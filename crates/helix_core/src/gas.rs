//! Sparse gas voxels. Ambient air is implicit until a cell is perturbed.
//!
//! Species masses are stored in kilograms: O2, N2, CO2, CO, H2O vapor,
//! fuel vapor, and soot. Transport is a conservative face exchange driven
//! by buoyancy and pressure. A cell that returns to ambient is dropped.

use std::collections::{HashMap, HashSet};

use crate::dna::AMBIENT_K;
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

pub const N_SPECIES: usize = 9;
pub const O2: usize = 0;
pub const N2: usize = 1;
pub const CO2: usize = 2;
pub const CO: usize = 3;
pub const H2O: usize = 4;
pub const FUEL: usize = 5;
pub const SOOT: usize = 6;
pub const PROPANE: usize = 7;
pub const METHANE: usize = 8;

pub const P_AMBIENT: f32 = 101_325.0;
pub const RHO_AMBIENT: f32 = 1.204;
pub const Y_O2_AMBIENT: f32 = 0.233;
pub const Y_N2_AMBIENT: f32 = 0.767;
pub const CP_GAS: f32 = 1005.0;
pub const R_AIR: f32 = 287.0;
pub const G: f32 = 9.81;

const MOLAR: [f32; N_SPECIES] = [
    0.032, 0.028, 0.044, 0.028, 0.018, 0.030, 0.012, 0.0441, 0.01604,
];

pub fn species_molar(species: usize) -> f32 {
    MOLAR.get(species).copied().unwrap_or(0.029)
}

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

#[derive(Clone, Copy, Debug)]
pub struct GasCell {
    pub mass: [f32; N_SPECIES],
    pub temperature: f32,
}

impl GasCell {
    pub fn ambient(volume: f32, ambient_k: f32) -> Self {
        let mass_total = RHO_AMBIENT * volume;
        let mut mass = [0.0; N_SPECIES];
        mass[O2] = Y_O2_AMBIENT * mass_total;
        mass[N2] = Y_N2_AMBIENT * mass_total;
        Self {
            mass,
            temperature: ambient_k,
        }
    }

    pub fn total_mass(&self) -> f32 {
        self.mass.iter().sum()
    }

    pub fn density(&self, volume: f32) -> f32 {
        self.total_mass() / volume.max(1.0e-9)
    }

    pub fn pressure(&self, volume: f32) -> f32 {
        self.density(volume) * R_AIR * self.temperature.max(1.0)
    }

    pub fn mass_fraction(&self, species: usize) -> f32 {
        let total = self.total_mass();
        if total <= 1.0e-12 {
            0.0
        } else {
            self.mass[species] / total
        }
    }

    pub fn volume_fraction(&self, species: usize) -> f32 {
        let mut moles = 0.0;
        for i in 0..N_SPECIES {
            moles += self.mass[i] / MOLAR[i];
        }
        if moles <= 1.0e-12 {
            0.0
        } else {
            (self.mass[species] / MOLAR[species]) / moles
        }
    }

