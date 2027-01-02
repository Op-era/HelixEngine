//! Data-driven material tables and a cheap baked temperature lookup.
//!
//! Each material type owns a thermal response table: temperature bands with a
//! reaction, strength and stiffness retention, and the failure mode that band
//! triggers. Rate limits say how large a neighbor temperature difference or
//! cooling rate the material can take before that failure mode fires.
//!
//! Runtime lookup uses pre-baked arrays indexed by material id and a 4 K
//! temperature bin. Voxels do not carry dictionaries.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::material::{material, BehaviorClass, Material, MaterialId, MATERIALS};
use crate::response::ReactionKind;

pub const BAKE_BIN_K: f32 = 1.0;
pub const BAKE_BINS: usize = 2048; // 0 .. 2048 K

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureMode {
    Bend,
    Shatter,
    Split,
    Spall,
    Flow,
}

impl FailureMode {
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "bend" => Self::Bend,
            "split" => Self::Split,
            "spall" => Self::Spall,
            "flow" => Self::Flow,
            _ => Self::Shatter,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Bend => "bend",
            Self::Shatter => "shatter",
            Self::Split => "split",
            Self::Spall => "spall",
            Self::Flow => "flow",
        }
    }
}

/// Authorable behavior inside one temperature band. The sim reads this
/// label, not the material name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandBehavior {
    Solid,
    Softening,
    Plastic,
    Melting,
    Liquid,
    Boiling,
    Pyrolysis,
    Burning,
    Ash,
}

impl BandBehavior {
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "softening" => Self::Softening,
            "plastic" => Self::Plastic,
            "melting" | "melt" => Self::Melting,
            "liquid" => Self::Liquid,
            "boiling" | "boil" => Self::Boiling,
            "pyrolysis" | "charring" | "pyrolysis_char" => Self::Pyrolysis,
            "burning" | "burn" => Self::Burning,
            "ash" => Self::Ash,
            _ => Self::Solid,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Softening => "softening",
            Self::Plastic => "plastic",
            Self::Melting => "melting",
            Self::Liquid => "liquid",
            Self::Boiling => "boiling",
            Self::Pyrolysis => "pyrolysis",
            Self::Burning => "burning",
            Self::Ash => "ash",
        }
    }

    pub fn reaction(self) -> ReactionKind {
        match self {
            Self::Softening => ReactionKind::Softening,
            Self::Melting | Self::Liquid => ReactionKind::Melting,
            Self::Boiling => ReactionKind::WaterCycle,
            Self::Pyrolysis | Self::Burning | Self::Ash => ReactionKind::PyrolysisChar,
            _ => ReactionKind::None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThermalBand {
    pub min_k: f32,
    pub max_k: f32,
    pub reaction: ReactionKind,
    pub behavior: BandBehavior,
    pub strength_retention: f32,
    pub stiffness_retention: f32,
    pub failure_mode: FailureMode,
}

#[derive(Clone, Copy, Debug)]
pub struct RateLimits {
    /// 0 means unlimited.
    pub max_heating_k_per_s: f32,
    pub max_cooling_k_per_s: f32,
    /// Neighbor or edge/center difference that triggers the failure mode.
    pub max_delta_t_k: f32,
}

#[derive(Clone, Debug)]
pub struct MaterialProfile {
    pub id: MaterialId,
    pub name: String,
    pub aliases: Vec<String>,
    pub bands: Vec<ThermalBand>,
    pub rates: RateLimits,
    pub failure_mode: FailureMode,
    pub thermal_expansion: f32,
    pub thermal_expansion_across: f32,
    pub moisture_shrinkage: f32,
    pub tension_pa: f32,
    pub compression_pa: f32,
    pub yield_pa: f32,
    pub ultimate_pa: f32,
    pub elongation: f32,
    pub sav_1_m: f32,
    pub packing_ratio: f32,
    pub thickness_m: f32,
    pub moisture_of_extinction: f32,
    pub hardening_pa: f32,
    pub modulus_of_rupture_pa: f32,
    pub melt_point_k: f32,
    pub boil_point_k: f32,
    pub latent_fusion_j_kg: f32,
    pub latent_vapor_j_kg: f32,
    pub char_rate_m_per_min: f32,
    pub resistivity_ohm_m: f32,
    pub resistivity_temp_coeff_per_k: f32,
    pub dielectric_strength_v_m: f32,
    pub relative_permittivity: f32,
    pub relative_permeability: f32,
    pub ferromagnetic: bool,
    pub curie_temperature_k: f32,
    pub dna_moisture_min: f32,
    pub dna_moisture_max: f32,
    pub dna_density_jitter: f32,
    pub dna_strength_min: f32,
    pub dna_strength_max: f32,
    pub dna_grain_tilt: f32,
    /// Surface emissivity, dimensionless, 0..1.
    pub emissivity: f32,
    /// Mode-I fracture toughness, Pa·√m.
    pub fracture_toughness: f32,
    /// ductile, brittle, grain, or soft.
    pub ductility_class: String,
    /// Along-grain / across-grain strength ratio. 1 is isotropic.
    pub grain_anisotropy: f32,
    /// Latent heat used when bound moisture boils, J/kg.
    pub latent_moisture_j_kg: f32,
    /// Multiplier on room-temperature k ρ c for the ignition surface stack.
    pub ignition_inertia_scale: f32,
    /// Optional baked 1 K strength curve, 0..2048 K. Empty means bake from bands.
    pub curve_strength: Vec<f32>,
    pub curve_stiffness: Vec<f32>,
}

struct BakeRow {
    strength: [f32; BAKE_BINS],
    stiffness: [f32; BAKE_BINS],
    reaction: [u8; BAKE_BINS],
    failure: [u8; BAKE_BINS],
}

struct Catalog {
    profiles: Vec<MaterialProfile>,
    by_name: HashMap<String, MaterialId>,
    bake: Vec<BakeRow>,
    dynamic: Vec<&'static Material>,
}

fn catalog() -> &'static RwLock<Catalog> {
    static CATALOG: OnceLock<RwLock<Catalog>> = OnceLock::new();
    CATALOG.get_or_init(|| RwLock::new(Catalog::seed()))
}

const BUILTIN_RESOURCES: &[&str] = &[
    include_str!("../../../addons/helix_engine/materials/softwood.tres"),
    include_str!("../../../addons/helix_engine/materials/hardwood.tres"),
    include_str!("../../../addons/helix_engine/materials/gypsum.tres"),
    include_str!("../../../addons/helix_engine/materials/glass.tres"),
    include_str!("../../../addons/helix_engine/materials/soil.tres"),
    include_str!("../../../addons/helix_engine/materials/stone.tres"),
    include_str!("../../../addons/helix_engine/materials/steel.tres"),
    include_str!("../../../addons/helix_engine/materials/aluminum.tres"),
    include_str!("../../../addons/helix_engine/materials/concrete.tres"),
    include_str!("../../../addons/helix_engine/materials/water.tres"),
    include_str!("../../../addons/helix_engine/materials/green_wood.tres"),
    include_str!("../../../addons/helix_engine/materials/leaf.tres"),
    include_str!("../../../addons/helix_engine/materials/root.tres"),
    include_str!("../../../addons/helix_engine/materials/fruit.tres"),
    include_str!("../../../addons/helix_engine/materials/tempered_glass.tres"),
    include_str!("../../../addons/helix_engine/materials/air.tres"),
    include_str!("../../../addons/helix_engine/materials/copper.tres"),
    include_str!("../../../addons/helix_engine/materials/pvc.tres"),
    include_str!("../../../addons/helix_engine/materials/pmma.tres"),
    include_str!("../../../addons/helix_engine/materials/oil.tres"),
    include_str!("../../../addons/helix_engine/materials/gasoline.tres"),
];

impl Catalog {
    fn insert(&mut self, profile: MaterialProfile, leaked: Option<&'static Material>) {
        let id = profile.id.0 as usize;
        if id < self.bake.len() {
            self.bake[id] = bake_profile(&profile);
        }
        self.by_name
            .insert(profile.name.to_ascii_lowercase(), profile.id);
        for alias in &profile.aliases {
            self.by_name
                .insert(alias.to_ascii_lowercase(), profile.id);
        }
        if let Some(mat) = leaked {
            self.dynamic.push(mat);
        }
        if let Some(slot) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *slot = profile;
        } else {
            self.profiles.push(profile);
        }
    }

    fn seed() -> Self {
        let mut cat = Self {
            profiles: Vec::new(),
            by_name: HashMap::new(),
            bake: (0..256).map(|_| BakeRow::flat()).collect(),
            dynamic: Vec::new(),
        };
        for text in BUILTIN_RESOURCES {
            let (mut profile, material) = parse_helix_material_tres(text).expect("built-in material resource");
            if profile.id.0 == 0 {
                let next = cat
                    .profiles
                    .iter()
                    .map(|p| p.id.0)
                    .max()
                    .unwrap_or(14)
                    .saturating_add(1)
                    .max(32);
                profile.id = MaterialId(next);
                let name: &'static str = Box::leak(profile.name.clone().into_boxed_str());
                let leaked = Box::leak(Box::new(Material { name, id: profile.id, ..material }));
                cat.insert(profile, Some(leaked));
            } else {
                cat.insert(profile, None);
            }
        }
        cat
    }
}

