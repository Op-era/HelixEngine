//! Wood charring under fire exposure.
//!
//! EN 1995-1-2 gives a one-dimensional design charring rate of 0.65 mm/min for
//! softwood under standard fire exposure, and 0.50 mm/min for hardwood at or
//! above 290 kg/m³. After 30 minutes a softwood face has a char depth of
//! 19.5 mm. The charred layer carries no load. Remaining strength follows the
//! uncharred section that is left.

use crate::dna::VoxelDna;
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

/// Softwood one-dimensional charring rate, m/min. EN 1995-1-2 §3.4.2, β0 = 0.65 mm/min.
pub const SOFTWOOD_CHAR_RATE_M_PER_MIN: f32 = 0.00065;
/// Hardwood one-dimensional charring rate, m/min. EN 1995-1-2, β0 = 0.50 mm/min.
pub const HARDWOOD_CHAR_RATE_M_PER_MIN: f32 = 0.00050;
/// Extra-channel name for char depth from the exposed face, metres.
pub const CHAR_DEPTH_CHANNEL: &str = "wood.char_depth_m";

pub fn is_charring_wood(id: MaterialId) -> bool {
    matches!(
        id,
        MaterialId::SOFTWOOD
            | MaterialId::HARDWOOD
            | MaterialId::GREEN_WOOD
            | MaterialId::ROOT
    )
}

pub fn char_rate_m_per_min(id: MaterialId) -> f32 {
    match id {
        MaterialId::HARDWOOD => HARDWOOD_CHAR_RATE_M_PER_MIN,
        MaterialId::SOFTWOOD | MaterialId::GREEN_WOOD | MaterialId::ROOT => {
            SOFTWOOD_CHAR_RATE_M_PER_MIN
        }
        _ => 0.0,
    }
}

/// Char depth after `minutes` of standard fire exposure.
pub fn char_depth_after_minutes(id: MaterialId, minutes: f32) -> f32 {
    char_rate_m_per_min(id) * minutes.max(0.0)
}

/// Uncharred fraction of a voxel of size `voxel_size`. The charred layer has
/// zero strength, so the remaining section is `(dx - depth) / dx`.
pub fn remaining_section_factor(char_depth_m: f32, voxel_size: f32) -> f32 {
    if voxel_size <= 0.0 {
        return 0.0;
    }
    ((voxel_size - char_depth_m.max(0.0)) / voxel_size).clamp(0.0, 1.0)
}

impl VoxelGrid {
    pub fn char_depth(&self, x: i32, y: i32, z: i32) -> f32 {
        if let Some(depth) = self.extra_scalar(x, y, z, CHAR_DEPTH_CHANNEL) {
            return depth.max(0.0);
        }
        let dna = self.sample_dna(x, y, z);
        if dna.material == MaterialId::EMPTY {
            0.0
        } else {
            dna.char_fraction.clamp(0.0, 1.0) * self.voxel_size
        }
    }

    pub fn set_char_depth(&mut self, x: i32, y: i32, z: i32, depth_m: f32) {
        let id = self.get_material(x, y, z);
        if id == MaterialId::EMPTY {
            return;
        }
        let depth = depth_m.max(0.0).min(self.voxel_size);
        self.set_extra_scalar(x, y, z, CHAR_DEPTH_CHANNEL, depth);
        let frac = if self.voxel_size > 0.0 {
            (depth / self.voxel_size).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.set_char_fraction(x, y, z, frac);
    }

    pub fn set_char_fraction(&mut self, x: i32, y: i32, z: i32, fraction: f32) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let (coord, index) = crate::grid::split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.char_fraction[index] = fraction.clamp(0.0, 1.0);
            chunk.sleeping = false;
        }
    }

    /// Advance char depth on one voxel by `minutes` of standard fire exposure.
    pub fn apply_standard_fire_minutes(&mut self, x: i32, y: i32, z: i32, minutes: f32) {
        let id = self.get_material(x, y, z);
        if !is_charring_wood(id) {
            return;
        }
        let next = self.char_depth(x, y, z) + char_depth_after_minutes(id, minutes);
        self.set_char_depth(x, y, z, next);
    }

    /// Advance char depth on every charring wood voxel. Used by the demo and
    /// by the 30-minute EN 1995-1-2 check.
    pub fn apply_standard_fire_exposure(&mut self, minutes: f32) {
        let voxels = self.occupied_voxels();
        for [x, y, z] in voxels {
            self.apply_standard_fire_minutes(x, y, z, minutes);
        }
        for cluster in &mut self.debris {
            cluster.apply_standard_fire_minutes(minutes);
        }
    }

    /// Grow char on burning wood at the EN 1995-1-2 rate for this heat step.
    pub fn advance_burning_char(&mut self, dt_s: f32) {
        if dt_s <= 0.0 {
            return;
        }
        let minutes = dt_s / 60.0;
        let voxels = self.occupied_voxels();
        for [x, y, z] in voxels {
            let dna = self.sample_dna(x, y, z);
            if dna.burning && is_charring_wood(dna.material) {
                self.apply_standard_fire_minutes(x, y, z, minutes);
            }
        }
        for cluster in &mut self.debris {
            cluster.advance_burning_char(minutes);
        }
    }
}

/// Remaining-section factor for one voxel DNA sample.
pub fn dna_char_factor(dna: &VoxelDna, char_depth_m: f32, voxel_size: f32) -> f32 {
    if !is_charring_wood(dna.material) {
        return 1.0;
    }
    let depth = if char_depth_m > 0.0 {
        char_depth_m
    } else {
        dna.char_fraction.clamp(0.0, 1.0) * voxel_size
    };
    remaining_section_factor(depth, voxel_size)
}
