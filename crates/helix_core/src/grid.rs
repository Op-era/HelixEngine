//! Chunked voxel grid. Each chunk stores common DNA as structure-of-arrays.
//! Class-specific fields live in [`ExtraChannels`] and are allocated on demand.

use std::collections::{HashMap, HashSet};

use crate::dna::{generate_voxel_dna, nominal_voxel_dna, DnaRanges, VoxelDna, AMBIENT_K};
use crate::extras::ExtraChannels;
use crate::material::{material, MaterialId};
use crate::wind::WindField;

pub const CHUNK_SIZE: i32 = 16;
pub const CHUNK_VOXELS: usize = 16 * 16 * 16;
pub const DEFAULT_VOXEL_SIZE: f32 = 0.25;
pub const DEFAULT_HZ: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkCoord {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub material: Vec<u8>,
    /// Region or tissue id. A later voxelizer writes anatomy labels here.
    pub region: Vec<u16>,
    pub temperature: Vec<f32>,
    pub moisture: Vec<f32>,
    pub fuel_mass: Vec<f32>,
    pub density: Vec<f32>,
    pub strength: Vec<f32>,
    pub grain_x: Vec<f32>,
    pub grain_y: Vec<f32>,
    pub grain_z: Vec<f32>,
    pub char_fraction: Vec<f32>,
    pub liquid_frac: Vec<f32>,
    pub vapor_frac: Vec<f32>,
    /// Free vapor mass in this voxel, kg. Bound water stays in moisture.
    pub vapor_kg: Vec<f32>,
    /// Surface-area-to-volume ratio, 1/m.
    pub sav_1_m: Vec<f32>,
    /// Packing ratio, bulk density divided by particle density.
    pub packing: Vec<f32>,
    /// Characteristic fuel thickness, metres.
    pub thickness_m: Vec<f32>,
    pub reaction: Vec<f32>,
    pub flags: Vec<u8>,
    pub extras: ExtraChannels,
    pub sleeping: bool,
}

pub const FLAG_BURNING: u8 = 1;
pub const FLAG_PINNED: u8 = 2;

impl Chunk {
    pub fn empty() -> Self {
        Self {
            material: vec![0; CHUNK_VOXELS],
            region: vec![0; CHUNK_VOXELS],
            temperature: vec![AMBIENT_K; CHUNK_VOXELS],
            moisture: vec![0.0; CHUNK_VOXELS],
            fuel_mass: vec![0.0; CHUNK_VOXELS],
            density: vec![0.0; CHUNK_VOXELS],
            strength: vec![0.0; CHUNK_VOXELS],
            grain_x: vec![1.0; CHUNK_VOXELS],
            grain_y: vec![0.0; CHUNK_VOXELS],
            grain_z: vec![0.0; CHUNK_VOXELS],
            char_fraction: vec![0.0; CHUNK_VOXELS],
            liquid_frac: vec![0.0; CHUNK_VOXELS],
            vapor_frac: vec![0.0; CHUNK_VOXELS],
            vapor_kg: vec![0.0; CHUNK_VOXELS],
            sav_1_m: vec![0.0; CHUNK_VOXELS],
            packing: vec![0.0; CHUNK_VOXELS],
            thickness_m: vec![0.0; CHUNK_VOXELS],
            reaction: vec![0.0; CHUNK_VOXELS],
            flags: vec![0; CHUNK_VOXELS],
            extras: ExtraChannels::new(),
            sleeping: true,
        }
    }

    pub fn is_empty_chunk(&self) -> bool {
        self.material.iter().all(|&m| m == 0)
    }
}

#[inline]
pub fn local_index(lx: i32, ly: i32, lz: i32) -> usize {
    (lx + ly * CHUNK_SIZE + lz * CHUNK_SIZE * CHUNK_SIZE) as usize
}

pub fn split_coord(x: i32, y: i32, z: i32) -> (ChunkCoord, usize) {
    let cx = x.div_euclid(CHUNK_SIZE);
    let cy = y.div_euclid(CHUNK_SIZE);
    let cz = z.div_euclid(CHUNK_SIZE);
    let lx = x.rem_euclid(CHUNK_SIZE);
    let ly = y.rem_euclid(CHUNK_SIZE);
    let lz = z.rem_euclid(CHUNK_SIZE);
    (
        ChunkCoord {
            x: cx,
            y: cy,
            z: cz,
        },
        local_index(lx, ly, lz),
    )
}

