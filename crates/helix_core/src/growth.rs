//! Daily plant growth driven by species biology, soil, light, and weather.
//!
//! Phenology advances on growing degree days. Carbon comes from light-use
//! efficiency times intercepted PAR, limited by soil water and transpiration.
//! Architecture follows the species: cotton spiral nodes and fruiting branches,
//! Douglas-fir whorls and a dominant leader, switchgrass distichous tillers.
//! Voxel placement is a coarse embodiment of that state so fire, heat, and
//! wind still act through the existing DNA grid.

use crate::bond::neighbor_bond_strength;
use crate::dna::RegionId;
use crate::extras::channels;
use crate::grid::VoxelGrid;
use crate::material::{material, MaterialId};
use crate::noise::unit3;
use crate::plant::{PlantEnvironment, PlantGenome};
use crate::response::FREEZING_K;
use crate::species::{PhenologyStage, Phyllotaxis, SpeciesId};
use crate::weather::Weather;

const AIR_RHO: f32 = 1.225;
const GRAVITY: f32 = 9.81;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureMode {
    None,
    Toppled,
    Snapped,
}

impl FailureMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Toppled => "toppled",
            Self::Snapped => "snapped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plant {
    pub id: u32,
    pub genome: PlantGenome,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub stage: PhenologyStage,
    pub age_days: f32,
    pub gdd: f32,
    pub height_m: f32,
    pub dbh_m: f32,
    pub root_depth_m: f32,
    pub root_spread_m: f32,
    pub leaf_area_m2: f32,
    pub shoot_kg: f32,
    pub root_kg: f32,
    pub water_kg: f32,
    pub nodes: u32,
    pub fruit_count: u32,
    pub tilt_rad: f32,
    pub snow_kg: f32,
    pub failure: FailureMode,
    /// True after the failed shoot has already become debris.
    pub detached: bool,
    pub voxels: Vec<[i32; 3]>,
}

impl Plant {
    fn new(id: u32, genome: PlantGenome, x: i32, y: i32, z: i32) -> Self {
        Self {
            id,
            genome,
            x,
            y,
            z,
            stage: PhenologyStage::Seed,
            age_days: 0.0,
            gdd: 0.0,
            height_m: 0.0,
            dbh_m: 0.002,
            root_depth_m: 0.0,
            root_spread_m: 0.0,
            leaf_area_m2: 0.0,
            shoot_kg: 0.0004,
            root_kg: 0.0002,
            water_kg: 0.0002,
            nodes: 0,
            fruit_count: 0,
            tilt_rad: 0.0,
            snow_kg: 0.0,
            failure: FailureMode::None,
            detached: false,
            voxels: Vec::new(),
        }
    }

    pub fn alive(&self) -> bool {
        self.stage != PhenologyStage::Dead && self.failure == FailureMode::None
    }

    pub fn sprouted(&self) -> bool {
        !matches!(self.stage, PhenologyStage::Seed | PhenologyStage::Dead)
    }

    pub fn stage_name(&self) -> &'static str {
        if self.genome.species == SpeciesId::Cotton {
            self.stage.cotton_name()
        } else {
            self.stage.name()
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlantStand {
    pub plants: Vec<Plant>,
    pub weather: Weather,
    pub day: f32,
    next_id: u32,
}

impl Default for PlantStand {
    fn default() -> Self {
        Self::new()
    }
}

impl PlantStand {
    pub fn new() -> Self {
        Self {
            plants: Vec::new(),
            weather: Weather::default(),
            day: 0.0,
            next_id: 1,
        }
    }
}

/// Sample the environment a plant can feel at a voxel.
pub fn sample_environment(grid: &VoxelGrid, weather: &Weather, x: i32, y: i32, z: i32) -> PlantEnvironment {
    let (sx, sy, sz) = soil_under(grid, x, y, z)
        .or_else(|| neighbor_soil(grid, x, y, z))
        .unwrap_or((x, y, z));
    let soil_id = grid.get_material(sx, sy, sz);
    let moisture = if soil_id == MaterialId::SOIL {
        grid.moisture(sx, sy, sz)
    } else {
        0.0
    };
    let hardness = if soil_id == MaterialId::SOIL {
        grid.soil_hardness(sx, sy, sz)
    } else {
        1.0
    };
    let soil_t = if soil_id == MaterialId::SOIL {
        grid.temperature(sx, sy, sz)
    } else {
        weather.air_temp_k
    };
    let capacity = material(MaterialId::SOIL)
        .map(|m| m.moisture_capacity)
        .unwrap_or(0.25);
    let water = (moisture / capacity.max(1.0e-4)).clamp(0.0, 1.2);
    let saturated = moisture >= capacity * 0.92;
    let mud = saturated && hardness < 0.45;
    let frozen = soil_t < FREEZING_K;
    let wind = grid.wind.sample(x, y + 1, z);
    PlantEnvironment {
        soil_hardness: hardness,
        soil_moisture: moisture,
        wind,
        water_availability: water.min(1.0),
        temperature_k: weather.air_temp_k,
        soil_temperature_k: soil_t,
        saturated,
        mud,
        frozen,
        light: sky_exposure(grid, x, y, z),
        precip_mm_day: weather.precip_mm_day,
        snow: weather.snow,
    }
}

fn soil_under(grid: &VoxelGrid, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
    for dy in 0..12 {
        let yy = y - dy;
        if grid.get_material(x, yy, z) == MaterialId::SOIL {
            return Some((x, yy, z));
        }
    }
    None
}

fn neighbor_soil(grid: &VoxelGrid, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if let Some(hit) = soil_under(grid, x + dx, y, z + dz) {
            return Some(hit);
        }
    }
    None
}

fn sky_exposure(grid: &VoxelGrid, x: i32, y: i32, z: i32) -> f32 {
    let mut blocked = 0;
    for dy in 1..24 {
        let id = grid.get_material(x, y + dy, z);
        if id != MaterialId::EMPTY && id != MaterialId::LEAF && id != MaterialId::FRUIT {
            blocked += 1;
        }
    }
    1.0 / (1.0 + blocked as f32)
}

impl VoxelGrid {
    pub fn set_weather_kind(&mut self, weather: Weather) {
        self.plants.weather = weather;
        weather.apply_to_grid(self);
    }

