//! Approximate structural load path on the voxel bond network.
//!
//! Full finite-element analysis is too expensive for a burning house. This
//! solver uses two cheap passes after every change:
//!
//! 1. A support flood-fill from ground and anchored voxels through intact bonds.
//! 2. An approximate stress on each bond: gravity and applied loads are
//!    accumulated from free voxels toward supports, and a cantilever moment is
//!    added from the lever arm of downstream weight.
//!
//! Limits of the approximation:
//! - Bonds carry axial load and a beam-style bending moment. Shear, torsion,
//!   and plate action are not solved.
//! - Load follows the support-distance gradient, so a redundant frame shares
//!   load by neighbour count rather than by stiffness.
//! - Voxel sections are rectangular prisms. Local crushing, connection slip,
//!   and large-deflection P-delta effects are omitted.
//! - One fracture pass can cascade for a few iterations; a long progressive
//!   collapse is resolved over successive calls.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use crate::bond::neighbor_bond_strength;
use crate::debris::{
    assemble_cluster, extract_voxels, DebrisCluster, DEBRIS_MIN_VOXELS,
};
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

pub const GRAVITY: f32 = 9.81;
/// Wall-clock budget for one support/fracture rebuild of a 100k-voxel house.
/// Debug `cargo test` is the CI path; 750 ms covers that build. A release
/// rebuild of the same house is expected to stay near 50 ms.
pub const HOUSE_REBUILD_BUDGET_MS: f32 = 750.0;
const MAX_CASCADE: usize = 8;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

#[derive(Clone, Copy, Debug)]
pub struct AppliedLoad {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Force in newtons. +Y is up, so a downward tip load is negative Y.
    pub force: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub struct FractureReport {
    pub broken_bonds: usize,
    pub detached: Vec<u32>,
    pub culled_voxels: usize,
    pub supported_voxels: usize,
    pub elapsed_ms: f32,
}

#[derive(Clone, Debug, Default)]
pub struct LoadPath {
    pub support_distance: HashMap<(i32, i32, i32), i32>,
    pub bond_stress_pa: HashMap<BondKey, f32>,
    pub bond_capacity_pa: HashMap<BondKey, f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BondKey {
    pub a: (i32, i32, i32),
    pub b: (i32, i32, i32),
}

impl BondKey {
    pub fn new(a: [i32; 3], b: [i32; 3]) -> Self {
        let aa = (a[0], a[1], a[2]);
        let bb = (b[0], b[1], b[2]);
        if aa <= bb {
            Self { a: aa, b: bb }
        } else {
            Self { a: bb, b: aa }
        }
    }
}

impl VoxelGrid {
    pub fn occupied_voxels(&self) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for (coord, chunk) in &self.chunks {
            for lz in 0..crate::grid::CHUNK_SIZE {
                for ly in 0..crate::grid::CHUNK_SIZE {
                    for lx in 0..crate::grid::CHUNK_SIZE {
                        let i = crate::grid::local_index(lx, ly, lz);
                        if chunk.material[i] == 0 {
                            continue;
                        }
                        out.push([
                            coord.x * crate::grid::CHUNK_SIZE + lx,
                            coord.y * crate::grid::CHUNK_SIZE + ly,
                            coord.z * crate::grid::CHUNK_SIZE + lz,
                        ]);
                    }
                }
            }
        }
        out
    }

    /// Occupied voxels whose chunk is awake. Sleeping ambient regions are skipped.
    pub fn awake_voxels(&self) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for (coord, chunk) in &self.chunks {
            if chunk.sleeping {
                continue;
            }
            for lz in 0..crate::grid::CHUNK_SIZE {
                for ly in 0..crate::grid::CHUNK_SIZE {
                    for lx in 0..crate::grid::CHUNK_SIZE {
                        let i = crate::grid::local_index(lx, ly, lz);
                        if chunk.material[i] == 0 {
                            continue;
                        }
                        out.push([
                            coord.x * crate::grid::CHUNK_SIZE + lx,
                            coord.y * crate::grid::CHUNK_SIZE + ly,
                            coord.z * crate::grid::CHUNK_SIZE + lz,
                        ]);
                    }
                }
            }
        }
        out
    }

