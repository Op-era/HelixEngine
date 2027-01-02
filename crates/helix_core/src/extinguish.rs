//! Extinguishing by mechanism, and liquid-fuel behaviour.
//!
//! Water cools and the steam displaces oxygen. Carbon dioxide displaces
//! oxygen with little cooling. Dry chemical interrupts the flame chain.
//! Foam floats and smothers. Oil floats on water; water thrown onto hot oil
//! sinks, flashes to steam, and ejects burning oil.

use crate::chemistry::chemistry;
use crate::gas::{CO2, H2O, N2, O2};
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

/// NFPA 11 minimum foam-solution application rate for hydrocarbon fuels.
pub const NFPA11_HYDROCARBON_L_MIN_M2: f32 = 4.1;
/// Low-expansion foam expansion ratio.
pub const FOAM_EXPANSION: f32 = 8.0;
/// Blanket depth that blocks vapor release and radiation feedback.
pub const FOAM_BLANKET_M: f32 = 0.010;
/// Time for 25% of the foam solution to drain, seconds. About 3 min.
pub const FOAM_DRAIN_25_S: f32 = 180.0;
/// EN 1568-3 Class I extinguishment time for a hydrocarbon fire, seconds.
pub const EN1568_CLASS_I_EXTINGUISH_S: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Water,
    CarbonDioxide,
    DryChemical,
    Foam,
}

impl Agent {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "water" => Some(Self::Water),
            "co2" | "carbon_dioxide" | "carbon dioxide" => Some(Self::CarbonDioxide),
            "dry_chemical" | "dry chemical" | "abc" => Some(Self::DryChemical),
            "foam" => Some(Self::Foam),
            _ => None,
        }
    }
}

impl VoxelGrid {
    pub fn apply_agent(&mut self, x: i32, y: i32, z: i32, agent: Agent, mass_kg: f32) {
        if mass_kg <= 0.0 {
            return;
        }
        match agent {
            Agent::Water => self.apply_water(x, y, z, mass_kg),
            Agent::CarbonDioxide => self.apply_co2(x, y, z, mass_kg),
            Agent::DryChemical => self.apply_dry_chemical(x, y, z, mass_kg),
            Agent::Foam => self.apply_foam(x, y, z, mass_kg),
        }
    }

    fn apply_water(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        let id = self.get_material(x, y, z);
        let chem = chemistry(id);
        if chem.liquid && chem.floats_on_water && self.temperature(x, y, z) >= chem.fire_point_k {
            self.slopover(x, y, z, mass_kg);
            return;
        }
        if id != MaterialId::EMPTY && id != MaterialId::AIR {
            let dna = self.sample_dna(x, y, z);
            let mass = (dna.density * self.voxel_volume()).max(1.0e-4);
            let cool = (mass_kg * 4184.0 * 40.0 + mass_kg * 2.26e6 * 0.35) / (mass * 1500.0);
            self.set_temperature(x, y, z, (dna.temperature - cool).max(self.ambient_k));
            if dna.burning && dna.temperature - cool < 500.0 {
                self.clear_voxel_flame(x, y, z);
            }
        }
        // Steam displaces oxygen in neighboring gas.
        let steam = mass_kg * 0.8;
        for (dx, dy, dz) in [
            (0, 0, 0),
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if self.is_gas_coord(nx, ny, nz) {
                self.ensure_gas(nx, ny, nz);
                self.add_gas_species(nx, ny, nz, H2O, steam / 7.0, 373.15);
                if let Some(cell) = self.gas.cells.get_mut(&(nx, ny, nz)) {
                    let displace = (steam / 7.0) * 0.4;
                    let take_o2 = cell.mass[O2].min(displace * 0.23);
                    let take_n2 = cell.mass[N2].min(displace * 0.77);
                    cell.mass[O2] -= take_o2;
                    cell.mass[N2] -= take_n2;
                    cell.temperature = (cell.temperature - 15.0).max(self.ambient_k);
                }
            }
        }
    }

