//! Moisture leaves a voxel as vapor and enters adjacent air.
//!
//! Boiling holds the voxel near 373.15 K until the local water is gone.
//! Below boiling, evaporation is slower and follows temperature and humidity.
//! Drying starts at the heated surface.

use crate::dna::{BOILING_K, LATENT_HEAT_VAPORIZATION};
use crate::grid::{split_coord, VoxelGrid};
use crate::material::{material, MaterialId};

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

impl VoxelGrid {
    pub fn set_air(&mut self, x: i32, y: i32, z: i32) {
        self.set_material(x, y, z, MaterialId::AIR);
    }

    pub fn vapor_kg(&self, x: i32, y: i32, z: i32) -> f32 {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| c.vapor_kg[index])
            .unwrap_or(0.0)
    }

    pub fn bound_water_kg(&self) -> f32 {
        let volume = self.voxel_volume();
        let mut mass = 0.0;
        for [x, y, z] in self.occupied_voxels() {
            let id = self.get_material(x, y, z);
            if id == MaterialId::AIR || id == MaterialId::WATER {
                continue;
            }
            mass += self.moisture(x, y, z) * self.sample_dna(x, y, z).density * volume;
        }
        mass
    }

    pub fn air_vapor_kg(&self) -> f32 {
        let mut mass = 0.0;
        for chunk in self.chunks.values() {
            for vapor in &chunk.vapor_kg {
                mass += *vapor;
            }
        }
        mass
    }

    /// Boil, dry inward from exposed faces, evaporate below boiling, and
    /// move vapor into neighboring air.
    pub fn step_moisture(&mut self, dt: f32) {
        let voxels = self.awake_voxels();
        let mut exports: Vec<(i32, i32, i32, f32)> = Vec::new();
        for [x, y, z] in voxels {
            let id = self.get_material(x, y, z);
            if id == MaterialId::EMPTY || id == MaterialId::AIR || id == MaterialId::WATER {
                continue;
            }
            if self.moisture(x, y, z) <= 0.0 {
                continue;
            }
            let Some(mat) = material(id) else { continue };
            let volume = self.voxel_volume();
            let dry = self.sample_dna(x, y, z).density * volume;
            let mut moisture = self.moisture(x, y, z);
            let mut temperature = self.temperature(x, y, z);
            let water = moisture * dry;
            if water <= 0.0 {
                continue;
            }
            let exposed = NEIGHBORS.iter().any(|(dx, dy, dz)| {
                let n = self.get_material(x + dx, y + dy, z + dz);
                n == MaterialId::EMPTY || n == MaterialId::AIR
            });
            let mut evaporated = 0.0;
            if temperature >= BOILING_K {
                let cap = dry * mat.specific_heat + water * 4184.0;
                let excess = ((temperature - BOILING_K) * cap).max(0.0);
                evaporated = (excess / LATENT_HEAT_VAPORIZATION).min(water);
                temperature = if water - evaporated > 1.0e-8 {
                    BOILING_K
                } else {
                    BOILING_K + ((excess - evaporated * LATENT_HEAT_VAPORIZATION) / cap.max(1.0e-6)).max(0.0)
                };
            } else if exposed {
                // Slow drying below boiling. Hotter and drier air removes water faster.
                let humidity = 0.5;
                let rate = 0.002 * ((temperature - 273.15) / 20.0).max(0.0) * (1.0 - humidity);
                evaporated = (water * rate * dt).min(water);
            }
            if evaporated <= 0.0 {
                continue;
            }
            moisture = ((water - evaporated) / dry.max(1.0e-8)).max(0.0);
            self.set_moisture(x, y, z, moisture);
            self.set_temperature(x, y, z, temperature);
            exports.push((x, y, z, evaporated));
        }
        for (x, y, z, mass) in exports {
            self.deposit_vapor(x, y, z, mass);
        }
    }

    fn deposit_vapor(&mut self, x: i32, y: i32, z: i32, mass: f32) {
        let mut targets = Vec::new();
        for (dx, dy, dz) in NEIGHBORS {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            let id = self.get_material(nx, ny, nz);
            if id == MaterialId::EMPTY || id == MaterialId::AIR {
                targets.push((nx, ny, nz));
            }
        }
        if targets.is_empty() {
            // Closed solid: keep vapor in the source voxel until a face opens.
            let (coord, index) = split_coord(x, y, z);
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.vapor_kg[index] += mass;
            }
            return;
        }
        let share = mass / targets.len() as f32;
        for (nx, ny, nz) in targets {
            if self.get_material(nx, ny, nz) == MaterialId::EMPTY {
                self.set_air(nx, ny, nz);
            }
            let (coord, index) = split_coord(nx, ny, nz);
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.vapor_kg[index] += share;
                chunk.temperature[index] = BOILING_K;
            }
        }
    }
}
