//! Fixed-timestep heat, moisture, ignition, combustion, and wind advection.
//!
//! Conduction uses Fourier's law on voxel faces: Q = k * A / dx * dT * dt.
//! Wind uses a conservative upwind enthalpy flux scaled by [`WIND_COUPLING`].
//! Chunks sleep when every occupied voxel is near ambient, dry of combustion,
//! and not receiving face heat.

use rayon::prelude::*;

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
                chunk.liquid_frac = update.liquid_frac;
                chunk.vapor_frac = update.vapor_frac;
                chunk.reaction = update.reaction;
                chunk.flags = update.flags;
                chunk.sleeping = update.sleeping;
            }
        }

        self.step_surfaces(dt);
        if self.gas.enabled {
            self.step_compartment_fire(dt);
            self.step_gas(dt);
            self.step_compartment_pressure(dt);
        }
        self.advance_burning_char(dt);
        self.step_foam(dt);
        self.step_leaks(dt);
        self.step_bleve(dt);
        // Free water is sparse. A large house steps it at 10 Hz so the
        // 20 Hz fire tick stays inside the 4 ms budget.
        if self.occupied_count() <= 20_000 || self.tick_index % 8 == 0 {
            let water_dt = if self.occupied_count() > 20_000 {
                dt * 8.0
            } else {
                dt
            };
            self.step_water(water_dt);
        }
        self.step_debris_heat(dt);
        // Moisture and thermal mechanics change slowly. Run them at 5 Hz.
        // Small scenes keep the 20 Hz moisture and mechanics step. A large
        // house runs those slower systems at 1.25 Hz.
        let slow = self.occupied_count() > 20_000;
        if !slow || self.tick_index % 16 == 0 {
            let scale = if slow { 16.0 } else { 1.0 };
            self.step_moisture(dt * scale);
            self.step_thermal_mechanics(dt * scale);
        }
        self.tick_index = self.tick_index.wrapping_add(1);
        if self.fracture_enabled {
            self.step_fracture();
        }
        self.time_s += dt as f64;
    }

    fn step_surfaces(&mut self, dt: f32) {
        let heats = self.face_heat.clone();
        for heat in &heats {
            let key = (heat.x, heat.y, heat.z, heat.face);
            let dna = self.sample_dna(heat.x, heat.y, heat.z);
            if dna.material == MaterialId::EMPTY {
                continue;
            }
            self.surfaces.entry(key).or_insert_with(|| {
                crate::surface::SurfaceStack::new(dna.temperature, dna.moisture)
            });
        }
        let mut flux_by_face = std::collections::HashMap::new();
        for heat in &heats {
            *flux_by_face
                .entry((heat.x, heat.y, heat.z, heat.face))
                .or_insert(0.0) += heat.flux;
        }
        let keys: Vec<(i32, i32, i32, u8)> = self.surfaces.keys().copied().collect();
        for key in keys {
            let (x, y, z, face) = key;
            let dna = self.sample_dna(x, y, z);
            let Some(mat) = material(dna.material) else {
                continue;
            };
            let flux = flux_by_face.get(&key).copied().unwrap_or(0.0);
            let area = self.face_area();
            let volume = self.voxel_volume();
            let ambient = self.ambient_k;
            let Some(stack) = self.surfaces.get_mut(&key) else {
                continue;
            };
            let into_bulk = crate::surface::step_stack(
                stack,
                mat,
                area,
                dna.density,
                dna.temperature,
                flux,
                ambient,
                dt,
                face,
                self.voxel_size,
            );
            let surface_k = stack.surface_k();
            let skin_moisture = stack.moisture;
            let (coord, index) = split_coord(x, y, z);
            if let Some(chunk) = self.chunks.get_mut(&coord) {
                let dry_mass = chunk.density[index] * volume;
                let cap = (dry_mass * mat.specific_heat).max(1.0e-6);
                chunk.temperature[index] += into_bulk / cap;
                chunk.sleeping = false;
                // Surface dries first. A wet core does not block surface ignition.
                let dry_enough = skin_moisture <= 0.02;
                if mat.combustible
                    && chunk.fuel_mass[index] > 0.0
                    && dry_enough
                    && surface_k >= mat.ignition_temperature
                {
                    chunk.flags[index] |= FLAG_BURNING;
                    self.burning_voxels.insert((x, y, z));
                }
            }
        }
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
        // Do not wake a neighbor merely because this chunk is awake. A sleeping
        // neighbor wakes only when a hot voxel touches it, below.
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
    liquid_frac: Vec<f32>,
    vapor_frac: Vec<f32>,
    reaction: Vec<f32>,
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
    let mut liquid_frac = chunk.liquid_frac.clone();
    let mut vapor_frac = chunk.vapor_frac.clone();
    let mut reaction = chunk.reaction.clone();
    let mut flags = chunk.flags.clone();
    let dx = grid.voxel_size;
    let area = grid.face_area();
    let volume = grid.voxel_volume();
    let mut surface_voxels = std::collections::HashSet::new();
    for key in grid.surfaces.keys() {
        surface_voxels.insert((key.0, key.1, key.2));
    }
    for heat in &grid.face_heat {
        surface_voxels.insert((heat.x, heat.y, heat.z));
    }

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
                // An ambient voxel with ambient neighbors does not conduct.
                // Skipping it keeps a mostly quiet awake chunk inside the tick budget.
                if flags[i] & FLAG_BURNING == 0
                    && (chunk.temperature[i] - grid.ambient_k).abs() <= grid.sleep_delta_k
                {
                    let mut quiet = true;
                    for (dxn, dyn_, dzn) in NEIGHBORS {
                        if let Some(neighbor) = read_voxel(grid, x + dxn, y + dyn_, z + dzn) {
                            if (neighbor.temperature - grid.ambient_k).abs() > grid.sleep_delta_k {
                                quiet = false;
                                break;
                            }
                        }
                    }
                    if quiet {
                        continue;
                    }
                }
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

                // Face flux is handled by the thermally thick surface stack.
                let mut t = energy / cap;
                if crate::catalog::is_water_cycle(id) || crate::response::melt_point(id).is_some() {
                    let mass = if crate::catalog::is_water_cycle(id) {
                        chunk.density[i] * volume
                    } else {
                        dry_mass
                    };
                    let before = crate::response::enthalpy_j(
                        id,
                        mass,
                        crate::response::PhaseBody {
                            temperature: t0,
                            liquid_frac: chunk.liquid_frac[i],
                            vapor_frac: chunk.vapor_frac[i],
                        },
                    );
                    let body = crate::response::apply_phase_heat(
                        id,
                        mass,
                        crate::response::PhaseBody {
                            temperature: t0,
                            liquid_frac: chunk.liquid_frac[i],
                            vapor_frac: chunk.vapor_frac[i],
                        },
                        energy - cap * t0,
                    );
                    let _ = before;
                    t = body.temperature;
                    liquid_frac[i] = body.liquid_frac;
                    vapor_frac[i] = body.vapor_frac;
                } else if water > 0.0 || chunk.vapor_frac[i] > 0.0 {
                    let vapor_mass = chunk.vapor_frac[i] * dry_mass;
                    let water_mass = water + vapor_mass;
                    let body = crate::response::apply_phase_heat(
                        MaterialId::WATER,
                        water_mass.max(1.0e-8),
                        crate::response::PhaseBody {
                            temperature: t0,
                            liquid_frac: chunk.liquid_frac[i],
                            vapor_frac: if water_mass > 0.0 {
                                vapor_mass / water_mass
                            } else {
                                0.0
                            },
                        },
                        (t - t0) * water_mass * 4184.0,
                    );
                    t = body.temperature;
                    liquid_frac[i] = body.liquid_frac;
                    vapor_frac[i] = body.vapor_frac;
                    moisture[i] = if dry_mass > 0.0 {
                        water_mass * (1.0 - body.vapor_frac) / dry_mass
                    } else {
                        0.0
                    };
                }

                let mut fuel = fuel_mass[i];
                let mut burning = flags[i] & FLAG_BURNING != 0;
                // Bulk ignition remains a fallback for voxels with no exposed stack.
                // Heated faces ignite from the surface temperature in `step_surfaces`.
                let has_surface = surface_voxels.contains(&(x, y, z));
                if !has_surface
                    && mat.combustible
                    && fuel > 0.0
                    && moisture[i] <= 0.02
                    && t >= mat.ignition_temperature
                {
                    burning = true;
                }
                reaction[i] = reaction_progress(id, t, reaction[i]);
                if burning && grid.combustion_enabled && fuel > 0.0 && !grid.gas.enabled {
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
        liquid_frac,
        vapor_frac,
        reaction,
        flags,
        sleeping,
    }
}

fn reaction_progress(id: MaterialId, temperature: f32, previous: f32) -> f32 {
    match crate::catalog::baked_reaction(id, temperature) {
        crate::response::ReactionKind::Dehydration => (previous + 0.02).min(1.0),
        crate::response::ReactionKind::Spalling => 1.0,
        crate::response::ReactionKind::Softening => (previous + 0.02).min(1.0),
        crate::response::ReactionKind::PyrolysisChar => (previous + 0.01).min(1.0),
        _ => previous,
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
