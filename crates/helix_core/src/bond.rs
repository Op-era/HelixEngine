//! Grain-dependent voxel bonds and a simple axial beam failure check.

use crate::dna::dot;
use crate::grid::VoxelGrid;
use crate::material::{bond_strength, material, MaterialId};

/// Bond strength in Pa between two neighboring voxels along `axis` (unit).
///
/// Capacity starts from Hankinson grain interpolation, then scales by the
/// voxel strength multiplier, temperature retention, moisture, remaining
/// uncharred section, and phase. Melted or vaporized material has no strength.
/// The charred layer of wood is treated as having zero strength.
pub fn neighbor_bond_strength(grid: &VoxelGrid, a: [i32; 3], b: [i32; 3]) -> f32 {
    let da = grid.sample_dna(a[0], a[1], a[2]);
    let db = grid.sample_dna(b[0], b[1], b[2]);
    if da.material == MaterialId::EMPTY || db.material == MaterialId::EMPTY {
        return 0.0;
    }
    let axis = crate::dna::normalize([
        (b[0] - a[0]) as f32,
        (b[1] - a[1]) as f32,
        (b[2] - a[2]) as f32,
    ]);
    let strength_one = |dna: crate::dna::VoxelDna, x: i32, y: i32, z: i32| {
        voxel_bond_capacity(grid, dna, axis, x, y, z)
    };
    // The weaker voxel limits the bond.
    strength_one(da, a[0], a[1], a[2]).min(strength_one(db, b[0], b[1], b[2]))
}

fn voxel_bond_capacity(
    grid: &VoxelGrid,
    dna: crate::dna::VoxelDna,
    axis: [f32; 3],
    x: i32,
    y: i32,
    z: i32,
) -> f32 {
    voxel_capacity_from_parts(
        dna,
        axis,
        grid.char_depth(x, y, z),
        grid.voxel_size,
    )
}

pub fn voxel_capacity_from_parts(
    dna: crate::dna::VoxelDna,
    axis: [f32; 3],
    char_depth_m: f32,
    voxel_size: f32,
) -> f32 {
    let Some(mat) = material(dna.material) else {
        return 0.0;
    };
    if dna.class == crate::material::BehaviorClass::Fluid
        || dna.liquid_frac >= 0.999
        || dna.vapor_frac >= 0.999
        || dna.phase != crate::response::Phase::Solid
    {
        return 0.0;
    }
    let cos_theta = dot(dna.grain, axis).abs();
    let retention = crate::response::strength_retention(dna.material, dna.temperature);
    let moisture = moisture_strength_factor(dna.material, dna.moisture);
    let char = crate::char::dna_char_factor(&dna, char_depth_m, voxel_size);
    bond_strength(mat.bond_along_grain, mat.bond_across_grain, cos_theta)
        * dna.strength
        * retention
        * moisture
        * char
}

