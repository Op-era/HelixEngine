//! Per-voxel DNA: material identity plus procedurally varied state.
//!
//! Common fields live in chunk structure-of-arrays. Class-specific fields
//! (strand tangents, fluid fill, soft-body strain, and later character data)
//! live in optional channels so adding a field does not reshape every chunk.

use crate::material::{material, BehaviorClass, MaterialId};
use crate::noise::{lerp, unit3};

/// Region or tissue label. World voxels use [`RegionId::BULK`]. The constants
/// from SKIN upward are reserved for a later mesh voxelizer and anatomy pass;
/// this milestone stores and returns them and does not simulate tissue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegionId(pub u16);

impl RegionId {
    pub const NONE: Self = Self(0);
    pub const BULK: Self = Self(1);
    pub const SKIN: Self = Self(10);
    pub const FAT: Self = Self(11);
    pub const MUSCLE: Self = Self(12);
    pub const ORGAN: Self = Self(13);
    pub const BONE: Self = Self(14);
    pub const BLOOD: Self = Self(15);
    pub const HAIR: Self = Self(16);
    pub const PLANT_STEM: Self = Self(20);
    pub const PLANT_LEAF: Self = Self(21);
    pub const PLANT_ROOT: Self = Self(22);
    pub const PLANT_FRUIT: Self = Self(23);

    pub fn name(self) -> &'static str {
        match self.0 {
            0 => "none",
            1 => "bulk",
            10 => "skin",
            11 => "fat",
            12 => "muscle",
            13 => "organ",
            14 => "bone",
            15 => "blood",
            16 => "hair",
            20 => "plant_stem",
            21 => "plant_leaf",
            22 => "plant_root",
            23 => "plant_fruit",
            _ => "custom",
        }
    }
}

/// Common DNA sampled for one voxel. SI units match the material table.
#[derive(Clone, Copy, Debug)]
pub struct VoxelDna {
    pub material: MaterialId,
    pub class: BehaviorClass,
    /// Material-region or tissue id. Independent of the behavior class so a
    /// later voxelizer can mark skin, fat, muscle, organ, bone, or blood
    /// without changing the chunk layout.
    pub region: RegionId,
    /// Kelvin.
    pub temperature: f32,
    /// kg water / kg dry solid.
    pub moisture: f32,
    /// kg of remaining combustible fuel in the voxel.
    pub fuel_mass: f32,
    /// kg/m^3, varied around the material density.
    pub density: f32,
    /// Multiplier on the material bond strengths.
    pub strength: f32,
    /// Unit grain axis. Bond strength uses the angle between this axis and the bond.
    pub grain: [f32; 3],
    /// 0 = virgin fuel, 1 = fully charred / burned out.
    pub char_fraction: f32,
    pub burning: bool,
    pub phase: crate::response::Phase,
    /// 0 = solid, 1 = fully melted or thawed.
    pub liquid_frac: f32,
    /// 0 = no vapor, 1 = fully vaporized. Used by water and by moisture.
    pub vapor_frac: f32,
    /// Reaction progress, 0 to 1: dehydration, spalling, or softening.
    pub reaction: f32,
}

impl VoxelDna {
    pub fn empty() -> Self {
        Self {
            material: MaterialId::EMPTY,
            class: BehaviorClass::Rigid,
            region: RegionId::NONE,
            temperature: AMBIENT_K,
            moisture: 0.0,
            fuel_mass: 0.0,
            density: 0.0,
            strength: 0.0,
            grain: [1.0, 0.0, 0.0],
            char_fraction: 0.0,
            burning: false,
            phase: crate::response::Phase::Solid,
            liquid_frac: 0.0,
            vapor_frac: 0.0,
            reaction: 0.0,
        }
    }
}

pub const AMBIENT_K: f32 = 293.15;
pub const BOILING_K: f32 = 373.15;
/// Latent heat of vaporization of water at 100 °C, J/kg.
/// Engineering ToolBox / IAPWS: 2256 kJ/kg, stored as the requested 2.26 MJ/kg.
pub const LATENT_HEAT_VAPORIZATION: f32 = 2.26e6;

/// Ranges used when DNA is generated from noise. Values are fractions or SI.
#[derive(Clone, Copy, Debug)]
pub struct DnaRanges {
    pub moisture_min: f32,
    pub moisture_max: f32,
    pub density_jitter: f32,
    pub strength_min: f32,
    pub strength_max: f32,
    /// Maximum tilt of the grain away from `base_grain`, radians.
    pub grain_tilt: f32,
    pub base_grain: [f32; 3],
}