#[derive(Clone, Debug)]
pub struct FaceHeat {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Outward face normal, axis aligned: index 0..5 for -X,+X,-Y,+Y,-Z,+Z.
    pub face: u8,
    /// W/m^2 into the voxel.
    pub flux: f32,
}

#[derive(Debug)]
pub struct VoxelGrid {
    pub voxel_size: f32,
    pub sim_hz: f32,
    pub ambient_k: f32,
    pub seed: u32,
    pub chunks: HashMap<ChunkCoord, Chunk>,
    pub wind: WindField,
    pub face_heat: Vec<FaceHeat>,
    pub surfaces: HashMap<(i32, i32, i32, u8), crate::surface::SurfaceStack>,
    pub time_s: f64,
    /// When false, combustion heat is not released. Used by the energy test.
    pub combustion_enabled: bool,
    pub sleep_delta_k: f32,
    pinned: HashSet<(i32, i32, i32)>,
    /// Living plants growing in this grid. Growth uses a coarse daily step.
    pub plants: crate::growth::PlantStand,
    /// Anchored voxels that count as structural supports.
    pub anchors: HashSet<(i32, i32, i32)>,
    /// Bonds broken by the fracture solver.
    pub broken_bonds: HashSet<crate::structure::BondKey>,
    /// External loads applied for the current fracture solve, newtons.
    pub loads: Vec<crate::structure::AppliedLoad>,
    /// Detached clusters that keep their DNA and stay in the heat sim.
    pub debris: Vec<crate::debris::DebrisCluster>,
    pub next_debris_id: u32,
    /// When true, `step` also runs support flood-fill and fracture.
    pub fracture_enabled: bool,
    /// Gravity load used by the approximate stress pass.
    pub gravity_enabled: bool,
    /// Permanent plastic state of each bond.
    pub bond_plastic: HashMap<crate::structure::BondKey, crate::failure::BondPlastic>,
    /// Permanent voxel rest offsets from plastic sag, metres.
    pub voxel_offset: HashMap<(i32, i32, i32), [f32; 3]>,
    /// Dissipated plastic work, joules.
    pub plastic_dissipation_j: f32,
    /// Temperature at which the voxel was stress-free, kelvin.
    pub thermal_ref: HashMap<(i32, i32, i32), f32>,
    /// Moisture at which the voxel was stress-free.
    pub moisture_ref: HashMap<(i32, i32, i32), f32>,
    /// Structure changed since the last completed fracture rebuild.
    pub structure_dirty: bool,
    /// Cached supported voxels from the last full support flood.
    pub support_cache: HashSet<(i32, i32, i32)>,
    /// Sparse gas. Ambient cells are absent until perturbed.
    pub gas: crate::gas::GasField,
    pub compartment: crate::compartment::CompartmentState,
    pub last_hrr_w: f32,
    pub peak_overpressure_pa: f32,
    pub backdraft_event: bool,
    pub flashover_event: bool,
    pub inhibit_s: f32,
    /// Dry-chemical cloud centre. Inhibition applies only inside `inhibit_radius_m`.
    pub inhibit_origin: Option<(i32, i32, i32)>,
    pub inhibit_radius_m: f32,
    pub foam_cover: f32,
    pub foam_area_m2: f32,
    /// Foam blanket depth on a liquid-fuel voxel, metres.
    pub foam_depth_m: HashMap<(i32, i32, i32), f32>,
    /// Distance the backdraft flame has travelled from the opening, metres.
    pub backdraft_flame_m: f32,
    pub backdraft_active: bool,
    /// Door is open, fuel-rich gas is mixing with the gravity current, and
    /// the mixed layer has not yet ignited.
    pub backdraft_mixing: bool,
    pub backdraft_mix_s: f32,
    pub backdraft_ignition_delay_s: f32,
    pub backdraft_origin: Option<(i32, i32, i32)>,
    pub fireball_fuel_kg: f32,
    pub fireball_reach_m: f32,
    /// True after an open room has vented below 500 Pa, so the stored
    /// overpressure of the previously sealed room is not counted as the backdraft peak.
    pub backdraft_vented: bool,
    pub was_sealed: bool,
    pub slopover_area_m2: f32,
    /// Oxygen drawn in through openings on the last gas step, kg.
    pub opening_o2_in_kg: f32,
    /// Burning or smoldering voxels. Combustion walks this list, not the house.
    pub burning_voxels: HashSet<(i32, i32, i32)>,
    pub smolder_voxels: HashSet<(i32, i32, i32)>,
    /// Sim tick counter used to run moisture and thermal mechanics at 5 Hz.
    pub tick_index: u32,
    pub bounds_cache: std::sync::Mutex<Option<Option<([i32; 3], [i32; 3])>>>,
    pub leaks: crate::leak::LeakState,
    pub vessels: Vec<crate::bleve::PressureVessel>,
    pub fireball: crate::bleve::Fireball,
    pub water: crate::water::WaterField,
    pub hose: crate::hose::HoseRuntime,
}

