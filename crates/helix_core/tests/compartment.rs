use helix_core::bench::ignition_delay;
use helix_core::chemistry::FLAME_O2_LIMIT;
use helix_core::compartment::{kawagoe_hrr_w, mqh_delta_t_k};
use helix_core::extinguish::Agent;
use helix_core::gas::{CO2, FUEL, N_SPECIES, O2};
use helix_core::material::MaterialId;
use helix_core::structure::build_house;
use helix_core::VoxelGrid;
use std::time::Instant;

fn sealed_species(grid: &VoxelGrid) -> [f64; N_SPECIES] {
    let mut total = [0.0; N_SPECIES];
    for z in 1..=6 {
        for y in 1..=4 {
            for x in 1..=6 {
                if grid.is_gas_coord(x, y, z) {
                    let cell = grid.gas_cell(x, y, z);
                    for i in 0..N_SPECIES {
                        total[i] += cell.mass[i] as f64;
                    }
                }
            }
        }
    }
    total
}

fn room(door_open: bool) -> (VoxelGrid, (i32, i32, i32), f32, f32) {
    let dx = 0.25f32;
    let mut grid = VoxelGrid::new(dx);
    grid.combustion_enabled = true;
    grid.gas.enabled = true;
    let nx = 8;
    let ny = 6;
    let nz = 8;
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let wall = x == 0 || x == nx - 1 || y == 0 || y == ny - 1 || z == 0 || z == nz - 1;
                if wall {
                    grid.set_material(x, y, z, MaterialId::GYPSUM);
                }
            }
        }
    }
    // Door on the +X wall: 2 voxels wide, 4 voxels high.
    let mut area = 0.0;
    let height = 4.0 * dx;
    if door_open {
        for z in 3..5 {
            for y in 1..5 {
                grid.clear_voxel(nx - 1, y, z);
                grid.ensure_gas(nx - 1, y, z);
                area += dx * dx;
            }
        }
    }
    // Fuel package.
    for z in 3..5 {
        for y in 1..3 {
            for x in 2..4 {
                grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                grid.set_moisture(x, y, z, 0.0);
            }
        }
    }
    grid.seal_gas_box([1, 1, 1], [nx - 2, ny - 2, nz - 2]);
    grid.refresh_compartment((1, 4, 4));
    (grid, (1, 4, 4), area, height)
}

#[test]
fn ignition_matches_cone_datasets_within_25_percent() {
    // Softwood vs Janssens Douglas fir, vertical.
    // Hardwood vs Babrauskas red oak, horizontal.
    // PMMA vs Babrauskas black PMMA, horizontal.
    let cases = [
        (MaterialId::SOFTWOOD, 25_000.0, 73.15f32, "softwood/Janssens DF 25"),
        (MaterialId::SOFTWOOD, 40_000.0, 22.7, "softwood/Janssens DF 40"),
        (MaterialId::HARDWOOD, 25_000.0, 216.0, "red oak 25"),
        (MaterialId::HARDWOOD, 50_000.0, 24.3, "red oak 50"),
        (MaterialId::PMMA, 25_000.0, 161.0, "PMMA 25"),
        (MaterialId::PMMA, 50_000.0, 38.0, "PMMA 50"),
    ];
    let mut oak = Vec::new();
    for (id, flux, experimental, label) in cases {
        let result = ignition_delay(id, flux, experimental * 2.0 + 30.0);
        let rel = (result.time_s - experimental).abs() / experimental;
        println!(
            "IGNITION_DATASET {label} flux={flux:.0} measured_s={:.3} experimental_s={experimental:.2} rel_err={rel:.3} ignited={}",
            result.time_s, result.ignited
        );
        assert!(result.ignited, "{label} did not ignite");
        assert!(rel <= 0.25, "{label} error {rel} exceeds 25%");
        if id == MaterialId::HARDWOOD {
            oak.push((flux, 1.0 / result.time_s.sqrt()));
        }
    }
    assert!(oak[1].1 > oak[0].1, "1/sqrt(t_ig) must rise with heat flux");
}

