//! Simple weather driver. Named regimes set wind, precipitation, and air
//! temperature. Daily growth reads those values; the heat solver still uses
//! the grid wind field.

use crate::grid::VoxelGrid;
use crate::material::MaterialId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Calm,
    Windy,
    Rainy,
    Snowy,
    Stormy,
    Dry,
}

impl WeatherKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "calm" => Some(Self::Calm),
            "windy" => Some(Self::Windy),
            "rainy" | "rain" => Some(Self::Rainy),
            "snowy" | "snow" => Some(Self::Snowy),
            "stormy" | "storm" => Some(Self::Stormy),
            "dry" => Some(Self::Dry),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Windy => "windy",
            Self::Rainy => "rainy",
            Self::Snowy => "snowy",
            Self::Stormy => "stormy",
            Self::Dry => "dry",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Weather {
    pub kind: WeatherKind,
    pub air_temp_k: f32,
    pub tmin_k: f32,
    pub tmax_k: f32,
    pub precip_mm_day: f32,
    pub snow: bool,
    pub wind: [f32; 3],
    pub gust: f32,
    /// Daily photosynthetically active radiation, MJ / m^2.
    pub par_mj_m2: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self::from_kind(WeatherKind::Calm)
    }
}

impl Weather {
    pub fn from_kind(kind: WeatherKind) -> Self {
        match kind {
            WeatherKind::Calm => Self {
                kind,
                air_temp_k: 295.15,
                tmin_k: 290.15,
                tmax_k: 300.15,
                precip_mm_day: 0.0,
                snow: false,
                wind: [1.5, 0.0, 0.0],
                gust: 0.05,
                par_mj_m2: 8.0,
            },
            WeatherKind::Windy => Self {
                kind,
                air_temp_k: 293.15,
                tmin_k: 288.15,
                tmax_k: 298.15,
                precip_mm_day: 0.0,
                snow: false,
                wind: [10.0, 0.0, 0.0],
                gust: 0.25,
                par_mj_m2: 7.0,
            },
            WeatherKind::Rainy => Self {
                kind,
                air_temp_k: 291.15,
                tmin_k: 288.15,
                tmax_k: 294.15,
                precip_mm_day: 12.0,
                snow: false,
                wind: [6.0, 0.0, 0.0],
                gust: 0.20,
                par_mj_m2: 4.0,
            },
            WeatherKind::Snowy => Self {
                kind,
                air_temp_k: 270.15,
                tmin_k: 266.15,
                tmax_k: 273.15,
                precip_mm_day: 8.0,
                snow: true,
                wind: [5.0, 0.0, 0.0],
                gust: 0.20,
                par_mj_m2: 3.0,
            },
            WeatherKind::Stormy => Self {
                kind,
                air_temp_k: 292.15,
                tmin_k: 288.15,
                tmax_k: 296.15,
                precip_mm_day: 28.0,
                snow: false,
                wind: [24.0, 0.0, 0.0],
                gust: 0.45,
                par_mj_m2: 3.5,
            },
            WeatherKind::Dry => Self {
                kind,
                air_temp_k: 303.15,
                tmin_k: 296.15,
                tmax_k: 310.15,
                precip_mm_day: 0.0,
                snow: false,
                wind: [3.0, 0.0, 0.0],
                gust: 0.10,
                par_mj_m2: 10.0,
            },
        }
    }

    pub fn mean_c(self) -> f32 {
        0.5 * (self.tmin_k + self.tmax_k) - 273.15
    }

    pub fn apply_to_grid(&self, grid: &mut VoxelGrid) {
        grid.wind.set(self.wind, self.gust);
        grid.ambient_k = self.air_temp_k;
        apply_soil_weather(grid, self);
    }
}

fn apply_soil_weather(grid: &mut VoxelGrid, weather: &Weather) {
    let capacity = crate::material::material(MaterialId::SOIL)
        .map(|m| m.moisture_capacity)
        .unwrap_or(0.25);
    let coords: Vec<_> = grid.chunks.keys().copied().collect();
    for coord in coords {
        for lz in 0..crate::grid::CHUNK_SIZE {
            for ly in 0..crate::grid::CHUNK_SIZE {
                for lx in 0..crate::grid::CHUNK_SIZE {
                    let x = coord.x * crate::grid::CHUNK_SIZE + lx;
                    let y = coord.y * crate::grid::CHUNK_SIZE + ly;
                    let z = coord.z * crate::grid::CHUNK_SIZE + lz;
                    if grid.get_material(x, y, z) != MaterialId::SOIL {
                        continue;
                    }
                    // Fast path: only the surface and the voxel immediately
                    // under it exchange water and heat with the weather.
                    let covered = grid.get_material(x, y + 1, z) == MaterialId::SOIL
                        || grid.get_material(x, y + 1, z).is_plant();
                    if covered && grid.get_material(x, y + 2, z) == MaterialId::SOIL {
                        continue;
                    }
                    let depth = if covered { 1.0 } else { 0.0 };
                    let t = grid.temperature(x, y, z);
                    let mix = if depth < 0.5 { 0.35 } else { 0.12 };
                    grid.set_temperature(x, y, z, t + (weather.air_temp_k - t) * mix);

                    let mut moist = grid.moisture(x, y, z);
                    if weather.precip_mm_day > 0.0 && !weather.snow {
                        let add = (weather.precip_mm_day / 80.0) * (1.0 / (1.0 + depth));
                        moist = (moist + add).min(capacity);
                    } else if weather.kind == WeatherKind::Dry || weather.precip_mm_day <= 0.0 {
                        let dry = if weather.kind == WeatherKind::Dry {
                            0.008
                        } else {
                            0.0004
                        };
                        moist = (moist - dry / (1.0 + depth)).max(0.02);
                    }
                    grid.set_moisture(x, y, z, moist);
                }
            }
        }
    }
}