impl DnaRanges {
    pub fn for_material(id: MaterialId) -> Self {
        let capacity = material(id).map(|m| m.moisture_capacity).unwrap_or(0.0);
        if let Some(profile) = crate::catalog::profile(id) {
            return Self {
                moisture_min: profile.dna_moisture_min,
                moisture_max: profile.dna_moisture_max.min(capacity.max(profile.dna_moisture_max)),
                density_jitter: profile.dna_density_jitter,
                strength_min: profile.dna_strength_min,
                strength_max: profile.dna_strength_max,
                grain_tilt: profile.dna_grain_tilt,
                base_grain: [1.0, 0.0, 0.0],
            };
        }
        Self {
            moisture_min: 0.0,
            moisture_max: capacity,
            density_jitter: 0.08,
            strength_min: 0.85,
            strength_max: 1.15,
            grain_tilt: 0.35,
            base_grain: [1.0, 0.0, 0.0],
        }
    }
}

pub fn generate_voxel_dna(
    id: MaterialId,
    seed: u32,
    x: i32,
    y: i32,
    z: i32,
    voxel_size: f32,
    ranges: &DnaRanges,
) -> VoxelDna {
    let Some(mat) = material(id) else {
        return VoxelDna::empty();
    };
    let moisture = lerp(
        ranges.moisture_min,
        ranges.moisture_max.min(mat.moisture_capacity),
        unit3(seed, x, y, z, 1),
    );
    let density = mat.density
        * lerp(
            1.0 - ranges.density_jitter,
            1.0 + ranges.density_jitter,
            unit3(seed, x, y, z, 2),
        );
    let strength = lerp(
        ranges.strength_min,
        ranges.strength_max,
        unit3(seed, x, y, z, 3),
    );
    let grain = perturb_grain(ranges.base_grain, ranges.grain_tilt, seed, x, y, z);
    let volume = voxel_size * voxel_size * voxel_size;
    let fuel_mass = if mat.combustible {
        density * volume
    } else {
        0.0
    };
    VoxelDna {
        material: id,
        class: mat.class,
        region: RegionId::BULK,
        temperature: AMBIENT_K,
        moisture,
        fuel_mass,
        density,
        strength,
        grain,
        char_fraction: 0.0,
        burning: false,
        phase: initial_phase(id),
        liquid_frac: if starts_liquid(id) { 1.0 } else { 0.0 },
        vapor_frac: 0.0,
        reaction: 0.0,
    }
}

fn starts_liquid(id: MaterialId) -> bool {
    if let Some(melt) = crate::response::melt_point(id) {
        let boil = crate::response::boil_point(id).unwrap_or(f32::INFINITY);
        return AMBIENT_K >= melt && AMBIENT_K < boil;
    }
    material(id)
        .map(|m| m.class == BehaviorClass::Fluid)
        .unwrap_or(false)
}

fn initial_phase(id: MaterialId) -> crate::response::Phase {
    if starts_liquid(id) {
        crate::response::Phase::Liquid
    } else {
        crate::response::Phase::Solid
    }
}

pub fn nominal_voxel_dna(id: MaterialId, voxel_size: f32) -> VoxelDna {
    let Some(mat) = material(id) else {
        return VoxelDna::empty();
    };
    let volume = voxel_size * voxel_size * voxel_size;
    VoxelDna {
        material: id,
        class: mat.class,
        region: RegionId::BULK,
        temperature: AMBIENT_K,
        moisture: 0.0,
        fuel_mass: if mat.combustible {
            mat.density * volume
        } else {
            0.0
        },
        density: mat.density,
        strength: 1.0,
        grain: [1.0, 0.0, 0.0],
        char_fraction: 0.0,
        burning: false,
        phase: initial_phase(id),
        liquid_frac: if starts_liquid(id) { 1.0 } else { 0.0 },
        vapor_frac: 0.0,
        reaction: 0.0,
    }
}

fn perturb_grain(base: [f32; 3], tilt: f32, seed: u32, x: i32, y: i32, z: i32) -> [f32; 3] {
    let mut g = normalize(base);
    let ax = (unit3(seed, x, y, z, 4) - 0.5) * 2.0 * tilt;
    let ay = (unit3(seed, x, y, z, 5) - 0.5) * 2.0 * tilt;
    let az = (unit3(seed, x, y, z, 6) - 0.5) * 2.0 * tilt;
    g[0] += ax;
    g[1] += ay;
    g[2] += az;
    normalize(g)
}

pub fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= 1.0e-8 {
        [1.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
