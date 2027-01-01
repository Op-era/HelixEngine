//! HelixEngine core: DNA, packed voxels, heat, bonds, and plant genomes.
//!
//! This crate has no Godot dependency. The GDExtension crate wraps [`VoxelGrid`].

pub mod bond;
pub mod dna;
pub mod extras;
pub mod grid;
pub mod heat;
pub mod material;
pub mod noise;
pub mod plant;
pub mod view;
pub mod wind;

pub use bond::{axial_beam_failure, neighbor_bond_strength, BeamResult};
pub use dna::{
    generate_voxel_dna, DnaRanges, RegionId, VoxelDna, AMBIENT_K, BOILING_K,
    LATENT_HEAT_VAPORIZATION,
};
pub use extras::{channels, ExtraChannels};
pub use grid::{VoxelGrid, CHUNK_SIZE, DEFAULT_HZ, DEFAULT_VOXEL_SIZE};
pub use material::{
    bond_strength, material, material_by_name, BehaviorClass, Material, MaterialId, MATERIALS,
};
pub use plant::{PlantEnvironment, PlantGenome, PlantStress};
pub use view::{lod_cell_size, LodRequest, VoxelView};
pub use wind::WindField;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
