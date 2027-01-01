use helix_core::catalog::profile;
use helix_core::material::{material_by_name, MaterialId};

#[test]
fn electrical_and_magnetic_fields_load_from_resources() {
    let copper = material_by_name("copper").expect("copper resource");
    let pvc = material_by_name("pvc").expect("pvc resource");
    let air = material_by_name("air").expect("air resource");
    let steel = profile(MaterialId::STEEL).expect("steel");
    let cu = profile(copper.id).expect("copper profile");
    let ins = profile(pvc.id).expect("pvc profile");
    let gas = profile(air.id).expect("air profile");

    println!(
        "ELECTRICAL copper_rho={:.4e} alpha={:.5} pvc_rho={:.3e} pvc_dielectric={:.3e} air_dielectric={:.3e} steel_curie={:.1} steel_mu={:.1}",
        cu.resistivity_ohm_m,
        cu.resistivity_temp_coeff_per_k,
        ins.resistivity_ohm_m,
        ins.dielectric_strength_v_m,
        gas.dielectric_strength_v_m,
        steel.curie_temperature_k,
        steel.relative_permeability
    );

    // CRC Handbook / IACS annealed copper at 293 K.
    assert!((cu.resistivity_ohm_m - 1.724e-8).abs() / 1.724e-8 < 0.01);
    assert!((cu.resistivity_temp_coeff_per_k - 0.00393).abs() < 0.00005);
    // PVC wire insulation, typical handbook band.
    assert!(ins.resistivity_ohm_m >= 1.0e11 && ins.resistivity_ohm_m <= 1.0e13);
    assert!(ins.dielectric_strength_v_m >= 20.0e6 && ins.dielectric_strength_v_m <= 30.0e6);
    assert!(ins.relative_permittivity >= 3.0 && ins.relative_permittivity <= 3.4);
    // Dry air breakdown field about 3 MV/m.
    assert!((gas.dielectric_strength_v_m - 3.0e6).abs() / 3.0e6 < 0.05);
    assert!(steel.ferromagnetic);
    assert!((steel.curie_temperature_k - 1043.0).abs() < 1.0);
}
