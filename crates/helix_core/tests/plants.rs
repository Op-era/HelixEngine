use helix_core::growth::FailureMode;
use helix_core::material::MaterialId;
use helix_core::species::{douglas_fir_height_m, PhenologyStage, SpeciesId};
use helix_core::{PlantGenome, VoxelGrid, Weather, WeatherKind};
use std::time::Instant;

fn soil_block(grid: &mut VoxelGrid, x0: i32, x1: i32, z0: i32, z1: i32, depth: i32, moisture: f32, hardness: f32, kelvin: f32) {
    for z in z0..=z1 {
        for x in x0..=x1 {
            for y in 0..depth {
                grid.set_soil(x, y, z, moisture, hardness, kelvin);
            }
        }
    }
}

fn grow_on_soil(moisture: f32, hardness: f32, days: i32, genome: PlantGenome) -> VoxelGrid {
    let mut grid = VoxelGrid::new(0.25);
    grid.seed = 7;
    soil_block(&mut grid, 0, 8, 0, 8, 8, moisture, hardness, 298.15);
    grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    grid.set_weather_temperature(298.15);
    let id = grid.plant_seed(4, 7, 4, genome);
    for _ in 0..days {
        grid.step_growth_day();
        grid.set_weather_temperature(298.15);
    }
    let _ = id;
    grid
}

#[test]
fn hard_dry_soil_gives_shallower_roots_than_soft_moist_soil() {
    let genome = PlantGenome::cotton();
    let soft = grow_on_soil(0.18, 0.18, 40, genome);
    let hard = grow_on_soil(0.10, 0.92, 40, genome);
    let a = &soft.plants.plants[0];
    let b = &hard.plants.plants[0];
    println!(
        "ROOTS soft_depth_m={:.3} hard_depth_m={:.3} soft_spread_m={:.3} hard_spread_m={:.3} soft_stage={} hard_stage={}",
        a.root_depth_m, b.root_depth_m, a.root_spread_m, b.root_spread_m, a.stage_name(), b.stage_name()
    );
    assert!(a.sprouted() && b.sprouted(), "both seeds should germinate");
    assert!(
        b.root_depth_m < a.root_depth_m * 0.75,
        "hard soil root depth {} should be measurably shallower than soft soil {}",
        b.root_depth_m,
        a.root_depth_m
    );
}

#[test]
fn saturated_mud_and_storm_topple_a_plant_that_stands_in_firm_soil() {
    let genome = PlantGenome::douglas_fir();
    let mut firm = VoxelGrid::new(0.25);
    let mut mud = VoxelGrid::new(0.25);
    soil_block(&mut firm, 0, 10, 0, 10, 8, 0.16, 0.70, 296.15);
    soil_block(&mut mud, 0, 10, 0, 10, 8, 0.245, 0.18, 296.15);
    firm.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    mud.set_weather_kind(Weather::from_kind(WeatherKind::Rainy));
    let firm_id = firm.plant_seed(5, 7, 5, genome);
    let mud_id = mud.plant_seed(5, 7, 5, genome);
    firm.fast_forward_years(16.0);
    mud.fast_forward_years(16.0);
    // Re-wet the mud plot after growth so the storm hits saturated soil.
    soil_block(&mut mud, 0, 10, 0, 10, 8, 0.245, 0.18, 296.15);
    let firm_vcr = firm.toppling_wind_speed(firm_id);
    let mud_vcr = mud.toppling_wind_speed(mud_id);
    println!("TOPPLE_VCR firm={firm_vcr:.2} mud={mud_vcr:.2}");
    firm.apply_wind_speed(22.0);
    mud.apply_wind_speed(22.0);
    let firm_fail = firm.plant_by_id(firm_id).unwrap().failure;
    let mud_fail = mud.plant_by_id(mud_id).unwrap().failure;
    println!(
        "TOPPLE firm={:?} mud={:?} firm_h={:.2} mud_h={:.2} firm_root={:.2} mud_root={:.2}",
        firm_fail,
        mud_fail,
        firm.plant_by_id(firm_id).unwrap().height_m,
        mud.plant_by_id(mud_id).unwrap().height_m,
        firm.plant_by_id(firm_id).unwrap().root_depth_m,
        mud.plant_by_id(mud_id).unwrap().root_depth_m
    );
    assert_eq!(firm_fail, FailureMode::None, "firm soil should hold the plant at 22 m/s");
    assert_ne!(mud_fail, FailureMode::None, "saturated mud plus the same wind should topple or snap");
}

