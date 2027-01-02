//! Propane and natural-gas leaks, flammability limits, and cloud deflagration.
//!
//! Propane is heavier than air and pools low. Methane is lighter and rises.
//! Ignition is allowed only inside the NFPA 497 volume-fraction limits. Once
//! lit, the flame crosses the flammable cloud at the E1 turbulent flame speed.

use crate::chemistry::{FLAME_O2_LIMIT, HUGGETT_J_PER_KG_O2};
use crate::compartment::BACKDRAFT_FLAME_M_S;
use crate::gas::{GasCell, METHANE, N2, O2, PROPANE};
use crate::grid::VoxelGrid;

/// NFPA 497 (2021) Table 4.4.2: propane LFL 2.1%, UFL 9.5% by volume.
pub const PROPANE_LFL: f32 = 0.021;
pub const PROPANE_UFL: f32 = 0.095;
/// NFPA 497 (2021) Table 4.4.2: methane LFL 5%, UFL 15% by volume.
pub const METHANE_LFL: f32 = 0.05;
pub const METHANE_UFL: f32 = 0.15;
/// NFPA 497 autoignition: propane 450 °C, methane 600 °C.
pub const PROPANE_AIT_K: f32 = 723.15;
pub const METHANE_AIT_K: f32 = 873.15;
/// Propane heat of combustion, J/kg.
pub const PROPANE_HOC: f32 = 46.4e6;
/// Methane heat of combustion, J/kg. CRC, about 50.0 MJ/kg.
pub const METHANE_HOC: f32 = 50.0e6;
/// Vapour density relative to air. NFPA 497: propane 1.6, methane 0.6.
pub const PROPANE_VAPOR_DENSITY: f32 = 1.55;
pub const METHANE_VAPOR_DENSITY: f32 = 0.55;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeakFuel {
    Propane,
    NaturalGas,
}