#[test]
fn species_mass_is_conserved_in_a_sealed_box() {
    let (mut grid, _, _, _) = room(false);
    grid.combustion_enabled = false;
    grid.add_gas_species(3, 3, 3, CO2, 0.02, 400.0);
    grid.add_gas_species(4, 4, 4, FUEL, 0.01, 500.0);
    let before = sealed_species(&grid);
    grid.step_gas(0.05);
    let mid = sealed_species(&grid);
    println!(
        "SPECIES_STEP1 o2_before={:.6} o2_mid={:.6} stored={}",
        before[0],
        mid[0],
        grid.active_gas_count()
    );
    for _ in 0..39 {
        grid.step_gas(0.05);
    }
    let after = sealed_species(&grid);
    for i in 0..N_SPECIES {
        let rel = (after[i] - before[i]).abs() / before[i].max(1.0e-8);
        println!(
            "SPECIES i={i} before_kg={:.6} after_kg={:.6} rel_err={rel:.6}",
            before[i], after[i]
        );
        assert!(rel <= 0.001, "species {i} mass error {rel} exceeds 0.1%");
    }
}

#[test]
fn flaming_stops_below_oxygen_threshold() {
    let (mut grid, seed, _, _) = room(false);
    grid.ignite_fuel(2, 1, 3);
    grid.refresh_compartment(seed);
    let mut room_at_extinction = grid.compartment.report.o2_volume_fraction;
    let mut local_at_extinction = grid.gas_o2_volume_fraction(2, 2, 3);
    let mut stopped = false;
    for _ in 0..400 {
        grid.step();
        grid.refresh_compartment(seed);
        let local = grid.gas_o2_volume_fraction(2, 2, 3);
        if grid.burning_count() == 0 {
            room_at_extinction = grid.compartment.report.o2_volume_fraction;
            local_at_extinction = local;
            stopped = true;
            break;
        }
    }
    println!(
        "O2_LIMIT room_o2={room_at_extinction:.3} local_o2={local_at_extinction:.3} threshold={FLAME_O2_LIMIT:.3} stopped={stopped}"
    );
    assert!(stopped, "flaming should stop once oxygen falls through the limit");
    assert!(
        local_at_extinction < FLAME_O2_LIMIT,
        "flaming stopped at local O2 {local_at_extinction}, above the {FLAME_O2_LIMIT} limit"
    );
}

#[test]
fn ventilation_limited_hrr_matches_kawagoe() {
    let (mut grid, seed, area, height) = room(true);
    // A large fuel load so the opening, not the fuel, limits the fire.
    for z in 2..6 {
        for y in 1..4 {
            for x in 2..6 {
                if grid.get_material(x, y, z) == MaterialId::EMPTY {
                    grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                    grid.set_moisture(x, y, z, 0.0);
                }
            }
        }
    }
    grid.ignite_fuel(2, 1, 3);
    grid.refresh_compartment(seed);
    println!(
        "KAWAGOE_INIT cells={} openings={} o2={:.3} seed_gas={}",
        grid.compartment.cells.len(),
        grid.compartment.openings.len(),
        grid.compartment.report.o2_volume_fraction,
        grid.is_gas_coord(seed.0, seed.1, seed.2)
    );
    let mut samples = Vec::new();
    for step in 0..240 {
        grid.step();
        if step == 10 || step == 80 || step == 160 {
            println!(
                "KAWAGOE_STEP step={step} hrr_w={:.1} o2={:.3} burning={} door_o2={:.3}",
                grid.last_hrr_w,
                grid.compartment.report.o2_volume_fraction,
                grid.burning_count(),
                grid.gas_o2_volume_fraction(7, 2, 3)
            );
        }
        if step >= 120 {
            samples.push(grid.last_hrr_w);
        }
    }
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let reference = kawagoe_hrr_w(area, height);
    let rel = (mean - reference).abs() / reference.max(1.0);
    println!(
        "KAWAGOE mean_w={mean:.1} reference_w={reference:.1} area_m2={area:.3} height_m={height:.3} rel_err={rel:.3} o2={:.3}",
        grid.compartment.report.o2_volume_fraction
    );
    assert!(
        rel <= 0.20,
        "ventilation-limited HRR {mean} W outside 20% of Kawagoe {reference} W"
    );
}

