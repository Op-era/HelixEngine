//! Sparse free water: shallow films on surfaces, falling particles, soaking,
//! runoff, and evaporation through the existing moisture path.
//!
//! Water exists only where it has been added. A closed inventory stays within
//! 0.1% because every transfer is a conservative debit and credit.

use std::collections::HashMap;

use crate::dna::BOILING_K;
use crate::grid::VoxelGrid;
use crate::hose::WATER_RHO;
use crate::material::material;

const G: f32 = 9.81;
/// Film deeper than this spills to a neighbour or falls.
const FILM_MAX_M: f32 = 0.012;
/// Capillary soak rate into a porous voxel, kg/(m²·s) at unit head.
const SOAK_KG_M2_S: f32 = 0.08;

#[derive(Clone, Copy, Debug)]
pub struct Film {
    pub mass_kg: f32,
    pub temperature_k: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub mass_kg: f32,
    pub temperature_k: f32,
    pub droplet_m: f32,
}

#[derive(Clone, Debug, Default)]
pub struct WaterField {
    pub films: HashMap<(i32, i32, i32), Film>,
    pub drops: Vec<Drop>,
    pub injected_kg: f64,
    pub vaporized_kg: f64,
    pub soaked_kg: f64,
}

impl WaterField {
    pub fn free_kg(&self) -> f64 {
        let films: f64 = self.films.values().map(|f| f.mass_kg as f64).sum();
        let drops: f64 = self.drops.iter().map(|d| d.mass_kg as f64).sum();
        films + drops
    }
}

impl VoxelGrid {
    pub fn add_water(&mut self, x: i32, y: i32, z: i32, kg: f32) {
        if kg <= 0.0 {
            return;
        }
        self.water.injected_kg += kg as f64;
        if self.is_gas_coord(x, y, z) {
            self.water.drops.push(Drop {
                x: (x as f32 + 0.5) * self.voxel_size,
                y: (y as f32 + 0.5) * self.voxel_size,
                z: (z as f32 + 0.5) * self.voxel_size,
                vx: 0.0,
                vy: 0.0,
                vz: 0.0,
                mass_kg: kg,
                temperature_k: 293.15,
                droplet_m: 0.002,
            });
        } else {
            self.deposit_film(x, y, z, kg, 293.15);
        }
    }

    pub fn water_mass_kg(&self) -> f64 {
        self.water.free_kg() + self.water.soaked_kg + self.water.vaporized_kg
    }

    pub fn film_depth_m(&self, x: i32, y: i32, z: i32) -> f32 {
        let Some(film) = self.water.films.get(&(x, y, z)) else {
            return 0.0;
        };
        film.mass_kg / (WATER_RHO * self.face_area())
    }

    fn deposit_film(&mut self, x: i32, y: i32, z: i32, kg: f32, temperature_k: f32) {
        let entry = self.water.films.entry((x, y, z)).or_insert(Film {
            mass_kg: 0.0,
            temperature_k,
        });
        let total = entry.mass_kg + kg;
        if total > 1.0e-9 {
            entry.temperature_k =
                (entry.mass_kg * entry.temperature_k + kg * temperature_k) / total;
        }
        entry.mass_kg = total;
    }

    pub fn step_water(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if self.water.films.is_empty() && self.water.drops.is_empty() {
            return;
        }
        self.step_drops(dt);
        self.step_films(dt);
        self.soak_films(dt);
        self.evaporate_films(dt);
        self.water.films.retain(|_, film| film.mass_kg > 1.0e-7);
        self.water.drops.retain(|drop| drop.mass_kg > 1.0e-7);
        self.merge_drops();
    }