    fn slopover(&mut self, x: i32, y: i32, z: i32, water_kg: f32) {
        // Water sinks through hot oil, flashes, and throws burning oil outward.
        self.slopover_area_m2 += self.face_area() * (1.0 + 4.0 * water_kg.max(0.05));
        let spread = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 0, 1),
            (0, 0, -1),
            (1, 0, 1),
            (-1, 0, -1),
        ];
        let dna = self.sample_dna(x, y, z);
        let mut targets = Vec::new();
        for (dx, _, dz) in spread {
            let nx = x + dx;
            let nz = z + dz;
            if self.get_material(nx, y, nz) == MaterialId::EMPTY {
                targets.push((nx, nz));
            }
        }
        // Ejected oil comes out of the source voxel. A full new voxel is not created.
        let share = if targets.is_empty() {
            0.0
        } else {
            (dna.fuel_mass * 0.15 / targets.len() as f32).min(dna.fuel_mass / targets.len() as f32)
        };
        let mut moved = 0.0;
        for (nx, nz) in targets {
            if share <= 1.0e-6 {
                break;
            }
            self.set_material(nx, y, nz, MaterialId::OIL);
            self.set_fuel_mass(nx, y, nz, share);
            self.set_temperature(nx, y, nz, dna.temperature);
            self.ignite_fuel(nx, y, nz);
            moved += share;
        }
        self.set_fuel_mass(x, y, z, (dna.fuel_mass - moved).max(0.0));
        self.set_temperature(x, y, z, dna.temperature + 20.0);
        for (dx, dy, dz) in [(0, 1, 0), (1, 0, 0), (-1, 0, 0)] {
            if self.is_gas_coord(x + dx, y + dy, z + dz) {
                self.add_gas_species(x + dx, y + dy, z + dz, H2O, water_kg * 0.3, 400.0);
            }
        }
    }

    fn apply_co2(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        let targets = if self.is_gas_coord(x, y, z) {
            vec![(x, y, z)]
        } else {
            vec![
                (x + 1, y, z),
                (x - 1, y, z),
                (x, y + 1, z),
                (x, y - 1, z),
                (x, y, z + 1),
                (x, y, z - 1),
            ]
        };
        let share = mass_kg / targets.len() as f32;
        for (nx, ny, nz) in targets {
            if !self.is_gas_coord(nx, ny, nz) {
                continue;
            }
            self.ensure_gas(nx, ny, nz);
            self.add_gas_species(nx, ny, nz, CO2, share, self.ambient_k);
            if let Some(cell) = self.gas.cells.get_mut(&(nx, ny, nz)) {
                // CO2 displaces oxygen. Little cooling.
                let displace = share * 0.7;
                cell.mass[O2] = (cell.mass[O2] - displace * 0.23).max(0.0);
                cell.mass[N2] = (cell.mass[N2] - displace * 0.77).max(0.0);
            }
        }
    }

    fn apply_dry_chemical(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        // Chain-breaking stays inside the discharge cloud. Cooling is small.
        self.inhibit_s = self.inhibit_s.max(2.0 + 4.0 * mass_kg);
        self.inhibit_origin = Some((x, y, z));
        self.inhibit_radius_m = (1.0 + mass_kg).clamp(1.0, 3.0);
        let voxels = self.occupied_voxels();
        for [vx, vy, vz] in voxels {
            if self.sample_dna(vx, vy, vz).burning && self.dry_chemical_inhibits(vx, vy, vz) {
                self.clear_voxel_flame(vx, vy, vz);
            }
        }
    }

    fn apply_foam(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        // Treat the applied mass as foam solution at about 1000 kg/m³.
        self.apply_foam_solution_l(x, y, z, mass_kg * 1000.0);
    }

    /// Apply finished foam solution, litres, onto the liquid surface at (x, y, z)
    /// and its neighbours. NFPA 11 hydrocarbon rate is 4.1 L/min/m².
    pub fn apply_foam_solution_l(&mut self, x: i32, y: i32, z: i32, litres: f32) {
        if litres <= 0.0 {
            return;
        }
        let mut targets = vec![(x, y, z)];
        for (dx, _, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (1, 0, 1), (-1, 0, -1), (1, 0, -1), (-1, 0, 1)] {
            targets.push((x + dx, y, z + dz));
        }
        let liquid: Vec<(i32, i32, i32)> = targets
            .into_iter()
            .filter(|&(tx, ty, tz)| {
                let id = self.get_material(tx, ty, tz);
                id == MaterialId::OIL || id == MaterialId::GASOLINE
            })
            .collect();
        if liquid.is_empty() {
            return;
        }
        // Low-expansion foam, expansion ratio 8. Depth added is solution volume
        // times expansion, spread over the wetted liquid area.
        let area = self.face_area() * liquid.len() as f32;
        let depth = (litres / 1000.0) * FOAM_EXPANSION / area.max(1.0e-4);
        for key in liquid {
            let entry = self.foam_depth_m.entry(key).or_insert(0.0);
            *entry += depth;
            if *entry >= FOAM_BLANKET_M {
                self.clear_voxel_flame(key.0, key.1, key.2);
            }
        }
        self.foam_cover = self
            .foam_depth_m
            .values()
            .copied()
            .fold(0.0, f32::max);
    }

    /// Apply foam solution to every liquid-fuel voxel at `litres` total.
    pub fn apply_foam_pool_l(&mut self, litres: f32) {
        let mut liquid = Vec::new();
        for [x, y, z] in self.occupied_voxels() {
            let id = self.get_material(x, y, z);
            if id == MaterialId::OIL || id == MaterialId::GASOLINE {
                liquid.push((x, y, z));
            }
        }
        if liquid.is_empty() || litres <= 0.0 {
            return;
        }
        let area = self.face_area() * liquid.len() as f32;
        let depth = (litres / 1000.0) * FOAM_EXPANSION / area.max(1.0e-4);
        for key in liquid {
            let entry = self.foam_depth_m.entry(key).or_insert(0.0);
            *entry += depth;
            if *entry >= FOAM_BLANKET_M {
                self.clear_voxel_flame(key.0, key.1, key.2);
            }
        }
    }

    /// Drain the blanket and keep covered liquid from burning. Drainage follows
    /// a 25% drain time of about 3 min, typical of a stable low-expansion foam.
    pub fn step_foam(&mut self, dt: f32) {
        if dt <= 0.0 || self.foam_depth_m.is_empty() {
            return;
        }
        let drain = dt / FOAM_DRAIN_25_S;
        let keys: Vec<(i32, i32, i32)> = self.foam_depth_m.keys().copied().collect();
        for key in keys {
            if let Some(depth) = self.foam_depth_m.get_mut(&key) {
                *depth = (*depth * (1.0 - 0.25 * drain)).max(0.0);
            }
            if self.foam_covers(key.0, key.1, key.2) {
                self.clear_voxel_flame(key.0, key.1, key.2);
            }
        }
        self.foam_depth_m.retain(|_, depth| *depth > 1.0e-8);
    }

    pub fn foam_covers(&self, x: i32, y: i32, z: i32) -> bool {
        self.foam_depth_m
            .get(&(x, y, z))
            .copied()
            .unwrap_or(0.0)
            >= FOAM_BLANKET_M
    }

    fn clear_voxel_flame(&mut self, x: i32, y: i32, z: i32) {
        let (coord, index) = crate::grid::split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.flags[index] &= !crate::grid::FLAG_BURNING;
        }
    }

    pub fn oil_burning_area_m2(&self) -> f32 {
        let mut area = 0.0;
        for [x, y, z] in self.occupied_voxels() {
            if self.get_material(x, y, z) == MaterialId::OIL
                && self.sample_dna(x, y, z).burning
                && !self.foam_covers(x, y, z)
            {
                area += self.face_area();
            }
        }
        area + self.slopover_area_m2
    }

    pub fn flood_co2_fraction(&mut self, seed: (i32, i32, i32), fraction: f32) {
        self.refresh_compartment(seed);
        let cells = self.compartment.cells.clone();
        if cells.is_empty() {
            return;
        }
        let volume = self.voxel_volume();
        for (x, y, z) in cells {
            self.ensure_gas(x, y, z);
            if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
                let _ = volume;
                // Design concentration is the final CO2 mole fraction.
                // Scale the other species, then set CO2 so that fraction is exact.
                let molar = [0.032, 0.028, 0.044, 0.028, 0.018, 0.030, 0.012];
                let scale = (1.0 - fraction).max(0.0);
                let mut other_moles = 0.0;
                for i in 0..7 {
                    if i == CO2 {
                        continue;
                    }
                    cell.mass[i] *= scale;
                    other_moles += cell.mass[i] / molar[i];
                }
                let co2_moles = if scale > 1.0e-6 {
                    fraction * other_moles / scale
                } else {
                    other_moles
                };
                cell.mass[CO2] = co2_moles * molar[CO2];
            }
        }
    }
}