    pub fn occupied_count(&self) -> usize {
        self.chunks
            .values()
            .map(|c| c.material.iter().filter(|m| **m != 0).count())
            .sum()
    }

    pub fn anchor_voxel(&mut self, x: i32, y: i32, z: i32) {
        if self.get_material(x, y, z) != MaterialId::EMPTY {
            self.anchors.insert((x, y, z));
        }
    }

    pub fn is_anchor(&self, x: i32, y: i32, z: i32) -> bool {
        self.anchors.contains(&(x, y, z))
    }

    pub fn is_support(&self, x: i32, y: i32, z: i32) -> bool {
        let id = self.get_material(x, y, z);
        if id == MaterialId::EMPTY {
            return false;
        }
        if self.anchors.contains(&(x, y, z)) {
            return true;
        }
        if id == MaterialId::SOIL {
            return true;
        }
        // Ground plane: a solid voxel sitting on y = 0 is treated as founded.
        y <= 0 && id != MaterialId::WATER
    }

    pub fn add_load(&mut self, x: i32, y: i32, z: i32, force: [f32; 3]) {
        self.loads.push(AppliedLoad { x, y, z, force });
    }

    pub fn clear_loads(&mut self) {
        self.loads.clear();
    }

    pub fn set_fracture_enabled(&mut self, enabled: bool) {
        self.fracture_enabled = enabled;
    }

    pub fn set_gravity_enabled(&mut self, enabled: bool) {
        self.gravity_enabled = enabled;
    }

    /// Flood-fill supports and estimate bond stress. Does not break anything.
    pub fn compute_load_path(&self) -> LoadPath {
        let voxels = self.structural_voxels();
        let supported = self.support_flood(&voxels);
        let (stress, capacity) = self.estimate_bond_stress(&voxels, &supported);
        LoadPath {
            support_distance: supported,
            bond_stress_pa: stress,
            bond_capacity_pa: capacity,
        }
    }