    fn merge_drops(&mut self) {
        if self.water.drops.len() < 24 {
            return;
        }
        let dx = self.voxel_size;
        let mut merged: HashMap<(i32, i32, i32), Drop> = HashMap::new();
        for drop in self.water.drops.drain(..) {
            let key = (
                (drop.x / dx).floor() as i32,
                (drop.y / dx).floor() as i32,
                (drop.z / dx).floor() as i32,
            );
            merged
                .entry(key)
                .and_modify(|kept| {
                    let total = kept.mass_kg + drop.mass_kg;
                    if total > 1.0e-9 {
                        kept.vx = (kept.vx * kept.mass_kg + drop.vx * drop.mass_kg) / total;
                        kept.vy = (kept.vy * kept.mass_kg + drop.vy * drop.mass_kg) / total;
                        kept.vz = (kept.vz * kept.mass_kg + drop.vz * drop.mass_kg) / total;
                        kept.temperature_k = (kept.temperature_k * kept.mass_kg
                            + drop.temperature_k * drop.mass_kg)
                            / total;
                    }
                    kept.mass_kg = total;
                    kept.droplet_m = kept.droplet_m.min(drop.droplet_m);
                })
                .or_insert(drop);
        }
        self.water.drops = merged.into_values().collect();
    }

    fn step_drops(&mut self, dt: f32) {
        let dx = self.voxel_size;
        let mut landed: Vec<(i32, i32, i32, f32, f32)> = Vec::new();
        let mut drops = std::mem::take(&mut self.water.drops);
        for drop in &mut drops {
            drop.vy -= G * dt;
            drop.x += drop.vx * dt;
            drop.y += drop.vy * dt;
            drop.z += drop.vz * dt;
            let ix = (drop.x / dx).floor() as i32;
            let iy = (drop.y / dx).floor() as i32;
            let iz = (drop.z / dx).floor() as i32;
            if !self.is_gas_coord(ix, iy, iz) {
                landed.push((ix, iy, iz, drop.mass_kg, drop.temperature_k));
                drop.mass_kg = 0.0;
                continue;
            }
            // Evaporate a falling drop that crosses hot gas.
            let gas_k = self.gas_temperature(ix, iy, iz);
            if gas_k > BOILING_K && drop.mass_kg > 0.0 {
                let area = 6.0 * drop.mass_kg / (WATER_RHO * drop.droplet_m.max(1.0e-5));
                let evap = (0.002 * area * (gas_k - BOILING_K) / 400.0 * dt).min(drop.mass_kg);
                if evap > 0.0 {
                    drop.mass_kg -= evap;
                    landed.push((ix, iy, iz, -evap, gas_k));
                }
            }
        }
        self.water.drops = drops;
        for (x, y, z, kg, t) in landed {
            if kg < 0.0 {
                let steam = -kg;
                self.water.vaporized_kg += steam as f64;
                self.add_gas_species(x, y, z, crate::gas::H2O, steam, t.max(BOILING_K));
                continue;
            }
            // Land on the solid that occupies this cell, or on the voxel below.
            if !self.is_gas_coord(x, y, z) {
                self.deposit_film(x, y, z, kg, t);
            } else if !self.is_gas_coord(x, y - 1, z) {
                self.deposit_film(x, y - 1, z, kg, t);
            } else {
                self.water.drops.push(Drop {
                    x: (x as f32 + 0.5) * dx,
                    y: (y as f32 + 0.5) * dx,
                    z: (z as f32 + 0.5) * dx,
                    vx: 0.0,
                    vy: 0.0,
                    vz: 0.0,
                    mass_kg: kg,
                    temperature_k: t,
                    droplet_m: 0.002,
                });
            }
        }
    }

