use godot::prelude::*;
use helix_core::catalog::{self, load_helix_material_tres, parse_helix_material_tres};

/// Authorable material resource. Every field the sim reads is exported in SI
/// units so the Godot inspector and the Helix dock can edit it.
#[derive(GodotClass)]
#[class(base = Resource, init)]
pub struct HelixMaterial {
    base: Base<Resource>,
    #[export]
    material_id: i32,
    #[export]
    material_name: GString,
    #[export]
    behavior_class: GString,
    #[export]
    density: f32,
    #[export]
    specific_heat: f32,
    #[export]
    conductivity: f32,
    #[export]
    emissivity: f32,
    #[export]
    ignition_temperature: f32,
    #[export]
    heat_of_combustion: f32,
    #[export]
    moisture_capacity: f32,
    #[export]
    latent_moisture_j_kg: f32,
    #[export]
    bond_along_grain: f32,
    #[export]
    bond_across_grain: f32,
    #[export]
    youngs_modulus: f32,
    #[export]
    yield_strength: f32,
    #[export]
    fracture_strength: f32,
    #[export]
    damping: f32,
    #[export]
    combustible: bool,
    #[export]
    failure_mode: GString,
    #[export]
    ductility_class: GString,
    #[export]
    grain_anisotropy: f32,
    #[export]
    thermal_expansion: f32,
    #[export]
    thermal_expansion_across: f32,
    #[export]
    moisture_shrinkage: f32,
    #[export]
    max_heating_k_per_s: f32,
    #[export]
    max_cooling_k_per_s: f32,
    #[export]
    max_delta_t_k: f32,
    #[export]
    yield_pa: f32,
    #[export]
    ultimate_pa: f32,
    #[export]
    tension_pa: f32,
    #[export]
    compression_pa: f32,
    #[export]
    elongation: f32,
    #[export]
    hardening_pa: f32,
    #[export]
    modulus_of_rupture_pa: f32,
    #[export]
    fracture_toughness: f32,
    #[export]
    melt_point_k: f32,
    #[export]
    boil_point_k: f32,
    #[export]
    latent_fusion_j_kg: f32,
    #[export]
    latent_vapor_j_kg: f32,
    #[export]
    char_rate_m_per_min: f32,
    #[export]
    sav_1_m: f32,
    #[export]
    packing_ratio: f32,
    #[export]
    thickness_m: f32,
    #[export]
    moisture_of_extinction: f32,
    #[export]
    ignition_inertia_scale: f32,
    #[export]
    resistivity_ohm_m: f32,
    #[export]
    resistivity_temp_coeff_per_k: f32,
    #[export]
    dielectric_strength_v_m: f32,
    #[export]
    relative_permittivity: f32,
    #[export]
    relative_permeability: f32,
    #[export]
    ferromagnetic: bool,
    #[export]
    curie_temperature_k: f32,
    #[export]
    band_min_k: PackedFloat32Array,
    #[export]
    band_max_k: PackedFloat32Array,
    #[export]
    band_reaction: PackedStringArray,
    #[export]
    band_behavior: PackedStringArray,
    #[export]
    band_strength: PackedFloat32Array,
    #[export]
    band_stiffness: PackedFloat32Array,
    #[export]
    band_failure: PackedStringArray,
    #[export]
    curve_strength: PackedFloat32Array,
    #[export]
    curve_stiffness: PackedFloat32Array,
}

#[godot_api]
impl HelixMaterial {
    #[func]
    fn register(&self) -> i32 {
        match load_helix_material_tres(&self.to_tres_text().to_string()) {
            Ok(id) => id.0 as i32,
            Err(_) => -1,
        }
    }

    #[func]
    fn to_tres_text(&self) -> GString {
        GString::from(self.serialize().as_str())
    }

    #[func]
    fn from_tres_text(&mut self, text: GString) -> bool {
        let text = text.to_string();
        if parse_helix_material_tres(&text).is_err() {
            return false;
        }
        self.apply_tres(&text);
        true
    }

