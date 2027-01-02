//! Boiling-liquid expanding-vapour explosion of a heated propane vessel.
//!
//! Liquid propane follows the NIST Antoine equation. The steel shell weakens
//! on the Material DNA strength curve and bursts when hoop stress exceeds the
//! remaining strength. The fireball uses the CCPS diameter and duration.

use crate::catalog;
use crate::grid::VoxelGrid;
use crate::leak::LeakFuel;
use crate::material::MaterialId;
use crate::response::strength_retention;

/// NIST Chemistry WebBook, propane, Helgeson and Sage (1967), 277.6–360.8 K.
/// `log10(P/bar) = A − B/(T + C)`, T in kelvin.
pub const ANTOINE_A: f32 = 4.53678;
pub const ANTOINE_B: f32 = 1149.36;
pub const ANTOINE_C: f32 = 24.906;
/// CCPS, *Guidelines for Evaluating the Characteristics of Vapor Cloud
/// Explosions, Flash Fires, and BLEVEs* (1994): `D = 5.8 M^(1/3)` m.
pub const CCPS_DIAMETER_COEFF: f32 = 5.8;
/// Same source: `t = 0.45 M^(1/3)` s for `M < 30 000` kg.
pub const CCPS_DURATION_COEFF: f32 = 0.45;
pub const CCPS_DURATION_MASS_LIMIT_KG: f32 = 30_000.0;
/// Propane liquid density near 20 °C, kg/m³. Engineering ToolBox / NIST.
pub const PROPANE_LIQUID_RHO: f32 = 493.0;
/// Propane latent heat of vaporization near the boiling point, J/kg.
pub const PROPANE_LATENT_J_KG: f32 = 425_000.0;
/// Propane heat of combustion, J/kg. CRC / NFPA, about 46.4 MJ/kg.
pub const PROPANE_HOC_J_KG: f32 = 46.4e6;
/// Mild-steel yield used with the DNA retention curve, Pa. steel.tres yield_pa.
pub const STEEL_YIELD_PA: f32 = 275.0e6;

/// Typical 20 lb / 9.07 kg consumer cylinder. Diameter 0.305 m, height 0.61 m,
/// wall 2.5 mm. Service pressure of a DOT-4BA240 cylinder is 240 psi.
pub const CYLINDER_RADIUS_M: f32 = 0.1525;
pub const CYLINDER_WALL_M: f32 = 0.0025;
pub const CYLINDER_HEIGHT_M: f32 = 0.61;
pub const CYLINDER_FILL_KG: f32 = 9.07;