impl LeakFuel {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "propane" | "lpg" => Some(Self::Propane),
            "natural_gas" | "natural gas" | "methane" | "ng" => Some(Self::NaturalGas),
            _ => None,
        }
    }

    pub fn species(self) -> usize {
        match self {
            Self::Propane => PROPANE,
            Self::NaturalGas => METHANE,
        }
    }

    pub fn lfl(self) -> f32 {
        match self {
            Self::Propane => PROPANE_LFL,
            Self::NaturalGas => METHANE_LFL,
        }
    }

    pub fn ufl(self) -> f32 {
        match self {
            Self::Propane => PROPANE_UFL,
            Self::NaturalGas => METHANE_UFL,
        }
    }

    pub fn ait_k(self) -> f32 {
        match self {
            Self::Propane => PROPANE_AIT_K,
            Self::NaturalGas => METHANE_AIT_K,
        }
    }

    pub fn hoc(self) -> f32 {
        match self {
            Self::Propane => PROPANE_HOC,
            Self::NaturalGas => METHANE_HOC,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LeakSource {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub fuel: LeakFuel,
    pub kg_per_s: f32,
    pub temperature_k: f32,
}

#[derive(Clone, Debug, Default)]
pub struct LeakState {
    pub sources: Vec<LeakSource>,
    pub deflagrating: bool,
    pub flame_m: f32,
    pub origin: Option<(i32, i32, i32)>,
    pub released_kg: f32,
    pub burned_kg: f32,
}

impl VoxelGrid {
    pub fn start_leak(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        fuel: LeakFuel,
        kg_per_s: f32,
        temperature_k: f32,
    ) {
        self.leaks.sources.push(LeakSource {
            x,
            y,
            z,
            fuel,
            kg_per_s: kg_per_s.max(0.0),
            temperature_k,
        });
        self.gas.enabled = true;
    }

    pub fn inject_leak_gas(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        fuel: LeakFuel,
        kg: f32,
        temperature_k: f32,
    ) {
        if kg <= 0.0 || !self.is_gas_coord(x, y, z) {
            return;
        }
        self.ensure_gas(x, y, z);
        let species = fuel.species();
        let molar = crate::gas::species_molar(species);
        let add_moles = kg / molar;
        if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
            // Displace an equal number of moles of air so a light gas lowers
            // density and a heavy gas raises it, at nearly constant pressure.
            let mut moles = 0.0;
            for i in 0..crate::gas::N_SPECIES {
                moles += cell.mass[i] / crate::gas::species_molar(i);
            }
            if moles > 1.0e-8 {
                let frac = (add_moles / moles).clamp(0.0, 0.85);
                cell.mass[O2] *= 1.0 - frac;
                cell.mass[N2] *= 1.0 - frac;
            }
            let before = cell.total_mass();
            cell.mass[species] += kg;
            let after = cell.total_mass();
            if after > 1.0e-9 {
                cell.temperature =
                    (before * cell.temperature + kg * temperature_k) / after;
            }
        }
        self.leaks.released_kg += kg;
    }

    pub fn gas_in_flammable_range(&self, x: i32, y: i32, z: i32) -> bool {
        if !self.is_gas_coord(x, y, z) {
            return false;
        }
        let cell = self.gas_cell(x, y, z);
        flammable(&cell).is_some()
    }

    pub fn try_ignite_cloud(&mut self, x: i32, y: i32, z: i32) -> bool {
        if !self.gas_in_flammable_range(x, y, z) {
            return false;
        }
        self.leaks.deflagrating = true;
        self.leaks.flame_m = 0.0;
        self.leaks.origin = Some((x, y, z));
        true
    }

    pub fn step_leaks(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let sources = self.leaks.sources.clone();
        for source in sources {
            let kg = source.kg_per_s * dt;
            self.inject_leak_gas(
                source.x,
                source.y,
                source.z,
                source.fuel,
                kg,
                source.temperature_k,
            );
        }
        // Large houses settle the leak cloud at 5 Hz. Small scenes stay at
        // the sim rate so the pooling test still separates the two gases.
        if self.occupied_count() <= 20_000 || self.tick_index % 4 == 2 {
            let settle_dt = if self.occupied_count() > 20_000 {
                dt * 4.0
            } else {
                dt
            };
            self.settle_leak_gas(settle_dt);
        }
        self.maybe_autoignite_cloud();
        if self.leaks.deflagrating {
            self.step_cloud_deflagration(dt);
        }
    }

    fn settle_leak_gas(&mut self, dt: f32) {
        let has_leak = self.gas.cells.values().any(|cell| {
            cell.mass[crate::gas::PROPANE] > 1.0e-8 || cell.mass[crate::gas::METHANE] > 1.0e-8
        });
        if !has_leak {
            return;
        }
        let keys: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        let mut next = self.gas.cells.clone();
        for (x, y, z) in keys {
            let above = (x, y + 1, z);
            if !self.gas.cells.contains_key(&above) {
                continue;
            }
            let frac = (0.55 * dt * 20.0).clamp(0.0, 0.35);
            let mut low = next[&(x, y, z)];
            let mut up = next[&above];
            // Propane is denser than air (NFPA 497 vapour density 1.5) and
            // moves down. Methane is lighter (0.55) and moves up. Air returns
            // the opposite way so each cell keeps about the same total mass.
            let propane_down = up.mass[crate::gas::PROPANE] * frac;
            let methane_up = low.mass[crate::gas::METHANE] * frac;
            if propane_down <= 1.0e-9 && methane_up <= 1.0e-9 {
                continue;
            }
            up.mass[crate::gas::PROPANE] -= propane_down;
            low.mass[crate::gas::PROPANE] += propane_down;
            low.mass[crate::gas::METHANE] -= methane_up;
            up.mass[crate::gas::METHANE] += methane_up;
            let air_up = propane_down;
            let air_down = methane_up;
            let n2_up = air_up * crate::gas::Y_N2_AMBIENT;
            let o2_up = air_up * crate::gas::Y_O2_AMBIENT;
            let n2_down = air_down * crate::gas::Y_N2_AMBIENT;
            let o2_down = air_down * crate::gas::Y_O2_AMBIENT;
            let take_n2_low = n2_up.min(low.mass[crate::gas::N2]);
            let take_o2_low = o2_up.min(low.mass[crate::gas::O2]);
            let take_n2_up = n2_down.min(up.mass[crate::gas::N2]);
            let take_o2_up = o2_down.min(up.mass[crate::gas::O2]);
            low.mass[crate::gas::N2] += take_n2_up - take_n2_low;
            low.mass[crate::gas::O2] += take_o2_up - take_o2_low;
            up.mass[crate::gas::N2] += take_n2_low - take_n2_up;
            up.mass[crate::gas::O2] += take_o2_low - take_o2_up;
            next.insert((x, y, z), low);
            next.insert(above, up);
        }
        self.gas.cells = next;
    }

    fn maybe_autoignite_cloud(&mut self) {
        if self.leaks.deflagrating {
            return;
        }
        let keys: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        for (x, y, z) in keys {
            let cell = self.gas_cell(x, y, z);
            if let Some(fuel) = flammable(&cell) {
                let hot_gas = cell.temperature >= fuel.ait_k();
                let pilot = NEIGHBORS.iter().any(|(dx, dy, dz)| {
                    let n = self.sample_dna(x + dx, y + dy, z + dz);
                    n.burning || n.temperature >= fuel.ait_k()
                });
                if hot_gas || pilot {
                    self.try_ignite_cloud(x, y, z);
                    return;
                }
            }
        }
    }

    fn step_cloud_deflagration(&mut self, dt: f32) {
        let Some(origin) = self.leaks.origin else {
            self.leaks.deflagrating = false;
            return;
        };
        // Reuse the E1 turbulent deflagration speed.
        self.leaks.flame_m += BACKDRAFT_FLAME_M_S * dt;
        let reach = self.leaks.flame_m;
        let keys: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        let mut burned = 0.0;
        let mut released = 0.0;
        let mut still_fuel = false;
        for (x, y, z) in keys {
            let dx = (x - origin.0) as f32 * self.voxel_size;
            let dy = (y - origin.1) as f32 * self.voxel_size;
            let dz = (z - origin.2) as f32 * self.voxel_size;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            let cell = match self.gas.cells.get_mut(&(x, y, z)) {
                Some(c) => c,
                None => continue,
            };
            let Some(fuel) = flammable(cell) else {
                continue;
            };
            still_fuel = true;
            if dist > reach {
                continue;
            }
            let species = fuel.species();
            let take = cell.mass[species] * 0.45;
            if take <= 0.0 {
                continue;
            }
            let o2_need = take * fuel.hoc() / HUGGETT_J_PER_KG_O2;
            let o2_got = cell.mass[O2].min(o2_need);
            let actual = if o2_need > 0.0 {
                take * (o2_got / o2_need)
            } else {
                0.0
            };
            if actual <= 0.0 {
                continue;
            }
            cell.mass[species] -= actual;
            cell.mass[O2] -= o2_got;
            cell.mass[crate::gas::CO2] += actual * 2.8;
            cell.mass[crate::gas::H2O] += actual * 1.6;
            let joules = o2_got * HUGGETT_J_PER_KG_O2;
            cell.temperature = (cell.temperature
                + joules / (cell.total_mass().max(1.0e-4) * crate::gas::CP_GAS))
                .min(1900.0);
            burned += actual;
            released += joules;
        }
        self.leaks.burned_kg += burned;
        if released > 0.0 {
            self.last_hrr_w += released / dt.max(1.0e-4);
        }
        if !still_fuel || reach > 40.0 {
            self.leaks.deflagrating = false;
        }
    }
}

pub fn flammable(cell: &GasCell) -> Option<LeakFuel> {
    if cell.volume_fraction(O2) < FLAME_O2_LIMIT {
        return None;
    }
    let propane = cell.volume_fraction(PROPANE);
    if propane >= PROPANE_LFL && propane <= PROPANE_UFL {
        return Some(LeakFuel::Propane);
    }
    let methane = cell.volume_fraction(METHANE);
    if methane >= METHANE_LFL && methane <= METHANE_UFL {
        return Some(LeakFuel::NaturalGas);
    }
    None
}

