//! Grain-dependent voxel bonds and a simple axial beam failure check.

use crate::dna::dot;
use crate::grid::VoxelGrid;
use crate::material::{bond_strength, material, MaterialId};

/// Bond strength in Pa between two neighboring voxels along `axis` (unit).
pub fn neighbor_bond_strength(grid: &VoxelGrid, a: [i32; 3], b: [i32; 3]) -> f32 {
    let da = grid.sample_dna(a[0], a[1], a[2]);
    let db = grid.sample_dna(b[0], b[1], b[2]);
    if da.material == MaterialId::EMPTY || db.material == MaterialId::EMPTY {
        return 0.0;
    }
    let axis = crate::dna::normalize([
        (b[0] - a[0]) as f32,
        (b[1] - a[1]) as f32,
        (b[2] - a[2]) as f32,
    ]);
    let strength_one = |dna: crate::dna::VoxelDna| {
        let Some(mat) = material(dna.material) else {
            return 0.0;
        };
        let cos_theta = dot(dna.grain, axis).abs();
        bond_strength(mat.bond_along_grain, mat.bond_across_grain, cos_theta) * dna.strength
    };
    // The weaker voxel limits the bond.
    strength_one(da).min(strength_one(db))
}

#[derive(Clone, Copy, Debug)]
pub struct BeamResult {
    pub failure_load_n: f32,
    pub bond_strength_pa: f32,
    pub area_m2: f32,
}

/// Axial load along +X on a beam of voxels from x=0 to x=length-1.
/// The beam fails when the tensile stress on the weakest X-bond reaches that
/// bond's grain-dependent strength.
pub fn axial_beam_failure(grid: &VoxelGrid, length: i32, y: i32, z: i32) -> BeamResult {
    let area = grid.face_area();
    let mut weakest = f32::INFINITY;
    for x in 0..length.saturating_sub(1) {
        let s = neighbor_bond_strength(grid, [x, y, z], [x + 1, y, z]);
        weakest = weakest.min(s);
    }
    if !weakest.is_finite() {
        weakest = 0.0;
    }
    BeamResult {
        failure_load_n: weakest * area,
        bond_strength_pa: weakest,
        area_m2: area,
    }
}