#[derive(Clone, Debug)]
pub struct PressureVessel {
    pub origin: (i32, i32, i32),
    pub liquid_kg: f32,
    pub vapor_kg: f32,
    pub temperature_k: f32,
    pub wall_k: f32,
    pub radius_m: f32,
    pub wall_m: f32,
    pub height_m: f32,
    pub pressure_pa: f32,
    pub hoop_pa: f32,
    pub strength_pa: f32,
    pub burst: bool,
    pub shell: Vec<(i32, i32, i32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Fireball {
    pub active: bool,
    pub mass_kg: f32,
    pub diameter_m: f32,
    pub duration_s: f32,
    pub age_s: f32,
    pub origin_m: [f32; 3],
}

impl Fireball {
    pub fn remaining_s(&self) -> f32 {
        (self.duration_s - self.age_s).max(0.0)
    }
}

/// Antoine vapour pressure of propane, pascals.
pub fn propane_vapor_pressure_pa(temperature_k: f32) -> f32 {
    let t = temperature_k.clamp(231.0, 360.0);
    let log10_bar = ANTOINE_A - ANTOINE_B / (t + ANTOINE_C);
    10.0f32.powf(log10_bar) * 1.0e5
}

/// Thin-wall hoop stress `σ = (P − P_atm) r / t`.
pub fn hoop_stress_pa(pressure_pa: f32, radius_m: f32, wall_m: f32) -> f32 {
    let gauge = (pressure_pa - crate::gas::P_AMBIENT).max(0.0);
    gauge * radius_m.max(1.0e-4) / wall_m.max(1.0e-5)
}

/// Remaining shell strength from the steel DNA curve.
pub fn shell_strength_pa(wall_k: f32) -> f32 {
    STEEL_YIELD_PA * strength_retention(MaterialId::STEEL, wall_k)
}

pub fn fireball_diameter_m(mass_kg: f32) -> f32 {
    CCPS_DIAMETER_COEFF * mass_kg.max(0.0).powf(1.0 / 3.0)
}

pub fn fireball_duration_s(mass_kg: f32) -> f32 {
    let m = mass_kg.max(0.0);
    if m < CCPS_DURATION_MASS_LIMIT_KG {
        CCPS_DURATION_COEFF * m.powf(1.0 / 3.0)
    } else {
        2.6 * m.powf(1.0 / 6.0)
    }
}

impl PressureVessel {
    pub fn cylinder_20lb(origin: (i32, i32, i32), ambient_k: f32) -> Self {
        let pressure = propane_vapor_pressure_pa(ambient_k);
        let hoop = hoop_stress_pa(pressure, CYLINDER_RADIUS_M, CYLINDER_WALL_M);
        Self {
            origin,
            liquid_kg: CYLINDER_FILL_KG,
            vapor_kg: 0.0,
            temperature_k: ambient_k,
            wall_k: ambient_k,
            radius_m: CYLINDER_RADIUS_M,
            wall_m: CYLINDER_WALL_M,
            height_m: CYLINDER_HEIGHT_M,
            pressure_pa: pressure,
            hoop_pa: hoop,
            strength_pa: shell_strength_pa(ambient_k),
            burst: false,
            shell: Vec::new(),
        }
    }

    pub fn fill_kg(&self) -> f32 {
        self.liquid_kg + self.vapor_kg
    }

    pub fn refresh_stress(&mut self) {
        self.pressure_pa = propane_vapor_pressure_pa(self.temperature_k);
        self.hoop_pa = hoop_stress_pa(self.pressure_pa, self.radius_m, self.wall_m);
        self.strength_pa = shell_strength_pa(self.wall_k);
    }

    pub fn should_burst(&self) -> bool {
        !self.burst && self.liquid_kg > 0.05 && self.hoop_pa > self.strength_pa
    }
}

/// Steel emissivity from the DNA profile, used by the renderer.
pub fn steel_emissivity() -> f32 {
    catalog::emissivity(MaterialId::STEEL)
}

impl VoxelGrid {
    /// Place a 20 lb propane cylinder as a steel shell around `origin`.
    pub fn place_propane_tank(&mut self, x: i32, y: i32, z: i32) {
        let mut vessel = PressureVessel::cylinder_20lb((x, y, z), self.ambient_k);
        let r: i32 = 1;
        let h = ((CYLINDER_HEIGHT_M / self.voxel_size).round() as i32).max(2);
        for dy in 0..h {
            for dz in -r..=r {
                for dx in -r..=r {
                    let shell = dx.abs() == r || dz.abs() == r || dy == 0 || dy == h - 1;
                    if !shell {
                        continue;
                    }
                    self.set_material(x + dx, y + dy, z + dz, MaterialId::STEEL);
                    self.anchor_voxel(x + dx, y + dy, z + dz);
                    vessel.shell.push((x + dx, y + dy, z + dz));
                }
            }
        }
        vessel.refresh_stress();
        self.vessels.push(vessel);
        self.fracture_enabled = true;
    }

    pub fn step_bleve(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if self.fireball.active {
            self.fireball.age_s += dt;
            if self.fireball.age_s >= self.fireball.duration_s {
                self.fireball.active = false;
            }
        }
        let n = self.vessels.len();
        for i in 0..n {
            if self.vessels[i].burst {
                continue;
            }
            self.heat_vessel(i, dt);
            self.vessels[i].refresh_stress();
            if self.vessels[i].should_burst() {
                self.burst_vessel(i);
            }
        }
    }

    fn heat_vessel(&mut self, index: usize, dt: f32) {
        let origin = self.vessels[index].origin;
        let mut wall = self.vessels[index].wall_k;
        let mut gas_k = self.ambient_k;
        let shell = self.vessels[index].shell.clone();
        for (x, y, z) in &shell {
            wall = wall.max(self.temperature(*x, *y, *z));
            for (dx, dy, dz) in [
                (-1, 0, 0),
                (1, 0, 0),
                (0, -1, 0),
                (0, 1, 0),
                (0, 0, -1),
                (0, 0, 1),
            ] {
                gas_k = gas_k.max(self.gas_temperature(x + dx, y + dy, z + dz));
            }
        }
        // Unwetted wall tracks the hotter of the steel and the nearby flame.
        let target = wall.max(gas_k);
        let vessel = &mut self.vessels[index];
        vessel.wall_k += (target - vessel.wall_k) * (dt * 2.0).min(1.0);
        // Liquid warms more slowly than the dry wall.
        vessel.temperature_k += (vessel.wall_k - vessel.temperature_k) * (dt * 0.35).min(1.0);
        let _ = origin;
        // Keep the shell voxels at the wall temperature so the DNA curve is
        // the same number the burst test reads.
        for (x, y, z) in shell {
            if self.get_material(x, y, z) == MaterialId::STEEL {
                let t = self.temperature(x, y, z).max(self.vessels[index].wall_k);
                self.set_temperature(x, y, z, t);
            }
        }
    }

    fn burst_vessel(&mut self, index: usize) {
        let mass = self.vessels[index].fill_kg();
        let origin = self.vessels[index].origin;
        let shell = self.vessels[index].shell.clone();
        self.vessels[index].burst = true;
        self.vessels[index].liquid_kg = 0.0;
        self.vessels[index].vapor_kg = 0.0;
        // Shell failure uses the existing fracture path: heated steel loses
        // strength, hoop load exceeds capacity, bonds break, debris detaches.
        self.fracture_enabled = true;
        for (x, y, z) in &shell {
            self.set_temperature(*x, *y, *z, self.vessels[index].wall_k.max(873.15));
            self.anchors.remove(&(*x, *y, *z));
            self.add_load(*x, *y, *z, [0.0, 80_000.0, 0.0]);
        }
        let _ = self.step_fracture();
        // Any remaining shell voxels are opened so the release is not trapped.
        for (x, y, z) in shell {
            if self.get_material(x, y, z) == MaterialId::STEEL {
                self.clear_voxel(x, y, z);
            }
        }
        let dx = self.voxel_size;
        self.fireball = Fireball {
            active: true,
            mass_kg: mass,
            diameter_m: fireball_diameter_m(mass),
            duration_s: fireball_duration_s(mass),
            age_s: 0.0,
            origin_m: [
                (origin.0 as f32 + 0.5) * dx,
                (origin.1 as f32 + 0.5) * dx + 0.75 * fireball_diameter_m(mass),
                (origin.2 as f32 + 0.5) * dx,
            ],
        };
        // Flash a share of the liquid into the surrounding air as propane.
        self.inject_leak_gas(origin.0, origin.1 + 1, origin.2, LeakFuel::Propane, mass * 0.35, 400.0);
        self.try_ignite_cloud(origin.0, origin.1 + 1, origin.2);
    }
}
