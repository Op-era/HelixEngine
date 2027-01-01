//! Plant genome data and environment inputs. Growth is a later milestone.
//!
//! Environment values a future growth step will read:
//! - `soil_hardness` in 0..1, 0 loose and 1 rock-hard
//! - `soil_moisture` in 0..1, water available to roots
//! - `wind` in m/s
//! - `water_availability` in 0..1, including standing water and irrigation
//! - `temperature_k` of the surrounding air or soil
//!
//! The genome does not grow here. [`PlantGenome::environment_stress`] only
//! reports how far an environment sits outside the stored tolerances, plus
//! simple response weights a later simulator can multiply into growth rates.

#[derive(Clone, Copy, Debug)]
pub struct PlantGenome {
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
        Self {
            root_depth_vs_hardness: 0.6,
            anchor_vs_moisture: 0.5,
            wind_response: 0.4,
            water_min: 0.15,
            water_max: 0.85,
            temperature_min_k: 273.15,
            temperature_max_k: 313.15,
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

impl PlantGenome {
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
