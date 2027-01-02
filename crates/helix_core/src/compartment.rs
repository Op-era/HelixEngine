//! Compartment fire: rooms from closed voxel geometry, openings, backdraft,
//! flashover, and firefighter warning signs.
//!
//! Radiation uses a gray upper-layer view-factor approximation: the hot gas
//! layer is a plane radiator with emissivity 0.8 and view factor 0.9 to the
//! floor and contents. Floor flux is `ε F σ (T_layer^4 − T_floor^4)`.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::chemistry::{
    chemistry, BACKDRAFT_FUEL_FRACTION, FLAME_O2_LIMIT, HUGGETT_J_PER_KG_O2, SMOLDER_O2_LIMIT,
};
use crate::gas::{CO, CO2, FUEL, H2O, N2, O2, SOOT};
use crate::grid::{VoxelGrid, FLAG_BURNING};
use crate::material::{material, MaterialId};

const STEFAN: f32 = 5.670_374_4e-8;
/// Gray-gas emissivity of a sooty upper layer.
pub const LAYER_EMISSIVITY: f32 = 0.80;
/// View factor from a large upper layer to the floor and contents.
pub const LAYER_VIEW_FACTOR: f32 = 0.90;
pub const FLASHOVER_LAYER_K: f32 = 773.15;
pub const FLASHOVER_FLOOR_FLUX: f32 = 20_000.0;
pub const FLAG_SMOLDERING: u8 = 4;
/// Glasstone, *The Effects of Nuclear Weapons* (1962), reviewed by Pritchard,
/// "Breakage of glass windows by explosions", Journal of Occupational Accidents
/// 3 (1981): window glass shatters at 3.4–6.9 kPa. Large panes fail at the
/// lower end of that band, inside the commonly cited 2–7 kPa range.
pub const GLASS_FAILURE_PA: f32 = 3_400.0;
/// A closed door is given the same lower-band failure pressure as the glazing
/// it sits beside, so a sealed room cannot hold a multi-atmosphere overpressure.
pub const DOOR_FAILURE_PA: f32 = 3_400.0;
/// Orifice discharge coefficient for a sharp compartment opening.
pub const VENT_CD: f32 = 0.70;
/// Turbulent deflagration speed through the mixed backdraft volume.
/// Fleischmann, Pagni and Williamson, Fire Safety Science 4, measured
/// deflagration travel across a 2.4 m compartment in 1.2–2.6 s, about
/// 0.9–2.0 m/s. The upper end of that measured band is a few m/s.
pub const BACKDRAFT_FLAME_M_S: f32 = 2.0;
/// Door gravity-current Froude number from Fleischmann, Pagni and Williamson,
/// "Salt Water Modeling of Fire Compartment Gravity Currents", Fire Safety
/// Science 4: door openings, v* = 0.35 and current height h* = 0.33.
pub const GRAVITY_CURRENT_FROUDE: f32 = 0.35;
pub const GRAVITY_CURRENT_HEIGHT: f32 = 0.33;
/// Methane flammability limits, used as the proxy for the unburned
/// hydrocarbon in the Fleischmann backdraft experiments. Volume fractions.
pub const FUEL_LFL: f32 = 0.05;
pub const FUEL_UFL: f32 = 0.15;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