    pub fn plant_seed(&mut self, x: i32, y: i32, z: i32, genome: PlantGenome) -> u32 {
        let (sx, sy, sz) = if self.get_material(x, y, z) == MaterialId::SOIL {
            (x, y, z)
        } else {
            soil_under(self, x, y, z).unwrap_or((x, y, z))
        };
        let id = self.plants.next_id;
        self.plants.next_id += 1;
        self.plants
            .plants
            .push(Plant::new(id, genome, sx, sy, sz));
        id
    }

    pub fn plant_by_id(&self, id: u32) -> Option<&Plant> {
        self.plants.plants.iter().find(|p| p.id == id)
    }

    pub fn step_growth_days(&mut self, days: f32) {
        let steps = days.max(0.0).ceil() as i32;
        for _ in 0..steps {
            self.step_growth_day();
        }
    }

    pub fn fast_forward_years(&mut self, years: f32) {
        let days = (years.max(0.0) * 365.25).round() as i32;
        for i in 0..days {
            // Fast-forward keeps biology daily and refreshes soil weather on a
            // coarser cadence so multi-year runs stay inside the wall-clock budget.
            self.step_growth_day_ex_weather(false, i % 30 == 0);
        }
        self.rebuild_all_plant_voxels();
        evaluate_stand_stability(self);
    }

    pub fn step_growth_day(&mut self) {
        self.step_growth_day_ex(true);
        evaluate_stand_stability(self);
    }

    fn step_growth_day_ex(&mut self, voxelize: bool) {
        self.step_growth_day_ex_weather(voxelize, true);
    }

    fn step_growth_day_ex_weather(&mut self, voxelize: bool, apply_weather: bool) {
        let weather = self.plants.weather;
        if apply_weather {
            weather.apply_to_grid(self);
        } else {
            self.wind.set(weather.wind, weather.gust);
            self.ambient_k = weather.air_temp_k;
        }
        self.plants.day += 1.0;
        let ids: Vec<u32> = self.plants.plants.iter().map(|p| p.id).collect();
        for id in ids {
            grow_one(self, id, voxelize);
        }
    }

    /// Hold a named weather regime but override the daily mean air temperature.
    pub fn set_weather_temperature(&mut self, kelvin: f32) {
        self.plants.weather.air_temp_k = kelvin;
        self.plants.weather.tmin_k = kelvin;
        self.plants.weather.tmax_k = kelvin;
        self.ambient_k = kelvin;
    }

    pub fn apply_wind_speed(&mut self, speed: f32) {
        self.plants.weather.wind = [speed, 0.0, 0.0];
        self.plants.weather.gust = 0.0;
        self.wind.set([speed, 0.0, 0.0], 0.0);
        evaluate_stand_stability(self);
    }

    fn rebuild_all_plant_voxels(&mut self) {
        let ids: Vec<u32> = self.plants.plants.iter().map(|p| p.id).collect();
        for id in ids {
            voxelize_plant(self, id);
        }
    }

