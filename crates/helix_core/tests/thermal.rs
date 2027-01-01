use helix_core::material::MaterialId;
use helix_core::{load_helix_material_tres, VoxelGrid};
use std::fs;
use std::path::PathBuf;

fn pane(id: MaterialId) -> VoxelGrid {
    let mut grid = VoxelGrid::new(0.05);
    for z in 0..3 {
        for y in 1..4 {
            for x in 0..3 {
                grid.set_material(x, y, z, id);
            }
        }
    }
    grid
}

#[test]
fn free_steel_bar_expands_by_alpha_l_dt() {
    let mut grid = VoxelGrid::new(0.10);
    for x in 0..10 {
        grid.set_material(x, 1, 0, MaterialId::STEEL);
        grid.set_reference_temperature(x, 1, 0, 293.15);
        grid.set_temperature(x, 1, 0, 793.15);
    }
    let length = grid.free_bar_length_m(10, 1, 0);
    let expected = 1.0 * (1.0 + 12.0e-6 * 500.0);
    let rel = (length - expected).abs() / expected;
    println!("FREE_BAR length_m={length:.8} expected_m={expected:.8} rel_err={rel:.6}");
    assert!(rel <= 0.02);
}

#[test]
fn restrained_steel_bar_matches_e_alpha_dt_until_yield() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_material(0, 1, 0, MaterialId::STEEL);
    grid.set_reference_temperature(0, 1, 0, 293.15);
    grid.set_temperature(0, 1, 0, 343.15);
    let elastic = grid.restrained_bar_stress_pa(0, 1, 0);
    let expected = 210.0e9 * 12.0e-6 * 50.0;
    let rel = (elastic - expected).abs() / expected;
    grid.set_temperature(0, 1, 0, 493.15);
    let yielded = grid.restrained_bar_stress_pa(0, 1, 0);
    println!(
        "RESTRAINED elastic_pa={elastic:.1} expected_pa={expected:.1} rel_err={rel:.5} yielded_pa={yielded:.1}"
    );
    assert!(rel <= 0.02);
    assert!((yielded - 275.0e6).abs() / 275.0e6 < 0.02);
}

#[test]
fn annealed_glass_cracks_on_fast_gradient_but_not_slow_uniform_heat() {
    let mut fast = pane(MaterialId::GLASS);
    fast.heat_pane_one_side(343.15, 293.15, 0, 2);
    fast.step_thermal_mechanics(0.05);
    let fast_delta = fast.max_neighbor_delta_k(1, 2, 1);
    let fast_broken = !fast.broken_bonds.is_empty();

    let mut slow = pane(MaterialId::GLASS);
    for z in 0..3 {
        for y in 1..4 {
            for x in 0..3 {
                slow.set_temperature(x, y, z, 343.15);
            }
        }
    }
    slow.step_thermal_mechanics(0.05);
    let slow_delta = slow.max_neighbor_delta_k(1, 2, 1);
    println!(
        "GLASS_SHOCK fast_delta_k={fast_delta:.2} fast_cracked={fast_broken} slow_delta_k={slow_delta:.2} slow_cracked={}",
        !slow.broken_bonds.is_empty()
    );
    assert!(fast_delta >= 40.0 && fast_delta <= 60.0);
    assert!(fast_broken, "fast gradient should crack annealed glass");
    assert!(slow.broken_bonds.is_empty(), "slow uniform heat should not crack glass");
}

#[test]
fn tempered_glass_resource_survives_quench_that_cracks_annealed_glass() {
    let text = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../addons/helix_engine/materials/tempered_glass.tres"),
    )
    .unwrap();
    let tempered = load_helix_material_tres(&text).expect("tempered glass resource");

    let mut annealed = pane(MaterialId::GLASS);
    let mut tough = pane(tempered);
    for grid in [&mut annealed, &mut tough] {
        for z in 0..3 {
            for y in 1..4 {
                for x in 0..3 {
                    grid.set_temperature(x, y, z, 373.15);
                }
            }
        }
        grid.quench_glass_with_water(293.15);
        // Restore a hot core so the surface-to-core difference is the quench gradient.
        grid.set_temperature(1, 2, 1, 373.15);
        grid.step_thermal_mechanics(0.05);
    }
    let delta = annealed.max_neighbor_delta_k(1, 2, 1);
    println!(
        "QUENCH delta_k={delta:.2} annealed_cracked={} tempered_cracked={} tempered_limit_k={}",
        !annealed.broken_bonds.is_empty(),
        !tough.broken_bonds.is_empty(),
        helix_core::catalog::rate_limits(tempered).max_delta_t_k
    );
    assert!(!annealed.broken_bonds.is_empty());
    assert!(tough.broken_bonds.is_empty());
    assert!((helix_core::catalog::rate_limits(tempered).max_delta_t_k - 200.0).abs() < 0.1);
}

#[test]
fn glass_above_softening_point_sags() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_material(0, 2, 0, MaterialId::GLASS);
    grid.set_temperature(0, 2, 0, 1000.0);
    grid.step_thermal_mechanics(1.0);
    let sag = grid.tip_sag_m(0, 2, 0);
    println!("GLASS_SAG sag_m={sag:.5} softening_k={}", helix_core::GLASS_SOFTENING_K);
    assert!(sag > 0.0);
}
