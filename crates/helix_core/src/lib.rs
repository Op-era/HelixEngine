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
pub mod response;
pub mod surface;
pub mod view;
pub mod wind;

pub use bond::{
    axial_beam_failure, axial_network_failure, neighbor_bond_strength, three_point_failure,
    BeamResult, LoadedBeam,
};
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
pub use response::{apply_phase_heat, enthalpy_j, PhaseBody};
pub use response::{
    latent_fusion, live_class, melt_point, stiffness_retention, strength_retention, Phase,
    ReactionKind, ALUMINUM_MELT_K, FREEZING_K, LATENT_HEAT_FUSION_ALUMINUM,
    LATENT_HEAT_FUSION_WATER, STEEL_MELT_K,
};
pub use view::{lod_cell_size, LodRequest, VoxelView};
pub use wind::WindField;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
