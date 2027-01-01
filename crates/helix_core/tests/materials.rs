use helix_core::catalog::{baked_strength_retention, parse_helix_material_tres, profile};
use helix_core::material::{material_by_name, MaterialId};
use std::fs;
use std::path::PathBuf;

fn materials_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../addons/helix_engine/materials")
}

#[test]
fn builtin_material_resources_load_and_expose_behavior_fields() {
    let dir = materials_dir();
    let mut count = 0;
    for entry in fs::read_dir(&dir).expect("materials dir") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("tres") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for key in [
            "material_name",
            "behavior_class",
            "density",
            "specific_heat",
            "conductivity",
            "youngs_modulus",
            "yield_pa",
            "ultimate_pa",
            "elongation",
            "failure_mode",
            "thermal_expansion",
            "max_delta_t_k",
            "band_min_k",
            "band_reaction",
            "sav_1_m",
            "packing_ratio",
            "thickness_m",
            "moisture_capacity",
            "resistivity_ohm_m",
            "dielectric_strength_v_m",
            "relative_permittivity",
            "relative_permeability",
            "curie_temperature_k",
            "melt_point_k",
            "char_rate_m_per_min",
        ] {
            assert!(
                text.contains(key),
                "{} missing {key}",
                path.display()
            );
        }
        let (parsed, mat) = parse_helix_material_tres(&text).expect("parse resource");
        assert!(!parsed.bands.is_empty(), "{} has no thermal bands", parsed.name);
        assert!(mat.specific_heat > 0.0);
        count += 1;
    }
    assert!(count >= 14, "expected built-in resources, got {count}");

    let steel = profile(MaterialId::STEEL).expect("steel profile");
    let retention = baked_strength_retention(MaterialId::STEEL, 873.15);
    println!(
        "RESOURCE steel bands={} retention_873={retention:.4} yield_pa={} elongation={} failure={}",
        steel.bands.len(),
        steel.yield_pa,
        steel.elongation,
        steel.failure_mode.name()
    );
    assert!((retention - 0.470).abs() <= 0.005);
    assert_eq!(steel.failure_mode.name(), "bend");
    assert!(material_by_name("pine").is_some());
    assert!(material_by_name("annealed_glass").is_some());
}