impl Default for VoxelGrid {
    fn default() -> Self {
        Self::new(DEFAULT_VOXEL_SIZE)
    }
}

impl VoxelGrid {
    pub fn new(voxel_size: f32) -> Self {
        Self {
            voxel_size: if voxel_size > 0.0 {
                voxel_size
            } else {
                DEFAULT_VOXEL_SIZE
            },
            sim_hz: DEFAULT_HZ,
            ambient_k: AMBIENT_K,
            seed: 1,
            chunks: HashMap::new(),
            wind: WindField::default(),
            face_heat: Vec::new(),
            surfaces: HashMap::new(),
            time_s: 0.0,
            combustion_enabled: true,
            sleep_delta_k: 0.25,
            pinned: HashSet::new(),
            plants: crate::growth::PlantStand::new(),
            anchors: HashSet::new(),
            broken_bonds: HashSet::new(),
            loads: Vec::new(),
            debris: Vec::new(),
            next_debris_id: 1,
            fracture_enabled: false,
            gravity_enabled: true,
            bond_plastic: HashMap::new(),
            voxel_offset: HashMap::new(),
            plastic_dissipation_j: 0.0,
            thermal_ref: HashMap::new(),
            moisture_ref: HashMap::new(),
            structure_dirty: true,
            support_cache: HashSet::new(),
            gas: crate::gas::GasField::new(),
            compartment: crate::compartment::CompartmentState::default(),
            last_hrr_w: 0.0,
            peak_overpressure_pa: 0.0,
            backdraft_event: false,
            flashover_event: false,
            inhibit_s: 0.0,
            inhibit_origin: None,
            inhibit_radius_m: 0.0,
            foam_cover: 0.0,
            foam_area_m2: 0.0,
            foam_depth_m: HashMap::new(),
            backdraft_flame_m: 0.0,
            backdraft_active: false,
            backdraft_mixing: false,
            backdraft_mix_s: 0.0,
            backdraft_ignition_delay_s: 0.0,
            backdraft_origin: None,
            fireball_fuel_kg: 0.0,
            fireball_reach_m: 0.0,
            backdraft_vented: false,
            was_sealed: true,
            slopover_area_m2: 0.0,
            opening_o2_in_kg: 0.0,
            burning_voxels: HashSet::new(),
            smolder_voxels: HashSet::new(),
            tick_index: 0,
            bounds_cache: std::sync::Mutex::new(None),
            leaks: crate::leak::LeakState::default(),
            vessels: Vec::new(),
            fireball: crate::bleve::Fireball::default(),
            water: crate::water::WaterField::default(),
            hose: crate::hose::HoseRuntime::default(),
        }
    }

    pub fn voxel_volume(&self) -> f32 {
        self.voxel_size * self.voxel_size * self.voxel_size
    }

    pub fn face_area(&self) -> f32 {
        self.voxel_size * self.voxel_size
    }

    fn chunk_mut(&mut self, coord: ChunkCoord) -> &mut Chunk {
        self.chunks.entry(coord).or_insert_with(Chunk::empty)
    }