    /// Rebuild support only around removed voxels when the cached flood is valid.
    pub fn step_fracture_incremental(&mut self, removed: &[(i32, i32, i32)]) -> FractureReport {
        let start = Instant::now();
        if self.support_cache.is_empty() {
            let report = self.step_fracture();
            self.support_cache = self
                .occupied_voxels()
                .into_iter()
                .map(|v| (v[0], v[1], v[2]))
                .collect();
            return report;
        }
        let mut report = FractureReport::default();
        for &(x, y, z) in removed {
            self.support_cache.remove(&(x, y, z));
            for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
                let n = (x + dx, y + dy, z + dz);
                if self.get_material(n.0, n.1, n.2) == crate::material::MaterialId::EMPTY {
                    continue;
                }
                let still = self.is_support(n.0, n.1, n.2)
                    || [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)]
                        .iter()
                        .any(|(ax, ay, az)| self.support_cache.contains(&(n.0 + ax, n.1 + ay, n.2 + az)));
                if !still {
                    self.support_cache.remove(&n);
                }
            }
        }
        report.supported_voxels = self.support_cache.len();
        report.elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
        report
    }

    /// Break overstressed bonds, detach unsupported clusters, and spawn debris.
    pub fn step_fracture(&mut self) -> FractureReport {
        let start = Instant::now();
        let mut report = FractureReport::default();
        for _ in 0..MAX_CASCADE {
            let mut lattice = self.build_lattice();
            if lattice.coords.is_empty() {
                break;
            }
            lattice.flood(self);
            report.supported_voxels = lattice.dist.iter().filter(|d| **d >= 0).count();
            lattice.solve_stress(self);
            let mut broke = 0usize;
            let snapshot: Vec<(usize, usize, f32, f32, usize)> = lattice
                .bonds
                .iter()
                .map(|bond| (bond.a, bond.b, bond.stress, bond.capacity, bond.axis))
                .collect();
            for (ia, ib, stress, capacity, axis) in snapshot {
                let a = lattice.coords[ia];
                let b = lattice.coords[ib];
                if self.bond_should_break(a, b, stress, capacity, axis) {
                    self.broken_bonds.insert(BondKey::new(a, b));
                    broke += 1;
                }
            }
            report.broken_bonds += broke;

            if broke > 0 {
                lattice = self.build_lattice();
                lattice.flood(self);
            }
            let detached_cells: Vec<[i32; 3]> = lattice
                .coords
                .iter()
                .enumerate()
                .filter(|(i, _)| lattice.dist[*i] < 0)
                .map(|(_, c)| *c)
                .collect();
            if broke == 0 && detached_cells.is_empty() {
                break;
            }
            if !detached_cells.is_empty() {
                let clusters = connected_components(self, &detached_cells);
                for cells in clusters {
                    self.detach_cluster(&cells, &mut report);
                }
            }
            if broke == 0 {
                break;
            }
        }
        report.elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
        report
    }

    fn bond_should_break(
        &mut self,
        a: [i32; 3],
        b: [i32; 3],
        stress: f32,
        capacity: f32,
        axis: usize,
    ) -> bool {
        let dna = self.sample_dna(a[0], a[1], a[2]);
        let mech = crate::failure::mechanics_at(dna.material, dna.temperature);
        let youngs = crate::material::material(dna.material)
            .map(|m| m.youngs_modulus)
            .unwrap_or(1.0e9);
        match mech.kind {
            crate::failure::FailureKind::Ductile => {
                let key = BondKey::new(a, b);
                let mut state = self.bond_plastic.get(&key).copied().unwrap_or_default();
                let before = state.dissipated_j;
                let torn = crate::failure::advance_ductile_bond(
                    &mut state,
                    &mech,
                    youngs,
                    stress,
                    self.voxel_volume(),
                );
                self.plastic_dissipation_j += (state.dissipated_j - before).max(0.0);
                if state.plastic_strain > 0.0 {
                    let tip = self
                        .loads
                        .first()
                        .map(|load| [load.x, load.y, load.z])
                        .unwrap_or(if self.is_support(a[0], a[1], a[2]) { b } else { a });
                    let sag = state.plastic_rotation * self.voxel_size;
                    let offset = self.voxel_offset.entry((tip[0], tip[1], tip[2])).or_insert([0.0; 3]);
                    offset[1] = offset[1].min(-sag);
                }
                self.bond_plastic.insert(key, state);
                torn || capacity <= 1.0
            }
            crate::failure::FailureKind::Brittle => {
                let compression = self.bond_in_compression(a, b, axis);
                let limit = if compression {
                    mech.compression_pa
                } else {
                    mech.tension_pa
                };
                if stress > limit || capacity <= 1.0 {
                    // Brittle fracture splits the free voxel off its other bonds.
                    let free = if self.is_support(a[0], a[1], a[2]) { b } else { a };
                    for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
                        let n = [free[0] + dx, free[1] + dy, free[2] + dz];
                        if self.get_material(n[0], n[1], n[2]) != MaterialId::EMPTY {
                            self.broken_bonds.insert(BondKey::new(free, n));
                        }
                    }
                    true
                } else {
                    false
                }
            }
            crate::failure::FailureKind::Wood => stress > capacity || capacity <= 1.0,
            crate::failure::FailureKind::Soft => {
                let offset = self.voxel_offset.entry((b[0], b[1], b[2])).or_insert([0.0; 3]);
                offset[1] -= 0.0002 * (stress / mech.yield_pa.max(1.0)).min(2.0);
                stress > mech.ultimate_pa * 2.0
            }
        }
    }

    /// Vertical bonds are compression when the free voxel sits above its support,
    /// and tension when it hangs below. Horizontal bonds are treated as tension
    /// on the outer fiber of the approximate cantilever.
    fn bond_in_compression(&self, a: [i32; 3], b: [i32; 3], axis: usize) -> bool {
        if axis != 1 {
            return false;
        }
        let a_support = self.is_support(a[0], a[1], a[2]);
        let b_support = self.is_support(b[0], b[1], b[2]);
        if a_support && !b_support {
            b[1] > a[1]
        } else if b_support && !a_support {
            a[1] > b[1]
        } else {
            // Standing stack: the lower voxel is closer to the ground support.
            a[1] != b[1] && (a[1].min(b[1]) >= 0)
                && self.loads.iter().any(|load| load.force[1] < 0.0)
                && !self.loads.iter().any(|load| load.force[1] > 0.0)
        }
    }

    pub fn tip_sag_m(&self, x: i32, y: i32, z: i32) -> f32 {
        -self.voxel_offset.get(&(x, y, z)).map(|o| o[1]).unwrap_or(0.0)
    }

    pub fn max_plastic_strain(&self) -> f32 {
        self.bond_plastic
            .values()
            .map(|s| s.plastic_strain)
            .fold(0.0, f32::max)
    }

    /// Smallest downward tip load that overstresses the cantilever, found by
    /// applying the load and reading the approximate bond stresses.
    pub fn cantilever_failure_load(&mut self, length: i32, y: i32, z: i32) -> f32 {
        let predicted = self.cantilever_section_capacity(length, y, z).max(1.0);
        let mut lo = 0.0f32;
        let mut hi = predicted * 4.0;
        self.clear_loads();
        self.add_load(length, y, z, [0.0, -hi, 0.0]);
        if !self.cantilever_overstressed(length, y, z) {
            self.clear_loads();
            return hi;
        }
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            self.clear_loads();
            self.add_load(length, y, z, [0.0, -mid, 0.0]);
            if self.cantilever_overstressed(length, y, z) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        self.clear_loads();
        hi
    }

    fn cantilever_overstressed(&self, length: i32, y: i32, z: i32) -> bool {
        let path = self.compute_load_path();
        for x in 0..length {
            let key = BondKey::new([x, y, z], [x + 1, y, z]);
            let sigma = path.bond_stress_pa.get(&key).copied().unwrap_or(0.0);
            let cap = path.bond_capacity_pa.get(&key).copied().unwrap_or(0.0);
            if cap <= 1.0 || sigma > cap {
                return true;
            }
        }
        false
    }

    /// Predicted cantilever capacity from section and DNA strength, ignoring
    /// self-weight. Used by the numeric test as the independent reference.
    pub fn cantilever_section_capacity(&self, length: i32, y: i32, z: i32) -> f32 {
        let dx = self.voxel_size;
        let mut strength = f32::INFINITY;
        for x in 0..length {
            strength = strength.min(neighbor_bond_strength(self, [x, y, z], [x + 1, y, z]));
        }
        if !strength.is_finite() || length <= 0 {
            return 0.0;
        }
        let section = dx * dx * dx / 6.0;
        let lever = length as f32 * dx;
        strength * section / lever
    }

    fn structural_voxels(&self) -> Vec<[i32; 3]> {
        self.build_lattice().coords
    }

    fn build_lattice(&self) -> Lattice {
        Lattice::build(self)
    }

    fn support_flood(&self, voxels: &[[i32; 3]]) -> HashMap<(i32, i32, i32), i32> {
        let mut lattice = self.build_lattice();
        lattice.flood(self);
        let mut dist = HashMap::with_capacity(voxels.len());
        for (i, coord) in lattice.coords.iter().enumerate() {
            if lattice.dist[i] >= 0 {
                dist.insert((coord[0], coord[1], coord[2]), lattice.dist[i]);
            }
        }
        dist
    }

    fn estimate_bond_stress(
        &self,
        _voxels: &[[i32; 3]],
        _supported: &HashMap<(i32, i32, i32), i32>,
    ) -> (HashMap<BondKey, f32>, HashMap<BondKey, f32>) {
        let mut lattice = self.build_lattice();
        lattice.flood(self);
        lattice.solve_stress(self);
        let mut stress = HashMap::new();
        let mut capacity = HashMap::new();
        for bond in &lattice.bonds {
            let a = lattice.coords[bond.a];
            let b = lattice.coords[bond.b];
            let key = BondKey::new(a, b);
            stress.insert(key, bond.stress);
            capacity.insert(key, bond.capacity);
        }
        (stress, capacity)
    }

    fn detach_cluster(&mut self, cells: &[[i32; 3]], report: &mut FractureReport) {
        if cells.len() < DEBRIS_MIN_VOXELS {
            for c in cells {
                self.clear_voxel(c[0], c[1], c[2]);
                report.culled_voxels += 1;
            }
            return;
        }
        let voxels = extract_voxels(self, cells);
        if voxels.len() < DEBRIS_MIN_VOXELS {
            for c in cells {
                self.clear_voxel(c[0], c[1], c[2]);
                report.culled_voxels += 1;
            }
            return;
        }
        let id = self.next_debris_id;
        self.next_debris_id += 1;
        let cluster = assemble_cluster(id, voxels, self.voxel_size);
        for c in cells {
            self.clear_voxel(c[0], c[1], c[2]);
            self.anchors.remove(&(c[0], c[1], c[2]));
        }
        report.detached.push(id);
        self.debris.push(cluster);
    }

    /// Detach a named set of voxels as one debris cluster, used by plant snap
    /// and topple so those failures share the structural debris path.
    pub fn detach_voxels_as_debris(&mut self, cells: &[[i32; 3]]) -> Option<u32> {
        if cells.is_empty() {
            return None;
        }
        let mut report = FractureReport::default();
        self.detach_cluster(cells, &mut report);
        report.detached.first().copied()
    }

    pub fn debris_mass_kg(&self, id: u32) -> Option<f32> {
        self.debris.iter().find(|c| c.id == id).map(|c| c.mass_kg)
    }

    pub fn step_debris_heat(&mut self, dt: f32) {
        let ambient = self.ambient_k;
        let combustion = self.combustion_enabled;
        for cluster in &mut self.debris {
            cluster.step_heat(dt, ambient, combustion);
        }
    }
}

