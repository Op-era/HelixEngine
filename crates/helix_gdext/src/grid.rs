use godot::prelude::*;
use helix_core::material::{material_by_name, MaterialId};
use helix_core::{DnaRanges, RegionId, VoxelGrid};

#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixVoxelGrid {
    grid: VoxelGrid,
}

#[godot_api]
impl HelixVoxelGrid {
    #[func]
    fn configure(&mut self, voxel_size: f32, sim_hz: f32, seed: i64) {
        self.grid = VoxelGrid::new(voxel_size);
        if sim_hz > 0.0 {
            self.grid.sim_hz = sim_hz;
        }
        self.grid.seed = seed as u32;
        self.grid.wind.seed = seed as u32;
    }

    #[func]
    fn set_material(&mut self, x: i32, y: i32, z: i32, material: GString) {
        if let Some(mat) = material_by_name(&material.to_string()) {
            self.grid.set_material(x, y, z, mat.id);
        }
    }

    #[func]
    fn get_material(&self, x: i32, y: i32, z: i32) -> GString {
        let id = self.grid.get_material(x, y, z);
        let name = helix_core::material(id).map(|m| m.name).unwrap_or("empty");
        GString::from(name)
    }

    #[func]
    fn set_region(&mut self, x: i32, y: i32, z: i32, region: i32) {
        self.grid
            .set_region(x, y, z, RegionId(region.max(0) as u16));
    }

    #[func]
    fn get_region(&self, x: i32, y: i32, z: i32) -> i32 {
        self.grid.region(x, y, z).0 as i32
    }

    #[func]
    fn generate_dna(&mut self, x: i32, y: i32, z: i32) {
        let id = self.grid.get_material(x, y, z);
        if id == MaterialId::EMPTY {
            return;
        }
        let ranges = DnaRanges::for_material(id);
        self.grid.generate_dna_at(x, y, z, &ranges);
    }

    #[func]
    fn sample_dna(&self, x: i32, y: i32, z: i32) -> VarDictionary {
        let dna = self.grid.sample_dna(x, y, z);
        let mut dict = VarDictionary::new();
        let mat_name = helix_core::material(dna.material)
            .map(|m| m.name)
            .unwrap_or("empty");
        dict.set("material", mat_name);
        dict.set("class", dna.class.name());
        dict.set("region", dna.region.0 as i32);
        dict.set("region_name", dna.region.name());
        dict.set("temperature", dna.temperature);
        dict.set("moisture", dna.moisture);
        dict.set("fuel_mass", dna.fuel_mass);
        dict.set("density", dna.density);
        dict.set("strength", dna.strength);
        dict.set(
            "grain",
            Vector3::new(dna.grain[0], dna.grain[1], dna.grain[2]),
        );
        dict.set("char_fraction", dna.char_fraction);
        dict.set("burning", dna.burning);
        dict.set("phase", dna.phase.name());
        dict.set("liquid_frac", dna.liquid_frac);
        dict.set("vapor_frac", dna.vapor_frac);
        dict
    }

    #[func]
    fn set_temperature(&mut self, x: i32, y: i32, z: i32, kelvin: f32) {
        self.grid.set_temperature(x, y, z, kelvin);
    }

    #[func]
    fn get_temperature(&self, x: i32, y: i32, z: i32) -> f32 {
        self.grid.temperature(x, y, z)
    }

    #[func]
    fn set_moisture(&mut self, x: i32, y: i32, z: i32, moisture: f32) {
        self.grid.set_moisture(x, y, z, moisture);
    }

    #[func]
    fn add_face_heat(&mut self, x: i32, y: i32, z: i32, face: i32, flux: f32) {
        self.grid
            .add_face_heat(x, y, z, face.clamp(0, 5) as u8, flux);
    }

    #[func]
    fn clear_face_heat(&mut self) {
        self.grid.clear_face_heat();
    }

    #[func]
    fn set_wind(&mut self, velocity: Vector3, gust_amplitude: f32) {
        self.grid
            .wind
            .set([velocity.x, velocity.y, velocity.z], gust_amplitude);
    }

    #[func]
    fn step(&mut self) {
        self.grid.step();
    }

    #[func]
    fn step_seconds(&mut self, seconds: f32) {
        self.grid.step_seconds(seconds);
    }

    #[func]
    fn get_time(&self) -> f64 {
        self.grid.time_s
    }

    #[func]
    fn burning_count(&self) -> i32 {
        self.grid.burning_count() as i32
    }

    #[func]
    fn max_temperature(&self) -> f32 {
        self.grid.max_temperature()
    }

    #[func]
    fn set_combustion_enabled(&mut self, enabled: bool) {
        self.grid.combustion_enabled = enabled;
    }
}
