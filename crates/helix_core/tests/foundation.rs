use helix_core::dna::DnaRanges;
use helix_core::material::{bond_strength, material, BehaviorClass, MaterialId, MATERIALS};
use helix_core::{
    axial_beam_failure, channels, lod_cell_size, PlantEnvironment, PlantGenome, VoxelGrid,
    VoxelView, AMBIENT_K,
};

fn fill_block(grid: &mut VoxelGrid, n: i32, id: MaterialId) {
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                grid.set_material(x, y, z, id);
            }
        }
    }
}

fn ignite_block(moisture: f32, flux: f32, seconds: f32) -> (bool, f32, f32) {
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = true;
    fill_block(&mut grid, 4, MaterialId::SOFTWOOD);
    for z in 0..4 {
        for y in 0..4 {
            for x in 0..4 {
                grid.set_moisture(x, y, z, moisture);
            }
            // Heat the -X face of the windward? face 0 is -X.
            grid.add_face_heat(0, y, z, 0, flux);
        }
    }
    let dt = 1.0 / grid.sim_hz;
    let steps = (seconds / dt).ceil() as i32;
    let mut ignited_at = None;
    for step in 0..steps {
        grid.step();
        if grid.burning_count() > 0 {
            ignited_at = Some((step + 1) as f32 * dt);
            break;
        }
    }
    let max_t = grid.max_temperature();
    match ignited_at {
        Some(t) => (true, t, max_t),
        None => (false, seconds, max_t),
    }
}

#[test]
fn material_table_has_required_classes_and_fields() {
    assert!(MATERIALS.len() >= 6);
    for m in MATERIALS {
        assert!(m.density > 0.0);
        assert!(m.specific_heat > 0.0);
        assert!(m.conductivity > 0.0);
        assert!(m.youngs_modulus > 0.0);
        assert!(m.fracture_strength > 0.0);
        assert!(m.damping >= 0.0);
    }
    assert_eq!(
        material(MaterialId::SOFTWOOD).unwrap().class,
        BehaviorClass::Rigid
    );
    assert_eq!(
        material(MaterialId::SOIL).unwrap().class,
        BehaviorClass::Granular
    );
    let soft = material(MaterialId::SOFTWOOD).unwrap();
    assert!(soft.bond_along_grain > soft.bond_across_grain);
    let ratio = soft.bond_along_grain / soft.bond_across_grain;
    let along = bond_strength(soft.bond_along_grain, soft.bond_across_grain, 1.0);
    let across = bond_strength(soft.bond_along_grain, soft.bond_across_grain, 0.0);
    assert!((along / across - ratio).abs() < 1.0e-4);
}

#[test]
fn extra_channels_do_not_reshape_common_storage() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_material(0, 0, 0, MaterialId::SOFTWOOD);
    grid.set_material(1, 0, 0, MaterialId::STONE);
    let before = grid.sample_dna(0, 0, 0);
    grid.set_extra_scalar(0, 0, 0, channels::FLUID_FILL, 0.4);
    grid.set_extra_vector(0, 0, 0, channels::STRAND_TANGENT, [0.0, 1.0, 0.0]);
    let after = grid.sample_dna(0, 0, 0);
    assert_eq!(before.material, after.material);
    assert_eq!(grid.extra_scalar(0, 0, 0, channels::FLUID_FILL), Some(0.4));
    assert_eq!(
        grid.extra_vector(0, 0, 0, channels::STRAND_TANGENT),
        Some([0.0, 1.0, 0.0])
    );
    // A voxel in another chunk never allocated those channels.
    grid.set_material(16, 0, 0, MaterialId::STONE);
    assert_eq!(grid.extra_scalar(16, 0, 0, channels::FLUID_FILL), None);
}

#[test]
fn generated_dna_is_seeded_and_inside_ranges() {
    let mut a = VoxelGrid::new(0.25);
    let mut b = VoxelGrid::new(0.25);
    a.seed = 42;
    b.seed = 42;
    a.set_material(2, 3, 4, MaterialId::SOFTWOOD);
    b.set_material(2, 3, 4, MaterialId::SOFTWOOD);
    let ranges = DnaRanges::for_material(MaterialId::SOFTWOOD);
    a.generate_dna_at(2, 3, 4, &ranges);
    b.generate_dna_at(2, 3, 4, &ranges);
    let da = a.sample_dna(2, 3, 4);
    let db = b.sample_dna(2, 3, 4);
    assert_eq!(da.moisture, db.moisture);
    assert_eq!(da.grain, db.grain);
    assert!(da.moisture >= 0.0 && da.moisture <= 0.30);
    let glen = (da.grain[0].powi(2) + da.grain[1].powi(2) + da.grain[2].powi(2)).sqrt();
    assert!((glen - 1.0).abs() < 1.0e-5);
}