impl BakeRow {
    fn flat() -> Self {
        Self {
            strength: [1.0; BAKE_BINS],
            stiffness: [1.0; BAKE_BINS],
            reaction: [0; BAKE_BINS],
            failure: [FailureMode::Shatter as u8; BAKE_BINS],
        }
    }
}

fn bake_profile(profile: &MaterialProfile) -> BakeRow {
    let mut row = BakeRow::flat();
    for bin in 0..BAKE_BINS {
        let t = bin as f32 * BAKE_BIN_K;
        let band = band_at(profile, t);
        row.strength[bin] = curve_or_interpolate(profile, t, true);
        row.stiffness[bin] = curve_or_interpolate(profile, t, false);
        row.reaction[bin] = reaction_code(band.map(|b| b.reaction).unwrap_or(ReactionKind::None));
        row.failure[bin] = band
            .map(|b| b.failure_mode)
            .unwrap_or(profile.failure_mode) as u8;
    }
    row
}

fn curve_or_interpolate(profile: &MaterialProfile, temperature_k: f32, strength: bool) -> f32 {
    let curve = if strength {
        &profile.curve_strength
    } else {
        &profile.curve_stiffness
    };
    if curve.len() >= BAKE_BINS {
        let x = temperature_k.clamp(0.0, (BAKE_BINS - 1) as f32);
        let i = x.floor() as usize;
        let t = x - i as f32;
        if i + 1 >= curve.len() {
            curve[curve.len() - 1]
        } else {
            curve[i] + (curve[i + 1] - curve[i]) * t
        }
    } else {
        interpolate_retention(profile, temperature_k, strength)
    }
}

fn band_at(profile: &MaterialProfile, temperature_k: f32) -> Option<&ThermalBand> {
    profile
        .bands
        .iter()
        .find(|b| temperature_k >= b.min_k && temperature_k < b.max_k)
        .or_else(|| profile.bands.last())
}

fn interpolate_retention(profile: &MaterialProfile, temperature_k: f32, strength: bool) -> f32 {
    if profile.bands.is_empty() {
        return 1.0;
    }
    let value = |b: &ThermalBand| {
        if strength {
            b.strength_retention
        } else {
            b.stiffness_retention
        }
    };
    if temperature_k <= profile.bands[0].min_k {
        return value(&profile.bands[0]);
    }
    for pair in profile.bands.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if temperature_k <= b.min_k {
            let span = (b.min_k - a.min_k).max(1.0e-3);
            let t = ((temperature_k - a.min_k) / span).clamp(0.0, 1.0);
            return value(a) + (value(b) - value(a)) * t;
        }
    }
    value(profile.bands.last().unwrap())
}

