use godot::prelude::*;
use helix_core::material::{material_by_name, MaterialId};
use helix_core::{sample_environment, DnaRanges, PlantGenome, RegionId, VoxelGrid, Weather, WeatherKind};

#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixVoxelGrid {
    pub(crate) grid: VoxelGrid,
}

#[godot_api]
impl HelixVoxelGrid {
    #[func]
    fn configure(&mut self, voxel_size: f32, sim_hz: f32, seed: i64) {
        self.grid = VoxelGrid::new(voxel_size);
        if sim_hz > 0.0 {
            self.grid.sim_hz = sim_hz;
        }
        self.grid.seed = seed as u32;
        self.grid.wind.seed = seed as u32;
    }

    #[func]
    fn set_material(&mut self, x: i32, y: i32, z: i32, material: GString) {
        if let Some(mat) = material_by_name(&material.to_string()) {
            self.grid.set_material(x, y, z, mat.id);
        }
    }

    #[func]
    fn get_material(&self, x: i32, y: i32, z: i32) -> GString {
        let id = self.grid.get_material(x, y, z);
        let name = helix_core::material(id).map(|m| m.name).unwrap_or("empty");
        GString::from(name)
    }

    #[func]
    fn set_region(&mut self, x: i32, y: i32, z: i32, region: i32) {
        self.grid
            .set_region(x, y, z, RegionId(region.max(0) as u16));
    }

    #[func]
    fn get_region(&self, x: i32, y: i32, z: i32) -> i32 {
        self.grid.region(x, y, z).0 as i32
    }

    #[func]
    fn generate_dna(&mut self, x: i32, y: i32, z: i32) {
        let id = self.grid.get_material(x, y, z);
        if id == MaterialId::EMPTY {
            return;
        }
        let ranges = DnaRanges::for_material(id);
        self.grid.generate_dna_at(x, y, z, &ranges);
    }

    #[func]
    fn sample_dna(&self, x: i32, y: i32, z: i32) -> VarDictionary {
        let dna = self.grid.sample_dna(x, y, z);
        let mut dict = VarDictionary::new();
        let mat_name = helix_core::material(dna.material)
            .map(|m| m.name)
            .unwrap_or("empty");
        dict.set("material", mat_name);
        dict.set("class", dna.class.name());
        dict.set("region", dna.region.0 as i32);
        dict.set("region_name", dna.region.name());
        dict.set("temperature", dna.temperature);
        dict.set("moisture", dna.moisture);
        dict.set("fuel_mass", dna.fuel_mass);
        dict.set("density", dna.density);
        dict.set("strength", dna.strength);
        dict.set(
            "grain",
            Vector3::new(dna.grain[0], dna.grain[1], dna.grain[2]),
        );
        dict.set("char_fraction", dna.char_fraction);
        dict.set("burning", dna.burning);
        dict.set("phase", dna.phase.name());
        dict.set("liquid_frac", dna.liquid_frac);
        dict.set("vapor_frac", dna.vapor_frac);
        dict
    }

    #[func]
    fn set_temperature(&mut self, x: i32, y: i32, z: i32, kelvin: f32) {
        self.grid.set_temperature(x, y, z, kelvin);
    }

    #[func]
    fn get_temperature(&self, x: i32, y: i32, z: i32) -> f32 {
        self.grid.temperature(x, y, z)
    }

    #[func]
    fn set_moisture(&mut self, x: i32, y: i32, z: i32, moisture: f32) {
        self.grid.set_moisture(x, y, z, moisture);
    }

    #[func]
    fn add_face_heat(&mut self, x: i32, y: i32, z: i32, face: i32, flux: f32) {
        self.grid
            .add_face_heat(x, y, z, face.clamp(0, 5) as u8, flux);
    }

    #[func]
    fn clear_face_heat(&mut self) {
        self.grid.clear_face_heat();
    }

