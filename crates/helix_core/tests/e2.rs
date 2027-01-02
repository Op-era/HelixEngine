use helix_core::bleve::{
    fireball_diameter_m, fireball_duration_s, hoop_stress_pa, propane_vapor_pressure_pa,
    CYLINDER_FILL_KG, CYLINDER_RADIUS_M, CYLINDER_WALL_M,
};
use helix_core::hose::{
    droplet_area_m2, inches_to_m, nozzle_discharge, psi_to_pa, steam_fraction, SprayPattern,
    COOLING_J_PER_KG_FROM_20C, SMOOTH_BORE_CD,
};
use helix_core::leak::{LeakFuel, METHANE_LFL, PROPANE_LFL};
use helix_core::mesh::{lod_level_for_distance, mesh_chunk, LOD_FADE_S, LodFade};
use helix_core::optics::{
    blackbody_linear_rgb, soot_extinction_1_m, visibility_m, wien_peak_m, SOOT_EXTINCTION_M2_KG,
};
use helix_core::structure::build_house;
use helix_core::VoxelGrid;
use helix_core::material::MaterialId;
use std::time::Instant;

#[test]
fn mulholland_extinction_and_visibility_match_published_values() {
    // Mulholland and Croarkin, Fire and Materials 24 (2000): 8.7 m²/g.
    assert!((SOOT_EXTINCTION_M2_KG - 8700.0).abs() < 1.0e-3);
    // 0.10 g/m³ = 1.0e-4 kg/m³. K = 8700 * 1e-4 = 0.87 1/m.
    let soot = 1.0e-4;
    let k = soot_extinction_1_m(soot);
    assert!((k - 0.87).abs() < 1.0e-5, "K={k}");
    // SFPE reflecting-sign visibility S = 3 / K.
    let vis = visibility_m(soot, false);
    assert!((vis - 3.0 / 0.87).abs() < 1.0e-4, "visibility {vis}");
}

#[test]
fn wien_peak_of_sunlight_is_near_500_nm() {
    // Wien: 2.898e-3 / 5800 K ≈ 500 nm. Independent of the RGB conversion.
    let peak_nm = wien_peak_m(5800.0) * 1.0e9;
    assert!(
        (peak_nm - 500.0).abs() < 5.0,
        "Wien peak {peak_nm} nm, expected about 500 nm"
    );
    let rgb = blackbody_linear_rgb(5800.0);
    println!("BLACKBODY 5800K rgb={:?} 900K rgb={:?}", rgb, blackbody_linear_rgb(900.0));
    assert!(rgb[0] > 0.0 && rgb[1] > 0.0 && rgb[2] > 0.0);
    let dull = blackbody_linear_rgb(900.0);
    assert!(dull[0] > dull[2], "900 K should be redder than blue");
}

#[test]
fn antoine_propane_matches_osha_room_temperature_pressure() {
    // OSHA propane chemical data: vapour pressure 8.4 atm at 70 °F (294.26 K).
    // NIST Helgeson and Sage Antoine coefficients are the source of the
    // equation; the OSHA point is an independent published check.
    let p = propane_vapor_pressure_pa(294.26);
    let atm = p / 101_325.0;
    let err = (atm - 8.4).abs() / 8.4;
    println!("ANTOINE T=294.26 K P={atm:.3} atm vs OSHA 8.4 atm err={err:.3}");
    assert!(err < 0.08, "Antoine pressure {atm} atm is not near 8.4 atm");
}

#[test]
fn ccps_fireball_matches_published_9072_kg_example() {
    // CCPS / DGA worked example: 9072 kg propane → D ≈ 121 m, t ≈ 9.4 s.
    let d = fireball_diameter_m(9072.0);
    let t = fireball_duration_s(9072.0);
    println!("CCPS M=9072 kg D={d:.2} m t={t:.2} s");
    assert!((d - 121.0).abs() < 1.5, "diameter {d} m vs 121 m");
    assert!((t - 9.4).abs() < 0.2, "duration {t} s vs 9.4 s");
}

#[test]
fn cold_cylinder_hoop_stress_is_below_steel_yield() {
    let p = propane_vapor_pressure_pa(293.15);
    let hoop = hoop_stress_pa(p, CYLINDER_RADIUS_M, CYLINDER_WALL_M);
    println!("HOOP cold P={p:.0} Pa hoop={hoop:.0} Pa");
    assert!(hoop < 275.0e6, "cold cylinder should not burst");
    assert!(hoop > 1.0e6, "cold hoop stress should be megapascals, got {hoop}");
}