/// Wood Handbook: mechanical properties fall as moisture rises from 12% MC
/// toward fibre saturation near 30%. At or below 12% the factor is 1. At 30%
/// the factor is 0.70, matching the green-wood table row. Other materials
/// ignore moisture for bond strength.
pub fn moisture_strength_factor(id: MaterialId, moisture: f32) -> f32 {
    match id {
        MaterialId::SOFTWOOD | MaterialId::HARDWOOD | MaterialId::GREEN_WOOD | MaterialId::ROOT => {
            if moisture <= 0.12 {
                1.0
            } else if moisture >= 0.30 {
                0.70
            } else {
                1.0 - 0.30 * (moisture - 0.12) / 0.18
            }
        }
        _ => 1.0,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BeamResult {
    pub failure_load_n: f32,
    pub bond_strength_pa: f32,
    pub area_m2: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LoadedBeam {
    pub failure_load_n: f32,
    pub failure_stress_pa: f32,
}

/// Axial tension on a two-voxel-wide bar. The load is increased until a bond
/// stress reaches the grain-dependent strength. Parallel bonds share the load.
pub fn axial_network_failure(grid: &VoxelGrid, length: i32, width: i32) -> LoadedBeam {
    let area = grid.face_area();
    let mut weakest = f32::INFINITY;
    for z in 0..width {
        for x in 0..length.saturating_sub(1) {
            weakest = weakest.min(neighbor_bond_strength(grid, [x, 0, z], [x + 1, 0, z]));
        }
    }
    if !weakest.is_finite() {
        weakest = 0.0;
    }
    let load = weakest * area * width as f32;
    LoadedBeam {
        failure_load_n: load,
        failure_stress_pa: weakest,
    }
}

/// Three-point bending on a voxel lattice.
///
/// End voxels on the bottom course are supported. A vertical load is applied at
/// midspan and increased until the most utilized bond reaches its grain-dependent
/// strength. The failure load is the largest load the intact lattice can carry.
pub fn three_point_failure(grid: &VoxelGrid, length: i32, height: i32, width: i32) -> LoadedBeam {
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    while utilization(grid, length, height, width, hi) < 1.0 && hi < 1.0e9 {
        hi *= 2.0;
    }
    for _ in 0..28 {
        let mid = 0.5 * (lo + hi);
        if utilization(grid, length, height, width, mid) < 1.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let area = grid.face_area();
    LoadedBeam {
        failure_load_n: lo,
        failure_stress_pa: if area > 0.0 { lo / area } else { 0.0 },
    }
}

fn utilization(grid: &VoxelGrid, length: i32, height: i32, width: i32, load_n: f32) -> f32 {
    let nodes = (length * height * width) as usize;
    if nodes == 0 {
        return 0.0;
    }
    let index = |x: i32, y: i32, z: i32| ((z * height + y) * length + x) as usize;
    let mut force = vec![[0.0f32; 3]; nodes];
    let mid = length / 2;
    for z in 0..width {
        force[index(mid, height - 1, z)][1] -= load_n / width as f32;
    }
    // Support reactions share the vertical load.
    for z in 0..width {
        force[index(0, 0, z)][1] += load_n / (2.0 * width as f32);
        force[index(length - 1, 0, z)][1] += load_n / (2.0 * width as f32);
    }

    let dx = grid.voxel_size;
    let area = grid.face_area();
    let mut disp = vec![[0.0f32; 3]; nodes];
    let mut fixed = vec![false; nodes];
    for z in 0..width {
        fixed[index(0, 0, z)] = true;
        fixed[index(length - 1, 0, z)] = true;
    }

    for _ in 0..80 {
        let mut next = disp.clone();
        for z in 0..width {
            for y in 0..height {
                for x in 0..length {
                    let i = index(x, y, z);
                    if fixed[i] {
                        continue;
                    }
                    let mut ksum = [1.0e-3f32; 3];
                    let mut f = force[i];
                    let neigh = [
                        (x - 1, y, z, 0usize),
                        (x + 1, y, z, 0),
                        (x, y - 1, z, 1),
                        (x, y + 1, z, 1),
                        (x, y, z - 1, 2),
                        (x, y, z + 1, 2),
                    ];
                    for (nx, ny, nz, axis) in neigh {
                        if nx < 0 || ny < 0 || nz < 0 || nx >= length || ny >= height || nz >= width
                        {
                            continue;
                        }
                        if grid.get_material(nx, ny, nz) == MaterialId::EMPTY {
                            continue;
                        }
                        let j = index(nx, ny, nz);
                        let stiff = bond_stiffness(grid, [x, y, z], [nx, ny, nz], area, dx);
                        ksum[axis] += stiff;
                        f[axis] += stiff * disp[j][axis];
                    }
                    for axis in 0..3 {
                        next[i][axis] = f[axis] / ksum[axis];
                    }
                }
            }
        }
        disp = next;
    }

    let mut worst = 0.0f32;
    for z in 0..width {
        for y in 0..height {
            for x in 0..length {
                let i = index(x, y, z);
                let neigh = [(x + 1, y, z, 0usize), (x, y + 1, z, 1), (x, y, z + 1, 2)];
                for (nx, ny, nz, axis) in neigh {
                    if nx >= length || ny >= height || nz >= width {
                        continue;
                    }
                    if grid.get_material(nx, ny, nz) == MaterialId::EMPTY {
                        continue;
                    }
                    let j = index(nx, ny, nz);
                    let stiff = bond_stiffness(grid, [x, y, z], [nx, ny, nz], area, dx);
                    let stretch = disp[j][axis] - disp[i][axis];
                    let stress = (stiff * stretch / area).abs();
                    let strength = neighbor_bond_strength(grid, [x, y, z], [nx, ny, nz]).max(1.0);
                    worst = worst.max(stress / strength);
                }
            }
        }
    }
    worst
}

fn bond_stiffness(grid: &VoxelGrid, a: [i32; 3], b: [i32; 3], area: f32, dx: f32) -> f32 {
    let da = grid.sample_dna(a[0], a[1], a[2]);
    let db = grid.sample_dna(b[0], b[1], b[2]);
    let ea = material(da.material)
        .map(|m| m.youngs_modulus)
        .unwrap_or(1.0);
    let eb = material(db.material)
        .map(|m| m.youngs_modulus)
        .unwrap_or(1.0);
    let e = 0.5 * (ea + eb);
    let ra = crate::response::stiffness_retention(da.material, da.temperature);
    let rb = crate::response::stiffness_retention(db.material, db.temperature);
    (e * ra.min(rb) * area / dx).max(1.0)
}

/// Axial load along +X on a beam of voxels from x=0 to x=length-1.
/// The beam fails when the tensile stress on the weakest X-bond reaches that
/// bond's grain-dependent strength.
pub fn axial_beam_failure(grid: &VoxelGrid, length: i32, y: i32, z: i32) -> BeamResult {
    let area = grid.face_area();
    let mut weakest = f32::INFINITY;
    for x in 0..length.saturating_sub(1) {
        let s = neighbor_bond_strength(grid, [x, y, z], [x + 1, y, z]);
        weakest = weakest.min(s);
    }
    if !weakest.is_finite() {
        weakest = 0.0;
    }
    BeamResult {
        failure_load_n: weakest * area,
        bond_strength_pa: weakest,
        area_m2: area,
    }
}