    pub fn is_ambient(&self, volume: f32, ambient_k: f32) -> bool {
        let ambient = Self::ambient(volume, ambient_k);
        if (self.temperature - ambient_k).abs() > 0.4 {
            return false;
        }
        for i in 0..N_SPECIES {
            if (self.mass[i] - ambient.mass[i]).abs() > 1.0e-6 {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Debug, Default)]
pub struct GasField {
    pub cells: HashMap<(i32, i32, i32), GasCell>,
    pub enabled: bool,
    /// Last tick wall time is stored by the caller. Active cell count is here.
    pub last_active: usize,
}

impl GasField {
    pub fn new() -> Self {
        Self {
            cells: HashMap::new(),
            enabled: true,
            last_active: 0,
        }
    }
}

impl VoxelGrid {
    pub fn is_gas_coord(&self, x: i32, y: i32, z: i32) -> bool {
        let id = self.get_material(x, y, z);
        id == MaterialId::EMPTY || id == MaterialId::AIR
    }

    /// Gas is simulated only inside the occupied bounding box plus a one-voxel
    /// halo. The far field stays implicit ambient air.
    pub fn in_gas_halo(&self, x: i32, y: i32, z: i32) -> bool {
        let Some((min, max)) = self.chunk_bounds() else {
            // An empty world still accepts leak and hose gas.
            return true;
        };
        x >= min[0] - 1
            && y >= min[1] - 1
            && z >= min[2] - 1
            && x <= max[0] + 1
            && y <= max[1] + 1
            && z <= max[2] + 1
    }

    pub fn gas_cell(&self, x: i32, y: i32, z: i32) -> GasCell {
        if let Some(cell) = self.gas.cells.get(&(x, y, z)) {
            *cell
        } else {
            GasCell::ambient(self.voxel_volume(), self.ambient_k)
        }
    }

    pub fn ensure_gas(&mut self, x: i32, y: i32, z: i32) {
        if !self.is_gas_coord(x, y, z) {
            return;
        }
        // Explicit writes (leaks, hose steam) may land one ring outside the
        // usual halo. Transport still activates only the halo.
        if !self.in_gas_halo(x, y, z) && self.chunk_bounds().is_some() {
            let Some((min, max)) = self.chunk_bounds() else {
                return;
            };
            let near = x >= min[0] - 2
                && y >= min[1] - 1
                && z >= min[2] - 2
                && x <= max[0] + 2
                && y <= max[1] + 3
                && z <= max[2] + 2;
            if !near {
                return;
            }
        }
        let volume = self.voxel_volume();
        let ambient = self.ambient_k;
        self.gas
            .cells
            .entry((x, y, z))
            .or_insert_with(|| GasCell::ambient(volume, ambient));
    }

    pub fn gas_o2_volume_fraction(&self, x: i32, y: i32, z: i32) -> f32 {
        if !self.is_gas_coord(x, y, z) {
            return 0.0;
        }
        self.gas_cell(x, y, z).volume_fraction(O2)
    }

    pub fn gas_temperature(&self, x: i32, y: i32, z: i32) -> f32 {
        if !self.is_gas_coord(x, y, z) {
            return self.temperature(x, y, z);
        }
        self.gas_cell(x, y, z).temperature
    }

    pub fn total_species_kg(&self) -> [f64; N_SPECIES] {
        let mut total = [0.0; N_SPECIES];
        let ambient = GasCell::ambient(self.voxel_volume(), self.ambient_k);
        // Implicit ambient cells are not stored. Conservation tests seal a
        // known set of cells and sum only stored masses plus a recorded
        // implicit count if needed. Here we sum stored cells only.
        let _ = ambient;
        for cell in self.gas.cells.values() {
            for i in 0..N_SPECIES {
                total[i] += cell.mass[i] as f64;
            }
        }
        total
    }

    pub fn stored_gas_mass_kg(&self) -> f64 {
        self.gas.cells.values().map(|c| c.total_mass() as f64).sum()
    }

    pub fn active_gas_count(&self) -> usize {
        self.gas.cells.len()
    }

    /// Fill every gas coordinate in the axis-aligned box, including implicit
    /// ambient cells, so a sealed conservation test has a closed mass budget.
    pub fn seal_gas_box(&mut self, min: [i32; 3], max: [i32; 3]) {
        for z in min[2]..=max[2] {
            for y in min[1]..=max[1] {
                for x in min[0]..=max[0] {
                    if self.is_gas_coord(x, y, z) {
                        self.ensure_gas(x, y, z);
                    }
                }
            }
        }
    }

    pub fn add_gas_species(&mut self, x: i32, y: i32, z: i32, species: usize, kg: f32, temperature: f32) {
        if kg == 0.0 || !self.is_gas_coord(x, y, z) {
            return;
        }
        self.ensure_gas(x, y, z);
        if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
            let before = cell.total_mass();
            cell.mass[species] = (cell.mass[species] + kg).max(0.0);
            let after = cell.total_mass();
            if after > 1.0e-9 {
                cell.temperature = (before * cell.temperature + kg.max(0.0) * temperature) / after;
            }
        }
    }

    pub fn take_oxygen(&mut self, x: i32, y: i32, z: i32, kg: f32) -> f32 {
        if kg <= 0.0 {
            return 0.0;
        }
        if !self.is_gas_coord(x, y, z) {
            return 0.0;
        }
        // Open air: implicit ambient can supply oxygen without storing a cell
        // until products perturb it.
        if !self.gas.cells.contains_key(&(x, y, z)) {
            let available = GasCell::ambient(self.voxel_volume(), self.ambient_k).mass[O2];
            return kg.min(available);
        }
        let cell = self.gas.cells.get_mut(&(x, y, z)).unwrap();
        let taken = kg.min(cell.mass[O2].max(0.0));
        cell.mass[O2] -= taken;
        taken
    }

    pub fn step_gas(&mut self, dt: f32) {
        if !self.gas.enabled || dt <= 0.0 {
            return;
        }
        self.activate_gas_neighborhood();
        self.transport_gas(dt);
        self.vent_openings(dt);
        self.drop_ambient_gas();
        self.gas.last_active = self.gas.cells.len();
    }

    fn activate_gas_neighborhood(&mut self) {
        let mut seeds: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        seeds.extend(self.burning_voxels.iter().copied());
        for (x, y, z) in seeds {
            for (dx, dy, dz) in NEIGHBORS {
                let nx = x + dx;
                let ny = y + dy;
                let nz = z + dz;
                if self.is_gas_coord(nx, ny, nz) && self.in_gas_halo(nx, ny, nz) {
                    // Only store a neighbor once a stored cell or a fire can
                    // perturb it. Ambient far field stays implicit.
                    if self.gas.cells.contains_key(&(x, y, z))
                        || self.sample_dna(x, y, z).burning
                    {
                        self.ensure_gas(nx, ny, nz);
                    }
                }
            }
        }
    }

    fn transport_gas(&mut self, dt: f32) {
        let keys: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        let volume = self.voxel_volume();
        let dx = self.voxel_size;
        let mut next = self.gas.cells.clone();
        let mut seen = HashSet::new();

        for &(x, y, z) in &keys {
            for (dxn, dyn_, dzn) in NEIGHBORS {
                let b = (x + dxn, y + dyn_, z + dzn);
                if !self.gas.cells.contains_key(&b) {
                    continue;
                }
                let a = (x, y, z);
                let edge = if a < b { (a, b) } else { (b, a) };
                if !seen.insert(edge) {
                    continue;
                }
                let left = self.gas.cells[&a];
                let right = self.gas.cells[&b];
                let rho_l = left.density(volume).clamp(0.2, 4.0);
                let rho_r = right.density(volume).clamp(0.2, 4.0);
                let dp = (left.pressure(volume) - right.pressure(volume)).clamp(-4000.0, 4000.0);
                let rho = 0.5 * (rho_l + rho_r);
                let mut speed = (2.0 * dp.abs() / rho).sqrt() * 0.35;
                if dyn_ != 0 {
                    speed += 0.25 * (G * dx * (rho_l - rho_r).abs() / rho).sqrt();
                }
                // Species also mix slowly even when the pressure jump is small.
                let mix = 0.08;
                let frac = (((speed * dt) / dx).max(mix * dt * 20.0)).clamp(0.0, 0.15);
                let mut moved_lr = [0.0; N_SPECIES];
                let mut moved_rl = [0.0; N_SPECIES];
                // Equal-volume exchange: each side gives `frac` of its mass and
                // receives the same fraction from the neighbour. Totals match.
                for i in 0..N_SPECIES {
                    moved_lr[i] = left.mass[i] * frac;
                    moved_rl[i] = right.mass[i] * frac;
                }
                if let Some(cell) = next.get_mut(&a) {
                    for i in 0..N_SPECIES {
                        cell.mass[i] += moved_rl[i] - moved_lr[i];
                    }
                    let mass_l: f32 = moved_lr.iter().sum();
                    let mass_r: f32 = moved_rl.iter().sum();
                    let energy = cell.total_mass() * cell.temperature - left.temperature * mass_l
                        + right.temperature * mass_r;
                    let mass = cell.total_mass().max(1.0e-8);
                    cell.temperature = (energy / mass).clamp(220.0, 1700.0);
                }
                if let Some(cell) = next.get_mut(&b) {
                    for i in 0..N_SPECIES {
                        cell.mass[i] += moved_lr[i] - moved_rl[i];
                    }
                    let mass_l: f32 = moved_lr.iter().sum();
                    let mass_r: f32 = moved_rl.iter().sum();
                    let energy = cell.total_mass() * cell.temperature - right.temperature * mass_r
                        + left.temperature * mass_l;
                    let mass = cell.total_mass().max(1.0e-8);
                    cell.temperature = (energy / mass).clamp(220.0, 1700.0);
                }
                // Buoyancy: on a vertical face, move extra mass from the hotter
                // cell into the upper cell and return the same total mass.
                if dyn_ != 0 {
                    let lower_key = if a.1 < b.1 { a } else { b };
                    let upper_key = if a.1 < b.1 { b } else { a };
                    let lower = self.gas.cells[&lower_key];
                    let upper = self.gas.cells[&upper_key];
                    if lower.temperature > upper.temperature + 2.0 {
                        // Hot smoke rises. 0.12 per 20 Hz step lifts a ceiling
                        // layer in a few seconds without emptying the lower cell.
                        let lift = 0.12;
                        let mut lower_cell = next[&lower_key];
                        let mut upper_cell = next[&upper_key];
                        for i in 0..N_SPECIES {
                            let rise = lower.mass[i] * lift;
                            let fall = upper.mass[i] * lift;
                            lower_cell.mass[i] += fall - rise;
                            upper_cell.mass[i] += rise - fall;
                        }
                        next.insert(lower_key, lower_cell);
                        next.insert(upper_key, upper_cell);
                    }
                }
            }
        }
        self.gas.cells = next;
    }

    fn vent_openings(&mut self, dt: f32) {
        self.opening_o2_in_kg = 0.0;
        let Some((min, max)) = self.occupied_bounds() else {
            return;
        };
        let volume = self.voxel_volume();
        let area = self.face_area();
        let ambient = GasCell::ambient(volume, self.ambient_k);
        let keys: Vec<(i32, i32, i32)> = self.gas.cells.keys().copied().collect();
        for (x, y, z) in keys {
            let boundary = x <= min[0] || y <= min[1] || z <= min[2] || x >= max[0] || y >= max[1] || z >= max[2];
            if !boundary {
                continue;
            }
            let Some(cell) = self.gas.cells.get(&(x, y, z)).copied() else {
                continue;
            };
            let dp = cell.pressure(volume) - P_AMBIENT;
            let stack = (G * self.voxel_size * (cell.temperature - self.ambient_k).abs()
                / cell.temperature.max(1.0))
            .sqrt();
            let speed = ((2.0 * dp.abs() / cell.density(volume).max(0.2)).sqrt() + 0.55 * stack).min(4.0);
            let frac = ((speed * area * dt) / volume).clamp(0.0, 0.22);
            if frac <= 0.0 {
                continue;
            }
            // Only vent cells that actually touch outdoor air.
            let outdoor = NEIGHBORS.iter().any(|(dx, dy, dz)| {
                let nx = x + dx;
                let ny = y + dy;
                let nz = z + dz;
                self.is_gas_coord(nx, ny, nz)
                    && (nx < min[0] || ny < min[1] || nz < min[2] || nx > max[0] || ny > max[1] || nz > max[2])
            });
            if !outdoor {
                continue;
            }
            // While a backdraft is mixing or deflagrating, the doorway exchange
            // is the gravity current and the orifice vent, not this bulk mix.
            if self.backdraft_mixing || self.backdraft_active {
                continue;
            }
            if let Some(cell) = self.gas.cells.get_mut(&(x, y, z)) {
                // Stack effect: hot openings exhaust, and the same volume of
                // ambient air returns so the doorway both vents and feeds the fire.
                let o2_before = cell.mass[O2];
                for i in 0..N_SPECIES {
                    cell.mass[i] = cell.mass[i] * (1.0 - frac) + ambient.mass[i] * frac;
                }
                self.opening_o2_in_kg += (cell.mass[O2] - o2_before).max(0.0);
                cell.temperature = cell.temperature * (1.0 - 0.5 * frac) + ambient.temperature * 0.5 * frac;
            }
        }
    }

    fn drop_ambient_gas(&mut self) {
        let volume = self.voxel_volume();
        let ambient = self.ambient_k;
        let bounds = self.occupied_bounds();
        self.gas.cells.retain(|key, cell| {
            if !cell.is_ambient(volume, ambient) {
                return true;
            }
            // Keep ambient interior cells so a sealed room does not lose its
            // inventory when a cell is dropped from the sparse map.
            if let Some((min, max)) = bounds {
                key.0 >= min[0]
                    && key.1 >= min[1]
                    && key.2 >= min[2]
                    && key.0 <= max[0]
                    && key.1 <= max[1]
                    && key.2 <= max[2]
            } else {
                false
            }
        });
    }
}

pub fn ambient_o2_volume() -> f32 {
    GasCell::ambient(1.0, AMBIENT_K).volume_fraction(O2)
}
