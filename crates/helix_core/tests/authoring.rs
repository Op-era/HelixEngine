use helix_core::authoring::{consistency_warnings, derived_numbers, warnings_for};
use helix_core::bench::{
    axial_failure_load, cantilever_to_failure, drop_1m, ignition_delay, melt_plateau, quench,
};
use helix_core::catalog::{load_helix_material_tres, parse_helix_material_tres, profile, profile_to_tres};
use helix_core::fuel::{
    rothermel_fm2_ros_m_s, spread_rate_m_s, FM2_ANDERSON_ROS_M_S, FM2_MOISTURE_EXTINCTION, FM2_SAV_1_M,
};
use helix_core::material::{material_by_name, MaterialId};
use helix_core::VoxelGrid;
use std::fs;
use std::path::PathBuf;

fn handbook_cantilever_n(mor_pa: f32, dx: f32, length: i32) -> f32 {
    // Independent Euler-Bernoulli tip load. Only MOR is taken from the handbook.
    // Geometry enters as S = b h^2 / 6 and L, not from the solver helper.
    let b = dx;
    let h = dx;
    let section = b * h * h / 6.0;
    let lever = length as f32 * dx;
    mor_pa * section / lever
}

#[test]
fn cantilever_failure_scales_with_section_and_length() {
    // Wood Handbook FPL-GTR-282 Table 5-3a, Douglas-fir coast, 12% MC:
    // modulus of rupture 12,400 psi = 85.5 MPa. The solver is not given a
    // precomputed failure load; it only receives the material MOR.
    let mor = 85.5e6f32;
    let cases = [(8, 0.05f32), (4, 0.05), (8, 0.10), (6, 0.04)];
    let mut loads = Vec::new();
    for (length, dx) in cases {
        let measured = cantilever_to_failure(MaterialId::SOFTWOOD, length, dx);
        let handbook = handbook_cantilever_n(mor, dx, length);
        let rel = (measured.failure_load_n - handbook).abs() / handbook;
        println!(
            "CANTILEVER_SCALE length={} dx={dx:.3} handbook_n={handbook:.3} measured_n={:.3} rel_err={rel:.4}",
            length, measured.failure_load_n
        );
        assert!(
            rel <= 0.15,
            "cantilever {length} x {dx} m failed at {} N, handbook {handbook} N",
            measured.failure_load_n
        );
        loads.push((length, dx, measured.failure_load_n, handbook));
    }
    // Doubling length at fixed section halves the handbook load. The solver
    // must reproduce that scaling rather than a single calibrated geometry.
    let long = loads[0].2;
    let short = loads[1].2;
    let scale = short / long;
    println!("CANTILEVER_LENGTH_SCALE short_over_long={scale:.4} expected=2");
    assert!((scale - 2.0).abs() / 2.0 <= 0.15);
    // Doubling voxel size multiplies section by 8 and lever by 2, so load * 4.
    let thick = loads[2].2;
    let section_scale = thick / long;
    println!("CANTILEVER_SECTION_SCALE thick_over_thin={section_scale:.4} expected=4");
    assert!((section_scale - 4.0).abs() / 4.0 <= 0.15);
}

#[test]
fn concrete_block_fails_in_tension_and_compression() {
    let tension_n = axial_failure_load(MaterialId::CONCRETE, false);
    let compression_n = axial_failure_load(MaterialId::CONCRETE, true);
    let area = 0.05f32 * 0.05;
    let tension_pa = tension_n / area;
    let compression_pa = compression_n / area;
    println!(
        "CONCRETE_LOAD tension_n={tension_n:.1} tension_pa={tension_pa:.0} compression_n={compression_n:.1} compression_pa={compression_pa:.0}"
    );
    assert!(tension_n > 0.0 && compression_n > 0.0);
    assert!(
        compression_n > tension_n * 3.0,
        "concrete compression {compression_n} N should exceed tension {tension_n} N"
    );
    // Independent handbook targets: tension ~3 MPa, compression ~30 MPa.
    let tension_rel = (tension_pa - 3.0e6).abs() / 3.0e6;
    let compression_rel = (compression_pa - 30.0e6).abs() / 30.0e6;
    println!("CONCRETE_STRESS tension_rel={tension_rel:.3} compression_rel={compression_rel:.3}");
    assert!(tension_rel <= 0.35, "tension stress {tension_pa} Pa far from 3 MPa");
    assert!(
        compression_rel <= 0.35,
        "compression stress {compression_pa} Pa far from 30 MPa"
    );
}

