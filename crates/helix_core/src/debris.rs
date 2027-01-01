//! Detached voxel clusters and the rigid-body data Godot needs to spawn them.
//!
//! Mass is the sum of voxel DNA density times voxel volume. The inertia tensor
//! treats each voxel as a uniform cube and shifts it to the cluster centre of
//! mass. Collision uses a greedy box decomposition, never a triangle mesh.

use crate::dna::VoxelDna;
use crate::grid::VoxelGrid;
use crate::material::MaterialId;

/// Clusters with fewer voxels than this become particles and are culled.
pub const DEBRIS_MIN_VOXELS: usize = 3;
/// Enable CCD when the cluster's characteristic size is below this, metres.
pub const CCD_SIZE_M: f32 = 1.5;

#[derive(Clone, Debug)]
pub struct DebrisVoxel {
    pub world: [i32; 3],
    pub local: [i32; 3],
    pub dna: VoxelDna,
    pub char_depth_m: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct DebrisBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct DebrisCluster {
    pub id: u32,
    pub voxels: Vec<DebrisVoxel>,
    pub mass_kg: f32,
    pub com: [f32; 3],
    pub inertia: [[f32; 3]; 3],
    pub boxes: Vec<DebrisBox>,
    pub hull: Vec<[f32; 3]>,
    pub ccd: bool,
    pub voxel_size: f32,
    pub origin: [i32; 3],
}

impl DebrisCluster {
    pub fn voxel_count(&self) -> usize {
        self.voxels.len()
    }

    pub fn burning_count(&self) -> usize {
        self.voxels.iter().filter(|v| v.dna.burning).count()
    }

    pub fn apply_standard_fire_minutes(&mut self, minutes: f32) {
        for voxel in &mut self.voxels {
            if crate::char::is_charring_wood(voxel.dna.material) {
                voxel.char_depth_m = (voxel.char_depth_m
                    + crate::char::char_depth_after_minutes(voxel.dna.material, minutes))
                .min(self.voxel_size);
                voxel.dna.char_fraction = if self.voxel_size > 0.0 {
                    (voxel.char_depth_m / self.voxel_size).clamp(0.0, 1.0)
                } else {
                    voxel.dna.char_fraction
                };
            }
        }
    }

    pub fn advance_burning_char(&mut self, minutes: f32) {
        for voxel in &mut self.voxels {
            if voxel.dna.burning && crate::char::is_charring_wood(voxel.dna.material) {
                voxel.char_depth_m = (voxel.char_depth_m
                    + crate::char::char_depth_after_minutes(voxel.dna.material, minutes))
                .min(self.voxel_size);
                voxel.dna.char_fraction = if self.voxel_size > 0.0 {
                    (voxel.char_depth_m / self.voxel_size).clamp(0.0, 1.0)
                } else {
                    voxel.dna.char_fraction
                };
            }
        }
    }

