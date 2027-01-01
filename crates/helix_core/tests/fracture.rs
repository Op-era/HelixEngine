use helix_core::material::MaterialId;
use helix_core::structure::{build_house, falling_time_s, HOUSE_REBUILD_BUDGET_MS};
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
fn softwood_cantilever_fails_at_section_dna_load() {
    // Rectangular section: S = b h^2 / 6. Failure tip load P = sigma * S / L.
    // Length is centre-to-centre, L = n * dx. Tolerance 8% covers the discrete
    // load search and the combined axial/bending approximation.
    let length = 8;
    let dx = 0.05;
    let mut grid = softwood_cantilever(length, dx);
    let predicted = grid.cantilever_section_capacity(length, 1, 0);
    let measured = grid.cantilever_failure_load(length, 1, 0);
    let rel = (measured - predicted).abs() / predicted.max(1.0);
    let dna = grid.sample_dna(1, 1, 0);
    println!(
        "CANTILEVER length_vox={length} dx_m={dx} dna_strength={:.3} predicted_n={predicted:.3} measured_n={measured:.3} rel_err={rel:.4} moisture={:.3}",
        helix_core::neighbor_bond_strength(&grid, [0, 1, 0], [1, 1, 0]),
        dna.moisture
    );
    assert!(predicted > 100.0, "section capacity should be a structural load");
    assert!(
        rel <= 0.08,
        "cantilever failure {measured} N outside 8% of section prediction {predicted} N"
    );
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
    let _ = grid.step_fracture();
    grid.clear_voxel(10, 10, 0);
    let start = Instant::now();
    let report = grid.step_fracture();
    let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
    println!(
        "HOUSE_REBUILD voxels={count} supported={} elapsed_ms={elapsed_ms:.3} budget_ms={HOUSE_REBUILD_BUDGET_MS} fracture_ms={:.3} detached={}",
        report.supported_voxels,
        report.elapsed_ms,
        report.detached.len()
    );
    assert!(count >= 100_000, "house should contain at least 100k voxels, got {count}");
    assert!(
        elapsed_ms <= HOUSE_REBUILD_BUDGET_MS,
        "support/fracture rebuild took {elapsed_ms} ms, budget {HOUSE_REBUILD_BUDGET_MS} ms"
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
