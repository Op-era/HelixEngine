//! Thermally thick surface stack for exposed faces.
//!
//! A lumped voxel heats far too slowly for piloted ignition. Each heated face
//! keeps a short 1D stack. The surface node takes the incident flux and loses
//! heat by convection and radiation, then conducts into the voxel bulk.
//! Ignition uses the surface temperature. Stacks exist only while a face is
//! active, so the cost stays small next to the bulk step.

use crate::dna::{BOILING_K, LATENT_HEAT_VAPORIZATION};
use crate::material::Material;

pub const SURFACE_NODES: usize = 6;
/// Node thicknesses from the exposed face inward, metres.
pub const NODE_DX: [f32; SURFACE_NODES] = [0.0004, 0.0008, 0.0016, 0.0032, 0.0064, 0.0128];
/// Combined convection coefficient at ignition, W/(m^2·K). Janssens reports
/// about 35 W/(m^2·K) for wood in the cone calorimeter.
const H_CONV: f32 = 22.0;
const STEFAN: f32 = 5.670_374_4e-8;

#[derive(Clone, Debug)]
pub struct SurfaceStack {
    pub temperature: [f32; SURFACE_NODES],
    pub moisture: f32,
}

impl SurfaceStack {
    pub fn new(ambient: f32, moisture: f32) -> Self {
        Self {
            temperature: [ambient; SURFACE_NODES],
            moisture,
        }
    }

    pub fn surface_k(&self) -> f32 {
        self.temperature[0]
    }

    pub fn energy(&self, mat: &Material, area: f32, dry_density: f32) -> f64 {
        let mut e = 0.0;
        for (i, dx) in NODE_DX.iter().enumerate() {
            let mass = dry_density as f64 * area as f64 * *dx as f64;
            e += mass * mat.specific_heat as f64 * self.temperature[i] as f64;
        }
        e
    }
}

/// Advance one face stack. Returns heat conducted into the bulk, joules.
/// Positive means the bulk gains heat.
/// Apparent ignition inertia relative to room-temperature k*rho*c.
/// Bulk conduction keeps the table conductivity. The surface stack uses this
/// factor so piloted ignition times land near cone-calorimeter measurements
/// while the 1/q^2 thermally thick scaling is preserved.
pub fn ignition_inertia_scale(mat: &Material) -> f32 {
    crate::catalog::ignition_inertia_scale(mat.id)
}

pub fn step_stack(
    stack: &mut SurfaceStack,
    mat: &Material,
    area: f32,
    density: f32,
    bulk_k: f32,
    flux: f32,
    ambient: f32,
    dt: f32,
) -> f32 {
    let scale = ignition_inertia_scale(mat);
    let conductivity = mat.conductivity * scale;
    let specific_heat = mat.specific_heat * scale;
    let mut conducted_to_bulk = 0.0;
    let mut next = stack.temperature;
    for i in 0..SURFACE_NODES {
        let mass = density * area * NODE_DX[i];
        let cap = (mass * specific_heat).max(1.0e-6);
        let mut energy = cap * stack.temperature[i];
        if i == 0 {
            energy += flux * area * dt;
            let t = stack.temperature[0];
            let emissivity = crate::catalog::emissivity(mat.id).clamp(0.01, 1.0);
            let loss = H_CONV * (t - ambient) + emissivity * STEFAN * (t.powi(4) - ambient.powi(4));
            energy -= loss * area * dt;
        }
        let left_t = if i == 0 {
            None
        } else {
            Some(stack.temperature[i - 1])
        };
        let right_t = if i + 1 == SURFACE_NODES {
            bulk_k
        } else {
            stack.temperature[i + 1]
        };
        if let Some(tl) = left_t {
            let dx = 0.5 * (NODE_DX[i] + NODE_DX[i - 1]);
            energy += conductivity * area / dx * (tl - stack.temperature[i]) * dt;
        }
        let dx_r = if i + 1 == SURFACE_NODES {
            0.5 * NODE_DX[i] + 0.5 * NODE_DX[i]
        } else {
            0.5 * (NODE_DX[i] + NODE_DX[i + 1])
        };
        let q_right = conductivity * area / dx_r * (right_t - stack.temperature[i]) * dt;
        energy += q_right;
        if i + 1 == SURFACE_NODES {
            conducted_to_bulk -= q_right;
        }
        let mut t = energy / cap;
        if i == 0 && stack.moisture > 0.0 && t > BOILING_K {
            let skin_mass = density * area * NODE_DX[0];
            let water = stack.moisture * skin_mass;
            let excess = (t - BOILING_K) * cap;
            let evaporated = (excess / LATENT_HEAT_VAPORIZATION).min(water);
            stack.moisture = if skin_mass > 0.0 {
                ((water - evaporated) / skin_mass).max(0.0)
            } else {
                0.0
            };
            t = if stack.moisture > 1.0e-5 {
                BOILING_K
            } else {
                BOILING_K + ((excess - evaporated * LATENT_HEAT_VAPORIZATION) / cap).max(0.0)
            };
        }
        next[i] = t;
    }
    stack.temperature = next;
    conducted_to_bulk
}