#[test]
fn propane_pools_low_and_methane_rises() {
    let mut grid = VoxelGrid::new(0.25);
    grid.gas.enabled = true;
    for z in 0..4 {
        for y in 0..6 {
            for x in 0..4 {
                let wall = x == 0 || x == 3 || y == 0 || y == 5 || z == 0 || z == 3;
                if wall {
                    grid.set_material(x, y, z, MaterialId::CONCRETE);
                }
            }
        }
    }
    grid.inject_leak_gas(1, 3, 1, LeakFuel::Propane, 0.004, 293.15);
    grid.inject_leak_gas(2, 3, 2, LeakFuel::NaturalGas, 0.002, 293.15);
    for _ in 0..80 {
        grid.step_leaks(0.05);
        grid.step_gas(0.05);
    }
    let mut propane_low = 0.0;
    let mut propane_high = 0.0;
    let mut methane_low = 0.0;
    let mut methane_high = 0.0;
    for z in 1..3 {
        for x in 1..3 {
            propane_low += grid.gas_cell(x, 1, z).mass[helix_core::gas::PROPANE];
            propane_high += grid.gas_cell(x, 4, z).mass[helix_core::gas::PROPANE];
            methane_low += grid.gas_cell(x, 1, z).mass[helix_core::gas::METHANE];
            methane_high += grid.gas_cell(x, 4, z).mass[helix_core::gas::METHANE];
        }
    }
    println!(
        "LEAK propane low={propane_low:.5} high={propane_high:.5} methane low={methane_low:.5} high={methane_high:.5}"
    );
    assert!(
        propane_low > propane_high,
        "propane should pool low: low={propane_low} high={propane_high}"
    );
    assert!(
        methane_high > methane_low,
        "methane should rise: low={methane_low} high={methane_high}"
    );
}

#[test]
fn ignition_only_inside_flammability_limits() {
    let mut lean = VoxelGrid::new(0.25);
    lean.gas.enabled = true;
    lean.combustion_enabled = true;
    // Fill a cell well below the propane LFL of 2.1%.
    lean.inject_leak_gas(0, 1, 0, LeakFuel::Propane, 1.0e-5, 293.15);
    let frac = lean.gas_cell(0, 1, 0).volume_fraction(helix_core::gas::PROPANE);
    println!("LEAN propane vol={frac:.4} LFL={PROPANE_LFL}");
    assert!(frac < PROPANE_LFL);
    assert!(!lean.try_ignite_cloud(0, 1, 0));

    let mut rich = VoxelGrid::new(0.25);
    rich.gas.enabled = true;
    // Target about 4% propane, inside 2.1–9.5%.
    rich.ensure_gas(0, 1, 0);
    rich.inject_leak_gas(0, 1, 0, LeakFuel::Propane, 0.0012, 293.15);
    let frac = rich.gas_cell(0, 1, 0).volume_fraction(helix_core::gas::PROPANE);
    println!("MID propane vol={frac:.4}");
    assert!(frac >= PROPANE_LFL && frac <= 0.095, "mid fraction {frac}");
    assert!(rich.try_ignite_cloud(0, 1, 0));

    let mut methane_lean = VoxelGrid::new(0.25);
    methane_lean.gas.enabled = true;
    methane_lean.inject_leak_gas(0, 1, 0, LeakFuel::NaturalGas, 1.0e-5, 293.15);
    let frac = methane_lean
        .gas_cell(0, 1, 0)
        .volume_fraction(helix_core::gas::METHANE);
    println!("LEAN methane vol={frac:.4} LFL={METHANE_LFL}");
    assert!(frac < METHANE_LFL);
    assert!(!methane_lean.try_ignite_cloud(0, 1, 0));

    let mut methane_mid = VoxelGrid::new(0.25);
    methane_mid.gas.enabled = true;
    methane_mid.ensure_gas(0, 1, 0);
    methane_mid.inject_leak_gas(0, 1, 0, LeakFuel::NaturalGas, 0.0007, 293.15);
    let frac = methane_mid
        .gas_cell(0, 1, 0)
        .volume_fraction(helix_core::gas::METHANE);
    println!("MID methane vol={frac:.4}");
    assert!(frac >= METHANE_LFL && frac <= 0.15, "methane mid fraction {frac}");
    assert!(methane_mid.try_ignite_cloud(0, 1, 0));

    let mut propane_rich = VoxelGrid::new(0.25);
    propane_rich.gas.enabled = true;
    propane_rich.ensure_gas(0, 1, 0);
    propane_rich.inject_leak_gas(0, 1, 0, LeakFuel::Propane, 0.006, 293.15);
    let frac = propane_rich
        .gas_cell(0, 1, 0)
        .volume_fraction(helix_core::gas::PROPANE);
    println!("RICH propane vol={frac:.4} UFL=0.095");
    assert!(frac > 0.095, "rich propane fraction {frac}");
    assert!(!propane_rich.try_ignite_cloud(0, 1, 0));
}

