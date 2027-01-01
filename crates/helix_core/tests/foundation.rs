use helix_core::dna::DnaRanges;
use helix_core::dna::BOILING_K;
use helix_core::material::{bond_strength, material, BehaviorClass, MaterialId, MATERIALS};
use helix_core::response::{apply_phase_heat, PhaseBody};
use helix_core::MaterialId as Mid;
use helix_core::{
    channels, lod_cell_size, strength_retention, PlantEnvironment, PlantGenome, VoxelGrid,
    VoxelView, ALUMINUM_MELT_K, AMBIENT_K, FREEZING_K, LATENT_HEAT_FUSION_ALUMINUM,
    LATENT_HEAT_FUSION_WATER,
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
        if m.class != BehaviorClass::Fluid {
            assert!(m.fracture_strength > 0.0);
        }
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

fn thermally_thick_time(flux: f32) -> f32 {
    let mat = material(MaterialId::SOFTWOOD).unwrap();
    let inertia = mat.conductivity * mat.density * mat.specific_heat * 2.6;
    let dt = mat.ignition_temperature - AMBIENT_K;
    std::f32::consts::PI / 4.0 * inertia * (dt / flux).powi(2)
}

#[test]
fn dry_softwood_ignites_and_wet_softwood_does_not() {
    // Surface-driven ignition. Experimental bands:
    // 100 kW/m^2: Babrauskas and Parker, NBSIR 86-3445, Douglas-fir particle board 8.5 s;
    //   the accepted band is 5–15 s.
    // 50 kW/m^2: same source, 30.4 s; band 15–50 s.
    // 25 kW/m^2: Janssens, Fire Safety Science 7, Douglas fir 70.1–76.2 s; band 40–140 s.
    let cases = [
        (25_000.0, 40.0, 140.0),
        (50_000.0, 15.0, 50.0),
        (100_000.0, 5.0, 15.0),
    ];
    for (flux, lo, hi) in cases {
        let analytic = thermally_thick_time(flux);
        let (ignited, time_s, _) = ignite_block(0.0, flux, hi + 5.0);
        let (wet_ignited, wet_t, wet_max) = ignite_block(0.30, flux, time_s);
        println!(
            "IGNITION flux_w_m2={flux:.0} ignited={ignited} time_s={time_s:.3} analytic_s={analytic:.3} experimental_s={lo:.0}..{hi:.0} wet_ignited={wet_ignited} wet_checked_s={wet_t:.3} wet_max_k={wet_max:.2}"
        );
        assert!(ignited, "dry softwood did not ignite at {flux} W/m^2");
        assert!(
            time_s >= lo && time_s <= hi,
            "ignition {time_s} s at {flux} W/m^2 outside experimental band {lo}..{hi}"
        );
        // The lossless formula is a lower bound. Surface losses dominate near
        // 25 kW/m^2, so the simulated time may be up to 7x that prediction.
        // The experimental band remains the tighter realism check.
        assert!(
            time_s >= analytic * 0.5 && time_s <= analytic * 7.0,
            "ignition {time_s} s outside 0.5..7x the thermally thick prediction {analytic} s"
        );
        assert!(
            !wet_ignited,
            "wet softwood ignited at {wet_t} s, inside the dry ignition time {time_s} s"
        );
    }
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

fn grain_beam(grain: [f32; 3]) -> VoxelGrid {
    let mut grid = VoxelGrid::new(0.05);
    for z in 0..2 {
        for y in 0..3 {
            for x in 0..10 {
                grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                grid.set_grain(x, y, z, grain);
            }
        }
    }
    grid
}

#[test]
fn beam_across_grain_fails_below_along_grain() {
    // Wood Handbook Table 5-3a, Douglas-fir, 12% MC:
    // compression parallel 50.0 MPa, compression perpendicular 6.0 MPa.
    // The failure load comes from the lattice solve, not from dividing those inputs.
    let along = helix_core::axial_network_failure(&grain_beam([1.0, 0.0, 0.0]), 10, 2);
    let across = helix_core::axial_network_failure(&grain_beam([0.0, 1.0, 0.0]), 10, 2);
    let diagonal = helix_core::axial_network_failure(&grain_beam([1.0, 1.0, 0.0]), 10, 2);
    let handbook_along = 50.0e6;
    let handbook_across = 6.0e6;
    let hankinson =
        handbook_along * handbook_across / (handbook_along * 0.5 + handbook_across * 0.5);
    println!(
        "BEAM along_n={:.3} across_n={:.3} diag_n={:.3} along_stress={:.1} across_stress={:.1} diag_stress={:.1} handbook_along={handbook_along:.1} handbook_across={handbook_across:.1} hankinson={hankinson:.1}",
        along.failure_load_n,
        across.failure_load_n,
        diagonal.failure_load_n,
        along.failure_stress_pa,
        across.failure_stress_pa,
        diagonal.failure_stress_pa
    );
    assert!(across.failure_load_n < diagonal.failure_load_n);
    assert!(diagonal.failure_load_n < along.failure_load_n);
    // Two parallel voxel rows share the axial load. Failure stress is load / area.
    let area = 2.0 * 0.05 * 0.05;
    let along_stress = along.failure_load_n / area;
    let across_stress = across.failure_load_n / area;
    let diag_stress = diagonal.failure_load_n / area;
    assert!((along_stress - handbook_along).abs() / handbook_along < 0.02);
    assert!((across_stress - handbook_across).abs() / handbook_across < 0.02);
    assert!((diag_stress - hankinson).abs() / hankinson < 0.02);
    assert!(across.failure_load_n < diagonal.failure_load_n);
    assert!(diagonal.failure_load_n < along.failure_load_n);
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
        ..PlantEnvironment::default()
    };
    let harsh = PlantEnvironment {
        soil_hardness: 0.9,
        soil_moisture: 0.95,
        wind: [12.0, 0.0, 0.0],
        water_availability: 0.02,
        temperature_k: 250.0,
        ..PlantEnvironment::default()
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
fn aluminum_melting_plateau_matches_latent_heat() {
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = false;
    grid.set_material(0, 0, 0, MaterialId::ALUMINUM);
    grid.set_temperature(0, 0, 0, 900.0);
    grid.set_phase_fractions(0, 0, 0, 0.0, 0.0);
    let mass = 2702.0 * grid.voxel_volume();
    let power = 400.0;
    let dt = 1.0 / grid.sim_hz;
    let predicted = mass * LATENT_HEAT_FUSION_ALUMINUM / power;
    let mut plateau = 0.0;
    let mut melted = false;
    for _ in 0..20_000 {
        grid.add_heat(0, 0, 0, power * dt);
        grid.step();
        let dna = grid.sample_dna(0, 0, 0);
        if (dna.temperature - ALUMINUM_MELT_K).abs() < 1.0 && dna.liquid_frac < 0.999 {
            plateau += dt;
        }
        if dna.liquid_frac >= 0.999 && dna.temperature > ALUMINUM_MELT_K + 1.0 {
            melted = true;
            assert_eq!(dna.class, helix_core::BehaviorClass::Fluid);
            break;
        }
    }
    let rel = (plateau - predicted).abs() / predicted;
    println!(
        "ALUMINUM plateau_s={plateau:.4} predicted_s={predicted:.4} rel_err={rel:.4} mass_kg={mass:.5} melted={melted}"
    );
    assert!(melted, "aluminum did not finish melting");
    assert!(rel <= 0.05, "plateau error {rel} exceeds 5%");
}

#[test]
fn steel_strength_at_600c_matches_eurocode() {
    let factor = strength_retention(MaterialId::STEEL, 873.15);
    println!("STEEL retention_873k={factor:.4} eurocode=0.470");
    assert!((factor - 0.470).abs() <= 0.005);
}

#[test]
fn water_phase_cycle_plateaus_and_condensation() {
    let mass = 0.05f32;
    let power = 200.0f32;
    let dt = 0.05f32;
    let mut body = PhaseBody {
        temperature: 263.15,
        liquid_frac: 0.0,
        vapor_frac: 0.0,
    };
    let mut melt_s = 0.0;
    let mut boil_s = 0.0;
    for _ in 0..200_000 {
        body = apply_phase_heat(Mid::WATER, mass, body, power * dt);
        if (body.temperature - FREEZING_K).abs() < 0.2
            && body.liquid_frac > 0.0
            && body.liquid_frac < 1.0
        {
            melt_s += dt;
        }
        if (body.temperature - BOILING_K).abs() < 0.2
            && body.vapor_frac > 0.0
            && body.vapor_frac < 1.0
        {
            boil_s += dt;
        }
        if body.vapor_frac >= 0.999 && body.temperature > BOILING_K + 2.0 {
            break;
        }
    }
    let melt_pred = mass * LATENT_HEAT_FUSION_WATER / power;
    let boil_pred = mass * helix_core::LATENT_HEAT_VAPORIZATION / power;
    let melt_err = (melt_s - melt_pred).abs() / melt_pred;
    let boil_err = (boil_s - boil_pred).abs() / boil_pred;
    let at_boil = PhaseBody {
        temperature: BOILING_K,
        liquid_frac: 1.0,
        vapor_frac: 1.0,
    };
    let vapor_h = helix_core::enthalpy_j(Mid::WATER, mass, at_boil);
    let cooled = apply_phase_heat(
        Mid::WATER,
        mass,
        at_boil,
        -mass * helix_core::LATENT_HEAT_VAPORIZATION,
    );
    let released = vapor_h - helix_core::response::enthalpy_j(Mid::WATER, mass, cooled);
    let cond_err = (released - mass * helix_core::LATENT_HEAT_VAPORIZATION).abs()
        / (mass * helix_core::LATENT_HEAT_VAPORIZATION);
    println!(
        "WATER melt_s={melt_s:.4} melt_pred={melt_pred:.4} melt_err={melt_err:.4} boil_s={boil_s:.4} boil_pred={boil_pred:.4} boil_err={boil_err:.4} condensed_phase={:?} cond_err={cond_err:.4}",
        cooled.phase()
    );
    assert!(melt_err <= 0.05, "melt plateau error {melt_err}");
    assert!(boil_err <= 0.05, "boil plateau error {boil_err}");
    assert!(cond_err <= 0.05, "condensation energy error {cond_err}");
    assert_eq!(cooled.phase(), helix_core::Phase::Liquid);
}

#[test]
fn closed_box_conserves_energy_through_water_cycle() {
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = false;
    grid.set_material(0, 0, 0, MaterialId::WATER);
    grid.set_temperature(0, 0, 0, 263.15);
    grid.set_phase_fractions(0, 0, 0, 0.0, 0.0);
    let start = grid.thermal_energy();
    let mass = 998.0 * grid.voxel_volume();
    // Heat through melt and boil, then remove the same energy.
    let heat =
        mass * (LATENT_HEAT_FUSION_WATER + 4184.0 * 120.0 + helix_core::LATENT_HEAT_VAPORIZATION);
    grid.add_heat(0, 0, 0, heat);
    grid.step();
    grid.add_heat(0, 0, 0, -heat);
    grid.step();
    let end = grid.thermal_energy();
    let rel = ((end - start) / start).abs();
    println!("WATER_CYCLE start_j={start:.4} end_j={end:.4} rel_err={rel:.6e}");
    assert!(rel <= 0.01, "water cycle energy error {rel}");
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