    #[func]
    fn bake_curves_from_samples(
        &mut self,
        strength_t: PackedFloat32Array,
        strength_y: PackedFloat32Array,
        stiffness_t: PackedFloat32Array,
        stiffness_y: PackedFloat32Array,
    ) {
        self.curve_strength = bake_pairs(&strength_t, &strength_y);
        self.curve_stiffness = bake_pairs(&stiffness_t, &stiffness_y);
    }

    #[func]
    fn warnings(&self) -> PackedStringArray {
        let id = self.register();
        let mut out = PackedStringArray::new();
        if id < 0 {
            out.push("material could not be registered");
            return out;
        }
        for warning in helix_core::authoring::warnings_for(helix_core::material::MaterialId(id as u8))
        {
            out.push(&warning);
        }
        out
    }

    #[func]
    fn derived(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let id = self.register();
        if id < 0 {
            return dict;
        }
        if let Some(derived) =
            helix_core::authoring::derived_numbers(helix_core::material::MaterialId(id as u8))
        {
            dict.set("thermal_diffusivity_m2_s", derived.thermal_diffusivity_m2_s);
            dict.set("speed_of_sound_m_s", derived.speed_of_sound_m_s);
            dict.set("melt_energy_j_kg", derived.melt_energy_j_kg);
        }
        dict
    }

    fn serialize(&self) -> String {
        let mut out = String::from("[gd_resource type=\"HelixMaterial\" format=3]\n\n[resource]\n");
        macro_rules! field {
            ($name:expr, $value:expr) => {{
                out.push_str($name);
                out.push_str(" = ");
                out.push_str(&$value);
                out.push('\n');
            }};
        }
        field!("material_id", self.material_id.max(0).to_string());
        field!("material_name", format!("\"{}\"", self.material_name));
        field!("behavior_class", format!("\"{}\"", self.behavior_class));
        field!("density", self.density.to_string());
        field!("specific_heat", self.specific_heat.to_string());
        field!("conductivity", self.conductivity.to_string());
        field!("emissivity", nz(self.emissivity, 0.90).to_string());
        field!("ignition_temperature", self.ignition_temperature.to_string());
        field!("heat_of_combustion", self.heat_of_combustion.to_string());
        field!("moisture_capacity", self.moisture_capacity.to_string());
        field!(
            "latent_moisture_j_kg",
            nz(self.latent_moisture_j_kg, 2.26e6).to_string()
        );
        field!("bond_along_grain", self.bond_along_grain.to_string());
        field!("bond_across_grain", self.bond_across_grain.to_string());
        field!("youngs_modulus", self.youngs_modulus.to_string());
        field!("yield_strength", self.yield_strength.to_string());
        field!("fracture_strength", self.fracture_strength.to_string());
        field!("damping", self.damping.to_string());
        field!("combustible", self.combustible.to_string());
        field!("failure_mode", format!("\"{}\"", self.failure_mode));
        field!("ductility_class", format!("\"{}\"", self.ductility_class));
        field!("grain_anisotropy", nz(self.grain_anisotropy, 1.0).to_string());
        field!("thermal_expansion", self.thermal_expansion.to_string());
        field!(
            "thermal_expansion_across",
            self.thermal_expansion_across.to_string()
        );
        field!("moisture_shrinkage", self.moisture_shrinkage.to_string());
        field!("max_heating_k_per_s", self.max_heating_k_per_s.to_string());
        field!("max_cooling_k_per_s", self.max_cooling_k_per_s.to_string());
        field!("max_delta_t_k", self.max_delta_t_k.to_string());
        field!("yield_pa", self.yield_pa.to_string());
        field!("ultimate_pa", self.ultimate_pa.to_string());
        field!("tension_pa", self.tension_pa.to_string());
        field!("compression_pa", self.compression_pa.to_string());
        field!("elongation", self.elongation.to_string());
        field!("hardening_pa", self.hardening_pa.to_string());
        field!(
            "modulus_of_rupture_pa",
            self.modulus_of_rupture_pa.to_string()
        );
        field!("fracture_toughness", self.fracture_toughness.to_string());
        field!("melt_point_k", self.melt_point_k.to_string());
        field!("boil_point_k", self.boil_point_k.to_string());
        field!("latent_fusion_j_kg", self.latent_fusion_j_kg.to_string());
        field!("latent_vapor_j_kg", self.latent_vapor_j_kg.to_string());
        field!("char_rate_m_per_min", self.char_rate_m_per_min.to_string());
        field!("sav_1_m", self.sav_1_m.to_string());
        field!("packing_ratio", self.packing_ratio.to_string());
        field!("thickness_m", self.thickness_m.to_string());
        field!(
            "moisture_of_extinction",
            self.moisture_of_extinction.to_string()
        );
        field!(
            "ignition_inertia_scale",
            nz(self.ignition_inertia_scale, 1.0).to_string()
        );
        field!("resistivity_ohm_m", self.resistivity_ohm_m.to_string());
        field!(
            "resistivity_temp_coeff_per_k",
            self.resistivity_temp_coeff_per_k.to_string()
        );
        field!(
            "dielectric_strength_v_m",
            self.dielectric_strength_v_m.to_string()
        );
        field!(
            "relative_permittivity",
            self.relative_permittivity.to_string()
        );
        field!(
            "relative_permeability",
            self.relative_permeability.to_string()
        );
        field!("ferromagnetic", self.ferromagnetic.to_string());
        field!("curie_temperature_k", self.curie_temperature_k.to_string());
        field!("band_min_k", packed_f32(&self.band_min_k));
        field!("band_max_k", packed_f32(&self.band_max_k));
        field!("band_reaction", packed_str(&self.band_reaction));
        field!("band_behavior", packed_str(&self.band_behavior));
        field!("band_strength", packed_f32(&self.band_strength));
        field!("band_stiffness", packed_f32(&self.band_stiffness));
        field!("band_failure", packed_str(&self.band_failure));
        if self.curve_strength.len() > 0 {
            field!("curve_strength", packed_f32(&self.curve_strength));
        }
        if self.curve_stiffness.len() > 0 {
            field!("curve_stiffness", packed_f32(&self.curve_stiffness));
        }
        out
    }

