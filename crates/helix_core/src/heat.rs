//! Fixed-timestep heat, moisture, ignition, combustion, and wind advection.
//!
//! Conduction uses Fourier's law on voxel faces: Q = k * A / dx * dT * dt.
//! Wind uses a conservative upwind enthalpy flux scaled by [`WIND_COUPLING`].
//! Chunks sleep when every occupied voxel is near ambient, dry of combustion,
//! and not receiving face heat.

use rayon::prelude::*;

use crate::dna::{BOILING_K, LATENT_HEAT_VAPORIZATION};
use crate::grid::{
    local_index, split_coord, Chunk, ChunkCoord, VoxelGrid, CHUNK_SIZE, CHUNK_VOXELS, FLAG_BURNING,
    FLAG_PINNED,
};
use crate::material::{material, MaterialId};

/// Fraction of air-like advective transport coupled into solid voxels.
/// Full air coupling (rho_air * cp_air * v) would swamp conduction at 5 m/s.
pub const WIND_COUPLING: f32 = 0.02;
const AIR_RHO_CP: f32 = 1.2 * 1005.0;
/// Fuel mass burned per second per voxel while flaming, scaled by voxel volume
/// relative to a 0.25 m voxel. Documented sim constant, not a lab burn rate.
const BURN_RATE_KG_S: f32 = 0.002;
/// Share of combustion heat deposited back into the burning voxel.
const COMBUSTION_RETENTION: f32 = 0.35;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

impl VoxelGrid {
    pub fn step(&mut self) {
        let dt = 1.0 / self.sim_hz.max(1.0);
        self.step_dt(dt);
    }

    /// Advance by `seconds` using a caller-chosen step. The conduction check
    /// uses a large stable step because wood diffusivity is tiny. Gameplay
    /// stepping stays on [`Self::step`] at `sim_hz`.
    pub fn advance(&mut self, seconds: f32, dt: f32) {
        let mut left = seconds.max(0.0);
        let dt = dt.max(1.0e-4);
        while left > 1.0e-6 {
            let slice = dt.min(left);
            self.step_dt(slice);
            left -= slice;
        }
    }

    pub fn step_seconds(&mut self, seconds: f32) {
        let dt = 1.0 / self.sim_hz.max(1.0);
        let mut left = seconds.max(0.0);
        while left > 1.0e-6 {
            let slice = dt.min(left);
            self.step_dt(slice);
            left -= slice;
        }
    }

    pub fn step_dt(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        self.wind.time_s = self.time_s as f32;
        self.wake_active_chunks();

        let coords: Vec<ChunkCoord> = self.chunks.keys().copied().collect();
        let snapshot = Snapshot { grid: self };
        let updates: Vec<(ChunkCoord, ChunkUpdate)> = coords
            .par_iter()
            .filter_map(|coord| {
                let chunk = snapshot.grid.chunks.get(coord)?;
                if chunk.sleeping {
                    return None;
                }
                Some((*coord, simulate_chunk(snapshot.grid, *coord, chunk, dt)))
            })
            .collect();

        for (coord, update) in updates {
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.temperature = update.temperature;
                chunk.moisture = update.moisture;
                chunk.fuel_mass = update.fuel_mass;
                chunk.char_fraction = update.char_fraction;
                chunk.flags = update.flags;
                chunk.sleeping = update.sleeping;
            }
        }

        self.time_s += dt as f64;
    }

    pub fn clear_face_heat(&mut self) {
        self.face_heat.clear();
    }

    fn wake_active_chunks(&mut self) {
        let mut wake = Vec::new();
        for heat in &self.face_heat {
            let (coord, _) = split_coord(heat.x, heat.y, heat.z);
            wake.push(coord);
        }
        for (coord, chunk) in &self.chunks {
            if chunk.sleeping {
                continue;
            }
            for n in neighbor_chunks(*coord) {
                wake.push(n);
            }
        }
        for coord in wake {
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.sleeping = false;
            }
        }
        // A sleeping chunk next to a hot voxel must wake even if the hot chunk slept
        // on the previous step after cooling. Scan occupied neighbors of hot chunks.
        let hot: Vec<ChunkCoord> = self
            .chunks
            .iter()
            .filter(|(_, c)| chunk_is_hot(c, self.ambient_k, self.sleep_delta_k))
            .map(|(k, _)| *k)
            .collect();
        for coord in hot {
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.sleeping = false;
            }
            for n in neighbor_chunks(coord) {
                if let Some(chunk) = self.chunks.get_mut(&n) {
                    chunk.sleeping = false;
                }
            }
        }
    }

    pub fn add_face_heat(&mut self, x: i32, y: i32, z: i32, face: u8, flux: f32) {
        self.face_heat.push(crate::grid::FaceHeat {
            x,
            y,
            z,
            face,
            flux,
        });
        let (coord, _) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.sleeping = false;
        }
    }
}