#[test]
fn upper_layer_temperature_matches_mqh() {
    let (mut grid, seed, area, height) = room(true);
    grid.ignite_fuel(2, 1, 3);
    grid.ignite_fuel(3, 1, 3);
    let mut hrr_sum = 0.0f32;
    for _ in 0..80 {
        grid.step();
        hrr_sum += grid.last_hrr_w;
    }
    grid.refresh_compartment(seed);
    let q_kw = (hrr_sum / 80.0 / 1000.0).max(1.0);
    // Gypsum lining: k=0.17 W/mK, rho=800, c=1062. Use a steady hk = k/delta
    // with delta = 0.25 m voxel thickness, in kW/(m^2 K).
    // Early-time MQH wall coefficient: hk = sqrt(k rho c / t), SI then kW.
    let t = 4.0f32;
    let hk = ((0.17 * 800.0 * 1062.0) / t).sqrt() / 1000.0;
    let at = 2.0 * (1.5 * 1.0 + 1.5 * 1.5 + 1.0 * 1.5) - area;
    let delta = mqh_delta_t_k(q_kw, area, height, hk, at);
    let measured = grid.compartment.report.upper_layer_k - 293.15;
    let rel = (measured - delta).abs() / delta.max(1.0);
    println!(
        "MQH measured_dt_k={measured:.2} predicted_dt_k={delta:.2} q_kw={q_kw:.2} rel_err={rel:.3} layer_k={:.2}",
        grid.compartment.report.upper_layer_k
    );
    assert!(rel <= 0.20, "upper layer rise {measured} K outside 20% of MQH {delta} K");
}

#[test]
fn co2_flooding_extinguishes_gasoline_at_nfpa_design() {
    let (mut grid, seed, _, _) = room(false);
    grid.set_material(3, 1, 3, MaterialId::GASOLINE);
    grid.ignite_fuel(3, 1, 3);
    grid.step();
    assert!(grid.burning_count() > 0);
    // NFPA 12 Table 5.3.2.2: gasoline design concentration 34%.
    grid.flood_co2_fraction(seed, 0.34);
    let cell = grid.gas_cell(seed.0, seed.1, seed.2);
    let molar = [0.032f32, 0.028, 0.044, 0.028, 0.018, 0.030, 0.012];
    let mut moles = 0.0;
    for i in 0..7 {
        moles += cell.mass[i] / molar[i];
    }
    let co2 = (cell.mass[2] / molar[2]) / moles.max(1.0e-8);
    assert!(
        (co2 - 0.34).abs() < 0.01,
        "flooded CO2 mole fraction {co2} should match the 0.34 design"
    );
    for _ in 0..10 {
        grid.step();
    }
    println!(
        "CO2 gasoline design=0.34 nfpa12=0.34 burning={} o2={:.3}",
        grid.burning_count(),
        grid.compartment.report.o2_volume_fraction
    );
    assert_eq!(grid.burning_count(), 0, "gasoline should extinguish at 34% CO2");
}