    fn step_films(&mut self, dt: f32) {
        let keys: Vec<(i32, i32, i32)> = self.water.films.keys().copied().collect();
        let mut moves: Vec<(i32, i32, i32, i32, i32, i32, f32)> = Vec::new();
        let runoff = self.tick_index % 2 == 0;
        for (x, y, z) in keys {
            let Some(film) = self.water.films.get(&(x, y, z)).copied() else {
                continue;
            };
            if film.mass_kg <= 1.0e-7 {
                continue;
            }
            if !runoff {
                continue;
            }
            let depth = film.mass_kg / (WATER_RHO * self.face_area());
            // Fall off an edge: no solid under this film and the cell below is gas.
            if self.is_gas_coord(x, y, z) && self.is_gas_coord(x, y - 1, z) {
                let fall = film.mass_kg.min(film.mass_kg * (8.0 * dt).min(1.0));
                moves.push((x, y, z, x, y - 1, z, -fall));
                continue;
            }
            if depth <= FILM_MAX_M {
                // Slow runoff toward a lower neighbour.
                self.queue_runoff(x, y, z, film.mass_kg, dt, 0.15, &mut moves);
                continue;
            }
            let excess = (depth - FILM_MAX_M) * WATER_RHO * self.face_area();
            self.queue_runoff(x, y, z, excess, dt, 1.0, &mut moves);
        }
        for (x, y, z, nx, ny, nz, kg) in moves {
            if kg < 0.0 {
                // Negative kg means the film becomes a falling drop.
                let take = (-kg).min(
                    self.water
                        .films
                        .get(&(x, y, z))
                        .map(|f| f.mass_kg)
                        .unwrap_or(0.0),
                );
                if take <= 0.0 {
                    continue;
                }
                if let Some(film) = self.water.films.get_mut(&(x, y, z)) {
                    film.mass_kg -= take;
                    self.water.drops.push(Drop {
                        x: (nx as f32 + 0.5) * self.voxel_size,
                        y: (ny as f32 + 0.8) * self.voxel_size,
                        z: (nz as f32 + 0.5) * self.voxel_size,
                        vx: 0.0,
                        vy: -0.2,
                        vz: 0.0,
                        mass_kg: take,
                        temperature_k: film.temperature_k,
                        droplet_m: 0.002,
                    });
                }
                continue;
            }
            let available = self
                .water
                .films
                .get(&(x, y, z))
                .map(|f| f.mass_kg)
                .unwrap_or(0.0);
            let take = kg.min(available);
            if take <= 0.0 {
                continue;
            }
            let temp = self
                .water
                .films
                .get(&(x, y, z))
                .map(|f| f.temperature_k)
                .unwrap_or(293.15);
            if let Some(film) = self.water.films.get_mut(&(x, y, z)) {
                film.mass_kg -= take;
            }
            if self.is_gas_coord(nx, ny, nz) {
                self.water.drops.push(Drop {
                    x: (nx as f32 + 0.5) * self.voxel_size,
                    y: (ny as f32 + 0.5) * self.voxel_size,
                    z: (nz as f32 + 0.5) * self.voxel_size,
                    vx: 0.0,
                    vy: -0.1,
                    vz: 0.0,
                    mass_kg: take,
                    temperature_k: temp,
                    droplet_m: 0.002,
                });
            } else {
                self.deposit_film(nx, ny, nz, take, temp);
            }
        }
    }