struct Snapshot<'a> {
    grid: &'a VoxelGrid,
}

struct ChunkUpdate {
    temperature: Vec<f32>,
    moisture: Vec<f32>,
    fuel_mass: Vec<f32>,
    char_fraction: Vec<f32>,
    flags: Vec<u8>,
    sleeping: bool,
}

fn neighbor_chunks(c: ChunkCoord) -> [ChunkCoord; 6] {
    [
        ChunkCoord {
            x: c.x - 1,
            y: c.y,
            z: c.z,
        },
        ChunkCoord {
            x: c.x + 1,
            y: c.y,
            z: c.z,
        },
        ChunkCoord {
            x: c.x,
            y: c.y - 1,
            z: c.z,
        },
        ChunkCoord {
            x: c.x,
            y: c.y + 1,
            z: c.z,
        },
        ChunkCoord {
            x: c.x,
            y: c.y,
            z: c.z - 1,
        },
        ChunkCoord {
            x: c.x,
            y: c.y,
            z: c.z + 1,
        },
    ]
}

fn chunk_is_hot(chunk: &Chunk, ambient: f32, delta: f32) -> bool {
    for i in 0..CHUNK_VOXELS {
        if chunk.material[i] == 0 {
            continue;
        }
        if (chunk.temperature[i] - ambient).abs() > delta || chunk.flags[i] & FLAG_BURNING != 0 {
            return true;
        }
    }
    false
}

fn simulate_chunk(grid: &VoxelGrid, coord: ChunkCoord, chunk: &Chunk, dt: f32) -> ChunkUpdate {
    let mut temperature = chunk.temperature.clone();
    let mut moisture = chunk.moisture.clone();
    let mut fuel_mass = chunk.fuel_mass.clone();
    let mut char_fraction = chunk.char_fraction.clone();
    let mut flags = chunk.flags.clone();
    let dx = grid.voxel_size;
    let area = grid.face_area();
    let volume = grid.voxel_volume();

    for lz in 0..CHUNK_SIZE {
        for ly in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let i = local_index(lx, ly, lz);
                let id = MaterialId(chunk.material[i]);
                let Some(mat) = material(id) else { continue };
                if flags[i] & FLAG_PINNED != 0 {
                    continue;
                }
                let x = coord.x * CHUNK_SIZE + lx;
                let y = coord.y * CHUNK_SIZE + ly;
                let z = coord.z * CHUNK_SIZE + lz;
                let t0 = chunk.temperature[i];
                let dry_mass = chunk.density[i] * volume;
                let mut water = moisture[i] * dry_mass;
                let mut cap = dry_mass * mat.specific_heat + water * 4184.0;
                if cap <= 0.0 {
                    continue;
                }
                let mut energy = cap * t0;

                for (face, (dxn, dyn_, dzn)) in NEIGHBORS.iter().enumerate() {
                    let nx = x + dxn;
                    let ny = y + dyn_;
                    let nz = z + dzn;
                    let Some(neighbor) = read_voxel(grid, nx, ny, nz) else {
                        continue;
                    };
                    let Some(nmat) = material(neighbor.id) else {
                        continue;
                    };
                    let k = harmonic(mat.conductivity, nmat.conductivity);
                    let flux_w = k * area / dx * (neighbor.temperature - t0);
                    energy += flux_w * dt;
                    let _ = face;
                }

                let wind = grid.wind.sample(x, y, z);
                energy += wind_energy(grid, x, y, z, t0, &wind, area, dt);

                for heat in &grid.face_heat {
                    if heat.x == x && heat.y == y && heat.z == z {
                        energy += heat.flux * area * dt;
                    }
                }

                // Moisture: hold at boiling while water remains.
                let mut t = energy / cap;
                if t > BOILING_K && water > 0.0 {
                    let excess = (t - BOILING_K) * cap;
                    let evaporated = (excess / LATENT_HEAT_VAPORIZATION).min(water);
                    water -= evaporated;
                    energy -= evaporated * LATENT_HEAT_VAPORIZATION;
                    moisture[i] = if dry_mass > 0.0 {
                        water / dry_mass
                    } else {
                        0.0
                    };
                    cap = dry_mass * mat.specific_heat + water * 4184.0;
                    t = if water > 1.0e-8 {
                        BOILING_K
                    } else if cap > 0.0 {
                        energy / cap
                    } else {
                        BOILING_K
                    };
                }

                let mut fuel = fuel_mass[i];
                let mut burning = flags[i] & FLAG_BURNING != 0;
                if mat.combustible
                    && fuel > 0.0
                    && moisture[i] <= 0.02
                    && t >= mat.ignition_temperature
                {
                    burning = true;
                }
                if burning && grid.combustion_enabled && fuel > 0.0 {
                    let rate = BURN_RATE_KG_S * (volume / (0.25 * 0.25 * 0.25));
                    let burned = (rate * dt).min(fuel);
                    fuel -= burned;
                    let released = burned * mat.heat_of_combustion * COMBUSTION_RETENTION;
                    if cap > 0.0 {
                        t += released / cap;
                    }
                    let initial = (chunk.density[i] * volume).max(1.0e-6);
                    char_fraction[i] = (1.0 - fuel / initial).clamp(0.0, 1.0);
                    if fuel <= 1.0e-6 {
                        fuel = 0.0;
                        burning = false;
                        char_fraction[i] = 1.0;
                    }
                } else if burning && fuel <= 0.0 {
                    burning = false;
                }
                fuel_mass[i] = fuel;
                if burning {
                    flags[i] |= FLAG_BURNING;
                } else {
                    flags[i] &= !FLAG_BURNING;
                }
                temperature[i] = t;
            }
        }
    }

    let sleeping = update_should_sleep(
        &temperature,
        &flags,
        &chunk.material,
        grid.ambient_k,
        grid.sleep_delta_k,
    ) && grid.face_heat.iter().all(|h| {
        let (c, _) = split_coord(h.x, h.y, h.z);
        c != coord
    }) && grid.wind.speed() <= 1.0e-4;

    ChunkUpdate {
        temperature,
        moisture,
        fuel_mass,
        char_fraction,
        flags,
        sleeping,
    }
}