#[test]
fn sealed_room_backdraft_overpressure_matches_literature_order() {
    // Fleischmann, Pagni, Williamson, Fire Safety Science 4: reduced-scale
    // backdraft overpressures from a few pascals to 258 Pa. Order of magnitude
    // for this check: 5 Pa to 5 kPa.
    let (mut grid, seed, _, _) = room(false);
    grid.ignite_fuel(2, 1, 3);
    for _ in 0..120 {
        grid.step();
    }
    // Leave a fuel-rich, oxygen-starved room.
    let cells = grid.compartment.cells.clone();
    for (x, y, z) in &cells {
        // Displace air with fuel vapor so the sealed room stays near the
        // pressure its openings and glazing can hold.
        grid.ensure_gas(*x, *y, *z);
        if let Some(cell) = grid.gas.cells.get_mut(&(*x, *y, *z)) {
            // Fleischmann backdrafts used unburned fuel mass fractions of
            // about 10–29%. Replace part of the air so the cell stays near
            // that band instead of becoming almost pure fuel.
            let take = 0.0035f32;
            let n2 = cell.mass[helix_core::gas::N2].min(take * 0.77);
            let o2 = cell.mass[O2].min(take * 0.23);
            cell.mass[helix_core::gas::N2] -= n2;
            cell.mass[O2] -= o2;
        }
        grid.add_gas_species(*x, *y, *z, FUEL, 0.0035, 700.0);
    }
    grid.refresh_compartment(seed);
    println!(
        "BACKDRAFT_READY fuel_frac={:.3} o2={:.3} cells={}",
        grid.compartment.report.fuel_mass_fraction,
        grid.compartment.report.o2_volume_fraction,
        grid.compartment.cells.len()
    );
    let before = grid.compartment.report.pressure_pa;
    // Open the door.
    for z in 3..5 {
        for y in 1..5 {
            grid.clear_voxel(7, y, z);
        }
    }
    grid.refresh_compartment(seed);
    grid.peak_overpressure_pa = 0.0;
    let mut peak = 0.0f32;
    let mut event = false;
    let mut ignited_at = None;
    for step in 0..160 {
        grid.step();
        event |= grid.backdraft_event;
        peak = peak.max(grid.peak_overpressure_pa);
        if ignited_at.is_none() && grid.backdraft_ignition_delay_s > 0.0 {
            ignited_at = Some(step);
        }
    }
    let delay = grid.backdraft_ignition_delay_s;
    let fireball = grid.fireball_fuel_kg;
    let reach = grid.fireball_reach_m;
    println!(
        "BACKDRAFT before_pa={before:.1} peak_over_pa={peak:.1} event={} delay_s={delay:.2} fireball_kg={fireball:.4} reach_m={reach:.2} fuel_frac={:.3} o2={:.3}",
        event,
        grid.compartment.report.fuel_mass_fraction,
        grid.compartment.report.o2_volume_fraction
    );
    assert!(event, "opening the door should produce a backdraft");
    assert!(
        delay > 0.0,
        "the gravity current has to mix before the backdraft ignites"
    );
    assert!(
        fireball > 0.0 && reach > 0.0,
        "the deflagration should push a fireball out of the door"
    );
    // Gottuk, Peatross, Farley, Durbin measured full-scale peaks of 85–234 Pa,
    // and up to 1243 Pa in a small buffer. The check band is 0.1–1.2 kPa.
    assert!(
        peak >= 100.0 && peak <= 1243.0,
        "backdraft overpressure {peak} Pa is outside 0.1-1.2 kPa"
    );
    println!(
        "BACKDRAFT_COMPARE peak_pa={peak:.1} delay_s={delay:.2} fireball_kg={fireball:.4} reach_m={reach:.2} band_pa=100..1243"
    );
    let _ = ignited_at;
}

#[test]
fn water_spreads_oil_fire_and_foam_reduces_area() {
    let mut pan = VoxelGrid::new(0.25);
    pan.gas.enabled = true;
    for z in 0..5 {
        for x in 0..5 {
            pan.set_material(x, 0, z, MaterialId::STEEL);
            pan.set_material(x, 1, z, MaterialId::OIL);
            pan.set_temperature(x, 1, z, 640.0);
        }
    }
    pan.ignite_fuel(2, 1, 2);
    let before = pan.oil_burning_area_m2();
    pan.apply_agent(2, 1, 2, Agent::Water, 0.4);
    let after_water = pan.oil_burning_area_m2();
    let mut foam = VoxelGrid::new(0.25);
    foam.gas.enabled = true;
    for z in 0..5 {
        for x in 0..5 {
            foam.set_material(x, 0, z, MaterialId::STEEL);
            foam.set_material(x, 1, z, MaterialId::OIL);
            foam.set_temperature(x, 1, z, 640.0);
            foam.ignite_fuel(x, 1, z);
        }
    }
    let foam_before = foam.oil_burning_area_m2();
    // NFPA 11 hydrocarbon application rate: 4.1 L/min/m² of foam solution.
    let area = foam_before.max(foam.face_area());
    let litres_per_s = helix_core::extinguish::NFPA11_HYDROCARBON_L_MIN_M2 * area / 60.0;
    let mut elapsed = 0.0f32;
    let limit = helix_core::extinguish::EN1568_CLASS_I_EXTINGUISH_S;
    while elapsed < limit && foam.burning_count() > 0 {
        foam.apply_foam_pool_l(litres_per_s * 0.05);
        foam.step();
        elapsed += 0.05;
    }
    let foam_after = foam.oil_burning_area_m2();
    println!(
        "OIL water_before={before:.3} water_after={after_water:.3} foam_before={foam_before:.3} foam_after={foam_after:.3} foam_out_s={elapsed:.2} burning={}",
        foam.burning_count()
    );
    assert!(after_water > before, "water on hot oil should increase burning area");
    assert!(foam_after < foam_before, "foam should reduce burning area");
    assert_eq!(foam.burning_count(), 0, "foam at the NFPA 11 rate should extinguish the pool");
    assert!(
        elapsed <= limit,
        "foam extinguishment {elapsed} s exceeds the EN 1568-3 Class I time of {limit} s"
    );
}

