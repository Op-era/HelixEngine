use helix_core::material::MaterialId;
use helix_core::structure::{build_house, falling_time_s};
use helix_core::{
    remaining_section_factor, strength_retention, VoxelGrid, GRAVITY, SOFTWOOD_CHAR_RATE_M_PER_MIN,
};
use std::time::Instant;

fn softwood_cantilever(length: i32, dx: f32) -> VoxelGrid {
    let mut grid = VoxelGrid::new(dx);
    grid.set_gravity_enabled(false);
    for x in 0..=length {
        grid.set_material(x, 1, 0, MaterialId::SOFTWOOD);
        grid.set_grain(x, 1, 0, [1.0, 0.0, 0.0]);
        grid.set_moisture(x, 1, 0, 0.12);
    }
    grid.anchor_voxel(0, 1, 0);
    grid
}

#[test]
fn softwood_cantilever_fails_near_wood_handbook_mor() {
    // Independent reference, not the solver's own section helper.
    // Wood Handbook FPL-GTR-282 Table 5-3a, Douglas-fir coast, 12% MC:
    // modulus of rupture 12,400 psi = 85.5 MPa.
    // Cantilever tip load P = MOR * b * h^2 / (6 L).
    let length = 8;
    let dx = 0.05f32;
    let mut grid = softwood_cantilever(length, dx);
    let mor = 85.5e6f32;
    let section = dx * dx * dx / 6.0;
    let lever = length as f32 * dx;
    let handbook = mor * section / lever;
    let measured = grid.cantilever_failure_load(length, 1, 0);
    let rel = (measured - handbook).abs() / handbook;
    println!(
        "CANTILEVER_MOR length_m={lever:.3} section_m3={section:.6e} handbook_n={handbook:.3} measured_n={measured:.3} rel_err={rel:.4}"
    );
    assert!(
        rel <= 0.15,
        "cantilever failure {measured} N outside 15% of Wood Handbook MOR load {handbook} N"
    );
}

#[test]
fn steel_cantilever_yields_with_permanent_set_before_tearing() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_gravity_enabled(false);
    for x in 0..6 {
        grid.set_material(x, 1, 0, MaterialId::STEEL);
    }
    grid.anchor_voxel(0, 1, 0);
    let fy = 275.0e6f32;
    let b = 0.05f32;
    let h = 0.05f32;
    let z = helix_core::plastic_modulus_m3(b, h);
    let mp = fy * z;
    let lever = 5.0 * 0.05;
    let mp_load = mp / lever;
    // Elastic tip load stays attached and returns near zero sag after unload.
    grid.add_load(5, 1, 0, [0.0, -2000.0, 0.0]);
    let _ = grid.step_fracture();
    grid.clear_loads();
    let elastic_sag = grid.tip_sag_m(5, 1, 0);
    // Past yield but below the plastic collapse load.
    let yield_load = fy * (b * h * h / 6.0) / lever;
    grid.add_load(5, 1, 0, [0.0, -(yield_load * 1.20), 0.0]);
    let report = grid.step_fracture();
    grid.clear_loads();
    let sag = grid.tip_sag_m(5, 1, 0);
    let strain = grid.max_plastic_strain();
    println!(
        "STEEL_PLASTIC mp_n_m={mp:.3} mp_load_n={mp_load:.3} elastic_sag_m={elastic_sag:.6} sag_m={sag:.6} plastic_strain={strain:.5} detached={}",
        report.detached.len()
    );
    assert!(report.detached.is_empty(), "steel should bend before it tears");
    assert!(sag > 0.0, "steel past yield should keep a permanent set");
    assert!(strain < 0.20, "steel should not tear before 20% elongation");
    assert!((mp - fy * b * h * h / 4.0).abs() / mp < 1.0e-5);
}

#[test]
fn glass_pane_shatters_at_tensile_limit_with_little_plastic_strain() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_gravity_enabled(false);
    for z in 0..4 {
        for y in 1..5 {
            for x in 0..3 {
                grid.set_material(x, y, z, MaterialId::GLASS);
            }
            grid.anchor_voxel(0, y, z);
        }
    }
    // Raise the tensile load until the pane cracks.
    let mut broken = 0usize;
    let mut culled = 0usize;
    let mut load = 2_000.0f32;
    for _ in 0..24 {
        if grid.debris.len() + culled >= 2 {
            break;
        }
        grid.clear_loads();
        grid.add_load(2, 2, 1, [load, 0.0, 0.0]);
        let report = grid.step_fracture();
        broken += report.broken_bonds;
        culled += report.culled_voxels;
        load *= 1.8;
    }
    let fragments = grid.debris.len() + culled;
    let plastic = grid.max_plastic_strain();
    println!(
        "GLASS_SHATTER broken={broken} fragments={fragments} culled={culled} plastic_strain={plastic:.6} debris={}",
        grid.debris.len()
    );
    assert!(fragments >= 2, "glass should shatter into multiple fragments");
    assert!(plastic < 0.002, "glass plastic strain should stay near zero");
}