    #[func]
    fn set_wind(&mut self, velocity: Vector3, gust_amplitude: f32) {
        self.grid
            .wind
            .set([velocity.x, velocity.y, velocity.z], gust_amplitude);
    }

    #[func]
    fn step(&mut self) {
        self.grid.step();
    }

    #[func]
    fn step_seconds(&mut self, seconds: f32) {
        self.grid.step_seconds(seconds);
    }

    #[func]
    fn get_time(&self) -> f64 {
        self.grid.time_s
    }

    #[func]
    fn burning_count(&self) -> i32 {
        self.grid.burning_count() as i32
    }

    #[func]
    fn max_temperature(&self) -> f32 {
        self.grid.max_temperature()
    }

    #[func]
    fn set_combustion_enabled(&mut self, enabled: bool) {
        self.grid.combustion_enabled = enabled;
    }

    #[func]
    fn set_soil(&mut self, x: i32, y: i32, z: i32, moisture: f32, hardness: f32, kelvin: f32) {
        self.grid.set_soil(x, y, z, moisture, hardness, kelvin);
    }

    #[func]
    fn set_weather(&mut self, kind: GString) -> bool {
        if let Some(weather) = WeatherKind::from_name(&kind.to_string()) {
            self.grid.set_weather_kind(Weather::from_kind(weather));
            true
        } else {
            false
        }
    }

    #[func]
    fn set_weather_temperature(&mut self, kelvin: f32) {
        self.grid.set_weather_temperature(kelvin);
    }

    #[func]
    fn plant_seed(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        genome: Gd<crate::plant::HelixPlantGenome>,
    ) -> i32 {
        self.plant_seed_genome(x, y, z, genome.bind().genome)
    }

    #[func]
    fn step_growth_days(&mut self, days: f32) {
        self.grid.step_growth_days(days);
    }

    #[func]
    fn fast_forward_years(&mut self, years: f32) {
        self.grid.fast_forward_years(years);
    }

    #[func]
    fn plant_count(&self) -> i32 {
        self.grid.plants.plants.len() as i32
    }

    #[func]
    pub(crate) fn plant_state(&self, id: i32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(plant) = self.grid.plant_by_id(id as u32) else {
            dict.set("found", false);
            return dict;
        };
        dict.set("found", true);
        dict.set("id", plant.id as i32);
        dict.set("species", plant.genome.species.name());
        dict.set("stage", plant.stage_name());
        dict.set("gdd", plant.gdd);
        dict.set("age_days", plant.age_days);
        dict.set("height_m", plant.height_m);
        dict.set("dbh_m", plant.dbh_m);
        dict.set("root_depth_m", plant.root_depth_m);
        dict.set("root_spread_m", plant.root_spread_m);
        dict.set("leaf_area_m2", plant.leaf_area_m2);
        dict.set("shoot_kg", plant.shoot_kg);
        dict.set("root_kg", plant.root_kg);
        dict.set("failure", plant.failure.name());
        dict.set("sprouted", plant.sprouted());
        dict.set("voxel_count", plant.voxels.len() as i32);
        dict
    }

    #[func]
    fn sample_plant_environment(&self, x: i32, y: i32, z: i32) -> VarDictionary {
        let env = sample_environment(&self.grid, &self.grid.plants.weather, x, y, z);
        let mut dict = VarDictionary::new();
        dict.set("soil_hardness", env.soil_hardness);
        dict.set("soil_moisture", env.soil_moisture);
        dict.set("water_availability", env.water_availability);
        dict.set("temperature_k", env.temperature_k);
        dict.set("soil_temperature_k", env.soil_temperature_k);
        dict.set("saturated", env.saturated);
        dict.set("mud", env.mud);
        dict.set("frozen", env.frozen);
        dict.set("light", env.light);
        dict.set("precip_mm_day", env.precip_mm_day);
        dict.set(
            "wind",
            Vector3::new(env.wind[0], env.wind[1], env.wind[2]),
        );
        dict
    }