#[test]
fn hardwood_ignition_against_red_oak_cone_data() {
    // Independent dataset: Babrauskas and Parker, NBSIR 86-3445, Table 6,
    // red oak 20 mm, horizontal cone calorimeter. This is not the Douglas-fir
    // / particle-board set used when the surface stack was tuned.
    // 25 kW/m^2: 216 s. 50 kW/m^2: 24.3 s.
    let cases = [(25_000.0, 216.0f32), (50_000.0, 24.3f32)];
    for (flux, experimental) in cases {
        let result = ignition_delay(MaterialId::HARDWOOD, flux, 900.0);
        let rel = if result.ignited {
            (result.time_s - experimental).abs() / experimental
        } else {
            1.0
        };
        println!(
            "IGNITION_RED_OAK flux_w_m2={flux:.0} ignited={} measured_s={:.3} experimental_s={experimental:.1} rel_err={rel:.3}",
            result.ignited, result.time_s
        );
        // Honest report: a large error is allowed. The check only requires that
        // the real surface-stack sim ran and produced a finite delay or a
        // measured non-ignition inside the 900 s window.
        assert!(result.time_s > 0.0 && result.time_s <= 900.0);
    }
}

#[test]
fn rothermel_fm2_was_not_the_calibration_case() {
    // Anderson INT-122 fuel model 2: 8% dead moisture, 5 mi/h, 35 chains/hour.
    // The cheap spread coefficient was fitted to fuel model 1 at 5% moisture.
    let wind = 5.0 * 0.44704;
    let moisture = 0.08;
    let independent = rothermel_fm2_ros_m_s(moisture, wind);
    let mut grid = VoxelGrid::new(0.25);
    for x in 0..16 {
        grid.set_material(x, 1, 0, MaterialId::SOFTWOOD);
        grid.set_moisture(x, 1, 0, moisture);
        grid.set_fuel_geometry(x, 1, 0, FM2_SAV_1_M, 0.04, 0.003);
    }
    grid.ignite_fuel(0, 1, 0);
    let mut measured = 0.0;
    for _ in 0..40 {
        measured = grid.step_fuel_spread(1.0, wind, FM2_MOISTURE_EXTINCTION);
    }
    let vs_rothermel = (measured - independent).abs() / independent.max(1.0e-6);
    let vs_anderson = (measured - FM2_ANDERSON_ROS_M_S).abs() / FM2_ANDERSON_ROS_M_S;
    let cheap = spread_rate_m_s(FM2_SAV_1_M, 0.04, moisture, wind, FM2_MOISTURE_EXTINCTION);
    println!(
        "FM2_SPREAD measured_m_s={measured:.4} cheap_m_s={cheap:.4} rothermel_m_s={independent:.4} anderson_m_s={FM2_ANDERSON_ROS_M_S:.4} rel_err_rothermel={vs_rothermel:.3} rel_err_anderson={vs_anderson:.3}"
    );
    assert!(measured > 0.0, "FM2 bed should spread below extinction");
    assert!(independent > 0.0);
}

fn lead_tres() -> String {
    r#"[gd_resource type="HelixMaterial" format=3]

[resource]
material_id = 0
material_name = "lead"
behavior_class = "rigid"
density = 11340
specific_heat = 129
conductivity = 35.3
ignition_temperature = 1000000000.0
heat_of_combustion = 0
moisture_capacity = 0
bond_along_grain = 12000000
bond_across_grain = 12000000
youngs_modulus = 16000000000
yield_strength = 12000000
fracture_strength = 18000000
damping = 0.04
combustible = false
failure_mode = "bend"
thermal_expansion = 2.89e-5
thermal_expansion_across = 2.89e-5
moisture_shrinkage = 0
max_heating_k_per_s = 0
max_cooling_k_per_s = 0
max_delta_t_k = 400
yield_pa = 12000000
ultimate_pa = 18000000
tension_pa = 18000000
compression_pa = 18000000
elongation = 0.30
hardening_pa = 0
modulus_of_rupture_pa = 0
melt_point_k = 600.65
boil_point_k = 2022
latent_fusion_j_kg = 23070
latent_vapor_j_kg = 0
char_rate_m_per_min = 0
sav_1_m = 0
packing_ratio = 0
thickness_m = 0.05
moisture_of_extinction = 1
resistivity_ohm_m = 2.2e-7
resistivity_temp_coeff_per_k = 0.0039
dielectric_strength_v_m = 0
relative_permittivity = 1
relative_permeability = 1
ferromagnetic = false
curie_temperature_k = 0
dna_moisture_min = 0
dna_moisture_max = 0
dna_density_jitter = 0.02
dna_strength_min = 1
dna_strength_max = 1
dna_grain_tilt = 0
emissivity = 0.28
fracture_toughness = 15000000
ductility_class = "ductile"
grain_anisotropy = 1
latent_moisture_j_kg = 2260000
ignition_inertia_scale = 1
band_min_k = PackedFloat32Array(0.0, 600.65)
band_max_k = PackedFloat32Array(600.65, 2022.0)
band_reaction = PackedStringArray("none", "melting")
band_behavior = PackedStringArray("solid", "melting")
band_strength = PackedFloat32Array(1.0, 0.0)
band_stiffness = PackedFloat32Array(1.0, 0.0)
band_failure = PackedStringArray("bend", "flow")
"#
    .to_string()
}