    pub fn set_material(&mut self, x: i32, y: i32, z: i32, id: MaterialId) {
        let dna = nominal_voxel_dna(id, self.voxel_size);
        self.write_dna(x, y, z, dna);
        if let Some(profile) = crate::catalog::profile(id) {
            self.set_fuel_geometry(x, y, z, profile.sav_1_m, profile.packing_ratio, profile.thickness_m);
        }
    }

    pub fn generate_dna_at(&mut self, x: i32, y: i32, z: i32, ranges: &DnaRanges) {
        let id = self.get_material(x, y, z);
        if id == MaterialId::EMPTY {
            return;
        }
        let mut dna = generate_voxel_dna(id, self.seed, x, y, z, self.voxel_size, ranges);
        dna.temperature = self.temperature(x, y, z);
        let existing = self.region(x, y, z);
        if existing != crate::dna::RegionId::NONE {
            dna.region = existing;
        }
        self.write_dna(x, y, z, dna);
    }

    pub fn write_dna(&mut self, x: i32, y: i32, z: i32, dna: VoxelDna) {
        let (coord, index) = split_coord(x, y, z);
        let chunk = self.chunk_mut(coord);
        chunk.material[index] = dna.material.0;
        chunk.region[index] = dna.region.0;
        chunk.temperature[index] = dna.temperature;
        chunk.moisture[index] = dna.moisture;
        chunk.fuel_mass[index] = dna.fuel_mass;
        chunk.density[index] = dna.density;
        chunk.strength[index] = dna.strength;
        chunk.grain_x[index] = dna.grain[0];
        chunk.grain_y[index] = dna.grain[1];
        chunk.grain_z[index] = dna.grain[2];
        chunk.char_fraction[index] = dna.char_fraction;
        chunk.liquid_frac[index] = dna.liquid_frac;
        chunk.vapor_frac[index] = dna.vapor_frac;
        chunk.reaction[index] = dna.reaction;
        let mut flags = chunk.flags[index] & FLAG_PINNED;
        if dna.burning {
            flags |= FLAG_BURNING;
        }
        chunk.flags[index] = flags;
        chunk.sleeping = false;
        if let Ok(mut cache) = self.bounds_cache.lock() {
            *cache = None;
        }
        if dna.burning {
            self.burning_voxels.insert((x, y, z));
        } else {
            self.burning_voxels.remove(&(x, y, z));
        }
    }