fn reaction_code(kind: ReactionKind) -> u8 {
    match kind {
        ReactionKind::None => 0,
        ReactionKind::PyrolysisChar => 1,
        ReactionKind::Dehydration => 2,
        ReactionKind::Spalling => 3,
        ReactionKind::Softening => 4,
        ReactionKind::Melting => 5,
        ReactionKind::WaterCycle => 6,
    }
}

fn reaction_from_code(code: u8) -> ReactionKind {
    match code {
        1 => ReactionKind::PyrolysisChar,
        2 => ReactionKind::Dehydration,
        3 => ReactionKind::Spalling,
        4 => ReactionKind::Softening,
        5 => ReactionKind::Melting,
        6 => ReactionKind::WaterCycle,
        _ => ReactionKind::None,
    }
}

fn bin_of(temperature_k: f32) -> usize {
    let bin = (temperature_k / BAKE_BIN_K).floor() as isize;
    bin.clamp(0, (BAKE_BINS - 1) as isize) as usize
}

fn baked_lerp(row: &[f32; BAKE_BINS], temperature_k: f32) -> f32 {
    let x = temperature_k.clamp(0.0, (BAKE_BINS - 1) as f32);
    let i = x.floor() as usize;
    let t = x - i as f32;
    if i + 1 >= BAKE_BINS {
        row[BAKE_BINS - 1]
    } else {
        row[i] + (row[i + 1] - row[i]) * t
    }
}

pub fn profile(id: MaterialId) -> Option<MaterialProfile> {
    let cat = catalog().read().ok()?;
    cat.profiles.iter().find(|p| p.id == id).cloned()
}

pub fn profile_by_name(name: &str) -> Option<MaterialProfile> {
    let cat = catalog().read().ok()?;
    let id = *cat.by_name.get(&name.to_ascii_lowercase())?;
    cat.profiles.iter().find(|p| p.id == id).cloned()
}

pub fn id_by_name(name: &str) -> Option<MaterialId> {
    let cat = catalog().read().ok()?;
    cat.by_name.get(&name.to_ascii_lowercase()).copied()
}

pub fn dynamic_material(id: MaterialId) -> Option<&'static Material> {
    let cat = catalog().read().ok()?;
    cat.dynamic.iter().copied().find(|m| m.id == id)
}

pub fn baked_strength_retention(id: MaterialId, temperature_k: f32) -> f32 {
    let Ok(cat) = catalog().read() else {
        return 1.0;
    };
    cat.bake
        .get(id.0 as usize)
        .map(|row| baked_lerp(&row.strength, temperature_k))
        .unwrap_or(1.0)
}

pub fn baked_stiffness_retention(id: MaterialId, temperature_k: f32) -> f32 {
    let Ok(cat) = catalog().read() else {
        return 1.0;
    };
    cat.bake
        .get(id.0 as usize)
        .map(|row| baked_lerp(&row.stiffness, temperature_k))
        .unwrap_or(1.0)
}

pub fn baked_reaction(id: MaterialId, temperature_k: f32) -> ReactionKind {
    let Ok(cat) = catalog().read() else {
        return ReactionKind::None;
    };
    cat.bake
        .get(id.0 as usize)
        .map(|row| reaction_from_code(row.reaction[bin_of(temperature_k)]))
        .unwrap_or(ReactionKind::None)
}

pub fn baked_failure_mode(id: MaterialId, temperature_k: f32) -> FailureMode {
    let Ok(cat) = catalog().read() else {
        return FailureMode::Shatter;
    };
    cat.bake
        .get(id.0 as usize)
        .map(|row| match row.failure[bin_of(temperature_k)] {
            0 => FailureMode::Bend,
            2 => FailureMode::Split,
            3 => FailureMode::Spall,
            4 => FailureMode::Flow,
            _ => FailureMode::Shatter,
        })
        .unwrap_or(FailureMode::Shatter)
}

pub fn rate_limits(id: MaterialId) -> RateLimits {
    profile(id)
        .map(|p| p.rates)
        .unwrap_or(RateLimits {
            max_heating_k_per_s: 0.0,
            max_cooling_k_per_s: 0.0,
            max_delta_t_k: 400.0,
        })
}