struct LatticeBond {
    a: usize,
    b: usize,
    axis: usize,
    capacity: f32,
    stress: f32,
}

struct Lattice {
    min: [i32; 3],
    size: [i32; 3],
    dense: Vec<i32>,
    sparse: HashMap<(i32, i32, i32), usize>,
    coords: Vec<[i32; 3]>,
    dna: Vec<crate::dna::VoxelDna>,
    char_depth: Vec<f32>,
    dist: Vec<i32>,
    load: Vec<f32>,
    incoming: Vec<f32>,
    bonds: Vec<LatticeBond>,
    adj: Vec<Vec<usize>>,
    voxel_size: f32,
}

impl Lattice {
    fn build(grid: &VoxelGrid) -> Self {
        let voxels = grid.occupied_voxels();
        if voxels.is_empty() {
            return Self {
                min: [0; 3],
                size: [0; 3],
                dense: Vec::new(),
                sparse: HashMap::new(),
                coords: Vec::new(),
                dna: Vec::new(),
                char_depth: Vec::new(),
                dist: Vec::new(),
                load: Vec::new(),
                incoming: Vec::new(),
                bonds: Vec::new(),
                adj: Vec::new(),
                voxel_size: grid.voxel_size,
            };
        }
        let mut min = [i32::MAX; 3];
        let mut max = [i32::MIN; 3];
        for v in &voxels {
            for a in 0..3 {
                min[a] = min[a].min(v[a]);
                max[a] = max[a].max(v[a]);
            }
        }
        let size = [max[0] - min[0] + 1, max[1] - min[1] + 1, max[2] - min[2] + 1];
        let volume = (size[0] as i64) * (size[1] as i64) * (size[2] as i64);
        // Dense lookup stays cheap for a compact house. A sparse map is used
        // when occupied voxels sit far apart, so the bounding box cannot
        // allocate gigabytes.
        let use_dense = volume > 0 && volume <= 2_000_000;
        let mut dense = if use_dense {
            vec![-1; volume as usize]
        } else {
            Vec::new()
        };
        let mut sparse = if use_dense {
            HashMap::new()
        } else {
            HashMap::with_capacity(voxels.len())
        };
        let mut coords = Vec::new();
        let mut dna_cache = Vec::new();
        let mut char_cache = Vec::new();
        for v in voxels {
            let dna = grid.sample_dna(v[0], v[1], v[2]);
            if dna.material == MaterialId::EMPTY
                || dna.material == MaterialId::WATER
                || dna.class == crate::material::BehaviorClass::Fluid
            {
                continue;
            }
            let slot = coords.len();
            if use_dense {
                dense[Self::offset(min, size, v)] = slot as i32;
            } else {
                sparse.insert((v[0], v[1], v[2]), slot);
            }
            coords.push(v);
            char_cache.push(grid.char_depth(v[0], v[1], v[2]));
            dna_cache.push(dna);
        }
        let n = coords.len();
        let mut lattice = Self {
            min,
            size,
            dense,
            sparse,
            coords,
            dna: dna_cache,
            char_depth: char_cache,
            dist: vec![-1; n],
            load: vec![0.0; n],
            incoming: vec![0.0; n],
            bonds: Vec::new(),
            adj: vec![Vec::new(); n],
            voxel_size: grid.voxel_size,
        };
        lattice.build_bonds(grid);
        lattice
    }