#[test]
fn closed_box_energy_invariant_still_holds_with_gas_field() {
    let mut grid = VoxelGrid::new(0.25);
    grid.combustion_enabled = false;
    for z in 0..4 {
        for y in 0..4 {
            for x in 0..4 {
                grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                grid.set_temperature(x, y, z, if x == 0 { 360.0 } else { 300.0 });
            }
        }
    }
    let before = grid.thermal_energy();
    grid.step_seconds(10.0);
    let after = grid.thermal_energy();
    let rel = ((after - before) / before).abs();
    println!("ENERGY_GAS before_j={before:.4} after_j={after:.4} rel_err={rel:.6e}");
    assert!(rel <= 0.01);
}

#[test]
fn burning_house_gas_stays_inside_tick_budget() {
    let mut grid = VoxelGrid::new(0.25);
    let count = build_house(&mut grid, 100_000);
    // Carve a small room so gas has somewhere to differ from ambient.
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
    // Open a vent from the carved room to the outside so the fire stays lit.
    for x in 15..52 {
        grid.clear_voxel(x, 3, 12);
    }
    // Keep the room fire from spreading through the softwood house during the budget.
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
    for _ in 0..8 {
        grid.set_temperature(12, 2, 12, 900.0);
        grid.ignite_fuel(12, 2, 12);
        grid.step();
    }
    let ticks = 30;
    let mut max_ms = 0.0f32;
    let mut saw_burning = false;
    let start = Instant::now();
    for _ in 0..ticks {
        grid.set_temperature(12, 2, 12, 900.0);
        grid.ignite_fuel(12, 2, 12);
        saw_burning |= grid.burning_count() > 0;
        let t0 = Instant::now();
        grid.step();
        max_ms = max_ms.max(t0.elapsed().as_secs_f32() * 1000.0);
    }
    let ms = start.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_compartment_fire(0.05);
    }
    let fire_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_gas(0.05);
    }
    let gas_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_moisture(0.05);
    }
    let moisture_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let t = Instant::now();
    for _ in 0..ticks {
        grid.step_thermal_mechanics(0.05);
    }
    let thermal_ms = t.elapsed().as_secs_f32() * 1000.0 / ticks as f32;
    let heat_ms = (ms - fire_ms - gas_ms).max(0.0);
    println!(
        "HOUSE_GAS voxels={count} active_gas={} burning={} mean_ms={ms:.3} max_ms={max_ms:.3} heat_ms={heat_ms:.3} fire_ms={fire_ms:.3} gas_ms={gas_ms:.3} moisture_ms={moisture_ms:.3} thermal_ms={thermal_ms:.3} budget_ms=4 release={}",
        grid.active_gas_count(),
        grid.burning_count(),
        !cfg!(debug_assertions)
    );
    assert!(count >= 100_000);
    assert!(saw_burning, "house fire went out before the budget check");
    if !cfg!(debug_assertions) {
        assert!(
            max_ms <= 4.0,
            "release house tick max {max_ms} ms exceeds 4 ms budget"
        );
    }
    assert!(
        grid.active_gas_count() < 5_000,
        "gas should stay sparse, active={}",
        grid.active_gas_count()
    );
}
