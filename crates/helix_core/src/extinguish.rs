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
            Agent::DryChemical => self.apply_dry_chemical(mass_kg),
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
        let share = (dna.fuel_mass * 0.15).max(0.001);
        for (dx, _, dz) in spread {
            let nx = x + dx;
            let nz = z + dz;
            if self.get_material(nx, y, nz) == MaterialId::EMPTY {
                self.set_material(nx, y, nz, MaterialId::OIL);
                self.set_temperature(nx, y, nz, dna.temperature);
                self.ignite_fuel(nx, y, nz);
            }
        }
        self.set_temperature(x, y, z, dna.temperature + 20.0);
        let _ = share;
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

    fn apply_dry_chemical(&mut self, mass_kg: f32) {
        // Chain-breaking: flaming stops while the cloud lasts. Cooling is small.
        self.inhibit_s = self.inhibit_s.max(2.0 + 4.0 * mass_kg);
        let voxels = self.occupied_voxels();
        for [x, y, z] in voxels {
            if self.sample_dna(x, y, z).burning {
                self.clear_voxel_flame(x, y, z);
            }
        }
    }

    fn apply_foam(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        self.foam_cover = (self.foam_cover + mass_kg).min(4.0);
        self.foam_area_m2 = (self.foam_area_m2 - self.face_area() * mass_kg * 8.0).max(0.0);
        if self.get_material(x, y, z) == MaterialId::OIL
            || self.get_material(x, y, z) == MaterialId::GASOLINE
        {
            self.clear_voxel_flame(x, y, z);
        }
        for (dx, dy, dz) in [(0, 1, 0), (0, 0, 0), (1, 0, 0), (-1, 0, 0)] {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if self.is_gas_coord(nx, ny, nz) {
                self.ensure_gas(nx, ny, nz);
                if let Some(cell) = self.gas.cells.get_mut(&(nx, ny, nz)) {
                    cell.mass[O2] *= 0.4;
                }
            }
        }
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
            if self.get_material(x, y, z) == MaterialId::OIL && self.sample_dna(x, y, z).burning {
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
                let total = cell.total_mass().max(crate::gas::RHO_AMBIENT * volume);
                // Volume fraction ≈ mole fraction. Add CO2 and scale others down.
                let mut moles = 0.0;
                let molar = [0.032, 0.028, 0.044, 0.028, 0.018, 0.030, 0.012];
                for i in 0..7 {
                    moles += cell.mass[i] / molar[i];
                }
                let co2_moles = fraction * moles / (1.0 - fraction).max(0.05);
                cell.mass[CO2] += co2_moles * 0.044;
                let scale = 1.0 - fraction;
                cell.mass[O2] *= scale;
                cell.mass[N2] *= scale;
                let _ = total;
            }
        }
    }
}