#[derive(Clone, Debug, Default)]
pub struct WarningSigns {
    pub pulsing_smoke: bool,
    pub smoke_drawn_in: bool,
    pub oily_windows: bool,
    pub whistling_gaps: bool,
    pub hot_door: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CompartmentReport {
    pub sealed: bool,
    pub opening_area_m2: f32,
    pub opening_height_m: f32,
    pub upper_layer_k: f32,
    pub floor_flux_w_m2: f32,
    pub heat_release_w: f32,
    pub pressure_pa: f32,
    pub peak_overpressure_pa: f32,
    pub backdraft: bool,
    pub flashover: bool,
    pub o2_volume_fraction: f32,
    pub fuel_mass_fraction: f32,
    pub kawagoe_w: f32,
    pub warnings: WarningSigns,
    /// Seconds from door opening until the mixed layer ignites.
    pub ignition_delay_s: f32,
    /// Unburned fuel carried out of the door by the backdraft, kg.
    pub fireball_fuel_kg: f32,
    /// Farthest exterior cell reached by that fireball, metres from the door.
    pub fireball_reach_m: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CompartmentState {
    pub cells: Vec<(i32, i32, i32)>,
    pub openings: Vec<(i32, i32, i32)>,
    pub report: CompartmentReport,
    pub smoke_phase: f32,
    pub last_outflow: f32,
}

impl VoxelGrid {
    pub fn find_compartment(&self, seed: (i32, i32, i32)) -> CompartmentState {
        let mut state = CompartmentState::default();
        if !self.is_gas_coord(seed.0, seed.1, seed.2) {
            return state;
        }
        let bounds = self.occupied_bounds().unwrap_or(([0, 0, 0], [0, 0, 0]));
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(seed);
        seen.insert(seed);
        let mut openings = Vec::new();
        let mut escaped = false;
        while let Some((x, y, z)) = q.pop_front() {
            state.cells.push((x, y, z));
            let mut open_face = false;
            for (dx, dy, dz) in NEIGHBORS {
                let n = (x + dx, y + dy, z + dz);
                if !self.is_gas_coord(n.0, n.1, n.2) {
                    continue;
                }
                let outside = n.0 < bounds.0[0]
                    || n.1 < bounds.0[1]
                    || n.2 < bounds.0[2]
                    || n.0 > bounds.1[0]
                    || n.1 > bounds.1[1]
                    || n.2 > bounds.1[2];
                if outside {
                    escaped = true;
                    open_face = true;
                    continue;
                }
                if seen.insert(n) {
                    q.push_back(n);
                }
            }
            if open_face {
                openings.push((x, y, z));
            }
        }
        state.openings = openings;
        state.report.sealed = !escaped && state.openings.is_empty();
        if !state.openings.is_empty() {
            let area = self.face_area();
            state.report.opening_area_m2 = state.openings.len() as f32 * area;
            let mut ymin = i32::MAX;
            let mut ymax = i32::MIN;
            for &(_, y, _) in &state.openings {
                ymin = ymin.min(y);
                ymax = ymax.max(y);
            }
            state.report.opening_height_m = (ymax - ymin + 1) as f32 * self.voxel_size;
            let a = state.report.opening_area_m2;
            let h = state.report.opening_height_m.max(self.voxel_size);
            state.report.kawagoe_w = 1500.0 * a * h.sqrt() * 1000.0;
        }
        state
    }

    pub fn refresh_compartment(&mut self, seed: (i32, i32, i32)) {
        let mut state = self.find_compartment(seed);
        self.measure_compartment(&mut state);
        self.compartment = state;
    }

    fn measure_compartment(&self, state: &mut CompartmentState) {
        if state.cells.is_empty() {
            return;
        }
        let mut ymax = i32::MIN;
        let mut ymin = i32::MAX;
        for &(_, y, _) in &state.cells {
            ymax = ymax.max(y);
            ymin = ymin.min(y);
        }
        let mid = (ymin + ymax) / 2;
        let mut upper_t = 0.0;
        let mut upper_n = 0.0;
        let mut o2 = 0.0;
        let mut fuel = 0.0;
        let mut pressure = 0.0;
        let volume = self.voxel_volume();
        for &(x, y, z) in &state.cells {
            let cell = self.gas_cell(x, y, z);
            o2 += cell.volume_fraction(O2);
            fuel += cell.mass_fraction(FUEL);
            pressure += cell.pressure(volume);
            if y >= mid {
                upper_t += cell.temperature;
                upper_n += 1.0;
            }
        }
        let n = state.cells.len() as f32;
        state.report.o2_volume_fraction = o2 / n;
        state.report.fuel_mass_fraction = fuel / n;
        state.report.pressure_pa = pressure / n;
        state.report.upper_layer_k = if upper_n > 0.0 {
            upper_t / upper_n
        } else {
            self.ambient_k
        };
        let t = state.report.upper_layer_k;
        state.report.floor_flux_w_m2 = LAYER_EMISSIVITY
            * LAYER_VIEW_FACTOR
            * STEFAN
            * (t.powi(4) - self.ambient_k.powi(4)).max(0.0);
        state.report.heat_release_w = self.last_hrr_w;
        state.report.peak_overpressure_pa = self.peak_overpressure_pa;
        state.report.backdraft = self.backdraft_event;
        state.report.flashover = self.flashover_event;
        state.report.warnings = self.warning_signs(state);
    }

    fn warning_signs(&self, state: &CompartmentState) -> WarningSigns {
        let mut signs = WarningSigns::default();
        if state.cells.is_empty() {
            return signs;
        }
        let fuel = state.report.fuel_mass_fraction;
        let soot = state
            .cells
            .iter()
            .map(|&(x, y, z)| self.gas_cell(x, y, z).mass_fraction(SOOT))
            .sum::<f32>()
            / state.cells.len() as f32;
        signs.oily_windows = soot > 0.002 || fuel > 0.04;
        signs.pulsing_smoke = state.report.sealed && fuel > 0.02 && self.compartment.smoke_phase.sin().abs() > 0.3;
        signs.smoke_drawn_in = !state.openings.is_empty()
            && state.report.upper_layer_k > 400.0
            && state.report.o2_volume_fraction < 0.16;
        let gap_speed = if state.report.opening_area_m2 > 0.0 {
            (2.0 * (state.report.pressure_pa - crate::gas::P_AMBIENT).abs() / 1.0).sqrt()
        } else {
            0.0
        };
        signs.whistling_gaps = gap_speed > 4.0 || (state.report.sealed && fuel > 0.03);
        let mut hot_door = false;
        for &(gx, gy, gz) in &state.cells {
            for (dx, dy, dz) in NEIGHBORS {
                let x = gx + dx;
                let y = gy + dy;
                let z = gz + dz;
                let id = self.get_material(x, y, z);
                if id == MaterialId::SOFTWOOD || id == MaterialId::HARDWOOD || id == MaterialId::GLASS
                {
                    if self.temperature(x, y, z) > 333.15
                        && self.gas_temperature(gx, gy, gz) > 350.0
                    {
                        hot_door = true;
                    }
                }
            }
        }
        signs.hot_door = hot_door;
        signs
    }

    pub fn step_compartment_fire(&mut self, dt: f32) {
        if !self.gas.enabled || !self.combustion_enabled {
            return;
        }
        self.backdraft_event = false;
        self.flashover_event = false;
        if self.compartment.openings.is_empty() {
            // Sealed overpressure is not a backdraft. The spike is measured
            // only after an opening lets the hot gas vent.
            self.peak_overpressure_pa = 0.0;
        }
        self.step_voxel_combustion(dt);
        self.maybe_backdraft(dt);
        self.maybe_flashover(dt);
        self.step_compartment_pressure(dt);
        self.compartment.smoke_phase += dt * 6.0;
        if self.tick_index % 4 == 0 {
            if let Some(seed) = self.compartment.cells.first().copied() {
                self.refresh_compartment(seed);
            }
        }
        let over = self.compartment_overpressure_pa();
        if self.backdraft_active || self.backdraft_ignition_delay_s > 0.0 {
            self.peak_overpressure_pa = self.peak_overpressure_pa.max(over);
        }
        self.compartment.report.peak_overpressure_pa = self.peak_overpressure_pa;
        self.compartment.report.ignition_delay_s = self.backdraft_ignition_delay_s;
        self.compartment.report.fireball_fuel_kg = self.fireball_fuel_kg;
        self.compartment.report.fireball_reach_m = self.fireball_reach_m;
        self.compartment.report.heat_release_w = self.last_hrr_w;
        self.compartment.report.pressure_pa = crate::gas::P_AMBIENT + over;
    }

    fn step_voxel_combustion(&mut self, dt: f32) {
        let mut voxels: Vec<[i32; 3]> = self
            .burning_voxels
            .iter()
            .map(|&(x, y, z)| [x, y, z])
            .collect();
        for &(x, y, z) in &self.smolder_voxels {
            if !self.burning_voxels.contains(&(x, y, z)) {
                voxels.push([x, y, z]);
            }
        }
        voxels.sort_unstable();
        let mut hrr = 0.0;
        let mut o2_budget = if self.compartment.openings.is_empty() {
            f32::INFINITY
        } else {
            // Ventilation limit: the fire cannot consume more oxygen than the
            // openings supplied on the previous gas step. A small inflow
            // estimate lets the fire start before the first doorway count.
            let area = self.compartment.report.opening_area_m2.max(self.face_area());
            let height = self.compartment.report.opening_height_m.max(self.voxel_size);
            let speed = 0.5 * (crate::gas::G * height).sqrt();
            let inflow_o2 = area * speed * crate::gas::RHO_AMBIENT * crate::gas::Y_O2_AMBIENT * 0.05;
            inflow_o2.max(self.opening_o2_in_kg).max(0.0)
        };
        for [x, y, z] in voxels {
            let dna = self.sample_dna(x, y, z);
            let Some(mat) = material(dna.material) else {
                continue;
            };
            if !mat.combustible || dna.fuel_mass <= 0.0 {
                continue;
            }
            let chem = chemistry(dna.material);
            if chem.liquid && self.foam_covers(x, y, z) {
                // A foam blanket blocks fuel-vapor release and radiation feedback.
                self.clear_flame(x, y, z);
                continue;
            }
            let (o2_frac, gas_pos) = self.best_adjacent_oxygen(x, y, z);
            // During the gravity-current mix and the deflagration, heat release
            // is the flame-speed burn inside the pressure substeps. A separate
            // voxel burn here would raise pressure before the orifice can vent.
            let flaming = dna.burning
                && o2_frac >= FLAME_O2_LIMIT
                && !self.dry_chemical_inhibits(x, y, z)
                && !self.backdraft_mixing
                && !self.backdraft_active;
            let smolder = (dna.burning || self.smoldering(x, y, z))
                && o2_frac >= SMOLDER_O2_LIMIT
                && o2_frac < FLAME_O2_LIMIT + 0.02;
            if self.backdraft_mixing || self.backdraft_active {
                // The deflagration, not the ordinary voxel fire, releases the
                // backdraft heat, and it does so inside the vented substeps.
                continue;
            }
            if !flaming && !smolder && !dna.burning {
                // Hot fuel still pyrolyzes in a sealed, oxygen-starved room.
                if dna.temperature > chem.flash_point_k && o2_frac < FLAME_O2_LIMIT {
                    self.pyrolyze_to_gas(x, y, z, dt, &chem, gas_pos);
                }
                // Returning oxygen reignites hot fuel.
                if dna.fuel_mass > 0.0
                    && o2_frac >= FLAME_O2_LIMIT
                    && !self.backdraft_mixing
                    && !self.backdraft_active
                    && (dna.temperature >= mat.ignition_temperature || self.smoldering(x, y, z))
                {
                    self.ignite_fuel(x, y, z);
                    self.set_smolder(x, y, z, false);
                }
                continue;
            }
            if dna.burning && o2_frac < FLAME_O2_LIMIT {
                self.set_smolder(x, y, z, true);
                self.clear_flame(x, y, z);
            }
            let volume = self.voxel_volume();
            // Exposed-area burning: a 0.25 m wood voxel flaming on one face
            // is about 0.012 kg/s, near 200 kW/m² times 17.5 MJ/kg.
            let exposed = NEIGHBORS
                .iter()
                .filter(|(dx, dy, dz)| self.is_gas_coord(x + dx, y + dy, z + dz))
                .count()
                .max(1) as f32;
            let base_rate = 0.012 * exposed * (volume / (0.25 * 0.25 * 0.25));
            let rate = if flaming {
                base_rate
            } else {
                base_rate * 0.22
            };
            // Spread flame to touching fuel when oxygen is available.
            if flaming {
                for (dx, dy, dz) in NEIGHBORS {
                    let nx = x + dx;
                    let ny = y + dy;
                    let nz = z + dz;
                    let n = self.sample_dna(nx, ny, nz);
                    if n.fuel_mass > 0.0 && o2_frac >= FLAME_O2_LIMIT {
                        self.ignite_fuel(nx, ny, nz);
                    }
                }
            }
            let want = (rate * dt).min(dna.fuel_mass);
            let o2_need = want * chem.oxygen_kg_per_kg;
            let o2_need = o2_need.min(o2_budget);
            let o2_got = if let Some((gx, gy, gz)) = gas_pos {
                self.ensure_gas(gx, gy, gz);
                self.take_oxygen_neighborhood(gx, gy, gz, o2_need)
            } else {
                0.0
            };
            o2_budget = (o2_budget - o2_got).max(0.0);
            let burned = if chem.oxygen_kg_per_kg > 0.0 {
                (o2_got / chem.oxygen_kg_per_kg).min(want)
            } else {
                0.0
            };
            if burned <= 0.0 {
                if dna.temperature > chem.flash_point_k {
                    self.pyrolyze_to_gas(x, y, z, dt, &chem, gas_pos);
                }
                continue;
            }
            let released = o2_got.min(burned * chem.oxygen_kg_per_kg) * HUGGETT_J_PER_KG_O2;
            hrr += released / dt;
            self.consume_fuel(x, y, z, burned, released);
            if let Some((gx, gy, gz)) = gas_pos {
                let soot = if flaming {
                    chem.soot_yield_flame
                } else {
                    chem.soot_yield_smolder
                };
                let co = if flaming {
                    chem.co_yield_flame
                } else {
                    chem.co_yield_smolder
                };
                self.add_gas_species(gx, gy, gz, CO2, burned * chem.co2_kg_per_kg, 900.0);
                self.add_gas_species(gx, gy, gz, H2O, burned * chem.h2o_kg_per_kg, 900.0);
                self.add_gas_species(gx, gy, gz, CO, burned * co, 900.0);
                self.add_gas_species(gx, gy, gz, SOOT, burned * soot, 900.0);
                self.add_gas_species(gx, gy, gz, N2, 0.0, 900.0);
                if let Some(cell) = self.gas.cells.get_mut(&(gx, gy, gz)) {
                    cell.temperature = (cell.temperature + released * 0.66 / (cell.total_mass().max(1.0e-4) * crate::gas::CP_GAS))
                        .min(1600.0);
                }
            }
            if dna.fuel_mass - burned <= 1.0e-6 {
                self.clear_flame(x, y, z);
                self.set_smolder(x, y, z, false);
            }
        }
        if self.inhibit_s > 0.0 {
            self.inhibit_s = (self.inhibit_s - dt).max(0.0);
        }
        self.last_hrr_w = hrr;
    }

    fn pyrolyze_to_gas(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        dt: f32,
        chem: &crate::chemistry::FuelChemistry,
        gas_pos: Option<(i32, i32, i32)>,
    ) {
        let dna = self.sample_dna(x, y, z);
        let mass = (0.0004 * dt * 20.0).min(dna.fuel_mass * 0.05);
        if mass <= 0.0 {
            return;
        }
        self.consume_fuel(x, y, z, mass, 0.0);
        if let Some((gx, gy, gz)) = gas_pos {
            self.add_gas_species(
                gx,
                gy,
                gz,
                FUEL,
                mass * chem.pyrolysis_vapor_yield,
                dna.temperature.max(500.0),
            );
            self.add_gas_species(gx, gy, gz, SOOT, mass * chem.soot_yield_smolder, dna.temperature);
            self.add_gas_species(gx, gy, gz, CO, mass * chem.co_yield_smolder, dna.temperature);
        }
    }

    fn maybe_backdraft(&mut self, dt: f32) {
        if let Some(seed) = self.compartment.cells.first().copied() {
            self.refresh_compartment(seed);
        }
        let openings = self.compartment.openings.clone();
        if openings.is_empty() {
            self.was_sealed = true;
            self.backdraft_mixing = false;
            return;
        }
        let fuel = self.compartment.report.fuel_mass_fraction;
        let o2 = self.compartment.report.o2_volume_fraction;
        // Only a room that was sealed can backdraft. An ordinary open fire
        // that becomes fuel-rich is not this sequence.
        let armed = self.was_sealed;
        if self.was_sealed {
            self.was_sealed = false;
        }
        // A vent may already have opened, as when glass fails, before the door
        // does. Start mixing when that sealed fuel-rich room first has an
        // opening, and do not restart after the backdraft has ignited.
        if armed
            && !self.backdraft_mixing
            && !self.backdraft_active
            && self.backdraft_ignition_delay_s <= 0.0
            && fuel >= BACKDRAFT_FUEL_FRACTION
            && o2 <= 0.16
        {
            self.backdraft_mixing = true;
            self.backdraft_mix_s = 0.0;
            self.backdraft_flame_m = 0.0;
            self.backdraft_origin = None;
        }
        if self.backdraft_mixing && !self.backdraft_active {
            self.advance_gravity_current(dt);
            self.backdraft_mix_s += dt;
            if let Some(origin) = self.flammable_ignition_cell() {
                self.backdraft_mixing = false;
                self.backdraft_active = true;
                self.backdraft_event = true;
                self.backdraft_origin = Some(origin);
                self.backdraft_ignition_delay_s = self.backdraft_mix_s;
                self.backdraft_flame_m = 0.0;
            }
        } else if self.backdraft_active {
            self.backdraft_event = true;
        }
    }

    /// Cold air enters along the floor at the door gravity-current speed and
    /// mixes with the hot fuel-rich layer. An equal volume of compartment gas
    /// leaves through the upper part of the opening.
    fn advance_gravity_current(&mut self, dt: f32) {
        let openings = self.compartment.openings.clone();
        if openings.is_empty() || dt <= 0.0 {
            return;
        }
        let height = self.compartment.report.opening_height_m.max(self.voxel_size);
        let area = self.compartment.report.opening_area_m2.max(self.face_area());
        let width = area / height;
        let (rho_in, temp_in) = self.compartment_density_temperature();
        let rho_out = crate::gas::RHO_AMBIENT;
        let g_prime = crate::gas::G * ((rho_out - rho_in) / rho_in.max(0.2)).max(0.0);
        let speed = GRAVITY_CURRENT_FROUDE * (g_prime * height).sqrt();
        let current_h = (GRAVITY_CURRENT_HEIGHT * height).max(self.voxel_size);
        let inflow_m3 = speed * current_h * width * dt;
        if inflow_m3 <= 0.0 {
            return;
        }
        self.backdraft_flame_m += speed * dt;
        let reach = self.backdraft_flame_m;
        let floor_y = self
            .compartment
            .cells
            .iter()
            .map(|c| c.1)
            .min()
            .unwrap_or(0);
        let current_top = floor_y + ((current_h / self.voxel_size).ceil() as i32).max(1);
        let mut receivers: Vec<(i32, i32, i32)> = self
            .compartment
            .cells
            .iter()
            .copied()
            .filter(|&(x, y, z)| {
                if y > current_top {
                    return false;
                }
                openings.iter().any(|&(ox, _oy, oz)| {
                    let dx = (x - ox) as f32 * self.voxel_size;
                    let dz = (z - oz) as f32 * self.voxel_size;
                    (dx * dx + dz * dz).sqrt() <= reach + self.voxel_size
                })
            })
            .collect();
        if receivers.is_empty() {
            receivers = openings.clone();
        }
        let volume = self.voxel_volume();
        let ambient = crate::gas::GasCell::ambient(volume, self.ambient_k);
        let mass_in = inflow_m3 * rho_out;
        let each = mass_in / receivers.len() as f32;
        for &(x, y, z) in &receivers {
            self.ensure_gas(x, y, z);
            if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
                let before = cell.total_mass().max(1.0e-6);
                for i in 0..crate::gas::N_SPECIES {
                    cell.mass[i] += ambient.mass[i] * (each / ambient.total_mass().max(1.0e-6));
                }
                let after = cell.total_mass().max(1.0e-6);
                cell.temperature = (cell.temperature * before + self.ambient_k * (after - before)) / after;
            }
        }
        // Upper opening cells exhaust the same volume that entered.
        let mut upper = openings.clone();
        upper.sort_by_key(|c| std::cmp::Reverse(c.1));
        let exhaust_cells = (upper.len() / 2).max(1);
        let mass_out = inflow_m3 * rho_in;
        let out_each = mass_out / exhaust_cells as f32;
        for &(x, y, z) in upper.iter().take(exhaust_cells) {
            self.exhaust_opening_cell(x, y, z, out_each, false);
        }
        let _ = temp_in;
    }

    fn compartment_density_temperature(&self) -> (f32, f32) {
        let volume = self.voxel_volume() * self.compartment.cells.len().max(1) as f32;
        let mut mass = 0.0;
        let mut temp_mass = 0.0;
        for &(x, y, z) in &self.compartment.cells {
            let cell = self.gas_cell(x, y, z);
            let m = cell.total_mass();
            mass += m;
            temp_mass += m * cell.temperature;
        }
        let rho = mass / volume.max(1.0e-6);
        let temp = if mass > 1.0e-6 {
            temp_mass / mass
        } else {
            self.ambient_k
        };
        (rho, temp)
    }

    fn flammable_ignition_cell(&self) -> Option<(i32, i32, i32)> {
        let mut best = None;
        for &(x, y, z) in &self.compartment.cells {
            let cell = self.gas_cell(x, y, z);
            let fuel = cell.volume_fraction(FUEL);
            let o2 = cell.volume_fraction(O2);
            if fuel < FUEL_LFL || fuel > FUEL_UFL || o2 < FLAME_O2_LIMIT {
                continue;
            }
            if cell.temperature >= 600.0 || self.touches_ignition_source(x, y, z) {
                best = Some((x, y, z));
                break;
            }
        }
        best
    }

    fn touches_ignition_source(&self, x: i32, y: i32, z: i32) -> bool {
        for (dx, dy, dz) in NEIGHBORS {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if self.smolder_voxels.contains(&(nx, ny, nz)) || self.burning_voxels.contains(&(nx, ny, nz))
            {
                return true;
            }
            if self.get_material(nx, ny, nz) != MaterialId::EMPTY && self.temperature(nx, ny, nz) >= 600.0
            {
                return true;
            }
        }
        false
    }

    fn exhaust_opening_cell(&mut self, x: i32, y: i32, z: i32, mass_kg: f32, fireball: bool) {
        if mass_kg <= 0.0 {
            return;
        }
        self.ensure_gas(x, y, z);
        let Some(cell) = self.gas.cells.get(&(x, y, z)).copied() else {
            return;
        };
        let total = cell.total_mass().max(1.0e-6);
        let frac = (mass_kg / total).clamp(0.0, 0.5);
        if frac <= 0.0 {
            return;
        }
        let mut moved = [0.0f32; crate::gas::N_SPECIES];
        let temp = cell.temperature;
        if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
            for i in 0..crate::gas::N_SPECIES {
                moved[i] = cell.mass[i] * frac;
                cell.mass[i] -= moved[i];
            }
        }
        if fireball {
            self.fireball_fuel_kg += moved[FUEL];
            // The jet leaves through the opening. Reach grows with the
            // deflagration time and the orifice speed, and the mass stays
            // outside the room so doorway transport cannot draw it back in.
            let speed = (2.0 * self.compartment_overpressure_pa().max(1.0)
                / crate::gas::RHO_AMBIENT)
                .sqrt();
            self.fireball_reach_m = self
                .fireball_reach_m
                .max((self.voxel_size + speed * 0.05).min(4.0));
        }
        let _ = temp;
    }