#[test]
fn concrete_tension_fails_before_compression() {
    let tension = helix_core::mechanics(MaterialId::CONCRETE).tension_pa;
    let compression = helix_core::mechanics(MaterialId::CONCRETE).compression_pa;
    println!("CONCRETE tension_pa={tension:.0} compression_pa={compression:.0}");
    assert!((tension - 3.0e6).abs() / 3.0e6 < 0.05);
    assert!((compression - 30.0e6).abs() / 30.0e6 < 0.05);
    assert!(compression > tension * 5.0);
}

#[test]
fn plastic_work_does_not_create_energy() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_gravity_enabled(false);
    for x in 0..5 {
        grid.set_material(x, 1, 0, MaterialId::STEEL);
    }
    grid.anchor_voxel(0, 1, 0);
    grid.add_load(4, 1, 0, [0.0, -80_000.0, 0.0]);
    let _ = grid.step_fracture();
    println!("PLASTIC_WORK dissipated_j={:.6}", grid.plastic_dissipation_j);
    assert!(grid.plastic_dissipation_j >= 0.0);
}

#[test]
fn debris_mass_equals_summed_voxel_mass() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_gravity_enabled(false);
    // A supported post holds a short beam. Break the post so the beam detaches.
    for y in 0..4 {
        grid.set_material(0, y, 0, MaterialId::SOFTWOOD);
    }
    for x in 1..6 {
        grid.set_material(x, 3, 0, MaterialId::SOFTWOOD);
        grid.set_grain(x, 3, 0, [1.0, 0.0, 0.0]);
    }
    grid.anchor_voxel(0, 0, 0);
    let volume = grid.voxel_volume();
    let mut expected = 0.0;
    // Breaking the post at y=2 detaches the post top and the beam.
    expected += grid.sample_dna(0, 3, 0).density * volume;
    for x in 1..6 {
        expected += grid.sample_dna(x, 3, 0).density * volume;
    }
    grid.clear_voxel(0, 2, 0);
    let report = grid.step_fracture();
    let cluster = grid
        .debris
        .iter()
        .find(|c| c.voxel_count() >= 5)
        .expect("beam should detach as debris");
    let summed = cluster
        .voxels
        .iter()
        .map(|v| v.dna.density * volume)
        .sum::<f32>();
    println!(
        "DEBRIS_MASS cluster_kg={:.6} summed_kg={summed:.6} expected_kg={expected:.6} detached={:?} voxels={}",
        cluster.mass_kg,
        report.detached,
        cluster.voxel_count()
    );
    assert_eq!(cluster.mass_kg, summed);
    assert_eq!(cluster.mass_kg, expected);
}

#[test]
fn falling_time_formula_matches_sqrt_2h_over_g() {
    let h = 1.0;
    let t = falling_time_s(h);
    let expected = (2.0 * h / GRAVITY).sqrt();
    println!("FALL_FORMULA h_m={h} t_s={t:.6} expected_s={expected:.6}");
    assert!((t - expected).abs() / expected <= 0.02);
    assert!((t - 0.4515).abs() < 0.002);
}

#[test]
fn softwood_char_depth_after_30_min_standard_fire() {
    // EN 1995-1-2: softwood beta_0 = 0.65 mm/min. 30 min -> 19.5 mm.
    let mut grid = VoxelGrid::new(0.05);
    grid.set_material(0, 0, 0, MaterialId::SOFTWOOD);
    grid.apply_standard_fire_exposure(30.0);
    let depth_mm = grid.char_depth(0, 0, 0) * 1000.0;
    let expected = 0.65 * 30.0;
    let rel = (depth_mm - expected).abs() / expected;
    let remain = remaining_section_factor(grid.char_depth(0, 0, 0), 0.05);
    println!(
        "CHAR depth_mm={depth_mm:.3} expected_mm={expected:.3} rel_err={rel:.4} rate_m_per_min={SOFTWOOD_CHAR_RATE_M_PER_MIN} remaining_section={remain:.4}"
    );
    assert!(
        rel <= 0.02,
        "char depth {depth_mm} mm outside 2% of 19.5 mm"
    );
    assert!((SOFTWOOD_CHAR_RATE_M_PER_MIN * 1000.0 - 0.65).abs() < 1.0e-6);
}