    fn offset(min: [i32; 3], size: [i32; 3], v: [i32; 3]) -> usize {
        let x = v[0] - min[0];
        let y = v[1] - min[1];
        let z = v[2] - min[2];
        (x + size[0] * (y + size[1] * z)) as usize
    }

    fn lookup(&self, v: [i32; 3]) -> Option<usize> {
        if !self.dense.is_empty() {
            if self.size[0] == 0 {
                return None;
            }
            for a in 0..3 {
                if v[a] < self.min[a] || v[a] >= self.min[a] + self.size[a] {
                    return None;
                }
            }
            let slot = self.dense[Self::offset(self.min, self.size, v)];
            if slot < 0 {
                None
            } else {
                Some(slot as usize)
            }
        } else {
            self.sparse.get(&(v[0], v[1], v[2])).copied()
        }
    }

    fn build_bonds(&mut self, grid: &VoxelGrid) {
        for i in 0..self.coords.len() {
            let a = self.coords[i];
            for (axis, (dx, dy, dz)) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)].iter().enumerate() {
                let b = [a[0] + dx, a[1] + dy, a[2] + dz];
                let Some(j) = self.lookup(b) else { continue };
                if grid.broken_bonds.contains(&BondKey::new(a, b)) {
                    continue;
                }
                let axis_v = crate::dna::normalize([*dx as f32, *dy as f32, *dz as f32]);
                let ca = crate::bond::voxel_capacity_from_parts(
                    self.dna[i],
                    axis_v,
                    self.char_depth[i],
                    self.voxel_size,
                );
                let cb = crate::bond::voxel_capacity_from_parts(
                    self.dna[j],
                    axis_v,
                    self.char_depth[j],
                    self.voxel_size,
                );
                let mut capacity = ca.min(cb);
                // Wood bending uses the modulus of rupture, not the along-grain
                // compression strength. Horizontal bonds carry that bending stress.
                if axis != 1 {
                    if let Some(profile) = crate::catalog::profile(self.dna[i].material) {
                        if profile.modulus_of_rupture_pa > 0.0
                            && profile.ductility_class.eq_ignore_ascii_case("grain")
                        {
                            let scale = if ca > 1.0 {
                                let cold = crate::material::material(self.dna[i].material)
                                    .map(|m| m.bond_along_grain)
                                    .unwrap_or(1.0)
                                    .max(1.0);
                                (ca / cold).clamp(0.0, 1.5)
                            } else {
                                0.0
                            };
                            capacity = profile.modulus_of_rupture_pa * scale;
                        }
                    }
                }
                if capacity <= 1.0 {
                    continue;
                }
                let bond_i = self.bonds.len();
                self.bonds.push(LatticeBond {
                    a: i,
                    b: j,
                    axis,
                    capacity,
                    stress: 0.0,
                });
                self.adj[i].push(bond_i);
                self.adj[j].push(bond_i);
            }
        }
    }

    fn flood(&mut self, grid: &VoxelGrid) {
        self.dist.fill(-1);
        let mut q = VecDeque::new();
        for i in 0..self.coords.len() {
            let c = self.coords[i];
            if grid.is_support(c[0], c[1], c[2]) {
                self.dist[i] = 0;
                q.push_back(i);
            }
        }
        while let Some(i) = q.pop_front() {
            let d = self.dist[i];
            let c = self.coords[i];
            for (dx, dy, dz) in NEIGHBORS {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                let Some(j) = self.lookup(n) else { continue };
                if self.dist[j] >= 0 {
                    continue;
                }
                if !self.bonded(i, j) {
                    continue;
                }
                self.dist[j] = d + 1;
                q.push_back(j);
            }
        }
    }

    fn bonded(&self, i: usize, j: usize) -> bool {
        self.adj[i].iter().any(|&b| {
            let bond = &self.bonds[b];
            (bond.a == i && bond.b == j) || (bond.a == j && bond.b == i)
        })
    }

    fn solve_stress(&mut self, grid: &VoxelGrid) {
        let volume = grid.voxel_volume();
        let area = grid.face_area();
        let dx = grid.voxel_size;
        let section = dx * dx * dx / 6.0;
        for i in 0..self.coords.len() {
            if self.dist[i] < 0 {
                self.load[i] = 0.0;
                continue;
            }
            self.load[i] = if grid.gravity_enabled {
                self.dna[i].density * volume * GRAVITY
            } else {
                0.0
            };
        }
        for load in &grid.loads {
            if let Some(i) = self.lookup([load.x, load.y, load.z]) {
                self.load[i] += load.force[0].abs() + load.force[1].abs() + load.force[2].abs();
            }
        }
        self.incoming.copy_from_slice(&self.load);
        let mut order: Vec<usize> = (0..self.coords.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.dist[i]));
        for i in order {
            let d = self.dist[i];
            if d <= 0 {
                continue;
            }
            let c = self.coords[i];
            let mut parents = [0usize; 6];
            let mut np = 0usize;
            for (dx, dy, dz) in NEIGHBORS {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                if let Some(j) = self.lookup(n) {
                    if self.dist[j] == d - 1 && self.bonded(i, j) {
                        parents[np] = j;
                        np += 1;
                    }
                }
            }
            if np == 0 {
                continue;
            }
            let share = self.incoming[i] / np as f32;
            for p in parents.iter().take(np) {
                self.incoming[*p] += share;
            }
        }
        let bond_count = self.bonds.len();
        for bi in 0..bond_count {
            let (a, b, axis) = {
                let bond = &self.bonds[bi];
                (bond.a, bond.b, bond.axis)
            };
            let stress = if self.dist[a] < 0 || self.dist[b] < 0 {
                0.0
            } else {
                let (free, support) = if self.dist[a] >= self.dist[b] {
                    (a, b)
                } else {
                    (b, a)
                };
                if axis == 1 {
                    if area > 0.0 {
                        self.incoming[free] / area
                    } else {
                        0.0
                    }
                } else {
                    let moment = self.downstream_moment(free, support, dx);
                    if section > 0.0 {
                        moment / section
                    } else {
                        0.0
                    }
                }
            };
            self.bonds[bi].stress = stress;
        }
    }

    fn downstream_moment(&self, free: usize, support: usize, dx: f32) -> f32 {
        let a = self.coords[free];
        let b = self.coords[support];
        let dir = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let d_free = self.dist[free];
        let mut cursor = free;
        let mut lever = dx;
        let mut moment = 0.0;
        loop {
            moment += self.load[cursor] * lever;
            let next = [
                self.coords[cursor][0] + dir[0],
                self.coords[cursor][1] + dir[1],
                self.coords[cursor][2] + dir[2],
            ];
            match self.lookup(next) {
                Some(j) if self.dist[j] > d_free && self.bonded(cursor, j) => {
                    cursor = j;
                    lever += dx;
                }
                _ => break,
            }
        }
        moment
    }
}