    /// Heat release and vent outflow in the same substep. Substeps stay short
    /// enough that orifice flow `Cd A sqrt(2 dP / rho)` cannot empty the room
    /// in one jump, so the peak is the residual the opening cannot relieve.
    pub fn step_compartment_pressure(&mut self, dt: f32) {
        if self.compartment.cells.is_empty() || dt <= 0.0 {
            return;
        }
        if !self.backdraft_active && !self.backdraft_mixing {
            self.fail_openings_if_overpressure();
            return;
        }
        let sub = 0.00025f32;
        let steps = ((dt / sub).ceil() as i32).clamp(1, 240);
        let h = dt / steps as f32;
        let hrr_before = self.last_hrr_w;
        for _ in 0..steps {
            self.fail_openings_if_overpressure();
            if self.backdraft_active {
                self.backdraft_burn_substep(h);
            }
            // Orifice flow runs in the same substep as the heat release.
            self.vent_orifice_substep(h);
            if self.backdraft_active || self.backdraft_ignition_delay_s > 0.0 {
                let over = self.compartment_overpressure_pa();
                self.peak_overpressure_pa = self.peak_overpressure_pa.max(over);
            }
        }
        if self.backdraft_active && self.backdraft_fuel_kg() <= 1.0e-4 {
            self.backdraft_active = false;
        }
        if self.backdraft_event {
            self.last_hrr_w = hrr_before + (self.last_hrr_w - hrr_before) / steps as f32;
        }
    }