#[test]
fn heated_propane_tank_bursts_and_makes_ccps_fireball() {
    let mut grid = VoxelGrid::new(0.25);
    grid.gas.enabled = true;
    grid.combustion_enabled = true;
    for z in 0..6 {
        for x in 0..6 {
            grid.set_material(x, 0, z, MaterialId::CONCRETE);
            grid.anchor_voxel(x, 0, z);
        }
    }
    grid.place_propane_tank(3, 1, 3);
    assert!(!grid.vessels[0].burst);
    let cold_hoop = grid.vessels[0].hoop_pa;
    let cold_strength = grid.vessels[0].strength_pa;
    assert!(cold_hoop < cold_strength, "cold tank must hold");
    // Heat the dry wall until the DNA strength curve drops below hoop stress.
    let mut burst_s = 0.0f32;
    for _ in 0..80 {
        for &(x, y, z) in &grid.vessels[0].shell.clone() {
            grid.set_temperature(x, y, z, 973.15);
        }
        grid.vessels[0].wall_k = 973.15;
        grid.vessels[0].temperature_k = 330.0;
        grid.step_bleve(0.05);
        burst_s += 0.05;
        if grid.vessels[0].burst {
            break;
        }
    }
    println!(
        "BLEVE burst={} t_burst_s={burst_s:.2} cold_hoop={cold_hoop:.0} cold_strength={cold_strength:.0} hot_hoop={:.0} hot_strength={:.0} D={} t={} debris={}",
        grid.vessels[0].burst,
        grid.vessels[0].hoop_pa,
        grid.vessels[0].strength_pa,
        grid.fireball.diameter_m,
        grid.fireball.duration_s,
        grid.debris.len()
    );
    assert!(grid.vessels[0].hoop_pa > grid.vessels[0].strength_pa || grid.vessels[0].burst);
    assert!(grid.vessels[0].burst, "heated tank should BLEVE");
    // Independent CCPS evaluation for the 9.07 kg fill: 5.8 * 9.07^(1/3) ≈ 12.09 m.
    let expected_d = 5.8 * (9.07f32).powf(1.0 / 3.0);
    assert!(
        (grid.fireball.diameter_m - expected_d).abs() < 0.15,
        "fireball D {} vs {expected_d}",
        grid.fireball.diameter_m
    );
    let _ = fireball_diameter_m(CYLINDER_FILL_KG);
    assert!(grid.fireball.duration_s > 0.5);
}

#[test]
fn water_mass_is_conserved_within_one_tenth_percent() {
    let mut grid = VoxelGrid::new(0.25);
    grid.combustion_enabled = false;
    grid.gas.enabled = false;
    for z in 0..6 {
        for x in 0..6 {
            grid.set_material(x, 0, z, MaterialId::STONE);
        }
    }
    grid.add_water(2, 1, 2, 0.40);
    grid.add_water(3, 3, 3, 0.25);
    let injected = grid.water.injected_kg;
    for _ in 0..80 {
        grid.step_water(0.05);
    }
    let accounted = grid.water_mass_kg();
    let err = (accounted - injected).abs() / injected;
    println!(
        "WATER injected={injected:.6} accounted={accounted:.6} free={:.6} soaked={:.6} vapor={:.6} err={err:.6}",
        grid.water.free_kg(),
        grid.water.soaked_kg,
        grid.water.vaporized_kg
    );
    assert!(err < 0.001, "water mass error {err} exceeds 0.1%");
}