    fn apply_tres(&mut self, text: &str) {
        let Ok((profile, mat)) = parse_helix_material_tres(text) else {
            return;
        };
        self.material_id = profile.id.0 as i32;
        self.material_name = GString::from(profile.name.as_str());
        self.behavior_class = GString::from(mat.class.name());
        self.density = mat.density;
        self.specific_heat = mat.specific_heat;
        self.conductivity = mat.conductivity;
        self.emissivity = profile.emissivity;
        self.ignition_temperature = mat.ignition_temperature;
        self.heat_of_combustion = mat.heat_of_combustion;
        self.moisture_capacity = mat.moisture_capacity;
        self.latent_moisture_j_kg = profile.latent_moisture_j_kg;
        self.bond_along_grain = mat.bond_along_grain;
        self.bond_across_grain = mat.bond_across_grain;
        self.youngs_modulus = mat.youngs_modulus;
        self.yield_strength = mat.yield_strength;
        self.fracture_strength = mat.fracture_strength;
        self.damping = mat.damping;
        self.combustible = mat.combustible;
        self.failure_mode = GString::from(profile.failure_mode.name());
        self.ductility_class = GString::from(profile.ductility_class.as_str());
        self.grain_anisotropy = profile.grain_anisotropy;
        self.thermal_expansion = profile.thermal_expansion;
        self.thermal_expansion_across = profile.thermal_expansion_across;
        self.moisture_shrinkage = profile.moisture_shrinkage;
        self.max_heating_k_per_s = profile.rates.max_heating_k_per_s;
        self.max_cooling_k_per_s = profile.rates.max_cooling_k_per_s;
        self.max_delta_t_k = profile.rates.max_delta_t_k;
        self.yield_pa = profile.yield_pa;
        self.ultimate_pa = profile.ultimate_pa;
        self.tension_pa = profile.tension_pa;
        self.compression_pa = profile.compression_pa;
        self.elongation = profile.elongation;
        self.hardening_pa = profile.hardening_pa;
        self.modulus_of_rupture_pa = profile.modulus_of_rupture_pa;
        self.fracture_toughness = profile.fracture_toughness;
        self.melt_point_k = profile.melt_point_k;
        self.boil_point_k = profile.boil_point_k;
        self.latent_fusion_j_kg = profile.latent_fusion_j_kg;
        self.latent_vapor_j_kg = profile.latent_vapor_j_kg;
        self.char_rate_m_per_min = profile.char_rate_m_per_min;
        self.sav_1_m = profile.sav_1_m;
        self.packing_ratio = profile.packing_ratio;
        self.thickness_m = profile.thickness_m;
        self.moisture_of_extinction = profile.moisture_of_extinction;
        self.ignition_inertia_scale = profile.ignition_inertia_scale;
        self.resistivity_ohm_m = profile.resistivity_ohm_m;
        self.resistivity_temp_coeff_per_k = profile.resistivity_temp_coeff_per_k;
        self.dielectric_strength_v_m = profile.dielectric_strength_v_m;
        self.relative_permittivity = profile.relative_permittivity;
        self.relative_permeability = profile.relative_permeability;
        self.ferromagnetic = profile.ferromagnetic;
        self.curie_temperature_k = profile.curie_temperature_k;
        self.band_min_k = to_packed_f32(profile.bands.iter().map(|b| b.min_k));
        self.band_max_k = to_packed_f32(profile.bands.iter().map(|b| b.max_k));
        self.band_reaction = to_packed_str(profile.bands.iter().map(|b| b.reaction.name()));
        self.band_behavior = to_packed_str(profile.bands.iter().map(|b| b.behavior.name()));
        self.band_strength = to_packed_f32(profile.bands.iter().map(|b| b.strength_retention));
        self.band_stiffness = to_packed_f32(profile.bands.iter().map(|b| b.stiffness_retention));
        self.band_failure = to_packed_str(profile.bands.iter().map(|b| b.failure_mode.name()));
        self.curve_strength = to_packed_f32(profile.curve_strength.iter().copied());
        self.curve_stiffness = to_packed_f32(profile.curve_stiffness.iter().copied());
    }
}