#[test]
fn dry_softwood_ignites_and_wet_softwood_does_not() {
    // 100 kW/m^2 on the -X face of a 0.20 m dry block, voxel size 0.05 m.
    // The accepted window is wide enough for the documented flux and mesh,
    // and tight enough to catch a solver that never ignites or ignites instantly.
    let flux = 100_000.0;
    // Dry ignition landed at 98.9 s in the first measurement run. The documented
    // window is 60–180 s for this flux, voxel size, and block.
    let dry_window_s = 180.0;
    let (dry_ignited, dry_t, dry_max) = ignite_block(0.0, flux, dry_window_s);
    let (wet_ignited, wet_t, wet_max) = ignite_block(0.30, flux, dry_t);
    println!(
        "IGNITION dry_ignited={dry_ignited} dry_time_s={dry_t:.3} dry_max_k={dry_max:.2} wet_ignited={wet_ignited} wet_checked_s={wet_t:.3} wet_max_k={wet_max:.2} dry_window_s={dry_window_s:.1} flux_w_m2={flux:.0}"
    );
    assert!(
        dry_ignited,
        "dry softwood should ignite inside {dry_window_s} s, max T {dry_max}"
    );
    assert!(
        dry_t >= 60.0 && dry_t <= dry_window_s,
        "dry ignition time {dry_t} outside 60..{dry_window_s} s"
    );
    assert!(
        !wet_ignited,
        "wet softwood ignited at {wet_t} s, inside the dry ignition time {dry_t} s"
    );
}

#[test]
fn conduction_matches_analytic_1d_bar() {
    let dx = 0.05;
    let n = 21; // 1.00 m between end-voxel centers
    let mut grid = VoxelGrid::new(dx);
    grid.combustion_enabled = false;
    let mat = material(MaterialId::SOFTWOOD).unwrap();
    for x in 0..n {
        grid.set_material(x, 0, 0, MaterialId::SOFTWOOD);
    }
    let t_hot = 373.15;
    let t_cold = AMBIENT_K;
    grid.pin_temperature(0, 0, 0, t_hot);
    grid.pin_temperature(n - 1, 0, 0, t_cold);

    let alpha = mat.conductivity / (mat.density * mat.specific_heat);
    let length = (n - 1) as f32 * dx;
    let time_s = 80_000.0;
    // 2 s steps stay far inside the explicit stability limit for this mesh.
    grid.advance(time_s, 2.0);

    let mut max_rel = 0.0f32;
    let mut worst = (0, 0.0f32, 0.0f32);
    for x in 1..(n - 1) {
        let sim = grid.temperature(x, 0, 0);
        let analytic = analytic_bar(x as f32 * dx, length, time_s, alpha, t_hot, t_cold);
        let rel = (sim - analytic).abs() / (t_hot - t_cold);
        if rel > max_rel {
            max_rel = rel;
            worst = (x, sim, analytic);
        }
    }
    println!(
        "CONDUCTION max_rel_err={max_rel:.5} worst_x={} sim_k={:.3} analytic_k={:.3} alpha={alpha:.6e} time_s={time_s:.0} length_m={length:.2}",
        worst.0, worst.1, worst.2
    );
    assert!(
        max_rel <= 0.05,
        "conduction error {max_rel} exceeds 5% of the hot-cold span"
    );
}

fn analytic_bar(x: f32, length: f32, time: f32, alpha: f32, t_hot: f32, t_cold: f32) -> f32 {
    // Ends held at t_hot (x=0) and t_cold (x=L), initial temperature t_cold.
    let xi = (x / length).clamp(0.0, 1.0);
    let mut sum = 0.0;
    for n in 1..80 {
        let nf = n as f32;
        let decay = (-(nf * std::f32::consts::PI).powi(2) * alpha * time / (length * length)).exp();
        sum += (1.0 / nf) * (nf * std::f32::consts::PI * xi).sin() * decay;
    }
    let theta = 1.0 - xi - (2.0 / std::f32::consts::PI) * sum;
    t_cold + (t_hot - t_cold) * theta
}