    fn queue_runoff(
        &self,
        x: i32,
        y: i32,
        z: i32,
        mass: f32,
        dt: f32,
        rate: f32,
        moves: &mut Vec<(i32, i32, i32, i32, i32, i32, f32)>,
    ) {
        let mut best = None;
        let mut best_score = 0.0;
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = x + dx;
            let nz = z + dz;
            // Prefer a neighbour whose support is lower, or an open edge.
            let support_here = if self.is_gas_coord(x, y, z) { y - 1 } else { y };
            let lower_open = self.is_gas_coord(nx, support_here, nz)
                && self.is_gas_coord(nx, support_here - 1, nz);
            let neighbor_solid = !self.is_gas_coord(nx, support_here, nz);
            let score = if lower_open {
                2.0
            } else if neighbor_solid {
                let d_here = self.film_depth_m(x, y, z);
                let d_n = self.film_depth_m(nx, y, nz);
                (d_here - d_n).max(0.0)
            } else {
                0.0
            };
            if score > best_score {
                best_score = score;
                best = Some((nx, y, nz, lower_open));
            }
        }
        let Some((nx, ny, nz, open)) = best else {
            return;
        };
        let take = (mass * rate * dt * 20.0).min(mass);
        if take <= 0.0 {
            return;
        }
        if open {
            moves.push((x, y, z, nx, support_y(self, nx, ny, nz), nz, -take));
        } else {
            moves.push((x, y, z, nx, ny, nz, take));
        }
    }

    fn soak_films(&mut self, dt: f32) {
        let keys: Vec<(i32, i32, i32)> = self.water.films.keys().copied().collect();
        for (x, y, z) in keys {
            let (sx, sy, sz) = if self.is_gas_coord(x, y, z) {
                (x, y - 1, z)
            } else {
                (x, y, z)
            };
            let id = self.get_material(sx, sy, sz);
            let Some(mat) = material(id) else {
                continue;
            };
            if mat.moisture_capacity <= 0.0 {
                continue;
            }
            let dna = self.sample_dna(sx, sy, sz);
            let room = (mat.moisture_capacity - dna.moisture).max(0.0);
            if room <= 0.0 {
                continue;
            }
            let dry = (dna.density * self.voxel_volume()).max(1.0e-4);
            let want = (SOAK_KG_M2_S * self.face_area() * dt).min(room * dry);
            let available = self
                .water
                .films
                .get(&(x, y, z))
                .map(|f| f.mass_kg)
                .unwrap_or(0.0);
            let take = want.min(available);
            if take <= 0.0 {
                continue;
            }
            if let Some(film) = self.water.films.get_mut(&(x, y, z)) {
                film.mass_kg -= take;
            }
            self.set_moisture(sx, sy, sz, dna.moisture + take / dry);
            self.water.soaked_kg += take as f64;
        }
    }

    fn evaporate_films(&mut self, dt: f32) {
        let keys: Vec<(i32, i32, i32)> = self.water.films.keys().copied().collect();
        for (x, y, z) in keys {
            let Some(film) = self.water.films.get(&(x, y, z)).copied() else {
                continue;
            };
            let surface_k = if self.is_gas_coord(x, y, z) {
                self.temperature(x, y - 1, z)
            } else {
                self.temperature(x, y, z)
            };
            if surface_k < 313.15 && film.temperature_k < 313.15 {
                continue;
            }
            let hot = surface_k.max(film.temperature_k);
            let rate = if hot >= BOILING_K {
                0.35
            } else {
                0.02 * (hot - 313.15) / 60.0
            };
            let evap = (film.mass_kg * rate * dt * 20.0).min(film.mass_kg);
            if evap <= 0.0 {
                continue;
            }
            if let Some(film) = self.water.films.get_mut(&(x, y, z)) {
                film.mass_kg -= evap;
            }
            self.water.vaporized_kg += evap as f64;
            let gx = x;
            let gy = if self.is_gas_coord(x, y, z) { y } else { y + 1 };
            let gz = z;
            if self.is_gas_coord(gx, gy, gz) {
                self.add_gas_species(gx, gy, gz, crate::gas::H2O, evap, hot.max(BOILING_K));
            }
            // Latent heat leaves the supporting solid.
            if !self.is_gas_coord(x, y, z) {
                let cool = evap * crate::dna::LATENT_HEAT_VAPORIZATION;
                self.add_heat(x, y, z, -cool);
            } else if !self.is_gas_coord(x, y - 1, z) {
                let cool = evap * crate::dna::LATENT_HEAT_VAPORIZATION;
                self.add_heat(x, y - 1, z, -cool);
            }
        }
    }
}

fn support_y(grid: &VoxelGrid, x: i32, y: i32, z: i32) -> i32 {
    if grid.is_gas_coord(x, y, z) {
        y
    } else {
        y
    }
}