    #[func]
    fn occupied_bounds(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        if let Some((min, max)) = self.grid.occupied_bounds() {
            dict.set("min", Vector3i::new(min[0], min[1], min[2]));
            dict.set("max", Vector3i::new(max[0], max[1], max[2]));
        }
        dict
    }

    #[func]
    fn anchor_voxel(&mut self, x: i32, y: i32, z: i32) {
        self.grid.anchor_voxel(x, y, z);
    }

    #[func]
    fn set_fracture_enabled(&mut self, enabled: bool) {
        self.grid.set_fracture_enabled(enabled);
    }

    #[func]
    fn set_gravity_enabled(&mut self, enabled: bool) {
        self.grid.set_gravity_enabled(enabled);
    }

    #[func]
    fn add_load(&mut self, x: i32, y: i32, z: i32, force: Vector3) {
        self.grid.add_load(x, y, z, [force.x, force.y, force.z]);
    }

    #[func]
    fn clear_loads(&mut self) {
        self.grid.clear_loads();
    }

    #[func]
    fn clear_voxel(&mut self, x: i32, y: i32, z: i32) {
        self.grid.clear_voxel(x, y, z);
    }

    #[func]
    fn apply_standard_fire(&mut self, minutes: f32) {
        self.grid.apply_standard_fire_exposure(minutes);
    }

    #[func]
    fn apply_standard_fire_at(&mut self, x: i32, y: i32, z: i32, minutes: f32) {
        self.grid.apply_standard_fire_minutes(x, y, z, minutes);
    }

    #[func]
    fn char_depth(&self, x: i32, y: i32, z: i32) -> f32 {
        self.grid.char_depth(x, y, z)
    }

    #[func]
    fn step_fracture(&mut self) -> VarDictionary {
        let report = self.grid.step_fracture();
        let mut dict = VarDictionary::new();
        dict.set("broken_bonds", report.broken_bonds as i32);
        dict.set("culled_voxels", report.culled_voxels as i32);
        dict.set("supported_voxels", report.supported_voxels as i32);
        dict.set("elapsed_ms", report.elapsed_ms);
        dict.set("debris_count", self.grid.debris.len() as i32);
        dict
    }

    #[func]
    fn debris_count(&self) -> i32 {
        self.grid.debris.len() as i32
    }

    #[func]
    fn tip_sag_m(&self, x: i32, y: i32, z: i32) -> f32 {
        self.grid.tip_sag_m(x, y, z)
    }

    #[func]
    fn max_plastic_strain(&self) -> f32 {
        self.grid.max_plastic_strain()
    }