/// Load, save, warn, and run the live benches from GDScript.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixMaterialLibrary;

#[godot_api]
impl HelixMaterialLibrary {
    #[func]
    fn load_tres(&self, text: GString) -> i32 {
        match load_helix_material_tres(&text.to_string()) {
            Ok(id) => id.0 as i32,
            Err(_) => -1,
        }
    }

    #[func]
    fn load_preset(&self, name: GString) -> i32 {
        catalog::id_by_name(&name.to_string())
            .map(|id| id.0 as i32)
            .unwrap_or(-1)
    }

    #[func]
    fn preset_names(&self) -> PackedStringArray {
        let mut names = PackedStringArray::new();
        for name in [
            "softwood",
            "hardwood",
            "gypsum",
            "glass",
            "tempered_glass",
            "soil",
            "stone",
            "steel",
            "aluminum",
            "concrete",
            "water",
            "copper",
            "pvc",
            "green_wood",
            "leaf",
            "root",
            "fruit",
            "air",
        ] {
            names.push(name);
        }
        names
    }

    #[func]
    fn tres_for(&self, name: GString) -> GString {
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return GString::new();
        };
        catalog::profile_to_tres(id)
            .map(|text| GString::from(text.as_str()))
            .unwrap_or_default()
    }

    #[func]
    fn warnings_for(&self, name: GString) -> PackedStringArray {
        let mut out = PackedStringArray::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            out.push("unknown material");
            return out;
        };
        for warning in helix_core::authoring::warnings_for(id) {
            out.push(&warning);
        }
        out
    }

    #[func]
    fn derived_for(&self, name: GString) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        if let Some(derived) = helix_core::authoring::derived_numbers(id) {
            dict.set("thermal_diffusivity_m2_s", derived.thermal_diffusivity_m2_s);
            dict.set("speed_of_sound_m_s", derived.speed_of_sound_m_s);
            dict.set("melt_energy_j_kg", derived.melt_energy_j_kg);
        }
        dict
    }

    #[func]
    fn run_drop(&self, name: GString) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        let result = helix_core::bench::drop_1m(id);
        dict.set("height_m", result.height_m);
        dict.set("time_s", result.time_s);
        dict.set("expected_s", result.expected_s);
        dict.set("mass_kg", result.mass_kg);
        dict
    }

    #[func]
    fn run_cantilever(&self, name: GString, length: i32, voxel_size: f32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        let result = helix_core::bench::cantilever_to_failure(id, length, voxel_size);
        dict.set("length_m", result.length_m);
        dict.set("section_m3", result.section_m3);
        dict.set("failure_load_n", result.failure_load_n);
        dict.set("mor_pa", result.mor_pa);
        dict
    }

    #[func]
    fn run_ignition(&self, name: GString, flux_w_m2: f32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        let result = helix_core::bench::ignition_delay(id, flux_w_m2, 240.0);
        dict.set("flux_w_m2", result.flux_w_m2);
        dict.set("ignited", result.ignited);
        dict.set("time_s", result.time_s);
        dict
    }

    #[func]
    fn run_quench(&self, name: GString) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        let result = helix_core::bench::quench(id, 373.15, 293.15);
        dict.set("delta_t_k", result.delta_t_k);
        dict.set("limit_k", result.limit_k);
        dict.set("cracked", result.cracked);
        dict
    }

    #[func]
    fn run_melt(&self, name: GString, power_w: f32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(id) = catalog::id_by_name(&name.to_string()) else {
            return dict;
        };
        let result = helix_core::bench::melt_plateau(id, power_w);
        dict.set("melt_point_k", result.melt_point_k);
        dict.set("plateau_s", result.plateau_s);
        dict.set("predicted_s", result.predicted_s);
        dict.set("relative_error", result.relative_error);
        dict.set("melted", result.melted);
        dict
    }
}