fn connected_components(grid: &VoxelGrid, cells: &[[i32; 3]]) -> Vec<Vec<[i32; 3]>> {
    let set: HashSet<(i32, i32, i32)> = cells.iter().map(|c| (c[0], c[1], c[2])).collect();
    let mut seen = HashSet::new();
    let mut clusters = Vec::new();
    for start in cells {
        let sk = (start[0], start[1], start[2]);
        if !seen.insert(sk) {
            continue;
        }
        let mut cluster = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(sk);
        while let Some((x, y, z)) = q.pop_front() {
            cluster.push([x, y, z]);
            for (dx, dy, dz) in NEIGHBORS {
                let n = (x + dx, y + dy, z + dz);
                if !set.contains(&n) || seen.contains(&n) {
                    continue;
                }
                if grid.get_material(n.0, n.1, n.2) == MaterialId::EMPTY {
                    continue;
                }
                // Only intact bonds keep detached voxels in one rigid cluster.
                if grid.broken_bonds.contains(&BondKey::new([x, y, z], [n.0, n.1, n.2])) {
                    continue;
                }
                if neighbor_bond_strength(grid, [x, y, z], [n.0, n.1, n.2]) <= 1.0 {
                    continue;
                }
                seen.insert(n);
                q.push_back(n);
            }
        }
        clusters.push(cluster);
    }
    clusters
}

