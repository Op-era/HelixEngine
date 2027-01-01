use godot::prelude::*;
use helix_core::{PlantEnvironment, PlantGenome};

/// Species-level genome. Growth lives on [`crate::grid::HelixVoxelGrid`].
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixPlantGenome {
    pub(crate) genome: PlantGenome,
}

#[godot_api]
impl HelixPlantGenome {
    #[func]
    fn from_species(&mut self, species: GString) -> bool {
        if let Some(genome) = PlantGenome::from_species_name(&species.to_string()) {
            self.genome = genome;
            true
        } else {
            false
        }
    }

    #[func]
    fn species(&self) -> GString {
        GString::from(self.genome.species.name())
    }

    #[func]
    fn set_genes(
        &mut self,
        root_depth_vs_hardness: f32,
        anchor_vs_moisture: f32,
        wind_response: f32,
        water_min: f32,
        water_max: f32,
        temperature_min_k: f32,
        temperature_max_k: f32,
    ) {
        self.genome.root_depth_vs_hardness = root_depth_vs_hardness;
        self.genome.anchor_vs_moisture = anchor_vs_moisture;
        self.genome.wind_response = wind_response;
        self.genome.water_min = water_min;
        self.genome.water_max = water_max;
        self.genome.temperature_min_k = temperature_min_k;
        self.genome.temperature_max_k = temperature_max_k;
    }

    #[func]
    fn environment_stress(
        &self,
        soil_hardness: f32,
        soil_moisture: f32,
        wind: Vector3,
        water_availability: f32,
        temperature_k: f32,
    ) -> VarDictionary {
        let stress = self.genome.environment_stress(&PlantEnvironment {
            soil_hardness,
            soil_moisture,
            wind: [wind.x, wind.y, wind.z],
            water_availability,
            temperature_k,
            ..PlantEnvironment::default()
        });
        let mut dict = VarDictionary::new();
        dict.set("water", stress.water);
        dict.set("temperature", stress.temperature);
        dict.set("root_limit", stress.root_limit);
        dict.set("anchor_loss", stress.anchor_loss);
        dict.set("wind_load", stress.wind_load);
        dict
    }
}

/// Handle for one planted seed. State is read back from the grid that owns it.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixPlant {
    id: i32,
}

#[godot_api]
impl HelixPlant {
    #[func]
    fn plant_seed(
        &mut self,
        grid: Gd<crate::grid::HelixVoxelGrid>,
        x: i32,
        y: i32,
        z: i32,
        genome: Gd<HelixPlantGenome>,
    ) -> i32 {
        let mut grid = grid;
        let id = grid
            .bind_mut()
            .plant_seed_genome(x, y, z, genome.bind().genome);
        self.id = id;
        id
    }

    #[func]
    fn get_id(&self) -> i32 {
        self.id
    }

    #[func]
    fn state(&self, grid: Gd<crate::grid::HelixVoxelGrid>) -> VarDictionary {
        grid.bind().plant_state(self.id)
    }
}
