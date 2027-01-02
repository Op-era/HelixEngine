//! HelixEngine core: DNA, packed voxels, heat, bonds, weather, and plant growth.
//!
//! This crate has no Godot dependency. The GDExtension crate wraps [`VoxelGrid`].

pub mod bond;
pub mod authoring;
pub mod bench;
pub mod catalog;
pub mod char;
pub mod chemistry;
pub mod compartment;
pub mod debris;
pub mod extinguish;
pub mod gas;
pub mod dna;
pub mod extras;
pub mod fuel;
pub mod failure;
pub mod grid;
pub mod growth;
pub mod heat;
pub mod material;
pub mod moisture;
pub mod noise;
pub mod plant;
pub mod response;
pub mod species;
pub mod structure;
pub mod surface;
pub mod thermal;
pub mod view;
pub mod weather;
pub mod wind;
pub mod optics;
pub mod leak;
pub mod bleve;
pub mod water;
pub mod hose;
pub mod mesh;

pub use bond::{
    axial_beam_failure, axial_network_failure, moisture_strength_factor, neighbor_bond_strength,
    three_point_failure, voxel_capacity_from_parts, BeamResult, LoadedBeam,
};
pub use char::{
    char_depth_after_minutes, remaining_section_factor, HARDWOOD_CHAR_RATE_M_PER_MIN,
    SOFTWOOD_CHAR_RATE_M_PER_MIN,
};
pub use debris::{DebrisCluster, DEBRIS_MIN_VOXELS};
pub use failure::{
    bilinear_strain, bilinear_stress, elastic_modulus_m3, mechanics, mechanics_at,
    plastic_modulus_m3, FailureKind, Mechanics,
};
pub use structure::{
    build_house, falling_time_s, AppliedLoad, BondKey, FractureReport, LoadPath, GRAVITY,
    HOUSE_REBUILD_BUDGET_MS,
};
pub use dna::{
    generate_voxel_dna, DnaRanges, RegionId, VoxelDna, AMBIENT_K, BOILING_K,
    LATENT_HEAT_VAPORIZATION,
};
pub use extras::{channels, ExtraChannels};
pub use grid::{VoxelGrid, CHUNK_SIZE, DEFAULT_HZ, DEFAULT_VOXEL_SIZE};
pub use catalog::{load_helix_material_tres, parse_helix_material_tres};
pub use material::{
    bond_strength, material, material_by_name, BehaviorClass, Material, MaterialId, MATERIALS,
};
pub use growth::{sample_environment, FailureMode, Plant, PlantStand};
pub use plant::{PlantEnvironment, PlantGenome, PlantStress};
pub use species::{
    douglas_fir_dbh_m, douglas_fir_height_m, species_biology, DouglasFirHeightFit,
    PhenologyStage, Phyllotaxis, SpeciesBiology, SpeciesId, DOUGLAS_FIR_HEIGHT_FIT,
};
pub use weather::{Weather, WeatherKind};
pub use response::{apply_phase_heat, enthalpy_j, PhaseBody};
pub use response::{
    latent_fusion, live_class, melt_point, stiffness_retention, strength_retention, Phase,
    ReactionKind, ALUMINUM_MELT_K, FREEZING_K, LATENT_HEAT_FUSION_ALUMINUM,
    LATENT_HEAT_FUSION_WATER, STEEL_MELT_K,
};
pub use thermal::{
    thermal_expansion_coeff, ANNEALED_GLASS_SHOCK_K, GLASS_SOFTENING_K, GLASS_TRANSITION_K,
    TEMPERED_GLASS_SHOCK_K,
};
pub use view::{lod_cell_size, LodRequest, VoxelView};
pub use wind::WindField;
pub use chemistry::{chemistry, FuelChemistry, HUGGETT_J_PER_KG_O2};
pub use compartment::{kawagoe_hrr_w, mqh_delta_t_k, CompartmentReport, WarningSigns};
pub use extinguish::Agent;
pub use gas::{GasCell, N_SPECIES};
pub use leak::LeakFuel;
pub use hose::{nozzle_discharge, SprayPattern};
pub use optics::{blackbody_linear_rgb, soot_extinction_1_m, visibility_m};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