    /// Keep burning debris in the heat and fire simulation.
    pub fn step_heat(&mut self, dt: f32, ambient_k: f32, combustion_enabled: bool) {
        if dt <= 0.0 {
            return;
        }
        let volume = self.voxel_size * self.voxel_size * self.voxel_size;
        for voxel in &mut self.voxels {
            let Some(mat) = crate::material::material(voxel.dna.material) else {
                continue;
            };
            // Debris cools toward ambient and, if burning, keeps consuming fuel.
            let cool = 0.15 * (ambient_k - voxel.dna.temperature) * dt;
            voxel.dna.temperature += cool;
            if voxel.dna.burning && combustion_enabled && voxel.dna.fuel_mass > 0.0 {
                let rate = 0.002 * (volume / (0.25 * 0.25 * 0.25));
                let burned = (rate * dt).min(voxel.dna.fuel_mass);
                voxel.dna.fuel_mass -= burned;
                let cap = (voxel.dna.density * volume * mat.specific_heat).max(1.0e-6);
                voxel.dna.temperature += burned * mat.heat_of_combustion * 0.35 / cap;
                let initial = (voxel.dna.density * volume).max(1.0e-6);
                voxel.dna.char_fraction = (1.0 - voxel.dna.fuel_mass / initial).clamp(0.0, 1.0);
                if voxel.dna.fuel_mass <= 1.0e-6 {
                    voxel.dna.fuel_mass = 0.0;
                    voxel.dna.burning = false;
                    voxel.dna.char_fraction = 1.0;
                    voxel.char_depth_m = self.voxel_size;
                }
            }
        }
    }
}

pub fn voxel_mass_kg(dna: &VoxelDna, volume: f32) -> f32 {
    dna.density * volume
}

pub fn summed_voxel_mass(voxels: &[DebrisVoxel], volume: f32) -> f32 {
    voxels.iter().map(|v| voxel_mass_kg(&v.dna, volume)).sum()
}

/// Build mass, centre of mass, inertia, boxes, and a convex hull from voxels.
pub fn assemble_cluster(
    id: u32,
    mut voxels: Vec<DebrisVoxel>,
    voxel_size: f32,
) -> DebrisCluster {
    let volume = voxel_size * voxel_size * voxel_size;
    let mass = summed_voxel_mass(&voxels, volume);
    let mut com = [0.0f32; 3];
    if mass > 0.0 {
        for v in &voxels {
            let m = voxel_mass_kg(&v.dna, volume);
            com[0] += m * (v.world[0] as f32 + 0.5) * voxel_size;
            com[1] += m * (v.world[1] as f32 + 0.5) * voxel_size;
            com[2] += m * (v.world[2] as f32 + 0.5) * voxel_size;
        }
        com[0] /= mass;
        com[1] /= mass;
        com[2] /= mass;
    }

    let origin = voxels
        .iter()
        .fold([i32::MAX; 3], |acc, v| {
            [
                acc[0].min(v.world[0]),
                acc[1].min(v.world[1]),
                acc[2].min(v.world[2]),
            ]
        });
    for v in &mut voxels {
        v.local = [
            v.world[0] - origin[0],
            v.world[1] - origin[1],
            v.world[2] - origin[2],
        ];
    }

    let inertia = inertia_about_com(&voxels, voxel_size, com, volume);
    let boxes = box_decomposition(&voxels, voxel_size);
    let hull = convex_hull_points(&voxels, voxel_size);
    let extent = cluster_extent(&voxels, voxel_size);
    DebrisCluster {
        id,
        voxels,
        mass_kg: mass,
        com,
        inertia,
        boxes,
        hull,
        ccd: extent <= CCD_SIZE_M || mass < 25.0,
        voxel_size,
        origin,
    }
}

fn inertia_about_com(
    voxels: &[DebrisVoxel],
    dx: f32,
    com: [f32; 3],
    volume: f32,
) -> [[f32; 3]; 3] {
    let mut i = [[0.0f32; 3]; 3];
    let i_cube = |m: f32| m * dx * dx / 6.0;
    for v in voxels {
        let m = voxel_mass_kg(&v.dna, volume);
        let cx = (v.world[0] as f32 + 0.5) * dx;
        let cy = (v.world[1] as f32 + 0.5) * dx;
        let cz = (v.world[2] as f32 + 0.5) * dx;
        let rx = cx - com[0];
        let ry = cy - com[1];
        let rz = cz - com[2];
        let ic = i_cube(m);
        i[0][0] += ic + m * (ry * ry + rz * rz);
        i[1][1] += ic + m * (rx * rx + rz * rz);
        i[2][2] += ic + m * (rx * rx + ry * ry);
        i[0][1] -= m * rx * ry;
        i[0][2] -= m * rx * rz;
        i[1][2] -= m * ry * rz;
    }
    i[1][0] = i[0][1];
    i[2][0] = i[0][2];
    i[2][1] = i[1][2];
    i
}

fn cluster_extent(voxels: &[DebrisVoxel], dx: f32) -> f32 {
    if voxels.is_empty() {
        return 0.0;
    }
    let mut min = [i32::MAX; 3];
    let mut max = [i32::MIN; 3];
    for v in voxels {
        for a in 0..3 {
            min[a] = min[a].min(v.world[a]);
            max[a] = max[a].max(v.world[a]);
        }
    }
    let sx = (max[0] - min[0] + 1) as f32 * dx;
    let sy = (max[1] - min[1] + 1) as f32 * dx;
    let sz = (max[2] - min[2] + 1) as f32 * dx;
    sx.max(sy).max(sz)
}

/// Greedy box decomposition of occupied voxels. Collision uses these boxes.
pub fn box_decomposition(voxels: &[DebrisVoxel], dx: f32) -> Vec<DebrisBox> {
    use std::collections::HashSet;
    let mut left: HashSet<(i32, i32, i32)> = voxels
        .iter()
        .map(|v| (v.world[0], v.world[1], v.world[2]))
        .collect();
    let mut boxes = Vec::new();
    while let Some(&(x0, y0, z0)) = left.iter().min() {
        let mut x1 = x0;
        while left.contains(&(x1 + 1, y0, z0)) {
            x1 += 1;
        }
        let mut y1 = y0;
        'grow_y: loop {
            for x in x0..=x1 {
                if !left.contains(&(x, y1 + 1, z0)) {
                    break 'grow_y;
                }
            }
            y1 += 1;
        }
        let mut z1 = z0;
        'grow_z: loop {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if !left.contains(&(x, y, z1 + 1)) {
                        break 'grow_z;
                    }
                }
            }
            z1 += 1;
        }
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    left.remove(&(x, y, z));
                }
            }
        }
        boxes.push(DebrisBox {
            min: [x0 as f32 * dx, y0 as f32 * dx, z0 as f32 * dx],
            max: [
                (x1 + 1) as f32 * dx,
                (y1 + 1) as f32 * dx,
                (z1 + 1) as f32 * dx,
            ],
        });
    }
    boxes
}

/// Corner points of the occupied voxels. Godot can build a convex hull from them.
pub fn convex_hull_points(voxels: &[DebrisVoxel], dx: f32) -> Vec<[f32; 3]> {
    let mut pts = Vec::with_capacity(voxels.len() * 8);
    for v in voxels {
        let x = v.world[0] as f32 * dx;
        let y = v.world[1] as f32 * dx;
        let z = v.world[2] as f32 * dx;
        for oz in [0.0, dx] {
            for oy in [0.0, dx] {
                for ox in [0.0, dx] {
                    pts.push([x + ox, y + oy, z + oz]);
                }
            }
        }
    }
    pts
}

pub fn extract_voxels(grid: &VoxelGrid, cells: &[[i32; 3]]) -> Vec<DebrisVoxel> {
    cells
        .iter()
        .filter_map(|&[x, y, z]| {
            let dna = grid.sample_dna(x, y, z);
            if dna.material == MaterialId::EMPTY {
                None
            } else {
                Some(DebrisVoxel {
                    world: [x, y, z],
                    local: [0, 0, 0],
                    dna,
                    char_depth_m: grid.char_depth(x, y, z),
                })
            }
        })
        .collect()
}