    pub fn get_material(&self, x: i32, y: i32, z: i32) -> MaterialId {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| MaterialId(c.material[index]))
            .unwrap_or(MaterialId::EMPTY)
    }

    pub fn sample_dna(&self, x: i32, y: i32, z: i32) -> VoxelDna {
        let (coord, index) = split_coord(x, y, z);
        let Some(chunk) = self.chunks.get(&coord) else {
            return VoxelDna::empty();
        };
        let id = MaterialId(chunk.material[index]);
        if id == MaterialId::EMPTY {
            return VoxelDna::empty();
        }
        let body = crate::response::PhaseBody {
            temperature: chunk.temperature[index],
            liquid_frac: chunk.liquid_frac[index],
            vapor_frac: chunk.vapor_frac[index],
        };
        let phase = if crate::response::melt_point(id).is_some() {
            body.phase()
        } else {
            crate::response::Phase::Solid
        };
        VoxelDna {
            material: id,
            class: crate::response::live_class(id, phase),
            region: crate::dna::RegionId(chunk.region[index]),
            temperature: chunk.temperature[index],
            moisture: chunk.moisture[index],
            fuel_mass: chunk.fuel_mass[index],
            density: chunk.density[index],
            strength: chunk.strength[index],
            grain: [
                chunk.grain_x[index],
                chunk.grain_y[index],
                chunk.grain_z[index],
            ],
            char_fraction: chunk.char_fraction[index],
            burning: chunk.flags[index] & FLAG_BURNING != 0,
            phase,
            liquid_frac: chunk.liquid_frac[index],
            vapor_frac: chunk.vapor_frac[index],
            reaction: chunk.reaction[index],
        }
    }

    pub fn temperature(&self, x: i32, y: i32, z: i32) -> f32 {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| c.temperature[index])
            .unwrap_or(self.ambient_k)
    }

    pub fn set_phase_fractions(&mut self, x: i32, y: i32, z: i32, liquid: f32, vapor: f32) {
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.liquid_frac[index] = liquid;
            chunk.vapor_frac[index] = vapor;
            chunk.sleeping = false;
        }
    }

    pub fn set_temperature(&mut self, x: i32, y: i32, z: i32, kelvin: f32) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.temperature[index] = kelvin;
            chunk.sleeping = false;
        }
    }

    pub fn set_fuel_mass(&mut self, x: i32, y: i32, z: i32, mass_kg: f32) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.fuel_mass[index] = mass_kg.max(0.0);
        }
    }

    pub fn dry_chemical_inhibits(&self, x: i32, y: i32, z: i32) -> bool {
        if self.inhibit_s <= 0.0 {
            return false;
        }
        let Some((ox, oy, oz)) = self.inhibit_origin else {
            return false;
        };
        let dx = (x - ox) as f32 * self.voxel_size;
        let dy = (y - oy) as f32 * self.voxel_size;
        let dz = (z - oz) as f32 * self.voxel_size;
        dx * dx + dy * dy + dz * dz <= self.inhibit_radius_m * self.inhibit_radius_m
    }

    pub fn set_moisture(&mut self, x: i32, y: i32, z: i32, moisture: f32) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.moisture[index] = moisture.max(0.0);
            chunk.sleeping = false;
        }
    }

    pub fn moisture(&self, x: i32, y: i32, z: i32) -> f32 {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| c.moisture[index])
            .unwrap_or(0.0)
    }

    pub fn set_soil_hardness(&mut self, x: i32, y: i32, z: i32, hardness: f32) {
        if self.get_material(x, y, z) != MaterialId::SOIL {
            return;
        }
        self.set_extra_scalar(
            x,
            y,
            z,
            crate::extras::channels::SOIL_HARDNESS,
            hardness.clamp(0.0, 1.0),
        );
    }

    pub fn soil_hardness(&self, x: i32, y: i32, z: i32) -> f32 {
        if self.get_material(x, y, z) != MaterialId::SOIL {
            return 1.0;
        }
        self.extra_scalar(x, y, z, crate::extras::channels::SOIL_HARDNESS)
            .unwrap_or(0.45)
    }

    /// Fill a soil voxel with moisture, hardness, and temperature in one call.
    pub fn set_soil(&mut self, x: i32, y: i32, z: i32, moisture: f32, hardness: f32, kelvin: f32) {
        self.set_material(x, y, z, MaterialId::SOIL);
        self.set_moisture(x, y, z, moisture);
        self.set_soil_hardness(x, y, z, hardness);
        self.set_temperature(x, y, z, kelvin);
    }

    pub fn clear_voxel(&mut self, x: i32, y: i32, z: i32) {
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.material[index] = 0;
            chunk.region[index] = 0;
            chunk.temperature[index] = self.ambient_k;
            chunk.moisture[index] = 0.0;
            chunk.fuel_mass[index] = 0.0;
            chunk.density[index] = 0.0;
            chunk.strength[index] = 0.0;
            chunk.grain_x[index] = 1.0;
            chunk.grain_y[index] = 0.0;
            chunk.grain_z[index] = 0.0;
            chunk.char_fraction[index] = 0.0;
            chunk.liquid_frac[index] = 0.0;
            chunk.vapor_frac[index] = 0.0;
            chunk.reaction[index] = 0.0;
            chunk.flags[index] = 0;
            chunk.sleeping = false;
        }
        self.pinned.remove(&(x, y, z));
        self.anchors.remove(&(x, y, z));
        self.burning_voxels.remove(&(x, y, z));
        if let Ok(mut cache) = self.bounds_cache.lock() {
            *cache = None;
        }
    }

    pub fn set_region(&mut self, x: i32, y: i32, z: i32, region: crate::dna::RegionId) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.region[index] = region.0;
        }
    }

    pub fn region(&self, x: i32, y: i32, z: i32) -> crate::dna::RegionId {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| crate::dna::RegionId(c.region[index]))
            .unwrap_or(crate::dna::RegionId::NONE)
    }

    pub fn set_grain(&mut self, x: i32, y: i32, z: i32, grain: [f32; 3]) {
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        let g = crate::dna::normalize(grain);
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.grain_x[index] = g[0];
            chunk.grain_y[index] = g[1];
            chunk.grain_z[index] = g[2];
        }
    }

    pub fn pin_temperature(&mut self, x: i32, y: i32, z: i32, kelvin: f32) {
        self.set_temperature(x, y, z, kelvin);
        self.pinned.insert((x, y, z));
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.flags[index] |= FLAG_PINNED;
        }
    }

    pub fn is_pinned(&self, x: i32, y: i32, z: i32) -> bool {
        self.pinned.contains(&(x, y, z))
    }

    pub fn add_heat(&mut self, x: i32, y: i32, z: i32, joules: f32) {
        let dna = self.sample_dna(x, y, z);
        if dna.material == MaterialId::EMPTY {
            return;
        }
        if crate::catalog::is_water_cycle(dna.material)
            || crate::response::melt_point(dna.material).is_some()
        {
            let mass = dna.density * self.voxel_volume();
            let body = crate::response::apply_phase_heat(
                dna.material,
                mass,
                crate::response::PhaseBody {
                    temperature: dna.temperature,
                    liquid_frac: dna.liquid_frac,
                    vapor_frac: dna.vapor_frac,
                },
                joules,
            );
            self.set_temperature(x, y, z, body.temperature);
            self.set_phase_fractions(x, y, z, body.liquid_frac, body.vapor_frac);
            return;
        }
        let cap = self.heat_capacity(&dna);
        if cap > 0.0 {
            self.set_temperature(x, y, z, dna.temperature + joules / cap);
        }
    }

    pub fn heat_capacity(&self, dna: &VoxelDna) -> f32 {
        let Some(mat) = material(dna.material) else {
            return 0.0;
        };
        let dry_mass = dna.density * self.voxel_volume();
        let water_mass = dna.moisture * dry_mass;
        dry_mass * mat.specific_heat + water_mass * 4184.0
    }

    pub fn set_extra_scalar(&mut self, x: i32, y: i32, z: i32, channel: &str, value: f32) {
        let (coord, index) = split_coord(x, y, z);
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        self.chunk_mut(coord)
            .extras
            .set_scalar(channel, index, value);
    }

    pub fn extra_scalar(&self, x: i32, y: i32, z: i32, channel: &str) -> Option<f32> {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .and_then(|c| c.extras.scalar(channel, index))
    }

    pub fn set_extra_vector(&mut self, x: i32, y: i32, z: i32, channel: &str, value: [f32; 3]) {
        let (coord, index) = split_coord(x, y, z);
        if self.get_material(x, y, z) == MaterialId::EMPTY {
            return;
        }
        self.chunk_mut(coord)
            .extras
            .set_vector(channel, index, value);
    }

    pub fn extra_vector(&self, x: i32, y: i32, z: i32, channel: &str) -> Option<[f32; 3]> {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .and_then(|c| c.extras.vector(channel, index))
    }

    /// Bounds of occupied chunks, expanded to the chunk faces. Cheap enough
    /// to call from the gas halo without scanning every voxel.
    pub fn chunk_bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        let mut any = false;
        for coord in self.chunks.keys() {
            any = true;
            min[0] = min[0].min(coord.x * CHUNK_SIZE);
            min[1] = min[1].min(coord.y * CHUNK_SIZE);
            min[2] = min[2].min(coord.z * CHUNK_SIZE);
            max[0] = max[0].max(coord.x * CHUNK_SIZE + CHUNK_SIZE - 1);
            max[1] = max[1].max(coord.y * CHUNK_SIZE + CHUNK_SIZE - 1);
            max[2] = max[2].max(coord.z * CHUNK_SIZE + CHUNK_SIZE - 1);
        }
        if any {
            Some((min, max))
        } else {
            None
        }
    }

    pub fn occupied_bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        if let Ok(cache) = self.bounds_cache.lock() {
            if let Some(cached) = *cache {
                return cached;
            }
        }
        let computed = self.scan_occupied_bounds();
        if let Ok(mut cache) = self.bounds_cache.lock() {
            *cache = Some(computed);
        }
        computed
    }

    fn scan_occupied_bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        let mut any = false;
        for (coord, chunk) in &self.chunks {
            for lz in 0..CHUNK_SIZE {
                for ly in 0..CHUNK_SIZE {
                    for lx in 0..CHUNK_SIZE {
                        let i = local_index(lx, ly, lz);
                        if chunk.material[i] == 0 {
                            continue;
                        }
                        any = true;
                        let x = coord.x * CHUNK_SIZE + lx;
                        let y = coord.y * CHUNK_SIZE + ly;
                        let z = coord.z * CHUNK_SIZE + lz;
                        min[0] = min[0].min(x);
                        min[1] = min[1].min(y);
                        min[2] = min[2].min(z);
                        max[0] = max[0].max(x);
                        max[1] = max[1].max(y);
                        max[2] = max[2].max(z);
                    }
                }
            }
        }
        if any {
            Some((min, max))
        } else {
            None
        }
    }

    /// Sensible heat plus stored latent heat of fusion and vaporization, joules.
    pub fn thermal_energy(&self) -> f64 {
        let mut energy = 0.0;
        let volume = self.voxel_volume();
        for chunk in self.chunks.values() {
            for i in 0..CHUNK_VOXELS {
                let id = MaterialId(chunk.material[i]);
                let Some(mat) = material(id) else { continue };
                let mass = chunk.density[i] * volume;
                if crate::catalog::is_water_cycle(id) || crate::response::melt_point(id).is_some() {
                    energy += crate::response::enthalpy_j(
                        id,
                        mass,
                        crate::response::PhaseBody {
                            temperature: chunk.temperature[i],
                            liquid_frac: chunk.liquid_frac[i],
                            vapor_frac: chunk.vapor_frac[i],
                        },
                    ) as f64;
                } else {
                    energy += (mass * mat.specific_heat * chunk.temperature[i]) as f64;
                }
                let water = chunk.moisture[i] * mass;
                if water > 0.0 {
                    energy += crate::response::enthalpy_j(
                        MaterialId::WATER,
                        water,
                        crate::response::PhaseBody {
                            temperature: chunk.temperature[i],
                            liquid_frac: chunk.liquid_frac[i],
                            vapor_frac: chunk.vapor_frac[i],
                        },
                    ) as f64;
                }
            }
        }
        for ((x, y, z, _), stack) in &self.surfaces {
            let id = self.get_material(*x, *y, *z);
            if let Some(mat) = material(id) {
                energy += stack.energy(mat, self.face_area(), self.sample_dna(*x, *y, *z).density);
            }
        }
        energy
    }

    pub fn surface_temperature(&self, x: i32, y: i32, z: i32, face: u8) -> Option<f32> {
        self.surfaces
            .get(&(x, y, z, face))
            .map(|stack| stack.surface_k())
    }

    pub fn burning_count(&self) -> usize {
        self.chunks
            .values()
            .map(|c| c.flags.iter().filter(|f| **f & FLAG_BURNING != 0).count())
            .sum()
    }

    pub fn max_temperature(&self) -> f32 {
        let mut max_t = self.ambient_k;
        for chunk in self.chunks.values() {
            for i in 0..CHUNK_VOXELS {
                if chunk.material[i] != 0 {
                    max_t = max_t.max(chunk.temperature[i]);
                }
            }
        }
        max_t
    }

    pub fn sleeping_chunk_count(&self) -> usize {
        self.chunks.values().filter(|c| c.sleeping).count()
    }

    pub fn wake_all(&mut self) {
        for chunk in self.chunks.values_mut() {
            chunk.sleeping = false;
        }
    }
}

// Moisture latent heat is tracked separately during evaporation. The conservation
// test stays below boiling, so the latent term is zero there. Kept out of the
// sensible sum so the 1% check measures conduction bookkeeping.
const LATENT_PLACEHOLDER: f64 = 0.0;