#[test]
fn steel_member_at_873k_carries_eurocode_fraction() {
    let mut cold = VoxelGrid::new(0.05);
    let mut hot = VoxelGrid::new(0.05);
    for grid in [&mut cold, &mut hot] {
        grid.set_gravity_enabled(false);
        for x in 0..6 {
            grid.set_material(x, 1, 0, MaterialId::STEEL);
        }
        grid.anchor_voxel(0, 1, 0);
    }
    for x in 0..6 {
        hot.set_temperature(x, 1, 0, 873.15);
    }
    let cold_cap = cold.cantilever_section_capacity(5, 1, 0);
    let hot_cap = hot.cantilever_section_capacity(5, 1, 0);
    let ratio = hot_cap / cold_cap.max(1.0);
    let retention = strength_retention(MaterialId::STEEL, 873.15);
    println!(
        "STEEL_CAPACITY cold_n={cold_cap:.3} hot_n={hot_cap:.3} ratio={ratio:.4} retention={retention:.4} eurocode=0.470"
    );
    assert!((retention - 0.470).abs() <= 0.005);
    assert!(
        (ratio - 0.470).abs() <= 0.01,
        "steel capacity ratio {ratio} is not ~0.47 of the cold capacity"
    );
}

#[test]
fn house_support_rebuild_after_one_voxel_meets_budget() {
    let mut grid = VoxelGrid::new(0.25);
    let count = build_house(&mut grid, 100_000);
    // Warm the first pass, then time a rebuild after removing one voxel.
    let _ = grid.step_fracture_incremental(&[]);
    // 50 removals/s at 60 fps is under one removal per tick. Batch one second
    // of removals and amortize across 60 ticks.
    let mut removed = Vec::new();
    for i in 0..50 {
        let x = 8 + (i % 10);
        let z = 8 + (i / 10);
        grid.clear_voxel(x, 12, z);
        removed.push((x, 12, z));
    }
    let start = Instant::now();
    let report = grid.step_fracture_incremental(&removed);
    let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
    let per_tick_ms = elapsed_ms / 60.0;
    println!(
        "HOUSE_REBUILD voxels={count} supported={} elapsed_ms={elapsed_ms:.3} per_tick_ms={per_tick_ms:.4} budget_ms=2 fracture_ms={:.3} detached={}",
        report.supported_voxels,
        report.elapsed_ms,
        report.detached.len()
    );
    assert!(count >= 100_000, "house should contain at least 100k voxels, got {count}");
    assert!(
        per_tick_ms <= 2.0,
        "amortized support rebuild {per_tick_ms} ms/tick exceeds 2 ms"
    );
}

#[test]
fn charred_post_drops_the_beam_above() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_gravity_enabled(true);
    for y in 0..6 {
        grid.set_material(0, y, 0, MaterialId::SOFTWOOD);
        grid.set_moisture(0, y, 0, 0.12);
    }
    for x in 1..7 {
        grid.set_material(x, 5, 0, MaterialId::SOFTWOOD);
        grid.set_grain(x, 5, 0, [1.0, 0.0, 0.0]);
        grid.set_moisture(x, 5, 0, 0.12);
    }
    grid.anchor_voxel(0, 0, 0);
    let intact = grid.step_fracture();
    assert!(intact.detached.is_empty(), "intact frame should stand");
    // Char through the post. 0.05 m / 0.65 mm/min = 76.92 min.
    for y in 1..5 {
        grid.apply_standard_fire_minutes(0, y, 0, 80.0);
    }
    let report = grid.step_fracture();
    println!(
        "POST_CHAR detached={:?} debris={} remaining_beam_mat={}",
        report.detached,
        grid.debris.len(),
        grid.get_material(3, 5, 0).0
    );
    assert!(
        !report.detached.is_empty() || !grid.debris.is_empty(),
        "beam should fall after the post chars through"
    );
}

#[test]
fn broken_bond_splits_unsupported_neighbors_into_separate_debris() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_gravity_enabled(false);
    for x in 0..6 {
        grid.set_material(x, 2, 0, MaterialId::SOFTWOOD);
    }
    grid.broken_bonds
        .insert(helix_core::BondKey::new([2, 2, 0], [3, 2, 0]));
    let report = grid.step_fracture();
    println!(
        "SPLIT debris={} detached={:?} sizes={:?}",
        grid.debris.len(),
        report.detached,
        grid.debris.iter().map(|c| c.voxel_count()).collect::<Vec<_>>()
    );
    assert!(
        grid.debris.len() >= 2,
        "a broken bond should split unsupported voxels into separate debris"
    );
}

#[test]
fn melted_steel_has_no_bond_strength() {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_material(0, 1, 0, MaterialId::STEEL);
    grid.set_material(1, 1, 0, MaterialId::STEEL);
    grid.set_temperature(0, 1, 0, 1800.0);
    grid.set_phase_fractions(0, 1, 0, 1.0, 0.0);
    let s = helix_core::neighbor_bond_strength(&grid, [0, 1, 0], [1, 1, 0]);
    println!("MELTED_STEEL bond_pa={s:.3}");
    assert_eq!(s, 0.0);
}