    #[func]
    fn debris_state(&self, index: i32) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(cluster) = self.grid.debris.get(index.max(0) as usize) else {
            dict.set("found", false);
            return dict;
        };
        dict.set("found", true);
        dict.set("id", cluster.id as i32);
        dict.set("mass_kg", cluster.mass_kg);
        dict.set("voxel_count", cluster.voxel_count() as i32);
        dict.set("burning", cluster.burning_count() as i32);
        dict.set("ccd", cluster.ccd);
        dict.set(
            "com",
            Vector3::new(cluster.com[0], cluster.com[1], cluster.com[2]),
        );
        dict.set(
            "inertia",
            Vector3::new(
                cluster.inertia[0][0],
                cluster.inertia[1][1],
                cluster.inertia[2][2],
            ),
        );
        let mut boxes = VarArray::new();
        for piece in &cluster.boxes {
            let mut b = VarDictionary::new();
            b.set("min", Vector3::new(piece.min[0], piece.min[1], piece.min[2]));
            b.set("max", Vector3::new(piece.max[0], piece.max[1], piece.max[2]));
            boxes.push(&b.to_variant());
        }
        dict.set("boxes", &boxes.to_variant());
        let mut hull = PackedVector3Array::new();
        for p in &cluster.hull {
            hull.push(Vector3::new(p[0], p[1], p[2]));
        }
        dict.set("hull", &hull.to_variant());
        let mut voxels = VarArray::new();
        for v in &cluster.voxels {
            voxels.push(&Vector3i::new(v.world[0], v.world[1], v.world[2]).to_variant());
        }
        dict.set("voxels", &voxels.to_variant());
        dict
    }

    #[func]
    fn cantilever_failure_load(&mut self, length: i32, y: i32, z: i32) -> f32 {
        self.grid.cantilever_failure_load(length, y, z)
    }

    #[func]
    fn cantilever_section_capacity(&self, length: i32, y: i32, z: i32) -> f32 {
        self.grid.cantilever_section_capacity(length, y, z)
    }

    #[func]
    fn set_gas_enabled(&mut self, enabled: bool) {
        self.grid.gas.enabled = enabled;
    }

    #[func]
    fn refresh_compartment(&mut self, x: i32, y: i32, z: i32) {
        self.grid.refresh_compartment((x, y, z));
    }

    #[func]
    fn open_opening(&mut self, x: i32, y: i32, z: i32) {
        self.grid.open_opening(&[(x, y, z)]);
    }

    #[func]
    fn add_fuel_vapor(&mut self, x: i32, y: i32, z: i32, kg: f32, temperature: f32) {
        self.grid.ensure_gas(x, y, z);
        if let Some(cell) = self.grid.gas.cells.get_mut(&(x, y, z)) {
            let take = kg.max(0.0);
            let n2 = cell.mass[helix_core::gas::N2].min(take * 0.77);
            let o2 = cell.mass[helix_core::gas::O2].min(take * 0.23);
            cell.mass[helix_core::gas::N2] -= n2;
            cell.mass[helix_core::gas::O2] -= o2;
        }
        self.grid
            .add_gas_species(x, y, z, helix_core::gas::FUEL, kg, temperature);
    }

    #[func]
    fn ignite(&mut self, x: i32, y: i32, z: i32) {
        self.grid.ignite_fuel(x, y, z);
    }

    #[func]
    fn apply_agent(&mut self, x: i32, y: i32, z: i32, agent: GString, mass_kg: f32) -> bool {
        if let Some(kind) = helix_core::Agent::parse(&agent.to_string()) {
            self.grid.apply_agent(x, y, z, kind, mass_kg);
            true
        } else {
            false
        }
    }

    #[func]
    fn sample_gas(&self, x: i32, y: i32, z: i32) -> VarDictionary {
        let cell = self.grid.gas_cell(x, y, z);
        let mut dict = VarDictionary::new();
        dict.set("temperature", cell.temperature);
        dict.set("o2", cell.volume_fraction(helix_core::gas::O2));
        dict.set("co2", cell.volume_fraction(helix_core::gas::CO2));
        dict.set("co", cell.mass_fraction(helix_core::gas::CO));
        dict.set("fuel", cell.mass_fraction(helix_core::gas::FUEL));
        dict.set("soot", cell.mass_fraction(helix_core::gas::SOOT));
        dict.set("soot_kg_m3", cell.mass[helix_core::gas::SOOT] / self.grid.voxel_volume());
        dict.set("h2o", cell.volume_fraction(helix_core::gas::H2O));
        dict.set("propane", cell.volume_fraction(helix_core::gas::PROPANE));
        dict.set("methane", cell.volume_fraction(helix_core::gas::METHANE));
        dict.set("pressure", cell.pressure(self.grid.voxel_volume()));
        dict
    }

    #[func]
    fn compartment_state(&self) -> VarDictionary {
        let report = &self.grid.compartment.report;
        let mut dict = VarDictionary::new();
        dict.set("sealed", report.sealed);
        dict.set("opening_area_m2", report.opening_area_m2);
        dict.set("opening_height_m", report.opening_height_m);
        dict.set("upper_layer_k", report.upper_layer_k);
        dict.set("floor_flux_w_m2", report.floor_flux_w_m2);
        dict.set("heat_release_w", report.heat_release_w);
        dict.set("pressure_pa", report.pressure_pa);
        dict.set("peak_overpressure_pa", report.peak_overpressure_pa);
        dict.set("backdraft", report.backdraft);
        dict.set("flashover", report.flashover);
        dict.set("o2", report.o2_volume_fraction);
        dict.set("fuel", report.fuel_mass_fraction);
        dict.set("kawagoe_w", report.kawagoe_w);
        dict.set("pulsing_smoke", report.warnings.pulsing_smoke);
        dict.set("smoke_drawn_in", report.warnings.smoke_drawn_in);
        dict.set("oily_windows", report.warnings.oily_windows);
        dict.set("whistling_gaps", report.warnings.whistling_gaps);
        dict.set("hot_door", report.warnings.hot_door);
        dict.set("ignition_delay_s", report.ignition_delay_s);
        dict.set("fireball_fuel_kg", report.fireball_fuel_kg);
        dict.set("fireball_reach_m", report.fireball_reach_m);
        dict.set("active_gas", self.grid.active_gas_count() as i32);
        dict
    }

    #[func]
    fn heat_release_w(&self) -> f32 {
        self.grid.last_hrr_w
    }

    #[func]
    fn start_leak(&mut self, x: i32, y: i32, z: i32, fuel: GString, kg_per_s: f32) -> bool {
        if let Some(kind) = helix_core::LeakFuel::parse(&fuel.to_string()) {
            self.grid.start_leak(x, y, z, kind, kg_per_s, 293.15);
            true
        } else {
            false
        }
    }

    #[func]
    fn try_ignite_cloud(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.grid.try_ignite_cloud(x, y, z)
    }

    #[func]
    fn place_propane_tank(&mut self, x: i32, y: i32, z: i32) {
        self.grid.place_propane_tank(x, y, z);
    }

    #[func]
    fn bleve_state(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        dict.set("vessel_count", self.grid.vessels.len() as i32);
        if let Some(vessel) = self.grid.vessels.first() {
            dict.set("burst", vessel.burst);
            dict.set("pressure_pa", vessel.pressure_pa);
            dict.set("hoop_pa", vessel.hoop_pa);
            dict.set("strength_pa", vessel.strength_pa);
            dict.set("wall_k", vessel.wall_k);
            dict.set("liquid_kg", vessel.liquid_kg);
        }
        dict.set("fireball", self.grid.fireball.active);
        dict.set("fireball_diameter_m", self.grid.fireball.diameter_m);
        dict.set("fireball_duration_s", self.grid.fireball.duration_s);
        dict.set("fireball_age_s", self.grid.fireball.age_s);
        dict.set(
            "fireball_origin",
            Vector3::new(
                self.grid.fireball.origin_m[0],
                self.grid.fireball.origin_m[1],
                self.grid.fireball.origin_m[2],
            ),
        );
        dict
    }

    #[func]
    fn add_water(&mut self, x: i32, y: i32, z: i32, kg: f32) {
        self.grid.add_water(x, y, z, kg);
    }

    #[func]
    fn water_state(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        dict.set("injected_kg", self.grid.water.injected_kg);
        dict.set("free_kg", self.grid.water.free_kg());
        dict.set("soaked_kg", self.grid.water.soaked_kg);
        dict.set("vaporized_kg", self.grid.water.vaporized_kg);
        dict.set("accounted_kg", self.grid.water_mass_kg());
        dict.set("films", self.grid.water.films.len() as i32);
        dict.set("drops", self.grid.water.drops.len() as i32);
        dict
    }

    #[func]
    fn apply_hose(
        &mut self,
        origin: Vector3,
        direction: Vector3,
        diameter_m: f32,
        pressure_pa: f32,
        pattern: GString,
        dt: f32,
    ) -> bool {
        if let Some(kind) = helix_core::SprayPattern::parse(&pattern.to_string()) {
            self.grid.apply_hose(
                [origin.x, origin.y, origin.z],
                [direction.x, direction.y, direction.z],
                diameter_m,
                pressure_pa,
                kind,
                dt,
            );
            true
        } else {
            false
        }
    }

    #[func]
    fn hose_state(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        dict.set("flowing", self.grid.hose.flowing);
        dict.set("reaction_n", self.grid.hose.reaction_n);
        dict.set("flow_kg_s", self.grid.hose.flow_kg_s);
        dict.set("steam_kg", self.grid.hose.steam_kg);
        dict.set("cooled_j", self.grid.hose.cooled_j);
        dict
    }

    #[func]
    fn mesh_chunk(&self, cx: i32, cy: i32, cz: i32, level: i32) -> VarDictionary {
        let mesh = helix_core::mesh::mesh_chunk(&self.grid, [cx, cy, cz], level.max(0) as u8);
        let mut dict = VarDictionary::new();
        let mut positions = PackedVector3Array::new();
        let mut normals = PackedVector3Array::new();
        let mut colors = PackedColorArray::new();
        let mut uvs = PackedVector2Array::new();
        let mut indices = PackedInt32Array::new();
        for i in (0..mesh.positions.len()).step_by(3) {
            positions.push(Vector3::new(
                mesh.positions[i],
                mesh.positions[i + 1],
                mesh.positions[i + 2],
            ));
            normals.push(Vector3::new(
                mesh.normals[i],
                mesh.normals[i + 1],
                mesh.normals[i + 2],
            ));
        }
        for i in (0..mesh.colors.len()).step_by(4) {
            colors.push(Color::from_rgba(
                mesh.colors[i],
                mesh.colors[i + 1],
                mesh.colors[i + 2],
                mesh.colors[i + 3],
            ));
        }
        for i in (0..mesh.uv.len()).step_by(2) {
            uvs.push(Vector2::new(mesh.uv[i], mesh.uv[i + 1]));
        }
        for index in mesh.indices {
            indices.push(index);
        }
        dict.set("positions", &positions.to_variant());
        dict.set("normals", &normals.to_variant());
        dict.set("colors", &colors.to_variant());
        dict.set("uvs", &uvs.to_variant());
        dict.set("indices", &indices.to_variant());
        dict.set("level", mesh.level as i32);
        dict
    }

    #[func]
    fn soot_volume(&self) -> VarDictionary {
        let (sx, sy, sz, origin, data) = helix_core::mesh::soot_density_volume(&self.grid);
        let mut dict = VarDictionary::new();
        dict.set("size", Vector3i::new(sx, sy, sz));
        dict.set("origin", Vector3i::new(origin[0], origin[1], origin[2]));
        let mut packed = PackedFloat32Array::new();
        for value in data {
            packed.push(value);
        }
        dict.set("density", &packed.to_variant());
        dict
    }

    #[func]
    fn ground_marks(&self, center_x: f32, center_z: f32, extent_m: f32, resolution: i32) -> PackedFloat32Array {
        let data = helix_core::mesh::ground_marks(&self.grid, center_x, center_z, extent_m, resolution);
        let mut packed = PackedFloat32Array::new();
        for value in data {
            packed.push(value);
        }
        packed
    }

    #[func]
    fn blackbody_rgb(&self, temperature_k: f32) -> Vector3 {
        let rgb = helix_core::blackbody_linear_rgb(temperature_k);
        Vector3::new(rgb[0], rgb[1], rgb[2])
    }

    #[func]
    fn smoke_visibility_m(&self, soot_kg_m3: f32) -> f32 {
        helix_core::visibility_m(soot_kg_m3, false)
    }
}

impl HelixVoxelGrid {
    pub(crate) fn plant_seed_genome(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        genome: PlantGenome,
    ) -> i32 {
        self.grid.plant_seed(x, y, z, genome) as i32
    }
}
