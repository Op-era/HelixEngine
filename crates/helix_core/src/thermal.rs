//! Thermal expansion, restrained thermal stress, and thermal shock.
//!
//! Temperature change produces strain `alpha * dT`. A free bar changes length
//! by that strain. Where supports or cooler neighbors restrain the expansion,
//! the strain becomes stress `E * alpha * dT * restraint`. That stress feeds
//! the same DNA failure modes as mechanical load.
//!
//! Approximations:
//! - Expansion is linear and isotropic except for wood, which uses a small
//!   along-grain coefficient and a larger across-grain coefficient.
//! - Wood also shrinks and swells across the grain with moisture.
//! - Restraint is 0 for a free bar, 1 for a bar held at both ends, and a
//!   neighbor-based fraction otherwise.
//! - Thermal shock uses the largest neighbor temperature difference, not a
//!   full transient stress field.
//! - Glass softening follows the generic temperature response: above the
//!   Littleton softening point the glass sags and reports a fluid state.

use crate::dna::dot;
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

/// Pilkington ATS-129 soda-lime float glass: annealing point 548 °C.
pub const GLASS_TRANSITION_K: f32 = 821.15;
/// Pilkington ATS-129: Littleton softening point 715 °C, viscosity 10^6.6 Pa·s.
pub const GLASS_SOFTENING_K: f32 = 988.15;
/// EN 572 / SANCO: annealed float glass resistance to changing temperatures, 40 K.
pub const ANNEALED_GLASS_SHOCK_K: f32 = 40.0;
/// EN 12150 / SANCO: toughened glass resistance to changing temperatures, 150 K.
pub const TEMPERED_GLASS_SHOCK_K: f32 = 150.0;

pub fn thermal_expansion_coeff(id: MaterialId, grain: [f32; 3], axis: [f32; 3]) -> f32 {
    let along = dot(grain, axis).abs();
    if let Some(profile) = crate::catalog::profile(id) {
        return profile.thermal_expansion * along
            + profile.thermal_expansion_across * (1.0 - along);
    }
    10.0e-6
}

/// Across-grain moisture strain per unit moisture change. Wood Handbook
/// shrinkage from green to oven-dry is a few percent; this is the linear slope.
pub const WOOD_MOISTURE_SHRINKAGE: f32 = 0.20;

pub fn moisture_strain(id: MaterialId, grain: [f32; 3], axis: [f32; 3], moisture_delta: f32) -> f32 {
    let shrink = crate::catalog::profile(id)
        .map(|p| p.moisture_shrinkage)
        .unwrap_or(0.0);
    if shrink <= 0.0 {
        return 0.0;
    }
    let across = 1.0 - dot(grain, axis).abs();
    shrink * moisture_delta * across
}

pub fn thermal_shock_limit_k(id: MaterialId, _tempered: bool) -> f32 {
    crate::catalog::rate_limits(id).max_delta_t_k
}

impl VoxelGrid {
    pub fn reference_temperature(&self, x: i32, y: i32, z: i32) -> f32 {
        self.thermal_ref
            .get(&(x, y, z))
            .copied()
            .unwrap_or(self.ambient_k)
    }

    pub fn set_reference_temperature(&mut self, x: i32, y: i32, z: i32, kelvin: f32) {
        self.thermal_ref.insert((x, y, z), kelvin);
    }

    pub fn ensure_thermal_reference(&mut self, x: i32, y: i32, z: i32) {
        let temperature = self.temperature(x, y, z);
        let moisture = self.moisture(x, y, z);
        self.thermal_ref.entry((x, y, z)).or_insert(temperature);
        self.moisture_ref.entry((x, y, z)).or_insert(moisture);
    }

    /// Length of a free bar after uniform heating, metres.
    pub fn free_bar_length_m(&self, length_voxels: i32, y: i32, z: i32) -> f32 {
        if length_voxels <= 0 {
            return 0.0;
        }
        let mut length = 0.0;
        for x in 0..length_voxels {
            let dna = self.sample_dna(x, y, z);
            let d_t = dna.temperature - self.reference_temperature(x, y, z);
            let alpha = thermal_expansion_coeff(dna.material, dna.grain, [1.0, 0.0, 0.0]);
            length += self.voxel_size * (1.0 + alpha * d_t);
        }
        length
    }

    /// Axial stress in a fully restrained bar, Pa. Positive is compression on heating.
    pub fn restrained_bar_stress_pa(&self, x: i32, y: i32, z: i32) -> f32 {
        let dna = self.sample_dna(x, y, z);
        let Some(mat) = crate::material::material(dna.material) else {
            return 0.0;
        };
        let d_t = dna.temperature - self.reference_temperature(x, y, z);
        let alpha = thermal_expansion_coeff(dna.material, dna.grain, [1.0, 0.0, 0.0]);
        let elastic = mat.youngs_modulus * alpha * d_t;
        let mech = crate::failure::mechanics_at(dna.material, dna.temperature);
        if mech.kind == crate::failure::FailureKind::Ductile && elastic.abs() > mech.yield_pa {
            elastic.signum() * mech.yield_pa
        } else {
            elastic
        }
    }