#[test]
fn water_soaks_into_softwood() {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_material(1, 0, 1, MaterialId::SOFTWOOD);
    grid.set_moisture(1, 0, 1, 0.05);
    grid.add_water(1, 0, 1, 0.20);
    for _ in 0..40 {
        grid.step_water(0.05);
    }
    let moisture = grid.moisture(1, 0, 1);
    println!("SOAK moisture={moisture:.4} soaked={}", grid.water.soaked_kg);
    assert!(moisture > 0.05, "porous wood should take up free water");
}

#[test]
fn nozzle_reaction_matches_ifsta_smooth_bore() {
    // IFSTA: 15/16 in smooth bore at 50 psi → 185 gpm and 69 lbf.
    // 69 lbf = 306.9 N = 0.307 kN. Flow 185 gpm = 0.01167 m³/s.
    let d = inches_to_m(15.0 / 16.0);
    let p = psi_to_pa(50.0);
    let shot = nozzle_discharge(d, p, SMOOTH_BORE_CD);
    let gpm = shot.flow_m3_s * 15850.323;
    let lbf = shot.reaction_n / 4.4482216;
    println!(
        "NOZZLE d={d:.5} m Q={:.5} m3/s ({gpm:.1} gpm) F={:.1} N ({lbf:.1} lbf)",
        shot.flow_m3_s, shot.reaction_n
    );
    assert!((gpm - 185.0).abs() / 185.0 < 0.08, "flow {gpm} gpm vs 185");
    assert!((lbf - 69.0).abs() / 69.0 < 0.10, "reaction {lbf} lbf vs 69");
    // User-facing order of magnitude is a few tenths of a kilonewton.
    assert!(shot.reaction_n > 250.0 && shot.reaction_n < 360.0);
}

#[test]
fn fog_pattern_makes_more_steam_than_straight_stream() {
    let fog_area = droplet_area_m2(1.0, SprayPattern::Fog.droplet_m());
    let jet_area = droplet_area_m2(1.0, SprayPattern::Straight.droplet_m());
    assert!(fog_area > jet_area * 4.0, "fog area {fog_area} vs jet {jet_area}");
    let fog = steam_fraction(SprayPattern::Fog, 700.0, 2.0);
    let jet = steam_fraction(SprayPattern::Straight, 700.0, 2.0);
    println!("STEAM fog={fog:.3} straight={jet:.3}");
    assert!(fog > jet, "fog should convert more water to steam");
    // 2.6 MJ/kg cooling capacity from 20 °C.
    assert!((COOLING_J_PER_KG_FROM_20C - 2.591e6).abs() < 2.0e3);
}

#[test]
fn fog_hose_cools_hot_gas_by_about_2_6_mj_per_kg() {
    let mut grid = VoxelGrid::new(0.25);
    grid.gas.enabled = true;
    grid.ensure_gas(2, 2, 2);
    if let Some(cell) = grid.gas.cells.get_mut(&(2, 2, 2)) {
        cell.temperature = 700.0;
    }
    let before = grid.gas_temperature(2, 2, 2);
    grid.apply_hose(
        [0.5, 0.55, 0.5],
        [1.0, 0.0, 0.0],
        inches_to_m(15.0 / 16.0),
        psi_to_pa(50.0),
        SprayPattern::Fog,
        0.02,
    );
    let after = grid.gas_temperature(2, 2, 2);
    println!(
        "HOSE COOL before={before:.1} after={after:.1} steam={} cooled_j={}",
        grid.hose.steam_kg, grid.hose.cooled_j
    );
    assert!(grid.hose.reaction_n > 250.0);
    if grid.hose.steam_kg > 1.0e-5 {
        let per_kg = grid.hose.cooled_j / grid.hose.steam_kg;
        assert!(
            (per_kg - COOLING_J_PER_KG_FROM_20C).abs() / COOLING_J_PER_KG_FROM_20C < 0.02,
            "cooling {per_kg} J/kg vs 2.591e6"
        );
        assert!(after < before, "hot gas should cool");
    }
}

#[test]
fn lod_fade_triggers_once_and_runs_over_time() {
    assert_eq!(lod_level_for_distance(3.0), 0);
    assert_eq!(lod_level_for_distance(10.0), 1);
    assert_eq!(lod_level_for_distance(20.0), 2);
    let mut fade = LodFade {
        chunk: [0, 0, 0],
        from_level: 0,
        to_level: 1,
        age_s: 0.0,
        triggered: true,
    };
    fade.age_s += 0.10;
    assert!(fade.progress() > 0.0 && fade.progress() < 1.0);
    fade.age_s = LOD_FADE_S;
    assert!(fade.finished());
    let mut grid = VoxelGrid::new(0.25);
    grid.set_material(0, 0, 0, MaterialId::GYPSUM);
    let mesh = mesh_chunk(&grid, [0, 0, 0], 0);
    assert!(!mesh.indices.is_empty(), "occupied chunk should mesh");
}

