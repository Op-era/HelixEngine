//! Thermally thick surface stack for exposed faces.
//!
//! A lumped voxel heats far too slowly for piloted ignition. Each heated face
//! keeps a short 1D stack. The exposed node absorbs `α q_inc`, loses heat by
//! convection and radiation, and conducts inward. Ignition uses the surface
//! temperature. Stacks exist only while a face is active.
//!
//! Wood heat capacity follows Wood Handbook FPL-GTR-282 eq. 3-8a. Wood
//! conductivity rises about 2.5% per 10 °C. Those temperature-dependent
//! properties replace the former 2.6 multiplier on room-temperature `k ρ c`.
//! That multiplier was applied to both `k` and `c`, so thermal inertia rose
//! by 6.76 and ignition ran about twice as long as cone-calorimeter data.

use crate::dna::{BOILING_K, LATENT_HEAT_VAPORIZATION};
use crate::material::{Material, MaterialId};

pub const SURFACE_NODES: usize = 6;
/// Node thicknesses from the exposed face inward, metres.
pub const NODE_DX: [f32; SURFACE_NODES] = [0.0004, 0.0008, 0.0016, 0.0032, 0.0064, 0.0128];
const STEFAN: f32 = 5.670_374_4e-8;
/// Vertical free convection on a cone specimen, W/(m²·K). Janssens reports
/// a combined ignition coefficient near 35 W/(m²·K); that figure already
/// includes linearized radiation. Radiation is integrated separately here,
/// so the convective part is the free-convection value for a small specimen.
const H_CONV_VERTICAL: f32 = 8.0;
/// Horizontal heated-plate free convection, W/(m²·K).
const H_CONV_HORIZONTAL: f32 = 12.0;

pub fn stack_thickness_m() -> f32 {
    NODE_DX.iter().sum()
}

/// Wood Handbook FPL-GTR-282 eq. 3-8a. `t` is kelvin, result J/(kg·K).
/// The published fit is for 280–420 K. Above 147 °C the 420 K value is held
/// so pyrolysis does not invent extra heat capacity.
pub fn wood_specific_heat_j_kgk(temperature_k: f32) -> f32 {
    let t = temperature_k.clamp(280.0, 420.15);
    (0.1031 + 0.003867 * t) * 1000.0
}

/// Wood Handbook: conductivity rises about 2–3% per 10 °C. 24 °C is the
/// handbook reference temperature for the room-temperature table value.
pub fn wood_conductivity(k_room: f32, temperature_k: f32) -> f32 {
    let rise = (temperature_k - 297.15).max(0.0);
    k_room * (1.0 + 0.0025 * rise)
}

fn is_wood(mat: &Material) -> bool {
    matches!(
        mat.id,
        MaterialId::SOFTWOOD
            | MaterialId::HARDWOOD
            | MaterialId::GREEN_WOOD
            | MaterialId::LEAF
            | MaterialId::ROOT
            | MaterialId::FRUIT
    ) || mat.name.eq_ignore_ascii_case("softwood")
        || mat.name.eq_ignore_ascii_case("hardwood")
        || mat.name.eq_ignore_ascii_case("oak")
        || mat.name.eq_ignore_ascii_case("pine")
}

fn is_pmma(mat: &Material) -> bool {
    mat.id == MaterialId::PMMA || mat.name.eq_ignore_ascii_case("pmma")
}

/// Local conductivity and specific heat at a stack node.
pub fn node_properties(mat: &Material, temperature_k: f32, moisture: f32) -> (f32, f32) {
    if is_wood(mat) {
        let c_dry = wood_specific_heat_j_kgk(temperature_k);
        let m = moisture.clamp(0.0, 0.30);
        // Rule of mixtures below fiber saturation, Wood Handbook eq. 3-9
        // without the small Ac bond correction.
        let c = (c_dry + m * 4184.0) / (1.0 + m);
        let k = wood_conductivity(mat.conductivity, temperature_k) * (1.0 + 0.4 * m);
        (k, c)
    } else if is_pmma(mat) {
        // PMMA specific heat rises with temperature. A linear 0.25%/K slope
        // from the 293 K table value matches handbook compilations within
        // the ignition range.
        let c = mat.specific_heat * (1.0 + 0.0025 * (temperature_k - 293.15).max(0.0));
        let k = mat.conductivity * (1.0 + 0.0015 * (temperature_k - 293.15).max(0.0));
        (k, c)
    } else {
        (mat.conductivity, mat.specific_heat)
    }
}

pub fn convection_coefficient(face: u8) -> f32 {
    // Faces 2 and 3 are -Y and +Y.
    if face == 2 || face == 3 {
        H_CONV_HORIZONTAL
    } else {
        H_CONV_VERTICAL
    }
}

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
            let (_, c) = node_properties(mat, self.temperature[i], self.moisture);
            e += mass * c as f64 * self.temperature[i] as f64;
        }
        e
    }
}

/// Advance one face stack. Returns heat conducted into the bulk, joules.
/// Positive means the bulk gains heat.
pub fn step_stack(
    stack: &mut SurfaceStack,
    mat: &Material,
    area: f32,
    density: f32,
    bulk_k: f32,
    flux: f32,
    ambient: f32,
    dt: f32,
    face: u8,
    voxel_size: f32,
) -> f32 {
    let absorptivity = crate::catalog::emissivity(mat.id).clamp(0.05, 1.0);
    let h_conv = convection_coefficient(face);
    let mut conducted_to_bulk = 0.0;
    let mut next = stack.temperature;
    let remaining = (voxel_size - stack_thickness_m()).max(0.5 * voxel_size);
    for i in 0..SURFACE_NODES {
        let (conductivity, specific_heat) =
            node_properties(mat, stack.temperature[i], if i == 0 { stack.moisture } else { 0.0 });
        let mass = density * area * NODE_DX[i];
        let cap = (mass * specific_heat).max(1.0e-6);
        let mut energy = cap * stack.temperature[i];
        if i == 0 {
            energy += absorptivity * flux * area * dt;
            let t = stack.temperature[0];
            let emissivity = crate::catalog::emissivity(mat.id).clamp(0.01, 1.0);
            let loss = h_conv * (t - ambient) + emissivity * STEFAN * (t.powi(4) - ambient.powi(4));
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
            0.5 * NODE_DX[i] + 0.5 * remaining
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