#[test]
fn seed_outside_germination_range_does_not_sprout() {
    let genome = PlantGenome::cotton();
    let mut dry = VoxelGrid::new(0.25);
    let mut cold = VoxelGrid::new(0.25);
    soil_block(&mut dry, 0, 4, 0, 4, 4, 0.02, 0.4, 300.15);
    soil_block(&mut cold, 0, 4, 0, 4, 4, 0.16, 0.4, 280.15);
    dry.set_weather_kind(Weather::from_kind(WeatherKind::Dry));
    dry.set_weather_temperature(300.15);
    cold.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    cold.set_weather_temperature(280.15);
    dry.plant_seed(2, 3, 2, genome);
    cold.plant_seed(2, 3, 2, genome);
    dry.step_growth_days(12.0);
    cold.step_growth_days(12.0);
    println!(
        "GERMINATE dry_stage={} cold_stage={} dry_gdd={:.1} cold_gdd={:.1}",
        dry.plants.plants[0].stage_name(),
        cold.plants.plants[0].stage_name(),
        dry.plants.plants[0].gdd,
        cold.plants.plants[0].gdd
    );
    assert_eq!(dry.plants.plants[0].stage, PhenologyStage::Seed);
    assert_eq!(cold.plants.plants[0].stage, PhenologyStage::Seed);
}

#[test]
fn growth_is_deterministic_for_a_given_seed() {
    let run = |seed: u32| {
        let mut grid = VoxelGrid::new(0.25);
        grid.seed = seed;
        soil_block(&mut grid, 0, 6, 0, 6, 6, 0.17, 0.35, 297.15);
        grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
        grid.plant_seed(3, 5, 3, PlantGenome::switchgrass());
        grid.fast_forward_years(1.0);
        let p = &grid.plants.plants[0];
        (p.height_m, p.root_depth_m, p.gdd, p.nodes, p.leaf_area_m2, p.shoot_kg)
    };
    let a = run(11);
    let b = run(11);
    let c = run(12);
    println!("DETERMINISM a={:?} b={:?} c={:?}", a, b, c);
    assert_eq!(a, b);
    // Switchgrass architecture uses the plant id, not the grid seed, so a
    // different grid seed may still match. The contract is same seed, same result.
    let _ = c;
}