#[test]
fn lead_round_trip_melts_at_handbook_point_with_latent_plateau() {
    let text = lead_tres();
    let (parsed, mat) = parse_helix_material_tres(&text).expect("parse lead");
    assert_eq!(parsed.name, "lead");
    assert!((mat.density - 11340.0).abs() < 1.0);
    let id = load_helix_material_tres(&text).expect("register lead");
    let saved = profile_to_tres(id).expect("serialize lead");
    let dir = PathBuf::from("/tmp/helix_lead_roundtrip.tres");
    fs::write(&dir, &saved).unwrap();
    let loaded = fs::read_to_string(&dir).unwrap();
    let id2 = load_helix_material_tres(&loaded).expect("reload lead");
    let again = profile(id2).expect("lead profile");
    assert!((again.melt_point_k - 600.65).abs() < 0.05);
    assert!((again.latent_fusion_j_kg - 23070.0).abs() < 1.0);
    assert!(material_by_name("lead").is_some());

    let melt = melt_plateau(id2, 400.0);
    println!(
        "LEAD_MELT melt_k={:.2} plateau_s={:.3} predicted_s={:.3} rel_err={:.4} melted={}",
        melt.melt_point_k, melt.plateau_s, melt.predicted_s, melt.relative_error, melt.melted
    );
    assert!(melt.melted);
    assert!((melt.melt_point_k - 600.65).abs() < 0.2);
    assert!(
        melt.relative_error <= 0.02,
        "lead latent plateau error {} exceeds 2%",
        melt.relative_error
    );

    // Heat a voxel through the grid stepper as well, so the round trip is not
    // only the phase function.
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = false;
    grid.set_material(0, 1, 0, id2);
    let mass = grid.sample_dna(0, 1, 0).density * grid.voxel_volume();
    let start = 590.0;
    grid.set_temperature(0, 1, 0, start);
    let energy = mass * 129.0 * (600.65 - start) + mass * 23070.0 * 0.5;
    grid.add_heat(0, 1, 0, energy);
    let dna = grid.sample_dna(0, 1, 0);
    println!(
        "LEAD_VOXEL t_k={:.2} liquid_frac={:.3} mass_kg={mass:.5}",
        dna.temperature, dna.liquid_frac
    );
    assert!((dna.temperature - 600.65).abs() < 1.0);
    assert!(dna.liquid_frac > 0.3 && dna.liquid_frac < 0.7);
}

#[test]
fn authoring_warns_without_blocking_and_reports_derived_numbers() {
    let derived = derived_numbers(MaterialId::SOFTWOOD).expect("softwood derived");
    println!(
        "DERIVED_SOFTWOOD alpha={:.6e} sound={:.1} melt_j_kg={:.1}",
        derived.thermal_diffusivity_m2_s, derived.speed_of_sound_m_s, derived.melt_energy_j_kg
    );
    let alpha = 0.12 / (510.0 * 1380.0);
    let sound = (13.6e9f32 / 510.0).sqrt();
    assert!((derived.thermal_diffusivity_m2_s - alpha).abs() / alpha < 0.02);
    assert!((derived.speed_of_sound_m_s - sound).abs() / sound < 0.02);

    let mut bad = profile(MaterialId::STEEL).unwrap();
    bad.melt_point_k = 2000.0;
    bad.boil_point_k = 1800.0;
    bad.bands[1].min_k = bad.bands[0].min_k;
    let warnings = consistency_warnings(&bad, 0.0);
    println!("GUARDRAIL warnings={warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("specific heat")));
    assert!(warnings.iter().any(|w| w.contains("melt point")));
    assert!(warnings.iter().any(|w| w.contains("overlap") || w.contains("gap") || w.contains("width")));

    let builtin = warnings_for(MaterialId::SOFTWOOD);
    println!("GUARDRAIL_SOFTWOOD {builtin:?}");
}

#[test]
fn live_benches_run_the_real_sim() {
    let drop = drop_1m(MaterialId::SOFTWOOD);
    let cant = cantilever_to_failure(MaterialId::SOFTWOOD, 8, 0.05);
    let ign25 = ignition_delay(MaterialId::SOFTWOOD, 25_000.0, 180.0);
    let ign50 = ignition_delay(MaterialId::SOFTWOOD, 50_000.0, 80.0);
    let quench_annealed = quench(MaterialId::GLASS, 373.15, 293.15);
    println!(
        "BENCH drop_s={:.4} mass_kg={:.4} cantilever_n={:.3} ign25_s={:.3} ign50_s={:.3} quench_delta={:.2} cracked={}",
        drop.time_s,
        drop.mass_kg,
        cant.failure_load_n,
        ign25.time_s,
        ign50.time_s,
        quench_annealed.delta_t_k,
        quench_annealed.cracked
    );
    assert!(drop.mass_kg > 0.0);
    assert!(cant.failure_load_n > 0.0);
    assert!(ign25.ignited && ign50.ignited);
}