    fn backdraft_fuel_kg(&self) -> f32 {
        self.compartment
            .cells
            .iter()
            .map(|&(x, y, z)| self.gas_cell(x, y, z).mass[FUEL])
            .sum()
    }

    fn backdraft_burn_substep(&mut self, dt: f32) {
        let Some(origin) = self.backdraft_origin else {
            return;
        };
        // The mixed charge is already inside the room. The flame crosses it at
        // the turbulent deflagration speed. Oxygen arriving during the burn is
        // not the limit; the oxygen mixed in before ignition is.
        self.backdraft_flame_m += BACKDRAFT_FLAME_M_S * dt;
        let reach = self.backdraft_flame_m;
        let cells = self.compartment.cells.clone();
        let oxygen_ratio = crate::chemistry::chemistry(MaterialId::SOFTWOOD).oxygen_kg_per_kg;
        let mut burned_fuel = 0.0;
        let mut released_j = 0.0;
        let cross = (BACKDRAFT_FLAME_M_S * dt / self.voxel_size).clamp(0.0, 1.0);
        for (x, y, z) in cells {
            let dx = (x - origin.0) as f32 * self.voxel_size;
            let dy = (y - origin.1) as f32 * self.voxel_size;
            let dz = (z - origin.2) as f32 * self.voxel_size;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > reach {
                continue;
            }
            let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) else {
                continue;
            };
            let fuel_frac = cell.volume_fraction(FUEL);
            // Only the mixed charge inside the flammability limits deflagrates.
            // Rich gas leaves through the door and burns as the fireball.
            if fuel_frac < FUEL_LFL
                || fuel_frac > FUEL_UFL
                || cell.volume_fraction(O2) < FLAME_O2_LIMIT
            {
                continue;
            }
            let take = (cell.mass[FUEL] * cross).min(cell.mass[FUEL]);
            let o2_need = take * oxygen_ratio;
            let o2_got = cell.mass[O2].min(o2_need);
            let actual = if oxygen_ratio > 0.0 {
                (o2_got / oxygen_ratio).min(take)
            } else {
                0.0
            };
            if actual <= 0.0 {
                continue;
            }
            cell.mass[FUEL] -= actual;
            cell.mass[O2] -= o2_got;
            cell.mass[CO2] += actual * 1.5;
            cell.mass[H2O] += actual * 0.55;
            let released = o2_got * HUGGETT_J_PER_KG_O2;
            cell.temperature = (cell.temperature
                + released / (cell.total_mass().max(1.0e-4) * crate::gas::CP_GAS))
                .min(1900.0);
            burned_fuel += actual;
            released_j += released;
        }
        if burned_fuel > 0.0 {
            self.backdraft_event = true;
            self.last_hrr_w += released_j / dt.max(1.0e-4);
        }
    }

    fn fail_openings_if_overpressure(&mut self) {
        let over = self.compartment_overpressure_pa();
        if over < GLASS_FAILURE_PA {
            return;
        }
        let cells = self.compartment.cells.clone();
        let mut broken = Vec::new();
        for (x, y, z) in cells {
            for (dx, dy, dz) in NEIGHBORS {
                let nx = x + dx;
                let ny = y + dy;
                let nz = z + dz;
                let id = self.get_material(nx, ny, nz);
                if id == MaterialId::GLASS && over >= GLASS_FAILURE_PA {
                    broken.push((nx, ny, nz));
                } else if (id == MaterialId::SOFTWOOD || id == MaterialId::HARDWOOD)
                    && over >= DOOR_FAILURE_PA
                    && self.occupied_bounds().is_some_and(|(min, max)| {
                        nx == min[0] || nx == max[0] || nz == min[2] || nz == max[2]
                    })
                {
                    // A door in the outer wall fails in the same pressure band
                    // as the glazing and becomes an opening.
                    broken.push((nx, ny, nz));
                }
            }
        }
        broken.sort_unstable();
        broken.dedup();
        if broken.is_empty() {
            return;
        }
        for (x, y, z) in broken {
            self.clear_voxel(x, y, z);
        }
        if let Some(seed) = self.compartment.cells.first().copied() {
            self.refresh_compartment(seed);
        }
    }

    /// Orifice outflow from the current gas state. Mass leaves at
    /// `Cd A sqrt(2 rho dP)`, using the room density and overpressure.
    fn vent_orifice_substep(&mut self, dt: f32) {
        let openings = self.compartment.openings.clone();
        if openings.is_empty() {
            // A sealed room still relaxes only by leakage through failed panes.
            return;
        }
        let over = self.compartment_overpressure_pa();
        if over <= 1.0 {
            return;
        }
        let volume = self.voxel_volume();
        let area = self.face_area() * openings.len() as f32;
        let mut rho_sum = 0.0f32;
        let mut n = 0.0f32;
        for &(x, y, z) in &self.compartment.cells {
            rho_sum += self.gas_cell(x, y, z).density(volume);
            n += 1.0;
        }
        let rho = (rho_sum / n.max(1.0)).clamp(0.2, 4.0);
        let speed = (2.0 * over / rho).sqrt();
        let outflow_kg = VENT_CD * area * rho * speed * dt;
        let room_mass: f32 = self
            .compartment
            .cells
            .iter()
            .map(|&(x, y, z)| self.gas_cell(x, y, z).total_mass())
            .sum();
        let frac = (outflow_kg / room_mass.max(1.0e-6)).clamp(0.0, 0.25);
        if frac <= 0.0 {
            return;
        }
        let cells = self.compartment.cells.clone();
        let fireball = self.backdraft_active;
        for (x, y, z) in cells {
            let mass = self.gas_cell(x, y, z).total_mass() * frac;
            if openings.iter().any(|&(ox, oy, oz)| ox == x && oy == y && oz == z) {
                self.exhaust_opening_cell(x, y, z, mass, fireball);
            } else if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
                for m in &mut cell.mass {
                    *m *= 1.0 - frac;
                }
            }
        }
    }

    fn maybe_flashover(&mut self, dt: f32) {
        let t = self.compartment.report.upper_layer_k;
        let flux = self.compartment.report.floor_flux_w_m2;
        if t < FLASHOVER_LAYER_K && flux < FLASHOVER_FLOOR_FLUX {
            // Still radiate to exposed surfaces.
            self.radiate_from_layer(flux, dt);
            return;
        }
        self.radiate_from_layer(flux.max(FLASHOVER_FLOOR_FLUX), dt);
        let cells = self.compartment.cells.clone();
        for (gx, gy, gz) in cells {
            for (dx, dy, dz) in NEIGHBORS {
                let x = gx + dx;
                let y = gy + dy;
                let z = gz + dz;
                let dna = self.sample_dna(x, y, z);
                let Some(mat) = material(dna.material) else {
                    continue;
                };
                if mat.combustible && dna.fuel_mass > 0.0 {
                    self.ignite_fuel(x, y, z);
                }
            }
        }
        self.flashover_event = true;
    }

    fn radiate_from_layer(&mut self, flux: f32, dt: f32) {
        if flux <= 0.0 || dt <= 0.0 {
            return;
        }
        let cells = self.compartment.cells.clone();
        let mut heated = HashSet::new();
        for (x, y, z) in cells {
            for (dx, dy, dz) in NEIGHBORS {
                let n = (x + dx, y + dy, z + dz);
                if heated.insert(n) && !self.is_gas_coord(n.0, n.1, n.2) {
                    let area = self.face_area();
                    // Flux is W/m². Energy for this step is flux * area * dt.
                    self.add_heat(n.0, n.1, n.2, flux * area * dt);
                }
            }
        }
    }

    fn best_adjacent_oxygen(&self, x: i32, y: i32, z: i32) -> (f32, Option<(i32, i32, i32)>) {
        let mut best = 0.0;
        let mut pos = None;
        let mut any_gas = false;
        for (dx, dy, dz) in NEIGHBORS {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if self.is_gas_coord(nx, ny, nz) {
                any_gas = true;
                let frac = self.gas_o2_volume_fraction(nx, ny, nz);
                if frac >= best {
                    best = frac;
                    pos = Some((nx, ny, nz));
                }
            }
        }
        if !any_gas {
            // Buried voxel: no oxygen path.
            (0.0, None)
        } else if pos.is_some() && !self.gas.cells.contains_key(&pos.unwrap()) && best > 0.20 {
            // Implicit ambient air.
            (0.209, pos)
        } else {
            (best, pos)
        }
    }

    fn take_oxygen_neighborhood(&mut self, x: i32, y: i32, z: i32, kg: f32) -> f32 {
        self.ensure_gas(x, y, z);
        let mut left = kg;
        let mut got = 0.0;
        let take = self.take_oxygen(x, y, z, left);
        got += take;
        left -= take;
        if left > 0.0 {
            for (dx, dy, dz) in NEIGHBORS {
                if left <= 0.0 {
                    break;
                }
                let nx = x + dx;
                let ny = y + dy;
                let nz = z + dz;
                if self.is_gas_coord(nx, ny, nz) {
                    let t = self.take_oxygen(nx, ny, nz, left);
                    got += t;
                    left -= t;
                }
            }
        }
        got
    }

    fn consume_fuel(&mut self, x: i32, y: i32, z: i32, burned: f32, released: f32) {
        let (coord, index) = crate::grid::split_coord(x, y, z);
        let volume = self.voxel_volume();
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.fuel_mass[index] = (chunk.fuel_mass[index] - burned).max(0.0);
            let dry = (chunk.density[index] * volume).max(1.0e-6);
            let cap = dry * material(MaterialId(chunk.material[index]))
                .map(|m| m.specific_heat)
                .unwrap_or(1000.0);
            chunk.temperature[index] += released * 0.35 / cap.max(1.0e-3);
            let initial = dry;
            chunk.char_fraction[index] = (1.0 - chunk.fuel_mass[index] / initial).clamp(0.0, 1.0);
            chunk.sleeping = false;
        }
    }

    fn smoldering(&self, x: i32, y: i32, z: i32) -> bool {
        let (coord, index) = crate::grid::split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| c.flags[index] & FLAG_SMOLDERING != 0)
            .unwrap_or(false)
    }

    fn set_smolder(&mut self, x: i32, y: i32, z: i32, on: bool) {
        let (coord, index) = crate::grid::split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            if on {
                chunk.flags[index] |= FLAG_SMOLDERING;
                self.smolder_voxels.insert((x, y, z));
            } else {
                chunk.flags[index] &= !FLAG_SMOLDERING;
                self.smolder_voxels.remove(&(x, y, z));
            }
        }
    }

    fn clear_flame(&mut self, x: i32, y: i32, z: i32) {
        let (coord, index) = crate::grid::split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.flags[index] &= !FLAG_BURNING;
        }
        self.burning_voxels.remove(&(x, y, z));
    }

    pub fn open_opening(&mut self, cells: &[(i32, i32, i32)]) {
        for &(x, y, z) in cells {
            self.clear_voxel(x, y, z);
        }
        if let Some(seed) = self.compartment.cells.first().copied() {
            self.refresh_compartment(seed);
        } else if let Some(&seed) = cells.first() {
            self.refresh_compartment(seed);
        }
    }

    /// Room overpressure from the bulk gas state, pascals.
    /// `P = (M / V) R T` with mass-weighted temperature. A flame cell that has
    /// not yet expanded is not treated as its own sealed bomb.
    pub(crate) fn compartment_overpressure_pa(&self) -> f32 {
        if self.compartment.cells.is_empty() {
            return 0.0;
        }
        let volume = self.voxel_volume() * self.compartment.cells.len() as f32;
        let mut mass = 0.0;
        let mut temp_mass = 0.0;
        for &(x, y, z) in &self.compartment.cells {
            let cell = self.gas_cell(x, y, z);
            let m = cell.total_mass();
            mass += m;
            temp_mass += m * cell.temperature;
        }
        if mass <= 1.0e-6 || volume <= 1.0e-6 {
            return 0.0;
        }
        let pressure = (mass / volume) * crate::gas::R_AIR * (temp_mass / mass);
        (pressure - crate::gas::P_AMBIENT).max(0.0)
    }

}

/// MQH upper-layer temperature rise, kelvin. Q in kW, areas in m², hk in kW/(m²·K).
pub fn mqh_delta_t_k(q_kw: f32, opening_area: f32, opening_height: f32, hk: f32, at: f32) -> f32 {
    let vent = (opening_area * opening_height.sqrt()).max(1.0e-4);
    let denom = (vent * hk.max(1.0e-5) * at.max(1.0e-3)).max(1.0e-6);
    6.85 * (q_kw * q_kw / denom).powf(1.0 / 3.0)
}

pub fn kawagoe_hrr_w(area_m2: f32, height_m: f32) -> f32 {
    1500.0 * area_m2 * height_m.max(0.0).sqrt() * 1000.0
}

#[allow(dead_code)]
fn _keep_map(_: HashMap<u8, u8>) {}