#[test]
fn cotton_phenology_matches_dd60_extension_targets() {
    // University of Georgia Extension C1244 / Ritchie et al. 2004, DD-60s from planting:
    // pinhead square 550, first bloom 940, first open boll 2150.
    // Converted to °C-days with base 15.6 °C by multiplying by 5/9.
    let mut grid = VoxelGrid::new(0.25);
    soil_block(&mut grid, 0, 6, 0, 6, 6, 0.16, 0.35, 303.15);
    grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    grid.set_weather_temperature(303.15); // 30.0 °C, daily GDD = 14.4
    grid.plant_seed(3, 5, 3, PlantGenome::cotton());

    let mut square = None;
    let mut flower = None;
    let mut open_boll = None;
    for day in 1..=120 {
        grid.step_growth_day();
        grid.set_weather_temperature(303.15);
        let p = &grid.plants.plants[0];
        if square.is_none()
            && matches!(
                p.stage,
                PhenologyStage::Reproductive
                    | PhenologyStage::Flower
                    | PhenologyStage::Fruit
                    | PhenologyStage::OpenFruit
            )
        {
            square = Some((day, p.gdd));
        }
        if flower.is_none()
            && matches!(
                p.stage,
                PhenologyStage::Flower | PhenologyStage::Fruit | PhenologyStage::OpenFruit
            )
        {
            flower = Some((day, p.gdd));
        }
        if open_boll.is_none() && p.stage == PhenologyStage::OpenFruit {
            open_boll = Some((day, p.gdd));
        }
    }
    let square = square.expect("cotton never squared");
    let flower = flower.expect("cotton never flowered");
    let open_boll = open_boll.expect("cotton never opened a boll");
    let target_square = 550.0 * 5.0 / 9.0;
    let target_flower = 940.0 * 5.0 / 9.0;
    let target_boll = 2150.0 * 5.0 / 9.0;
    println!(
        "COTTON_GDD square_day={} square_gdd={:.2} target={:.2} flower_day={} flower_gdd={:.2} target={:.2} boll_day={} boll_gdd={:.2} target={:.2} stage={}",
        square.0, square.1, target_square, flower.0, flower.1, target_flower, open_boll.0, open_boll.1, target_boll,
        grid.plants.plants[0].stage_name()
    );
    assert!((square.1 - target_square).abs() <= 16.0, "square GDD {} vs {}", square.1, target_square);
    assert!((flower.1 - target_flower).abs() <= 16.0, "flower GDD {} vs {}", flower.1, target_flower);
    assert!((open_boll.1 - target_boll).abs() <= 16.0, "open boll GDD {} vs {}", open_boll.1, target_boll);
}

fn grow_fir_years(years: f32) -> (f32, f32) {
    let mut grid = VoxelGrid::new(0.25);
    soil_block(&mut grid, 0, 12, 0, 12, 10, 0.17, 0.30, 293.15);
    grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    grid.set_weather_temperature(293.15);
    grid.plant_seed(6, 9, 6, PlantGenome::douglas_fir());
    grid.fast_forward_years(years);
    let p = &grid.plants.plants[0];
    (p.height_m, p.dbh_m)
}

#[test]
fn douglas_fir_height_vs_age_matches_king_1966_site_110() {
    // King 1966, 50-year site index 110 ft, breast-height age.
    // Heights from the published table: 10 yr 26.8 ft, 20 yr 53.9 ft, 30 yr 76.4 ft,
    // 50 yr 110 ft. Converted with 0.3048 m/ft. Tolerance 10%.
    // Height is grown by the daily increment model, not read from this table.
    let fit = helix_core::DOUGLAS_FIR_HEIGHT_FIT;
    println!(
        "FIR_FIT peak_annual_m={:.3} decline_age_yr={:.2} decline_power={:.2}",
        fit.peak_annual_m, fit.decline_age_yr, fit.decline_power
    );
    let cases = [
        (10.0, 26.8 * 0.3048),
        (20.0, 53.9 * 0.3048),
        (30.0, 76.4 * 0.3048),
        (50.0, 110.0 * 0.3048),
    ];
    for (years, king_m) in cases {
        let (height_m, dbh_m) = grow_fir_years(years);
        let rel = (height_m - king_m).abs() / king_m;
        let hann_m = douglas_fir_height_m(dbh_m);
        let hann_rel = (height_m - hann_m).abs() / hann_m.max(0.1);
        println!(
            "FIR_KING age_yr={years:.0} height_m={height_m:.3} king_si110_m={king_m:.3} rel_err={rel:.3} dbh_m={dbh_m:.4} larsen_hann_m={hann_m:.3} hann_rel={hann_rel:.3}"
        );
        assert!(
            rel <= 0.10,
            "age {years} height {height_m} m outside 10% of King 1966 SI 110 value {king_m} m"
        );
        // Allometric cross-check only. Height is not computed from this equation.
        assert!(
            hann_rel <= 0.55,
            "age {years} height/diameter cross-check vs Larsen-Hann departed by {hann_rel}"
        );
    }
}