fn nz(value: f32, fallback: f32) -> f32 {
    if value == 0.0 {
        fallback
    } else {
        value
    }
}

fn packed_f32(values: &PackedFloat32Array) -> String {
    let inner = values
        .as_slice()
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!("PackedFloat32Array({inner})")
}

fn packed_str(values: &PackedStringArray) -> String {
    let inner = values
        .as_slice()
        .iter()
        .map(|v| format!("\"{v}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!("PackedStringArray({inner})")
}

fn to_packed_f32(values: impl Iterator<Item = f32>) -> PackedFloat32Array {
    let mut out = PackedFloat32Array::new();
    for value in values {
        out.push(value);
    }
    out
}

fn to_packed_str<'a>(values: impl Iterator<Item = &'a str>) -> PackedStringArray {
    let mut out = PackedStringArray::new();
    for value in values {
        out.push(value);
    }
    out
}

fn bake_pairs(times: &PackedFloat32Array, values: &PackedFloat32Array) -> PackedFloat32Array {
    let mut samples = Vec::new();
    let n = times.len().min(values.len());
    for i in 0..n {
        samples.push((times[i], values[i]));
    }
    samples.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let baked = helix_core::authoring::bake_curve_samples(&samples);
    to_packed_f32(baked.into_iter())
}
