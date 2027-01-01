//! Read-only voxel view for meshing and LOD.
//!
//! The simulation grid does not build meshes. A later mesher, chunk LOD, or
//! far-field simplifier reads [`VoxelView`] and may downsample without touching
//! heat, DNA, or chunk storage.

use crate::grid::VoxelGrid;
use crate::material::MaterialId;

/// Occupancy and material lookup. Implementations may be the live grid or a
/// downsampled LOD snapshot.
pub trait VoxelView {
    fn voxel_size(&self) -> f32;
    fn material_at(&self, x: i32, y: i32, z: i32) -> MaterialId;
    fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        self.material_at(x, y, z) != MaterialId::EMPTY
    }
}

impl VoxelView for VoxelGrid {
    fn voxel_size(&self) -> f32 {
        self.voxel_size
    }

    fn material_at(&self, x: i32, y: i32, z: i32) -> MaterialId {
        self.get_material(x, y, z)
    }
}

/// Hint for a later LOD pass. Level 0 is the sim resolution. Higher levels
/// cover 2^level voxels per LOD cell. Not consumed by the heat solver.
#[derive(Clone, Copy, Debug)]
pub struct LodRequest {
    pub chunk: [i32; 3],
    pub level: u8,
}

/// Placeholder extractor boundary. This milestone does not emit geometry.
pub fn lod_cell_size(voxel_size: f32, level: u8) -> f32 {
    voxel_size * (1u32 << level.min(8)) as f32
}