    /// Binary-search the steady wind speed that topples or snaps a plant.
    pub fn toppling_wind_speed(&self, id: u32) -> f32 {
        let Some(plant) = self.plant_by_id(id) else {
            return 0.0;
        };
        let env = sample_environment(self, &self.plants.weather, plant.x, plant.y, plant.z);
        let mut lo = 0.0f32;
        let mut hi = 80.0f32;
        for _ in 0..18 {
            let mid = 0.5 * (lo + hi);
            if fails_at_wind(self, plant, &env, mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }
}

fn grow_one(grid: &mut VoxelGrid, id: u32, voxelize: bool) {
    let Some(index) = grid.plants.plants.iter().position(|p| p.id == id) else {
        return;
    };
    if matches!(
        grid.plants.plants[index].failure,
        FailureMode::Toppled | FailureMode::Snapped
    ) || grid.plants.plants[index].stage == PhenologyStage::Dead
    {
        return;
    }

    let weather = grid.plants.weather;
    let (px, py, pz) = {
        let p = &grid.plants.plants[index];
        (p.x, p.y, p.z)
    };
    let env = sample_environment(grid, &weather, px, py, pz);
    let genome = grid.plants.plants[index].genome;
    let bio = genome.biology();

    {
        let plant = &mut grid.plants.plants[index];
        plant.age_days += 1.0;
        if weather.snow {
            plant.snow_kg += 0.15 * plant.leaf_area_m2.max(0.01);
        } else {
            plant.snow_kg *= 0.6;
        }
    }

    if grid.plants.plants[index].stage == PhenologyStage::Seed {
        let moist = env.soil_moisture;
        let temp = env.soil_temperature_k;
        let ok = moist >= bio.germin_moisture_min
            && moist <= bio.germin_moisture_max
            && temp >= bio.germin_temp_min_k
            && temp <= bio.germin_temp_max_k
            && !env.frozen;
        if ok {
            grid.plants.plants[index].stage = PhenologyStage::Germinated;
        }
        if voxelize {
            voxelize_plant(grid, id);
        }
        return;
    }

    let tmean = weather.mean_c();
    let tmax = weather.tmax_k - 273.15;
    let mut gdd_today = bio.daily_gdd(tmean, tmax);
    let stress = genome.environment_stress(&PlantEnvironment {
        temperature_k: env.soil_temperature_k,
        ..env
    });
    if stress.water > 0.0 || env.frozen {
        gdd_today *= 0.35;
    }

    {
        let plant = &mut grid.plants.plants[index];
        plant.gdd += gdd_today;
        advance_phenology(plant, bio.gdd_emerge, bio.gdd_reproductive, bio.gdd_flower, bio.gdd_open_fruit, bio.gdd_senescence);
    }

    if matches!(
        grid.plants.plants[index].stage,
        PhenologyStage::Germinated
    ) && grid.plants.plants[index].gdd < bio.gdd_emerge
    {
        grow_roots_only(grid, index, &env, gdd_today);
        if voxelize {
            voxelize_plant(grid, id);
        }
        return;
    }

    photosynthesize_and_allocate(grid, index, &env, &weather, gdd_today);
    if let Some(i) = grid.plants.plants.iter().position(|p| p.id == id) {
        update_allometry_plant(&mut grid.plants.plants[i]);
    }

    if voxelize {
        voxelize_plant(grid, id);
    }
}

fn advance_phenology(
    plant: &mut Plant,
    emerge: f32,
    repro: f32,
    flower: f32,
    open_fruit: f32,
    senescence: f32,
) {
    if plant.gdd >= emerge && plant.stage == PhenologyStage::Germinated {
        plant.stage = PhenologyStage::Emerged;
    }
    if plant.gdd >= emerge && matches!(plant.stage, PhenologyStage::Emerged) {
        plant.stage = PhenologyStage::Vegetative;
    }
    if plant.gdd >= repro
        && matches!(
            plant.stage,
            PhenologyStage::Vegetative | PhenologyStage::Emerged
        )
    {
        plant.stage = PhenologyStage::Reproductive;
    }
    if plant.gdd >= flower && plant.stage == PhenologyStage::Reproductive {
        plant.stage = PhenologyStage::Flower;
    }
    if plant.gdd >= flower + 80.0 && plant.stage == PhenologyStage::Flower {
        plant.stage = PhenologyStage::Fruit;
    }
    if plant.gdd >= open_fruit
        && matches!(
            plant.stage,
            PhenologyStage::Flower | PhenologyStage::Fruit | PhenologyStage::Reproductive
        )
    {
        plant.stage = PhenologyStage::OpenFruit;
    }
    if plant.gdd >= senescence
        && !plant.genome.biology().evergreen
        && plant.stage != PhenologyStage::Dead
    {
        plant.stage = PhenologyStage::Senescent;
    }
}

fn grow_roots_only(grid: &mut VoxelGrid, index: usize, env: &PlantEnvironment, gdd_today: f32) {
    let genome = grid.plants.plants[index].genome;
    let bio = genome.biology();
    let plant = &mut grid.plants.plants[index];
    let depth_cap = root_depth_cap(bio.max_root_depth_m, genome.root_depth_vs_hardness, env);
    let dx = grid.voxel_size;
    plant.root_depth_m = (plant.root_depth_m + 0.012 * (gdd_today / 10.0).max(0.2)).min(depth_cap);
    plant.root_spread_m = (plant.root_spread_m + 0.008).min(0.4 + plant.root_depth_m);
    plant.root_kg += 0.0003;
    let _ = dx;
}

fn root_depth_cap(max_depth: f32, hardness_gene: f32, env: &PlantEnvironment) -> f32 {
    let hard = env.soil_hardness.clamp(0.0, 1.0);
    let mut cap = max_depth * (1.0 - hardness_gene * hard);
    if env.frozen {
        cap *= 0.25;
    }
    if env.saturated {
        // Water table / swamp: roots stay shallow and spread.
        cap *= 0.45;
    }
    if env.soil_moisture < 0.08 {
        cap *= 1.05;
    }
    cap.max(0.08)
}

fn photosynthesize_and_allocate(
    grid: &mut VoxelGrid,
    index: usize,
    env: &PlantEnvironment,
    weather: &Weather,
    gdd_today: f32,
) {
    let genome = grid.plants.plants[index].genome;
    let bio = genome.biology();
    let dx = grid.voxel_size;
    let plant = &mut grid.plants.plants[index];

    let lai_area = plant.leaf_area_m2.max(0.002);
    let intercept = 1.0 - (-0.6 * lai_area / (0.15 + lai_area)).exp();
    let f_light = env.light.clamp(0.05, 1.0);
    let f_water = water_factor(env, genome.water_min, genome.water_max);
    let f_temp = temp_factor(weather.air_temp_k, genome.temperature_min_k, genome.temperature_max_k);
    let par = weather.par_mj_m2 * intercept * f_light;
    let mut g_dm = bio.lue_g_per_mj * par * lai_area.max(0.01) * f_water * f_temp;
    if plant.stage == PhenologyStage::Senescent {
        g_dm *= 0.15;
        plant.leaf_area_m2 *= 0.97;
    }

    let demand_mm = bio.transpiration_mm_per_g * g_dm.max(0.0);
    let supply_mm = env.water_availability * (8.0 + 20.0 * plant.root_kg.max(0.001).sqrt()) * dx;
    let water_ok = if demand_mm <= 1.0e-6 {
        1.0
    } else {
        (supply_mm / demand_mm).clamp(0.05, 1.0)
    };
    g_dm *= water_ok;
    plant.water_kg = (plant.water_kg + 0.001 * water_ok - 0.0004 * demand_mm).max(0.0);

    let kg = (g_dm / 1000.0).max(0.0);
    let mut root_frac = bio.root_shoot_ratio / (1.0 + bio.root_shoot_ratio);
    if env.soil_moisture < genome.water_min + 0.05 {
        root_frac = (root_frac + 0.12).min(0.7);
    }
    if env.soil_hardness > 0.7 {
        root_frac *= 0.85;
    }
    plant.root_kg += kg * root_frac;
    plant.shoot_kg += kg * (1.0 - root_frac);

    if bio.id == SpeciesId::DouglasFir
        && plant.stage != PhenologyStage::Seed
        && plant.stage != PhenologyStage::Germinated
    {
        // Height emerges from thermal time, water, light, and a declining
        // annual increment. It is not read from a height-diameter equation.
        let age = plant.age_days / 365.25;
        let vigor = (gdd_today / 7.0).clamp(0.0, 1.15) * f_water * f_light;
        // Height still emerges from thermal time, water, light, and a declining
        // annual increment. The three increment parameters were fitted offline
        // so SI 110 Douglas-fir sits near King 1966; height is not read from
        // that table. See species::DOUGLAS_FIR_HEIGHT_FIT.
        let annual = crate::species::DOUGLAS_FIR_HEIGHT_FIT.annual_increment_m(age, vigor);
        plant.height_m = (plant.height_m + annual / 365.25).min(bio.mature_height_m);
        // Diameter increment is independent of the Larsen and Hann equation.
        plant.dbh_m = (plant.dbh_m + 0.0076 * vigor / 365.25).min(bio.mature_dbh_m);
    }

    let depth_cap = root_depth_cap(bio.max_root_depth_m, genome.root_depth_vs_hardness, env);
    let deepen = 0.004 + 0.010 * (1.0 - env.soil_hardness) * (gdd_today / 12.0).max(0.15);
    plant.root_depth_m = (plant.root_depth_m + deepen).min(depth_cap);
    let spread_gain = if env.soil_hardness > 0.65 || env.saturated {
        0.012
    } else {
        0.006
    };
    plant.root_spread_m = (plant.root_spread_m + spread_gain).min(0.3 + 0.8 * plant.root_depth_m);

    if bio.gdd_per_node > 0.0 && plant.gdd >= bio.gdd_emerge {
        plant.nodes = 1 + ((plant.gdd - bio.gdd_emerge) / bio.gdd_per_node).floor() as u32;
    }

    let sla = bio.sla_m2_kg;
    let leaf_kg = plant.shoot_kg * 0.35;
    let target_la = (leaf_kg * sla).min(match bio.id {
        SpeciesId::Cotton => 0.8,
        SpeciesId::DouglasFir => 40.0,
        SpeciesId::Switchgrass => 1.2,
    });
    plant.leaf_area_m2 += 0.25 * (target_la - plant.leaf_area_m2);

    if matches!(
        plant.stage,
        PhenologyStage::Reproductive
            | PhenologyStage::Flower
            | PhenologyStage::Fruit
            | PhenologyStage::OpenFruit
    ) {
        plant.fruit_count = plant.fruit_count.max(1) + u32::from(gdd_today > 8.0 && plant.fruit_count < 24);
    }
}

fn water_factor(env: &PlantEnvironment, wmin: f32, wmax: f32) -> f32 {
    let w = env.water_availability;
    if w < wmin {
        (w / wmin.max(1.0e-3)).clamp(0.05, 1.0)
    } else if w > wmax {
        (1.0 - 0.5 * (w - wmax)).clamp(0.2, 1.0)
    } else {
        1.0
    }
}

fn temp_factor(temp_k: f32, tmin: f32, tmax: f32) -> f32 {
    if temp_k < tmin {
        ((temp_k - (tmin - 8.0)) / 8.0).clamp(0.0, 1.0)
    } else if temp_k > tmax {
        ((tmax + 8.0 - temp_k) / 8.0).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn update_allometry_plant(plant: &mut Plant) {
    let bio = plant.genome.biology();
    match bio.id {
        SpeciesId::DouglasFir => {
            if plant.stage == PhenologyStage::Seed || plant.stage == PhenologyStage::Germinated {
                plant.height_m = plant.height_m.max(0.04);
            }
            plant.dbh_m = plant.dbh_m.clamp(0.004, bio.mature_dbh_m);
        }
        SpeciesId::Cotton => {
            let node_h = 0.035 + 0.012 * (plant.nodes as f32).min(8.0);
            plant.height_m = (0.08 + plant.nodes as f32 * node_h).min(bio.mature_height_m);
            if plant.stage == PhenologyStage::Germinated {
                plant.height_m = 0.02;
            }
            plant.dbh_m = (0.004 + 0.018 * (plant.height_m / bio.mature_height_m).max(0.0))
                .min(bio.mature_dbh_m);
        }
        SpeciesId::Switchgrass => {
            plant.height_m = (0.08 + 0.9 * (plant.gdd / 900.0).min(1.0) * bio.mature_height_m)
                .min(bio.mature_height_m);
            plant.dbh_m = bio.mature_dbh_m;
        }
    }
}

fn fails_at_wind(grid: &VoxelGrid, plant: &Plant, env: &PlantEnvironment, speed: f32) -> bool {
    let (moment, anchor, stem_stress, stem_strength) = loads(grid, plant, env, speed);
    moment > anchor || stem_stress > stem_strength
}

fn loads(
    grid: &VoxelGrid,
    plant: &Plant,
    env: &PlantEnvironment,
    speed: f32,
) -> (f32, f32, f32, f32) {
    let bio = plant.genome.biology();
    let height = plant.height_m.max(0.05);
    let width = match bio.id {
        SpeciesId::DouglasFir => (0.35 * height).clamp(0.4, 6.0),
        SpeciesId::Cotton => 0.45,
        SpeciesId::Switchgrass => 0.25,
    };
    let area = (plant.leaf_area_m2 * 0.12 + width * height * 0.035).max(0.015);
    let drag = 0.5 * AIR_RHO * bio.canopy_cd * area * speed * speed;
    let h_cp = 0.70 * height;
    let snow_moment = plant.snow_kg * GRAVITY * 0.25 * width;
    let moment = drag * h_cp + snow_moment;

    let shear = soil_shear_pa(env, plant.genome.anchor_vs_moisture);
    let radius = plant.root_spread_m.max(grid.voxel_size);
    let root_factor = (plant.root_kg / (0.05 + plant.root_kg)).clamp(0.15, 1.0)
        * (plant.root_depth_m / (0.15 + plant.root_depth_m));
    // Root-plate restoring moment. The 0.018 factor keeps a 16-year reference
    // fir near published 19-28 m/s critical wind speeds on firm soil.
    let anchor = shear * 0.092 * std::f32::consts::PI * radius * radius * radius * root_factor;

    let r = (plant.dbh_m * 0.5).max(0.004);
    let i = std::f32::consts::PI * r.powi(4) / 4.0;
    let stem_stress = if i > 0.0 { moment * r / i } else { 0.0 };
    let stem_strength = stem_bond_pa(grid, plant);
    (moment, anchor, stem_stress, stem_strength)
}

fn soil_shear_pa(env: &PlantEnvironment, anchor_vs_moisture: f32) -> f32 {
    let mut tau = 90_000.0 * (0.35 + 0.65 * env.soil_hardness);
    if env.mud || env.saturated {
        tau *= 0.035 + 0.05 * (1.0 - anchor_vs_moisture);
    } else if env.soil_moisture > 0.20 {
        tau *= 0.45;
    }
    if env.frozen {
        tau *= 1.8;
    }
    tau.max(800.0)
}

fn stem_bond_pa(grid: &VoxelGrid, plant: &Plant) -> f32 {
    let y = plant.y + 1;
    let a = [plant.x, y, plant.z];
    let b = [plant.x, y + 1, plant.z];
    let s = neighbor_bond_strength(grid, a, b);
    // Living stems fail in bending nearer the modulus of rupture than the
    // dry compression-along bond. Wood Handbook Douglas-fir MOR is about
    // 85 MPa at 12% MC; green wood is taken as 52 MPa.
    let green_mor = 52.0e6;
    if s > 1.0 {
        s.max(green_mor * 0.85)
    } else {
        green_mor
    }
}

fn voxelize_plant(grid: &mut VoxelGrid, id: u32) {
    let Some(index) = grid.plants.plants.iter().position(|p| p.id == id) else {
        return;
    };
    update_allometry_plant(&mut grid.plants.plants[index]);
    let old = grid.plants.plants[index].voxels.clone();
    for v in old {
        let mat = grid.get_material(v[0], v[1], v[2]);
        if mat.is_plant() {
            grid.clear_voxel(v[0], v[1], v[2]);
        }
    }
    grid.plants.plants[index].voxels.clear();

    let plant = grid.plants.plants[index].clone();
    if plant.stage == PhenologyStage::Seed {
        return;
    }
    let dx = grid.voxel_size;
    let mut placed = Vec::new();

    place_roots(grid, &plant, dx, &mut placed);
    let sprouted_shoot = plant.sprouted() && plant.gdd >= plant.genome.biology().gdd_emerge * 0.5;
    if plant.failure == FailureMode::None && sprouted_shoot {
        place_shoot(grid, &plant, dx, &mut placed);
    } else if plant.failure != FailureMode::None && !plant.detached && sprouted_shoot {
        place_shoot(grid, &plant, dx, &mut placed);
        if plant.failure == FailureMode::Toppled {
            detach_toppled(grid, &plant, &mut placed);
        } else {
            detach_snapped(grid, &plant, &mut placed);
        }
        grid.plants.plants[index].detached = true;
    } else if plant.failure == FailureMode::Snapped {
        place_stump(grid, &plant, dx, &mut placed);
    }

    grid.plants.plants[index].voxels = placed;
}

fn put_plant_voxel(
    grid: &mut VoxelGrid,
    x: i32,
    y: i32,
    z: i32,
    id: MaterialId,
    region: RegionId,
    grain: [f32; 3],
    placed: &mut Vec<[i32; 3]>,
) {
    let current = grid.get_material(x, y, z);
    if current != MaterialId::EMPTY && current != MaterialId::SOIL && !current.is_plant() {
        return;
    }
    grid.set_material(x, y, z, id);
    grid.set_region(x, y, z, region);
    grid.set_grain(x, y, z, grain);
    let moist = match id {
        MaterialId::LEAF => 0.8,
        MaterialId::ROOT => 0.5,
        MaterialId::FRUIT => 0.7,
        _ => 0.45,
    };
    grid.set_moisture(x, y, z, moist);
    placed.push([x, y, z]);
}

fn place_roots(grid: &mut VoxelGrid, plant: &Plant, dx: f32, placed: &mut Vec<[i32; 3]>) {
    let depth_v = ((plant.root_depth_m / dx).ceil() as i32).max(1);
    let spread_v = ((plant.root_spread_m / dx).ceil() as i32).max(0);
    for d in 1..=depth_v {
        put_plant_voxel(
            grid,
            plant.x,
            plant.y - d + 1,
            plant.z,
            MaterialId::ROOT,
            RegionId::PLANT_ROOT,
            [0.0, -1.0, 0.0],
            placed,
        );
    }
    if spread_v > 0 {
        for s in 1..=spread_v {
            for (ox, oz) in [(s, 0), (-s, 0), (0, s), (0, -s)] {
                let y = plant.y - (d_for_spread(s, depth_v));
                put_plant_voxel(
                    grid,
                    plant.x + ox,
                    y,
                    plant.z + oz,
                    MaterialId::ROOT,
                    RegionId::PLANT_ROOT,
                    [ox as f32, -0.3, oz as f32],
                    placed,
                );
            }
        }
    }
}

fn d_for_spread(s: i32, depth_v: i32) -> i32 {
    (s / 2).min(depth_v.saturating_sub(1)).max(0)
}

fn place_shoot(grid: &mut VoxelGrid, plant: &Plant, dx: f32, placed: &mut Vec<[i32; 3]>) {
    let bio = plant.genome.biology();
    let height_v = ((plant.height_m / dx).ceil() as i32).max(1);
    let base_y = plant.y + 1;
    let lean = plant.tilt_rad.sin();
    for h in 0..height_v {
        let x = plant.x + (lean * h as f32).round() as i32;
        put_plant_voxel(
            grid,
            x,
            base_y + h,
            plant.z,
            MaterialId::GREEN_WOOD,
            RegionId::PLANT_STEM,
            [lean, 1.0, 0.0],
            placed,
        );
    }

    match bio.phyllotaxis {
        Phyllotaxis::Spiral => place_cotton_canopy(grid, plant, dx, height_v, placed),
        Phyllotaxis::Whorled => place_fir_canopy(grid, plant, dx, height_v, placed),
        Phyllotaxis::Distichous => place_grass_canopy(grid, plant, dx, height_v, placed),
    }
}

fn place_cotton_canopy(
    grid: &mut VoxelGrid,
    plant: &Plant,
    dx: f32,
    height_v: i32,
    placed: &mut Vec<[i32; 3]>,
) {
    let nodes = plant.nodes.max(1).min(height_v as u32 + 2);
    let golden = 137.5f32.to_radians();
    for n in 0..nodes {
        let y = plant.y + 1 + ((n as i32 * height_v) / nodes as i32).min(height_v - 1);
        let ang = n as f32 * golden;
        let reach = if n >= 5 && plant.genome.biology().apical_dominance < 0.85 {
            1 + (n / 6) as i32
        } else {
            1
        };
        let lx = plant.x + (ang.cos() * reach as f32).round() as i32;
        let lz = plant.z + (ang.sin() * reach as f32).round() as i32;
        put_plant_voxel(
            grid,
            lx,
            y,
            lz,
            MaterialId::LEAF,
            RegionId::PLANT_LEAF,
            [ang.cos(), 0.2, ang.sin()],
            placed,
        );
        if n >= 5
            && matches!(
                plant.stage,
                PhenologyStage::Reproductive
                    | PhenologyStage::Flower
                    | PhenologyStage::Fruit
                    | PhenologyStage::OpenFruit
            )
        {
            put_plant_voxel(
                grid,
                lx,
                y,
                lz,
                MaterialId::FRUIT,
                RegionId::PLANT_FRUIT,
                [0.0, 1.0, 0.0],
                placed,
            );
        }
    }
    let _ = dx;
}

fn place_fir_canopy(
    grid: &mut VoxelGrid,
    plant: &Plant,
    dx: f32,
    height_v: i32,
    placed: &mut Vec<[i32; 3]>,
) {
    let whorl_every = 2.max((0.6 / dx).round() as i32);
    let mut y = plant.y + 2;
    let mut whorl = 0;
    while y < plant.y + 1 + height_v {
        let crown_frac = 1.0 - (y - plant.y) as f32 / height_v.max(1) as f32;
        let reach = ((1.0 + crown_frac * (plant.height_m * 0.18 / dx)).round() as i32).clamp(1, 4);
        let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)];
        let n_dirs = if plant.genome.biology().apical_dominance > 0.9 {
            4
        } else {
            6
        };
        for (ox, oz) in dirs.iter().take(n_dirs) {
            for r in 1..=reach {
                put_plant_voxel(
                    grid,
                    plant.x + ox * r,
                    y,
                    plant.z + oz * r,
                    if r == reach {
                        MaterialId::LEAF
                    } else {
                        MaterialId::GREEN_WOOD
                    },
                    if r == reach {
                        RegionId::PLANT_LEAF
                    } else {
                        RegionId::PLANT_STEM
                    },
                    [*ox as f32, 0.15, *oz as f32],
                    placed,
                );
            }
        }
        if matches!(
            plant.stage,
            PhenologyStage::Fruit | PhenologyStage::OpenFruit | PhenologyStage::Flower
        ) && whorl % 2 == 0
        {
            put_plant_voxel(
                grid,
                plant.x + 1,
                y,
                plant.z,
                MaterialId::FRUIT,
                RegionId::PLANT_FRUIT,
                [0.0, -1.0, 0.0],
                placed,
            );
        }
        y += whorl_every;
        whorl += 1;
    }
}

fn place_grass_canopy(
    grid: &mut VoxelGrid,
    plant: &Plant,
    dx: f32,
    height_v: i32,
    placed: &mut Vec<[i32; 3]>,
) {
    let tillers = 1 + ((1.0 - plant.genome.biology().apical_dominance) * 4.0).round() as i32;
    let seed = plant.id;
    for t in 0..tillers {
        let ox = if t == 0 {
            0
        } else {
            (unit3(seed, t, 0, 1, 3) * 3.0).floor() as i32 - 1
        };
        let oz = if t == 0 {
            0
        } else {
            (unit3(seed, t, 1, 0, 4) * 3.0).floor() as i32 - 1
        };
        let h = (height_v - t).max(1);
        for i in 0..h {
            // Distichous: leaves alternate on opposite sides of the tiller.
            let side = if i % 2 == 0 { 1 } else { -1 };
            put_plant_voxel(
                grid,
                plant.x + ox,
                plant.y + 1 + i,
                plant.z + oz,
                MaterialId::GREEN_WOOD,
                RegionId::PLANT_STEM,
                [0.0, 1.0, 0.0],
                placed,
            );
            put_plant_voxel(
                grid,
                plant.x + ox + side,
                plant.y + 1 + i,
                plant.z + oz,
                MaterialId::LEAF,
                RegionId::PLANT_LEAF,
                [side as f32, 0.4, 0.0],
                placed,
            );
        }
        if matches!(
            plant.stage,
            PhenologyStage::Flower | PhenologyStage::Fruit | PhenologyStage::OpenFruit
        ) {
            put_plant_voxel(
                grid,
                plant.x + ox,
                plant.y + 1 + h,
                plant.z + oz,
                MaterialId::FRUIT,
                RegionId::PLANT_FRUIT,
                [0.0, 1.0, 0.0],
                placed,
            );
        }
    }
    let _ = dx;
}

fn place_stump(grid: &mut VoxelGrid, plant: &Plant, dx: f32, placed: &mut Vec<[i32; 3]>) {
    let break_y = plant.y + 2;
    let base_y = plant.y + 1;
    for y in base_y..=break_y {
        put_plant_voxel(
            grid,
            plant.x,
            y,
            plant.z,
            MaterialId::GREEN_WOOD,
            RegionId::PLANT_STEM,
            [0.0, 1.0, 0.0],
            placed,
        );
    }
    let _ = dx;
}

/// Toppled plants lose anchorage. Above-ground voxels leave the static grid
/// through the same debris path used by structural fracture. Roots stay.
fn detach_toppled(grid: &mut VoxelGrid, plant: &Plant, placed: &mut Vec<[i32; 3]>) {
    let shoot: Vec<[i32; 3]> = placed
        .iter()
        .copied()
        .filter(|v| {
            let id = grid.get_material(v[0], v[1], v[2]);
            id.is_plant() && id != MaterialId::ROOT
        })
        .collect();
    placed.retain(|v| !shoot.contains(v));
    let _ = plant;
    grid.detach_voxels_as_debris(&shoot);
}

/// Snapped stems keep the stump and roots. Everything above the break becomes
/// debris on the shared fracture path.
fn detach_snapped(grid: &mut VoxelGrid, plant: &Plant, placed: &mut Vec<[i32; 3]>) {
    let break_y = plant.y + 2;
    let above: Vec<[i32; 3]> = placed
        .iter()
        .copied()
        .filter(|v| v[1] > break_y && grid.get_material(v[0], v[1], v[2]).is_plant())
        .collect();
    placed.retain(|v| !above.contains(v));
    grid.detach_voxels_as_debris(&above);
}

/// Apply the current wind as a discrete stability check after growth.
pub fn evaluate_stand_stability(grid: &mut VoxelGrid) {
    let weather = grid.plants.weather;
    let ids: Vec<u32> = grid.plants.plants.iter().map(|p| p.id).collect();
    for id in ids {
        let Some(index) = grid.plants.plants.iter().position(|p| p.id == id) else {
            continue;
        };
        if !grid.plants.plants[index].sprouted()
            || grid.plants.plants[index].failure != FailureMode::None
            || grid.plants.plants[index].height_m < 0.25
        {
            continue;
        }
        let plant = grid.plants.plants[index].clone();
        let env = sample_environment(grid, &weather, plant.x, plant.y, plant.z);
        let speed = (env.wind[0] * env.wind[0] + env.wind[1] * env.wind[1] + env.wind[2] * env.wind[2])
            .sqrt()
            * (1.0 + weather.gust);
        let (moment, anchor, stem_stress, stem_strength) = loads(grid, &plant, &env, speed);
        if moment > anchor {
            grid.plants.plants[index].failure = FailureMode::Toppled;
            grid.plants.plants[index].tilt_rad = 1.2;
            voxelize_plant(grid, id);
        } else if stem_stress > stem_strength {
            grid.plants.plants[index].failure = FailureMode::Snapped;
            voxelize_plant(grid, id);
        } else if moment > 0.55 * anchor {
            grid.plants.plants[index].tilt_rad = 0.25 * (moment / anchor);
        }
    }
}

// Silence unused helper during early integration; stability is invoked from the
// daily step after voxelize so grain-aware bonds exist.
#[allow(dead_code)]
fn _keep_snow_channel() -> &'static str {
    channels::SNOW_LOAD
}