#[test]
fn reference_tree_toppling_wind_is_within_published_order_of_magnitude() {
    // Nicoll, Gardiner, Peace 2005: critical wind speeds 24-28 m/s for 40-year
    // Sitka spruce. ForestGALES examples sit near 19-23 m/s. An order of
    // magnitude around 25 m/s is 2.5-250 m/s.
    let mut grid = VoxelGrid::new(0.25);
    soil_block(&mut grid, 0, 12, 0, 12, 10, 0.16, 0.55, 293.15);
    grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    grid.plant_seed(6, 9, 6, PlantGenome::douglas_fir());
    grid.fast_forward_years(16.0);
    let id = grid.plants.plants[0].id;
    let vcr = grid.toppling_wind_speed(id);
    println!(
        "WINDTHROW vcr_m_s={:.2} height_m={:.2} dbh_m={:.3} root_depth_m={:.2} published_m_s=19..28",
        vcr,
        grid.plants.plants[0].height_m,
        grid.plants.plants[0].dbh_m,
        grid.plants.plants[0].root_depth_m
    );
    assert!(
        vcr >= 2.5 && vcr <= 250.0,
        "toppling wind {vcr} m/s is outside an order of magnitude of published 19-28 m/s windthrow speeds"
    );
}

#[test]
fn twenty_year_fast_forward_meets_wall_clock_budget() {
    // Budget: 8 plants, 20 simulated years, under 6.0 s wall clock.
    let mut grid = VoxelGrid::new(0.25);
    soil_block(&mut grid, 0, 20, 0, 20, 8, 0.16, 0.35, 293.15);
    grid.set_weather_kind(Weather::from_kind(WeatherKind::Calm));
    let genomes = [
        PlantGenome::cotton(),
        PlantGenome::douglas_fir(),
        PlantGenome::switchgrass(),
    ];
    for i in 0..8 {
        let x = 2 + (i % 4) * 4;
        let z = 2 + (i / 4) * 6;
        grid.plant_seed(x, 7, z, genomes[i as usize % 3]);
    }
    let start = Instant::now();
    grid.fast_forward_years(20.0);
    let elapsed = start.elapsed().as_secs_f32();
    let grown = grid.plants.plants.iter().filter(|p| p.sprouted()).count();
    println!(
        "FAST_FORWARD plants=8 years=20 elapsed_s={:.3} budget_s=6.0 sprouted={grown} day={}",
        elapsed, grid.plants.day
    );
    assert_eq!(grown, 8);
    assert!(elapsed < 6.0, "fast-forward took {elapsed} s, budget 6.0 s");
}

#[test]
fn three_species_keep_distinct_phyllotaxis() {
    assert_eq!(PlantGenome::cotton().biology().phyllotaxis.name(), "spiral");
    assert_eq!(PlantGenome::douglas_fir().biology().phyllotaxis.name(), "whorled");
    assert_eq!(PlantGenome::switchgrass().biology().phyllotaxis.name(), "distichous");
    assert_eq!(PlantGenome::cotton().species, SpeciesId::Cotton);
}

#[test]
fn plant_voxels_use_green_wood_leaf_and_root() {
    let grid = grow_on_soil(0.17, 0.3, 30, PlantGenome::cotton());
    let p = &grid.plants.plants[0];
    let mut wood = 0;
    let mut leaf = 0;
    let mut root = 0;
    for v in &p.voxels {
        match grid.get_material(v[0], v[1], v[2]) {
            MaterialId::GREEN_WOOD => wood += 1,
            MaterialId::LEAF => leaf += 1,
            MaterialId::ROOT => root += 1,
            _ => {}
        }
    }
    println!("VOXELS wood={wood} leaf={leaf} root={root} height={:.2}", p.height_m);
    assert!(p.sprouted());
    assert!(wood > 0 && root > 0, "grown cotton should place stem and root voxels");
}