/// Register or replace a material from an authored table. Returns the id.
pub fn register_profile(mut profile: MaterialProfile, base: Material) -> MaterialId {
    let mut cat = catalog().write().expect("catalog");
    if profile.id.0 == 0 {
        let next = cat
            .profiles
            .iter()
            .map(|p| p.id.0)
            .max()
            .unwrap_or(14)
            .saturating_add(1)
            .max(32);
        profile.id = MaterialId(next);
    }
    let id = profile.id;
    let leaked = if MATERIALS.iter().any(|m| m.id == id) {
        None
    } else {
        let name: &'static str = Box::leak(profile.name.clone().into_boxed_str());
        let mat = Material { name, id, ..base };
        Some(Box::leak(Box::new(mat)) as &'static Material)
    };
    cat.insert(profile, leaked);
    id
}

pub fn parse_helix_material_tres(text: &str) -> Result<(MaterialProfile, Material), String> {
    let mut fields: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('[') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        fields.insert(key.trim().to_string(), value.trim().to_string());
    }
    let name = unquote(fields.get("material_name").ok_or("material_name missing")?);
    let material_id = fields
        .get("material_id")
        .and_then(|v| unquote(v).parse::<u8>().ok())
        .unwrap_or(0);
    let class = match unquote(fields.get("behavior_class").map(String::as_str).unwrap_or("rigid")).as_str()
    {
        "soft" => BehaviorClass::Soft,
        "strand" => BehaviorClass::Strand,
        "granular" => BehaviorClass::Granular,
        "fluid" => BehaviorClass::Fluid,
        _ => BehaviorClass::Rigid,
    };
    let f = |key: &str, default: f32| -> f32 {
        fields
            .get(key)
            .and_then(|v| unquote(v).parse().ok())
            .unwrap_or(default)
    };
    let material = Material {
        id: MaterialId(0),
        name: "pending",
        class,
        density: f("density", 1000.0),
        specific_heat: f("specific_heat", 1000.0),
        conductivity: f("conductivity", 1.0),
        ignition_temperature: f("ignition_temperature", 1.0e9),
        heat_of_combustion: f("heat_of_combustion", 0.0),
        moisture_capacity: f("moisture_capacity", 0.0),
        bond_along_grain: f("bond_along_grain", 1.0e6),
        bond_across_grain: f("bond_across_grain", 1.0e6),
        youngs_modulus: f("youngs_modulus", 1.0e9),
        yield_strength: f("yield_strength", 1.0e6),
        fracture_strength: f("fracture_strength", 1.0e6),
        damping: f("damping", 0.02),
        combustible: unquote(fields.get("combustible").map(String::as_str).unwrap_or("false"))
            == "true",
    };
    let mins = packed_f32(fields.get("band_min_k").map(String::as_str).unwrap_or(""));
    let maxs = packed_f32(fields.get("band_max_k").map(String::as_str).unwrap_or(""));
    let reactions = packed_str(fields.get("band_reaction").map(String::as_str).unwrap_or(""));
    let strengths = packed_f32(fields.get("band_strength").map(String::as_str).unwrap_or(""));
    let stiffness = packed_f32(fields.get("band_stiffness").map(String::as_str).unwrap_or(""));
    let failures = packed_str(fields.get("band_failure").map(String::as_str).unwrap_or(""));
    let behaviors = packed_str(fields.get("band_behavior").map(String::as_str).unwrap_or(""));
    let mut bands = Vec::new();
    for i in 0..mins.len() {
        let reaction = parse_reaction(reactions.get(i).map(String::as_str).unwrap_or("none"));
        let behavior = behaviors
            .get(i)
            .map(|name| BandBehavior::parse(name))
            .unwrap_or_else(|| behavior_from_reaction(reaction));
        bands.push(ThermalBand {
            min_k: mins[i],
            max_k: *maxs.get(i).unwrap_or(&mins[i]),
            reaction: if reactions.get(i).is_some() {
                reaction
            } else {
                behavior.reaction()
            },
            behavior,
            strength_retention: *strengths.get(i).unwrap_or(&1.0),
            stiffness_retention: *stiffness.get(i).unwrap_or(&1.0),
            failure_mode: FailureMode::parse(failures.get(i).map(String::as_str).unwrap_or("shatter")),
        });
    }
    let aliases = packed_str(fields.get("aliases").map(String::as_str).unwrap_or(""));
    let profile = MaterialProfile {
        id: MaterialId(material_id),
        name,
        aliases,
        bands,
        rates: RateLimits {
            max_heating_k_per_s: f("max_heating_k_per_s", 0.0),
            max_cooling_k_per_s: f("max_cooling_k_per_s", 0.0),
            max_delta_t_k: f("max_delta_t_k", 400.0),
        },
        failure_mode: FailureMode::parse(
            &unquote(fields.get("failure_mode").map(String::as_str).unwrap_or("shatter")),
        ),
        thermal_expansion: f("thermal_expansion", 10.0e-6),
        thermal_expansion_across: f("thermal_expansion_across", 10.0e-6),
        moisture_shrinkage: f("moisture_shrinkage", 0.0),
        tension_pa: f("tension_pa", material.fracture_strength),
        compression_pa: f("compression_pa", material.fracture_strength),
        yield_pa: f("yield_pa", material.yield_strength),
        ultimate_pa: f("ultimate_pa", material.fracture_strength),
        elongation: f("elongation", 0.01),
        sav_1_m: f("sav_1_m", 24.0),
        packing_ratio: f("packing_ratio", 0.5),
        thickness_m: f("thickness_m", 0.05),
        moisture_of_extinction: f("moisture_of_extinction", 0.30),
        hardening_pa: f("hardening_pa", 0.0),
        modulus_of_rupture_pa: f("modulus_of_rupture_pa", 0.0),
        melt_point_k: f("melt_point_k", 0.0),
        boil_point_k: f("boil_point_k", 0.0),
        latent_fusion_j_kg: f("latent_fusion_j_kg", 0.0),
        latent_vapor_j_kg: f("latent_vapor_j_kg", 0.0),
        char_rate_m_per_min: f("char_rate_m_per_min", 0.0),
        resistivity_ohm_m: f("resistivity_ohm_m", 1.0e12),
        resistivity_temp_coeff_per_k: f("resistivity_temp_coeff_per_k", 0.0),
        dielectric_strength_v_m: f("dielectric_strength_v_m", 0.0),
        relative_permittivity: f("relative_permittivity", 1.0),
        relative_permeability: f("relative_permeability", 1.0),
        ferromagnetic: unquote(fields.get("ferromagnetic").map(String::as_str).unwrap_or("false"))
            == "true",
        curie_temperature_k: f("curie_temperature_k", 0.0),
        dna_moisture_min: f("dna_moisture_min", 0.0),
        dna_moisture_max: f("dna_moisture_max", material.moisture_capacity),
        dna_density_jitter: f("dna_density_jitter", 0.08),
        dna_strength_min: f("dna_strength_min", 0.85),
        dna_strength_max: f("dna_strength_max", 1.15),
        dna_grain_tilt: f("dna_grain_tilt", 0.35),
        emissivity: f("emissivity", 0.90),
        fracture_toughness: f("fracture_toughness", 0.0),
        ductility_class: {
            if let Some(raw) = fields.get("ductility_class") {
                unquote(raw)
            } else {
                infer_ductility(
                    FailureMode::parse(
                        &unquote(fields.get("failure_mode").map(String::as_str).unwrap_or("shatter")),
                    ),
                    f("modulus_of_rupture_pa", 0.0),
                    class,
                )
            }
        },
        grain_anisotropy: f("grain_anisotropy", {
            let along = material.bond_along_grain.max(1.0);
            let across = material.bond_across_grain.max(1.0);
            along / across
        }),
        latent_moisture_j_kg: f("latent_moisture_j_kg", 2.26e6),
        ignition_inertia_scale: f("ignition_inertia_scale", 1.0),
        curve_strength: packed_f32(fields.get("curve_strength").map(String::as_str).unwrap_or("")),
        curve_stiffness: packed_f32(fields.get("curve_stiffness").map(String::as_str).unwrap_or("")),
    };
    Ok((profile, material))
}