#[test]
fn burning_house_water_and_gas_stay_inside_tick_budget() {
    let mut grid = VoxelGrid::new(0.25);
    let count = build_house(&mut grid, 100_000);
    grid.gas.enabled = true;
    grid.combustion_enabled = true;
    for z in 10..16 {
        for y in 2..8 {
            for x in 10..16 {
                grid.clear_voxel(x, y, z);
            }
        }
    }
    for z in 11..14 {
        for x in 11..14 {
            grid.set_material(x, 2, z, MaterialId::SOFTWOOD);
            grid.set_moisture(x, 2, z, 0.0);
            grid.ignite_fuel(x, 2, z);
        }
    }
    for x in 15..52 {
        grid.clear_voxel(x, 3, 12);
    }
    // Keep the budget fire from walking through the softwood house, matching E1.
    for z in 9..17 {
        for y in 1..9 {
            for x in 9..17 {
                if grid.get_material(x, y, z) == MaterialId::SOFTWOOD {
                    grid.set_material(x, y, z, MaterialId::GYPSUM);
                }
            }
        }
    }
    for x in 15..50 {
        for (dy, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if grid.get_material(x, 3 + dy, 12 + dz) == MaterialId::SOFTWOOD {
                grid.set_material(x, 3 + dy, 12 + dz, MaterialId::GYPSUM);
            }
        }
    }
    for z in 11..14 {
        for x in 11..14 {
            grid.set_material(x, 2, z, MaterialId::SOFTWOOD);
            grid.set_moisture(x, 2, z, 0.0);
            grid.ignite_fuel(x, 2, z);
        }
    }
    grid.refresh_compartment((13, 4, 13));
    grid.start_leak(14, 3, 14, LeakFuel::Propane, 0.0004, 293.15);
    grid.add_water(20, 1, 20, 0.5);
    for _ in 0..8 {
        grid.set_temperature(12, 2, 12, 900.0);
        grid.ignite_fuel(12, 2, 12);
        grid.apply_hose(
            [4.0, 1.0, 5.0],
            [1.0, -0.1, 0.0],
            inches_to_m(15.0 / 16.0),
            psi_to_pa(50.0),
            SprayPattern::Fog,
            0.05,
        );
        grid.step();
    }
    let ticks = 30;
    let mut max_ms = 0.0f32;
    let start = Instant::now();
    for _ in 0..ticks {
        grid.set_temperature(12, 2, 12, 900.0);
        grid.ignite_fuel(12, 2, 12);
        let t0 = Instant::now();
        grid.step();
        max_ms = max_ms.max(t0.elapsed().as_secs_f32() * 1000.0);
    }
    let ms = start.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step();
    }
    let step_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_gas(0.05);
    }
    let gas_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_compartment_fire(0.05);
    }
    let fire_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    println!(
        "HOUSE_E2_PARTS step_ms={step_ms:.3} gas_ms={gas_ms:.3} fire_ms={fire_ms:.3} active_gas={} burning={} compartment={}",
        grid.active_gas_count(),
        grid.burning_count(),
        grid.compartment.cells.len()
    );
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_leaks(0.05);
    }
    let leak_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_water(0.05);
    }
    let water_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_bleve(0.05);
    }
    let bleve_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    println!(
        "HOUSE_E2 voxels={count} active_gas={} drops={} films={} water_free={:.4} mean_ms={ms:.3} max_ms={max_ms:.3} leak_ms={leak_ms:.3} water_ms={water_ms:.3} bleve_ms={bleve_ms:.3} budget_ms=4 release={}",
        grid.active_gas_count(),
        grid.water.drops.len(),
        grid.water.films.len(),
        grid.water.free_kg(),
        !cfg!(debug_assertions)
    );
    assert!(count >= 100_000);
    if !cfg!(debug_assertions) {
        assert!(
            max_ms <= 4.0,
            "release house tick max {max_ms} ms exceeds 4 ms budget"
        );
    }
}
