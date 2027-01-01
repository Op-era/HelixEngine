//! Species-level plant genome and environment inputs.
//!
//! The original environment-response genes stay on [`PlantGenome`]. Species
//! presets fill those genes plus the biology a growth step needs: thermal-time
//! base temperature, phenology targets, phyllotaxis, apical dominance, light-use
//! efficiency, transpiration, allometry, reproduction, and senescence.

use crate::species::{species_biology, SpeciesBiology, SpeciesId};

#[derive(Clone, Copy, Debug)]
pub struct PlantGenome {
    pub species: SpeciesId,
    /// 0 ignores hard soil, 1 strongly reduces root depth as hardness rises.
    pub root_depth_vs_hardness: f32,
    /// 0 ignores wet soil, 1 makes saturated mud likely to lose anchorage.
    pub anchor_vs_moisture: f32,
    /// 0 ignores wind, 1 strongly couples crown motion and toppling risk to wind.
    pub wind_response: f32,
    pub water_min: f32,
    pub water_max: f32,
    pub temperature_min_k: f32,
    pub temperature_max_k: f32,
}

impl Default for PlantGenome {
    fn default() -> Self {
        Self::cotton()
    }
}

impl PlantGenome {
    pub fn cotton() -> Self {
        species_biology(SpeciesId::Cotton).genome()
    }

    pub fn douglas_fir() -> Self {
        species_biology(SpeciesId::DouglasFir).genome()
    }

    pub fn switchgrass() -> Self {
        species_biology(SpeciesId::Switchgrass).genome()
    }

    pub fn from_species_name(name: &str) -> Option<Self> {
        SpeciesId::from_name(name).map(|id| species_biology(id).genome())
    }

    pub fn biology(&self) -> SpeciesBiology {
        species_biology(self.species)
    }

    pub fn environment_stress(&self, env: &PlantEnvironment) -> PlantStress {
        let water = if env.water_availability < self.water_min {
            self.water_min - env.water_availability
        } else if env.water_availability > self.water_max {
            env.water_availability - self.water_max
        } else {
            0.0
        };
        let temperature = if env.temperature_k < self.temperature_min_k {
            self.temperature_min_k - env.temperature_k
        } else if env.temperature_k > self.temperature_max_k {
            env.temperature_k - self.temperature_max_k
        } else {
            0.0
        };
        let speed =
            (env.wind[0] * env.wind[0] + env.wind[1] * env.wind[1] + env.wind[2] * env.wind[2])
                .sqrt();
        PlantStress {
            water,
            temperature,
            root_limit: self.root_depth_vs_hardness * env.soil_hardness.clamp(0.0, 1.0),
            anchor_loss: self.anchor_vs_moisture * env.soil_moisture.clamp(0.0, 1.0),
            wind_load: self.wind_response * speed,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlantEnvironment {
    pub soil_hardness: f32,
    pub soil_moisture: f32,
    pub wind: [f32; 3],
    pub water_availability: f32,
    pub temperature_k: f32,
    pub soil_temperature_k: f32,
    pub saturated: bool,
    pub mud: bool,
    pub frozen: bool,
    pub light: f32,
    pub precip_mm_day: f32,
    pub snow: bool,
}

impl Default for PlantEnvironment {
    fn default() -> Self {
        Self {
            soil_hardness: 0.45,
            soil_moisture: 0.15,
            wind: [0.0, 0.0, 0.0],
            water_availability: 0.5,
            temperature_k: 293.15,
            soil_temperature_k: 293.15,
            saturated: false,
            mud: false,
            frozen: false,
            light: 1.0,
            precip_mm_day: 0.0,
            snow: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlantStress {
    /// 0 inside tolerance, positive outside.
    pub water: f32,
    pub temperature: f32,
    /// Higher means roots penetrate less.
    pub root_limit: f32,
    /// Higher means weaker anchorage in wet soil.
    pub anchor_loss: f32,
    /// Higher means stronger wind loading.
    pub wind_load: f32,
}