fn update_should_sleep(
    temperature: &[f32],
    flags: &[u8],
    material: &[u8],
    ambient: f32,
    delta: f32,
) -> bool {
    for i in 0..CHUNK_VOXELS {
        if material[i] == 0 {
            continue;
        }
        if flags[i] & FLAG_BURNING != 0 {
            return false;
        }
        if (temperature[i] - ambient).abs() > delta {
            return false;
        }
    }
    true
}

struct VoxelRead {
    id: MaterialId,
    temperature: f32,
}

fn read_voxel(grid: &VoxelGrid, x: i32, y: i32, z: i32) -> Option<VoxelRead> {
    let (coord, index) = split_coord(x, y, z);
    let chunk = grid.chunks.get(&coord)?;
    let id = MaterialId(chunk.material[index]);
    if id == MaterialId::EMPTY {
        return None;
    }
    Some(VoxelRead {
        id,
        temperature: chunk.temperature[index],
    })
}

fn harmonic(a: f32, b: f32) -> f32 {
    if a + b <= 0.0 {
        0.0
    } else {
        2.0 * a * b / (a + b)
    }
}

/// Conservative upwind exchange.
///
/// On each axis the inflow uses the upwind temperature and the outflow uses
/// this voxel temperature. A missing neighbor is treated as ambient air.
#[allow(clippy::too_many_arguments)]
fn wind_energy(
    grid: &VoxelGrid,
    x: i32,
    y: i32,
    z: i32,
    t0: f32,
    wind: &[f32; 3],
    area: f32,
    dt: f32,
) -> f32 {
    let mut energy = 0.0;
    let axes = [
        (wind[0], (-1, 0, 0), (1, 0, 0)),
        (wind[1], (0, -1, 0), (0, 1, 0)),
        (wind[2], (0, 0, -1), (0, 0, 1)),
    ];
    for (speed, neg, pos) in axes {
        if speed.abs() < 1.0e-5 {
            continue;
        }
        let h = WIND_COUPLING * AIR_RHO_CP * speed.abs();
        let up = if speed > 0.0 { neg } else { pos };
        let t_up = read_voxel(grid, x + up.0, y + up.1, z + up.2)
            .map(|v| v.temperature)
            .unwrap_or(grid.ambient_k);
        energy += h * area * (t_up - t0) * dt;
    }
    energy
}
