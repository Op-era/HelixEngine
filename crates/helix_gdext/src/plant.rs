use godot::prelude::*;
use helix_core::{PlantEnvironment, PlantGenome};

/// Genome data only. Growth is a later milestone.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixPlantGenome {
    genome: PlantGenome,
}

#[godot_api]
impl HelixPlantGenome {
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
        self.genome = PlantGenome {
            root_depth_vs_hardness,
            anchor_vs_moisture,
            wind_response,
            water_min,
            water_max,
            temperature_min_k,
            temperature_max_k,
        };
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