/// Build a simple 100k-voxel house: slab, walls, floors, and a roof.
pub fn build_house(grid: &mut VoxelGrid, target_voxels: usize) -> usize {
    // 50 x 40 x 50 = 100_000 solid voxels, then carve rooms so it reads as a house.
    let nx = 50;
    let ny = 40;
    let nz = 50;
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let wall = x == 0 || x == nx - 1 || z == 0 || z == nz - 1;
                let floor = y % 8 == 0;
                let roof = y == ny - 1;
                if wall || floor || roof || y == 0 {
                    grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                }
            }
        }
    }
    // Fill until the occupied count reaches the target, keeping the house shape.
    let mut count = grid.occupied_count();
    if count < target_voxels {
        'fill: for z in 1..nz - 1 {
            for y in 1..ny - 1 {
                for x in 1..nx - 1 {
                    if grid.get_material(x, y, z) == MaterialId::EMPTY {
                        grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                        count += 1;
                        if count >= target_voxels {
                            break 'fill;
                        }
                    }
                }
            }
        }
    }
    grid.occupied_count()
}

pub fn falling_time_s(height_m: f32) -> f32 {
    (2.0 * height_m.max(0.0) / GRAVITY).sqrt()
}

#[allow(dead_code)]
fn _keep_cluster_type(_: &DebrisCluster) {}