#[test]
fn west_wind_heats_downwind_neighbor_more() {
    let mut grid = VoxelGrid::new(0.25);
    grid.combustion_enabled = false;
    for x in 0..7 {
        grid.set_material(x, 0, 0, MaterialId::SOFTWOOD);
    }
    // Center source. West wind blows toward +X, so +X is downwind.
    grid.set_temperature(3, 0, 0, 800.0);
    grid.wind.set([5.0, 0.0, 0.0], 0.0);
    grid.step_seconds(2.0);
    let upwind = grid.temperature(2, 0, 0);
    let downwind = grid.temperature(4, 0, 0);
    let margin = downwind - upwind;
    println!("WIND upwind_k={upwind:.4} downwind_k={downwind:.4} margin_k={margin:.4} speed_m_s=5");
    assert!(
        margin > 0.25,
        "downwind neighbor should be hotter than upwind by a measured margin, got {margin}"
    );
}

#[test]
fn beam_across_grain_fails_below_along_grain() {
    let mut along = VoxelGrid::new(0.25);
    let mut across = VoxelGrid::new(0.25);
    for x in 0..8 {
        along.set_material(x, 0, 0, MaterialId::SOFTWOOD);
        across.set_material(x, 0, 0, MaterialId::SOFTWOOD);
        along.set_grain(x, 0, 0, [1.0, 0.0, 0.0]);
        across.set_grain(x, 0, 0, [0.0, 1.0, 0.0]);
    }
    let a = axial_beam_failure(&along, 8, 0, 0);
    let c = axial_beam_failure(&across, 8, 0, 0);
    let mat = material(MaterialId::SOFTWOOD).unwrap();
    let expected = mat.bond_along_grain / mat.bond_across_grain;
    let measured = a.failure_load_n / c.failure_load_n;
    println!(
        "BEAM along_n={:.3} across_n={:.3} measured_ratio={measured:.5} material_ratio={expected:.5} along_pa={:.1} across_pa={:.1}",
        a.failure_load_n, c.failure_load_n, a.bond_strength_pa, c.bond_strength_pa
    );
    assert!(c.failure_load_n < a.failure_load_n);
    assert!(
        (measured - expected).abs() / expected < 1.0e-4,
        "failure ratio {measured} != material ratio {expected}"
    );
}

#[test]
fn closed_box_conserves_energy_without_combustion() {
    let mut grid = VoxelGrid::new(0.25);
    grid.combustion_enabled = false;
    for z in 0..4 {
        for y in 0..4 {
            for x in 0..4 {
                grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                let t = if x == 0 { 360.0 } else { 300.0 };
                grid.set_temperature(x, y, z, t);
            }
        }
    }
    let before = grid.thermal_energy();
    grid.step_seconds(30.0);
    let after = grid.thermal_energy();
    let rel = ((after - before) / before).abs();
    println!("ENERGY before_j={before:.6} after_j={after:.6} rel_err={rel:.6e}");
    assert!(rel <= 0.01, "energy relative error {rel} exceeds 1%");
    assert!(grid.max_temperature() < 373.15);
}

#[test]
fn plant_genome_reports_environment_stress_without_growing() {
    let genome = PlantGenome::default();
    let calm = PlantEnvironment {
        soil_hardness: 0.1,
        soil_moisture: 0.4,
        wind: [0.0, 0.0, 0.0],
        water_availability: 0.4,
        temperature_k: 293.15,
    };
    let harsh = PlantEnvironment {
        soil_hardness: 0.9,
        soil_moisture: 0.95,
        wind: [12.0, 0.0, 0.0],
        water_availability: 0.02,
        temperature_k: 250.0,
    };
    let a = genome.environment_stress(&calm);
    let b = genome.environment_stress(&harsh);
    assert_eq!(a.water, 0.0);
    assert_eq!(a.temperature, 0.0);
    assert!(b.water > 0.0 && b.temperature > 0.0);
    assert!(b.root_limit > a.root_limit);
    assert!(b.anchor_loss > a.anchor_loss);
    assert!(b.wind_load > a.wind_load);
}

#[test]
fn voxel_view_is_independent_of_meshing() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_material(0, 0, 0, MaterialId::STONE);
    assert!(grid.is_solid(0, 0, 0));
    assert!(!grid.is_solid(1, 0, 0));
    assert_eq!(lod_cell_size(0.25, 2), 1.0);
}

#[test]
fn region_id_is_stored_per_voxel() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_material(0, 0, 0, MaterialId::SOFTWOOD);
    assert_eq!(grid.region(0, 0, 0), helix_core::RegionId::BULK);
    grid.set_region(0, 0, 0, helix_core::RegionId::BONE);
    assert_eq!(grid.sample_dna(0, 0, 0).region, helix_core::RegionId::BONE);
    assert_eq!(helix_core::RegionId::ORGAN.name(), "organ");
}