    pub fn max_neighbor_delta_k(&self, x: i32, y: i32, z: i32) -> f32 {
        let t = self.temperature(x, y, z);
        let mut worst: f32 = 0.0;
        for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
            if self.get_material(x + dx, y + dy, z + dz) == MaterialId::EMPTY {
                continue;
            }
            worst = worst.max((self.temperature(x + dx, y + dy, z + dz) - t).abs());
        }
        worst
    }

    /// Apply thermal stress, shock cracking, drying checks, and glass sag.
    pub fn step_thermal_mechanics(&mut self, dt: f32) {
        let mut voxels = Vec::new();
        for (coord, chunk) in &self.chunks {
            if chunk.sleeping {
                continue;
            }
            for lz in 0..crate::grid::CHUNK_SIZE {
                for ly in 0..crate::grid::CHUNK_SIZE {
                    for lx in 0..crate::grid::CHUNK_SIZE {
                        let i = crate::grid::local_index(lx, ly, lz);
                        if chunk.material[i] == 0 {
                            continue;
                        }
                        let burning = chunk.flags[i] & crate::grid::FLAG_BURNING != 0;
                        if !burning
                            && (chunk.temperature[i] - self.ambient_k).abs() <= self.sleep_delta_k
                        {
                            continue;
                        }
                        let x = coord.x * crate::grid::CHUNK_SIZE + lx;
                        let y = coord.y * crate::grid::CHUNK_SIZE + ly;
                        let z = coord.z * crate::grid::CHUNK_SIZE + lz;
                        voxels.push([x, y, z]);
                        // Thermal shock is the gradient. The cold voxel against
                        // this hot one has to be checked even when it is still
                        // at ambient, or the interface never cracks.
                        for (dx, dy, dz) in
                            [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)]
                        {
                            let nx = x + dx;
                            let ny = y + dy;
                            let nz = z + dz;
                            if self.get_material(nx, ny, nz) != MaterialId::EMPTY {
                                voxels.push([nx, ny, nz]);
                            }
                        }
                    }
                }
            }
        }
        voxels.sort_unstable();
        voxels.dedup();
        for [x, y, z] in &voxels {
            self.ensure_thermal_reference(*x, *y, *z);
        }
        let mut cracks = Vec::new();
        for [x, y, z] in voxels {
            let dna = self.sample_dna(x, y, z);
            if dna.material == MaterialId::EMPTY {
                continue;
            }
            let delta = self.max_neighbor_delta_k(x, y, z);
            let limit = thermal_shock_limit_k(dna.material, false);
            if delta > limit {
                cracks.push((x, y, z));
            }
            // Spalling bands crack when a thermal gradient and free moisture coincide.
            let reaction = crate::catalog::baked_reaction(dna.material, dna.temperature);
            if reaction == crate::response::ReactionKind::Spalling && delta > 50.0 && dna.moisture > 0.02
            {
                cracks.push((x, y, z));
            }
            // Charring materials check as they dry or char.
            if crate::char::is_charring_wood(dna.material) {
                let m0 = self.moisture_ref.get(&(x, y, z)).copied().unwrap_or(dna.moisture);
                if (m0 - dna.moisture) > 0.08 || dna.char_fraction > 0.35 {
                    cracks.push((x, y, z));
                }
            }
            let behavior = crate::catalog::behavior_at(dna.material, dna.temperature);
            let softening = matches!(
                behavior,
                crate::catalog::BandBehavior::Softening | crate::catalog::BandBehavior::Liquid
            ) || crate::catalog::baked_failure_mode(dna.material, dna.temperature)
                == crate::catalog::FailureMode::Flow;
            if softening {
                let start = crate::catalog::profile(dna.material)
                    .and_then(|p| {
                        p.bands
                            .iter()
                            .find(|b| {
                                b.behavior == crate::catalog::BandBehavior::Softening
                                    || b.failure_mode == crate::catalog::FailureMode::Flow
                            })
                            .map(|b| b.min_k)
                    })
                    .unwrap_or(GLASS_SOFTENING_K);
                if dna.temperature >= start {
                    let sag = 0.15 * dt * ((dna.temperature - start) / 50.0).clamp(0.0, 4.0);
                    let offset = self.voxel_offset.entry((x, y, z)).or_insert([0.0; 3]);
                    offset[1] -= sag;
                }
            }
        }
        cracks.sort_unstable();
        cracks.dedup();
        for (x, y, z) in cracks {
            self.crack_voxel_bonds(x, y, z);
        }
    }

    fn crack_voxel_bonds(&mut self, x: i32, y: i32, z: i32) {
        for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if self.get_material(nx, ny, nz) == MaterialId::EMPTY {
                continue;
            }
            self.broken_bonds
                .insert(crate::structure::BondKey::new([x, y, z], [nx, ny, nz]));
        }
        self.structure_dirty = true;
    }

    /// Fast one-sided heating of a pane: raise the hot face and leave the far face cold.
    pub fn heat_pane_one_side(&mut self, hot_k: f32, cold_k: f32, x_hot: i32, x_cold: i32) {
        let Some((min, max)) = self.occupied_bounds() else {
            return;
        };
        for z in min[2]..=max[2] {
            for y in min[1]..=max[1] {
                if self.get_material(x_hot, y, z) != MaterialId::EMPTY {
                    self.set_temperature(x_hot, y, z, hot_k);
                }
                if self.get_material(x_cold, y, z) != MaterialId::EMPTY {
                    self.set_temperature(x_cold, y, z, cold_k);
                }
            }
        }
    }

    /// Quench every occupied voxel toward water temperature. Shock cracking
    /// then uses the material's authored `max_delta_t_k` and cooling-rate limit.
    pub fn quench_glass_with_water(&mut self, water_k: f32) {
        self.quench_with_water(water_k);
    }

    pub fn quench_with_water(&mut self, water_k: f32) {
        let voxels = self.occupied_voxels();
        for [x, y, z] in voxels {
            if self.get_material(x, y, z) == MaterialId::EMPTY {
                continue;
            }
            let t = self.temperature(x, y, z);
            self.set_temperature(x, y, z, water_k + 0.15 * (t - water_k));
        }
    }
}