pub fn load_helix_material_tres(text: &str) -> Result<MaterialId, String> {
    let (profile, material) = parse_helix_material_tres(text)?;
    Ok(register_profile(profile, material))
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}

fn packed_f32(value: &str) -> Vec<f32> {
    let inner = value
        .trim()
        .trim_start_matches("PackedFloat32Array(")
        .trim_end_matches(')');
    if inner.is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect()
}

fn packed_str(value: &str) -> Vec<String> {
    let inner = value
        .trim()
        .trim_start_matches("PackedStringArray(")
        .trim_end_matches(')');
    if inner.is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|p| unquote(p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn parse_reaction(name: &str) -> ReactionKind {
    match name.trim().to_ascii_lowercase().as_str() {
        "pyrolysis_char" | "charring" | "pyrolysis" => ReactionKind::PyrolysisChar,
        "dehydration" => ReactionKind::Dehydration,
        "spalling" | "spall" => ReactionKind::Spalling,
        "softening" => ReactionKind::Softening,
        "melting" => ReactionKind::Melting,
        "boiling" | "water_cycle" => ReactionKind::WaterCycle,
        "yield_reduction" => ReactionKind::None,
        _ => ReactionKind::None,
    }
}

fn builtin_profiles() -> Vec<MaterialProfile> {
    MATERIALS.iter().map(profile_for_builtin).collect()
}

fn profile_for_builtin(mat: &Material) -> MaterialProfile {
    let (bands, rates, failure, alpha, alpha_x, shrink, tension, compression, elongation) =
        builtin_response(mat.id);
    MaterialProfile {
        id: mat.id,
        name: mat.name.to_string(),
        aliases: builtin_aliases(mat.id),
        bands,
        rates,
        failure_mode: failure,
        thermal_expansion: alpha,
        thermal_expansion_across: alpha_x,
        moisture_shrinkage: shrink,
        tension_pa: tension,
        compression_pa: compression,
        yield_pa: mat.yield_strength,
        ultimate_pa: mat.fracture_strength,
        elongation,
        sav_1_m: if mat.combustible { 6.0 / 0.05 } else { 0.0 },
        packing_ratio: if mat.id == MaterialId::LEAF { 0.02 } else { 0.45 },
        thickness_m: if mat.id == MaterialId::LEAF { 0.001 } else { 0.05 },
        moisture_of_extinction: if mat.combustible { 0.30 } else { 1.0 },
        hardening_pa: 0.0,
        modulus_of_rupture_pa: 0.0,
        melt_point_k: crate::response::melt_point(mat.id).unwrap_or(0.0),
        boil_point_k: crate::response::boil_point(mat.id).unwrap_or(0.0),
        latent_fusion_j_kg: crate::response::latent_fusion(mat.id),
        latent_vapor_j_kg: if mat.id == MaterialId::WATER {
            crate::dna::LATENT_HEAT_VAPORIZATION
        } else {
            0.0
        },
        char_rate_m_per_min: crate::char::char_rate_m_per_min(mat.id),
        resistivity_ohm_m: 1.0e12,
        resistivity_temp_coeff_per_k: 0.0,
        dielectric_strength_v_m: 0.0,
        relative_permittivity: 1.0,
        relative_permeability: 1.0,
        ferromagnetic: mat.id == MaterialId::STEEL,
        curie_temperature_k: if mat.id == MaterialId::STEEL { 1043.0 } else { 0.0 },
        dna_moisture_min: 0.0,
        dna_moisture_max: mat.moisture_capacity,
        dna_density_jitter: 0.08,
        dna_strength_min: 0.85,
        dna_strength_max: 1.15,
        dna_grain_tilt: 0.35,
        emissivity: 0.90,
        fracture_toughness: 0.0,
        ductility_class: "brittle".into(),
        grain_anisotropy: 1.0,
        latent_moisture_j_kg: 2.26e6,
        ignition_inertia_scale: 1.0,
        curve_strength: Vec::new(),
        curve_stiffness: Vec::new(),
    }
}

fn builtin_aliases(id: MaterialId) -> Vec<String> {
    match id {
        MaterialId::SOFTWOOD => vec!["pine".into()],
        MaterialId::HARDWOOD => vec!["oak".into()],
        MaterialId::GLASS => vec!["annealed_glass".into()],
        MaterialId::STEEL => vec!["mild_steel".into()],
        MaterialId::CONCRETE => vec!["normal_concrete".into()],
        _ => Vec::new(),
    }
}

fn builtin_response(
    id: MaterialId,
) -> (
    Vec<ThermalBand>,
    RateLimits,
    FailureMode,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
) {
    let unlimited = RateLimits {
        max_heating_k_per_s: 0.0,
        max_cooling_k_per_s: 0.0,
        max_delta_t_k: 400.0,
    };
    match id {
        MaterialId::STEEL => (
            steel_bands(),
            unlimited,
            FailureMode::Bend,
            12.0e-6,
            12.0e-6,
            0.0,
            430.0e6,
            430.0e6,
            0.20,
        ),
        MaterialId::ALUMINUM => (
            vec![
                band(0.0, 933.0, ReactionKind::Melting, 1.0, 1.0, FailureMode::Bend),
                band(933.0, 2000.0, ReactionKind::Melting, 0.0, 0.0, FailureMode::Flow),
            ],
            unlimited,
            FailureMode::Bend,
            23.0e-6,
            23.0e-6,
            0.0,
            110.0e6,
            110.0e6,
            0.12,
        ),
        MaterialId::GLASS => (
            glass_bands(FailureMode::Shatter),
            RateLimits {
                max_heating_k_per_s: 0.0,
                max_cooling_k_per_s: 0.0,
                // EN 572 / SANCO: annealed float glass, 40 K.
                max_delta_t_k: 40.0,
            },
            FailureMode::Shatter,
            9.0e-6,
            9.0e-6,
            0.0,
            40.0e6,
            1000.0e6,
            0.001,
        ),
        MaterialId::CONCRETE => (
            vec![
                band(0.0, 573.15, ReactionKind::None, 1.0, 1.0, FailureMode::Spall),
                band(573.15, 2000.0, ReactionKind::Spalling, 0.6, 0.6, FailureMode::Spall),
            ],
            RateLimits {
                max_heating_k_per_s: 0.0,
                max_cooling_k_per_s: 0.0,
                max_delta_t_k: 80.0,
            },
            FailureMode::Spall,
            11.0e-6,
            11.0e-6,
            0.0,
            3.0e6,
            30.0e6,
            0.0002,
        ),
        MaterialId::SOFTWOOD | MaterialId::HARDWOOD | MaterialId::GREEN_WOOD => (
            vec![
                band(0.0, 473.15, ReactionKind::None, 1.0, 1.0, FailureMode::Split),
                band(473.15, 573.15, ReactionKind::PyrolysisChar, 0.7, 0.7, FailureMode::Split),
                band(573.15, 2000.0, ReactionKind::PyrolysisChar, 0.2, 0.2, FailureMode::Split),
            ],
            RateLimits {
                max_heating_k_per_s: 0.0,
                max_cooling_k_per_s: 0.0,
                max_delta_t_k: 120.0,
            },
            FailureMode::Split,
            4.0e-6,
            30.0e-6,
            0.20,
            if id == MaterialId::HARDWOOD { 7.4e6 } else { 6.0e6 },
            if id == MaterialId::HARDWOOD { 51.3e6 } else { 50.0e6 },
            0.02,
        ),
        MaterialId::GYPSUM => (
            vec![
                band(0.0, 398.15, ReactionKind::None, 1.0, 1.0, FailureMode::Shatter),
                band(398.15, 2000.0, ReactionKind::Dehydration, 0.4, 0.4, FailureMode::Shatter),
            ],
            unlimited,
            FailureMode::Shatter,
            15.0e-6,
            15.0e-6,
            0.0,
            2.4e6,
            2.4e6,
            0.002,
        ),
        MaterialId::WATER => (
            vec![
                band(0.0, 273.15, ReactionKind::WaterCycle, 1.0, 1.0, FailureMode::Flow),
                band(273.15, 373.15, ReactionKind::WaterCycle, 0.0, 0.0, FailureMode::Flow),
                band(373.15, 2000.0, ReactionKind::WaterCycle, 0.0, 0.0, FailureMode::Flow),
            ],
            unlimited,
            FailureMode::Flow,
            69.0e-6,
            69.0e-6,
            0.0,
            0.0,
            0.0,
            1.0,
        ),
        MaterialId::STONE => (
            vec![band(0.0, 2000.0, ReactionKind::None, 1.0, 1.0, FailureMode::Shatter)],
            RateLimits {
                max_heating_k_per_s: 0.0,
                max_cooling_k_per_s: 0.0,
                max_delta_t_k: 60.0,
            },
            FailureMode::Shatter,
            8.0e-6,
            8.0e-6,
            0.0,
            4.8e6,
            130.0e6,
            0.0003,
        ),
        _ => (
            vec![band(0.0, 2000.0, ReactionKind::None, 1.0, 1.0, FailureMode::Bend)],
            unlimited,
            FailureMode::Bend,
            10.0e-6,
            10.0e-6,
            0.0,
            material(id).map(|m| m.fracture_strength).unwrap_or(1.0e6),
            material(id).map(|m| m.fracture_strength).unwrap_or(1.0e6),
            0.05,
        ),
    }
}

fn band(
    min_k: f32,
    max_k: f32,
    reaction: ReactionKind,
    strength: f32,
    stiffness: f32,
    failure: FailureMode,
) -> ThermalBand {
    ThermalBand {
        min_k,
        max_k,
        reaction,
        behavior: behavior_from_reaction(reaction),
        strength_retention: strength,
        stiffness_retention: stiffness,
        failure_mode: failure,
    }
}

fn infer_ductility(failure: FailureMode, mor: f32, class: BehaviorClass) -> String {
    if class == BehaviorClass::Soft || class == BehaviorClass::Fluid || class == BehaviorClass::Granular
    {
        return "soft".into();
    }
    match failure {
        FailureMode::Bend if mor > 0.0 => "grain".into(),
        FailureMode::Bend => "ductile".into(),
        FailureMode::Split => "grain".into(),
        FailureMode::Flow => "soft".into(),
        _ => "brittle".into(),
    }
}

fn behavior_from_reaction(reaction: ReactionKind) -> BandBehavior {
    match reaction {
        ReactionKind::Softening => BandBehavior::Softening,
        ReactionKind::Melting => BandBehavior::Melting,
        ReactionKind::WaterCycle => BandBehavior::Boiling,
        ReactionKind::PyrolysisChar => BandBehavior::Pyrolysis,
        _ => BandBehavior::Solid,
    }
}

fn steel_bands() -> Vec<ThermalBand> {
    // EN 1993-1-2 Table 3.1 knots, stored as bands. Bake interpolates between them.
    let knots = [
        (293.15, 1.000, 1.000),
        (373.15, 1.000, 1.000),
        (473.15, 1.000, 0.900),
        (573.15, 1.000, 0.800),
        (673.15, 1.000, 0.700),
        (773.15, 0.780, 0.600),
        (873.15, 0.470, 0.310),
        (973.15, 0.230, 0.130),
        (1073.15, 0.110, 0.090),
        (1173.15, 0.060, 0.0675),
        (1273.15, 0.040, 0.045),
        (1373.15, 0.020, 0.0225),
        (1473.15, 0.000, 0.000),
    ];
    let mut bands = Vec::new();
    for (i, (t, s, k)) in knots.iter().enumerate() {
        let next = knots.get(i + 1).map(|n| n.0).unwrap_or(2000.0);
        let reaction = if *t >= 1750.0 {
            ReactionKind::Melting
        } else {
            ReactionKind::None
        };
        let failure = if *t >= 1750.0 {
            FailureMode::Flow
        } else {
            FailureMode::Bend
        };
        bands.push(band(*t, next, reaction, *s, *k, failure));
    }
    bands
}

fn glass_bands(failure: FailureMode) -> Vec<ThermalBand> {
    vec![
        // Pilkington ATS-129: strain 511 °C, annealing 548 °C, softening 715 °C.
        band(0.0, 784.15, ReactionKind::None, 1.0, 1.0, failure),
        band(784.15, 821.15, ReactionKind::Softening, 1.0, 1.0, failure),
        band(821.15, 873.15, ReactionKind::Softening, 0.70, 0.70, failure),
        band(873.15, 988.15, ReactionKind::Softening, 0.35, 0.35, failure),
        band(988.15, 1173.15, ReactionKind::Softening, 0.05, 0.05, FailureMode::Flow),
        band(1173.15, 2000.0, ReactionKind::Softening, 0.0, 0.0, FailureMode::Flow),
    ]
}

pub fn band_at_temperature(id: MaterialId, temperature_k: f32) -> Option<ThermalBand> {
    let profile = profile(id)?;
    band_at(&profile, temperature_k).cloned()
}

pub fn behavior_at(id: MaterialId, temperature_k: f32) -> BandBehavior {
    band_at_temperature(id, temperature_k)
        .map(|b| b.behavior)
        .unwrap_or(BandBehavior::Solid)
}

pub fn emissivity(id: MaterialId) -> f32 {
    profile(id).map(|p| p.emissivity).unwrap_or(0.90)
}

pub fn ignition_inertia_scale(id: MaterialId) -> f32 {
    profile(id)
        .map(|p| p.ignition_inertia_scale.max(0.05))
        .unwrap_or(1.0)
}

pub fn latent_moisture(id: MaterialId) -> f32 {
    profile(id)
        .map(|p| {
            if p.latent_moisture_j_kg > 0.0 {
                p.latent_moisture_j_kg
            } else {
                2.26e6
            }
        })
        .unwrap_or(2.26e6)
}

pub fn ductility_class(id: MaterialId) -> String {
    profile(id)
        .map(|p| p.ductility_class)
        .unwrap_or_else(|| "brittle".into())
}

pub fn is_water_cycle(id: MaterialId) -> bool {
    profile(id)
        .map(|p| {
            p.bands
                .iter()
                .any(|b| b.reaction == ReactionKind::WaterCycle || b.behavior == BandBehavior::Boiling)
                && p.boil_point_k > 0.0
        })
        .unwrap_or(false)
}

/// Serialize a registered material back to HelixMaterial `.tres` text.
pub fn profile_to_tres(id: MaterialId) -> Option<String> {
    let profile = profile(id)?;
    let mat = material(id)?;
    Some(format_tres(&profile, mat))
}

pub fn format_tres(profile: &MaterialProfile, mat: &Material) -> String {
    let mut out = String::from("[gd_resource type=\"HelixMaterial\" format=3]\n\n[resource]\n");
    let push = |out: &mut String, key: &str, value: String| {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(&value);
        out.push('\n');
    };
    push(&mut out, "material_id", profile.id.0.to_string());
    push(&mut out, "material_name", format!("\"{}\"", profile.name));
    push(
        &mut out,
        "behavior_class",
        format!("\"{}\"", mat.class.name()),
    );
    push(&mut out, "density", mat.density.to_string());
    push(&mut out, "specific_heat", mat.specific_heat.to_string());
    push(&mut out, "conductivity", mat.conductivity.to_string());
    push(
        &mut out,
        "ignition_temperature",
        mat.ignition_temperature.to_string(),
    );
    push(
        &mut out,
        "heat_of_combustion",
        mat.heat_of_combustion.to_string(),
    );
    push(
        &mut out,
        "moisture_capacity",
        mat.moisture_capacity.to_string(),
    );
    push(
        &mut out,
        "bond_along_grain",
        mat.bond_along_grain.to_string(),
    );
    push(
        &mut out,
        "bond_across_grain",
        mat.bond_across_grain.to_string(),
    );
    push(&mut out, "youngs_modulus", mat.youngs_modulus.to_string());
    push(&mut out, "yield_strength", mat.yield_strength.to_string());
    push(
        &mut out,
        "fracture_strength",
        mat.fracture_strength.to_string(),
    );
    push(&mut out, "damping", mat.damping.to_string());
    push(&mut out, "combustible", mat.combustible.to_string());
    push(
        &mut out,
        "failure_mode",
        format!("\"{}\"", profile.failure_mode.name()),
    );
    push(
        &mut out,
        "thermal_expansion",
        profile.thermal_expansion.to_string(),
    );
    push(
        &mut out,
        "thermal_expansion_across",
        profile.thermal_expansion_across.to_string(),
    );
    push(
        &mut out,
        "moisture_shrinkage",
        profile.moisture_shrinkage.to_string(),
    );
    push(
        &mut out,
        "max_heating_k_per_s",
        profile.rates.max_heating_k_per_s.to_string(),
    );
    push(
        &mut out,
        "max_cooling_k_per_s",
        profile.rates.max_cooling_k_per_s.to_string(),
    );
    push(
        &mut out,
        "max_delta_t_k",
        profile.rates.max_delta_t_k.to_string(),
    );
    push(&mut out, "yield_pa", profile.yield_pa.to_string());
    push(&mut out, "ultimate_pa", profile.ultimate_pa.to_string());
    push(&mut out, "tension_pa", profile.tension_pa.to_string());
    push(&mut out, "compression_pa", profile.compression_pa.to_string());
    push(&mut out, "elongation", profile.elongation.to_string());
    push(&mut out, "hardening_pa", profile.hardening_pa.to_string());
    push(
        &mut out,
        "modulus_of_rupture_pa",
        profile.modulus_of_rupture_pa.to_string(),
    );
    push(&mut out, "melt_point_k", profile.melt_point_k.to_string());
    push(&mut out, "boil_point_k", profile.boil_point_k.to_string());
    push(
        &mut out,
        "latent_fusion_j_kg",
        profile.latent_fusion_j_kg.to_string(),
    );
    push(
        &mut out,
        "latent_vapor_j_kg",
        profile.latent_vapor_j_kg.to_string(),
    );
    push(
        &mut out,
        "char_rate_m_per_min",
        profile.char_rate_m_per_min.to_string(),
    );
    push(&mut out, "sav_1_m", profile.sav_1_m.to_string());
    push(&mut out, "packing_ratio", profile.packing_ratio.to_string());
    push(&mut out, "thickness_m", profile.thickness_m.to_string());
    push(
        &mut out,
        "moisture_of_extinction",
        profile.moisture_of_extinction.to_string(),
    );
    push(
        &mut out,
        "resistivity_ohm_m",
        profile.resistivity_ohm_m.to_string(),
    );
    push(
        &mut out,
        "resistivity_temp_coeff_per_k",
        profile.resistivity_temp_coeff_per_k.to_string(),
    );
    push(
        &mut out,
        "dielectric_strength_v_m",
        profile.dielectric_strength_v_m.to_string(),
    );
    push(
        &mut out,
        "relative_permittivity",
        profile.relative_permittivity.to_string(),
    );
    push(
        &mut out,
        "relative_permeability",
        profile.relative_permeability.to_string(),
    );
    push(&mut out, "ferromagnetic", profile.ferromagnetic.to_string());
    push(
        &mut out,
        "curie_temperature_k",
        profile.curie_temperature_k.to_string(),
    );
    push(
        &mut out,
        "dna_moisture_min",
        profile.dna_moisture_min.to_string(),
    );
    push(
        &mut out,
        "dna_moisture_max",
        profile.dna_moisture_max.to_string(),
    );
    push(
        &mut out,
        "dna_density_jitter",
        profile.dna_density_jitter.to_string(),
    );
    push(
        &mut out,
        "dna_strength_min",
        profile.dna_strength_min.to_string(),
    );
    push(
        &mut out,
        "dna_strength_max",
        profile.dna_strength_max.to_string(),
    );
    push(&mut out, "dna_grain_tilt", profile.dna_grain_tilt.to_string());
    push(&mut out, "emissivity", profile.emissivity.to_string());
    push(
        &mut out,
        "fracture_toughness",
        profile.fracture_toughness.to_string(),
    );
    push(
        &mut out,
        "ductility_class",
        format!("\"{}\"", profile.ductility_class),
    );
    push(
        &mut out,
        "grain_anisotropy",
        profile.grain_anisotropy.to_string(),
    );
    push(
        &mut out,
        "latent_moisture_j_kg",
        profile.latent_moisture_j_kg.to_string(),
    );
    push(
        &mut out,
        "ignition_inertia_scale",
        profile.ignition_inertia_scale.to_string(),
    );
    if !profile.aliases.is_empty() {
        let aliases = profile
            .aliases
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(", ");
        push(
            &mut out,
            "aliases",
            format!("PackedStringArray({aliases})"),
        );
    }
    let mins = join_f32(profile.bands.iter().map(|b| b.min_k));
    let maxs = join_f32(profile.bands.iter().map(|b| b.max_k));
    let reactions = profile
        .bands
        .iter()
        .map(|b| format!("\"{}\"", b.reaction.name()))
        .collect::<Vec<_>>()
        .join(", ");
    let behaviors = profile
        .bands
        .iter()
        .map(|b| format!("\"{}\"", b.behavior.name()))
        .collect::<Vec<_>>()
        .join(", ");
    let strengths = join_f32(profile.bands.iter().map(|b| b.strength_retention));
    let stiffness = join_f32(profile.bands.iter().map(|b| b.stiffness_retention));
    let failures = profile
        .bands
        .iter()
        .map(|b| format!("\"{}\"", b.failure_mode.name()))
        .collect::<Vec<_>>()
        .join(", ");
    push(&mut out, "band_min_k", format!("PackedFloat32Array({mins})"));
    push(&mut out, "band_max_k", format!("PackedFloat32Array({maxs})"));
    push(
        &mut out,
        "band_reaction",
        format!("PackedStringArray({reactions})"),
    );
    push(
        &mut out,
        "band_behavior",
        format!("PackedStringArray({behaviors})"),
    );
    push(
        &mut out,
        "band_strength",
        format!("PackedFloat32Array({strengths})"),
    );
    push(
        &mut out,
        "band_stiffness",
        format!("PackedFloat32Array({stiffness})"),
    );
    push(
        &mut out,
        "band_failure",
        format!("PackedStringArray({failures})"),
    );
    if profile.curve_strength.len() >= BAKE_BINS {
        push(
            &mut out,
            "curve_strength",
            format!(
                "PackedFloat32Array({})",
                join_f32(profile.curve_strength.iter().copied())
            ),
        );
    }
    if profile.curve_stiffness.len() >= BAKE_BINS {
        push(
            &mut out,
            "curve_stiffness",
            format!(
                "PackedFloat32Array({})",
                join_f32(profile.curve_stiffness.iter().copied())
            ),
        );
    }
    out
}

fn join_f32(values: impl Iterator<Item = f32>) -> String {
    values
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
