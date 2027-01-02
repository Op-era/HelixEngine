//! Chunk meshing and distance LOD.
//!
//! The heat grid is unchanged. Level 0 emits one quad per exposed voxel face.
//! Higher levels merge `2^level` voxels into one cell. A swap is requested
//! once when the camera crosses a distance threshold; the renderer then
//! dithers from the old mesh to the new one over a short fade.

use crate::catalog;
use crate::grid::{VoxelGrid, CHUNK_SIZE};
use crate::material::MaterialId;
use crate::optics::{char_albedo, wet_albedo};
use crate::view::lod_cell_size;

/// Distance, metres, at which a chunk first asks to drop one LOD level.
pub const LOD_NEAR_M: f32 = 8.0;
pub const LOD_MID_M: f32 = 16.0;
/// Seconds the dithered fade runs after a swap is triggered.
pub const LOD_FADE_S: f32 = 0.35;

#[derive(Clone, Debug, Default)]
pub struct ChunkMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    pub uv: Vec<f32>,
    pub indices: Vec<i32>,
    pub level: u8,
}

#[derive(Clone, Debug)]
pub struct LodFade {
    pub chunk: [i32; 3],
    pub from_level: u8,
    pub to_level: u8,
    pub age_s: f32,
    pub triggered: bool,
}

impl LodFade {
    pub fn progress(&self) -> f32 {
        (self.age_s / LOD_FADE_S).clamp(0.0, 1.0)
    }

    pub fn finished(&self) -> bool {
        self.age_s >= LOD_FADE_S
    }
}

/// Choose a level from camera distance. The choice is sticky: once a fade
/// starts it is not retriggered until the fade ends.
pub fn lod_level_for_distance(distance_m: f32) -> u8 {
    if distance_m < LOD_NEAR_M {
        0
    } else if distance_m < LOD_MID_M {
        1
    } else {
        2
    }
}

pub fn mesh_chunk(grid: &VoxelGrid, chunk: [i32; 3], level: u8) -> ChunkMesh {
    let mut mesh = ChunkMesh {
        level,
        ..ChunkMesh::default()
    };
    let cell = 1i32 << level.min(3);
    let voxel = grid.voxel_size;
    let origin = [
        chunk[0] * CHUNK_SIZE,
        chunk[1] * CHUNK_SIZE,
        chunk[2] * CHUNK_SIZE,
    ];
    let cells = CHUNK_SIZE / cell;
    for cz in 0..cells {
        for cy in 0..cells {
            for cx in 0..cells {
                let x = origin[0] + cx * cell;
                let y = origin[1] + cy * cell;
                let z = origin[2] + cz * cell;
                let Some(sample) = sample_cell(grid, x, y, z, cell) else {
                    continue;
                };
                let size = lod_cell_size(voxel, level);
                for (face, normal, corners) in FACES {
                    let nx = x + normal[0] * cell;
                    let ny = y + normal[1] * cell;
                    let nz = z + normal[2] * cell;
                    if sample_cell(grid, nx, ny, nz, cell).is_some() {
                        continue;
                    }
                    emit_quad(
                        &mut mesh,
                        [
                            x as f32 * voxel,
                            y as f32 * voxel,
                            z as f32 * voxel,
                        ],
                        size,
                        face,
                        corners,
                        sample,
                    );
                }
            }
        }
    }
    mesh
}

#[derive(Clone, Copy)]
struct CellSample {
    albedo: [f32; 3],
    temperature: f32,
    moisture: f32,
    char_fraction: f32,
    emissivity: f32,
}

fn sample_cell(grid: &VoxelGrid, x: i32, y: i32, z: i32, cell: i32) -> Option<CellSample> {
    let mut count = 0.0;
    let mut temp = 0.0;
    let mut moist = 0.0;
    let mut char = 0.0;
    let mut albedo = [0.0; 3];
    let mut emiss = 0.0;
    let mut found = false;
    for dz in 0..cell {
        for dy in 0..cell {
            for dx in 0..cell {
                let id = grid.get_material(x + dx, y + dy, z + dz);
                if id == MaterialId::EMPTY || id == MaterialId::AIR {
                    continue;
                }
                found = true;
                let dna = grid.sample_dna(x + dx, y + dy, z + dz);
                let base = material_albedo(id);
                let wet = (dna.moisture / 0.30).clamp(0.0, 1.0);
                let color = wet_albedo(char_albedo(base, dna.char_fraction), wet);
                albedo[0] += color[0];
                albedo[1] += color[1];
                albedo[2] += color[2];
                temp += dna.temperature;
                moist += dna.moisture;
                char += dna.char_fraction;
                emiss += catalog::emissivity(id);
                count += 1.0;
            }
        }
    }
    if !found {
        return None;
    }
    Some(CellSample {
        albedo: [albedo[0] / count, albedo[1] / count, albedo[2] / count],
        temperature: temp / count,
        moisture: moist / count,
        char_fraction: char / count,
        emissivity: emiss / count,
    })
}

fn material_albedo(id: MaterialId) -> [f32; 3] {
    match id {
        MaterialId::SOFTWOOD | MaterialId::GREEN_WOOD => [0.55, 0.38, 0.20],
        MaterialId::HARDWOOD => [0.42, 0.26, 0.14],
        MaterialId::GYPSUM => [0.82, 0.80, 0.74],
        MaterialId::GLASS => [0.55, 0.70, 0.78],
        MaterialId::STEEL => [0.45, 0.47, 0.50],
        MaterialId::ALUMINUM => [0.62, 0.64, 0.66],
        MaterialId::CONCRETE | MaterialId::STONE => [0.48, 0.47, 0.45],
        MaterialId::SOIL => [0.28, 0.20, 0.12],
        MaterialId::LEAF => [0.18, 0.38, 0.12],
        _ => [0.50, 0.48, 0.44],
    }
}

const FACES: [(u8, [i32; 3], [[f32; 3]; 4]); 6] = [
    (
        0,
        [-1, 0, 0],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]],
    ),
    (
        1,
        [1, 0, 0],
        [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
    ),
    (
        2,
        [0, -1, 0],
        [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
    ),
    (
        3,
        [0, 1, 0],
        [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]],
    ),
    (
        4,
        [0, 0, -1],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
    ),
    (
        5,
        [0, 0, 1],
        [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]],
    ),
];

fn emit_quad(
    mesh: &mut ChunkMesh,
    origin: [f32; 3],
    size: f32,
    _face: u8,
    corners: [[f32; 3]; 4],
    sample: CellSample,
) {
    let base = (mesh.positions.len() / 3) as i32;
    let n = face_normal(corners);
    for corner in corners {
        mesh.positions
            .extend_from_slice(&[
                origin[0] + corner[0] * size,
                origin[1] + corner[1] * size,
                origin[2] + corner[2] * size,
            ]);
        mesh.normals.extend_from_slice(&n);
        mesh.colors.extend_from_slice(&[
            sample.albedo[0],
            sample.albedo[1],
            sample.albedo[2],
            sample.emissivity,
        ]);
        // u = temperature / 2000 K, v = moisture. The shader reads both.
        mesh.uv
            .extend_from_slice(&[sample.temperature / 2000.0, sample.moisture]);
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn face_normal(corners: [[f32; 3]; 4]) -> [f32; 3] {
    let ax = corners[1][0] - corners[0][0];
    let ay = corners[1][1] - corners[0][1];
    let az = corners[1][2] - corners[0][2];
    let bx = corners[2][0] - corners[0][0];
    let by = corners[2][1] - corners[0][1];
    let bz = corners[2][2] - corners[0][2];
    let mut n = [
        ay * bz - az * by,
        az * bx - ax * bz,
        ax * by - ay * bx,
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1.0e-6);
    n[0] /= len;
    n[1] /= len;
    n[2] /= len;
    n
}

/// Ground-mark sample around a world position. Channels: scorch, soot, ash, wet.
pub fn ground_marks(
    grid: &VoxelGrid,
    center_x: f32,
    center_z: f32,
    extent_m: f32,
    resolution: i32,
) -> Vec<f32> {
    let res = resolution.max(1) as usize;
    let mut out = vec![0.0; res * res * 4];
    let voxel = grid.voxel_size;
    for iz in 0..res {
        for ix in 0..res {
            let u = (ix as f32 + 0.5) / res as f32;
            let v = (iz as f32 + 0.5) / res as f32;
            let wx = center_x + (u - 0.5) * extent_m;
            let wz = center_z + (v - 0.5) * extent_m;
            let x = (wx / voxel).floor() as i32;
            let z = (wz / voxel).floor() as i32;
            let mut scorch = 0.0f32;
            let mut soot = 0.0f32;
            let mut ash = 0.0f32;
            let mut wet = 0.0f32;
            for y in 0..6 {
                let dna = grid.sample_dna(x, y, z);
                if dna.material != MaterialId::EMPTY && dna.material != MaterialId::AIR {
                    scorch = scorch.max(dna.char_fraction);
                    if dna.char_fraction > 0.85 && !dna.burning {
                        ash = ash.max(dna.char_fraction);
                    }
                    wet = wet.max((dna.moisture / 0.30).clamp(0.0, 1.0));
                }
                let gas = grid.gas_cell(x, y, z);
                soot = soot.max(gas.mass_fraction(crate::gas::SOOT) * 8.0);
                wet = wet.max(grid.film_depth_m(x, y, z) / 0.008);
            }
            let i = (iz * res + ix) * 4;
            out[i] = scorch.clamp(0.0, 1.0);
            out[i + 1] = soot.clamp(0.0, 1.0);
            out[i + 2] = ash.clamp(0.0, 1.0);
            out[i + 3] = wet.clamp(0.0, 1.0);
        }
    }
    out
}

/// Pack soot density (kg/m³) for a Texture3D covering the occupied halo.
pub fn soot_density_volume(grid: &VoxelGrid) -> (i32, i32, i32, [i32; 3], Vec<f32>) {
    let Some((min, max)) = grid.occupied_bounds() else {
        return (1, 1, 1, [0, 0, 0], vec![0.0]);
    };
    let sx = (max[0] - min[0] + 3).max(1);
    let sy = (max[1] - min[1] + 3).max(1);
    let sz = (max[2] - min[2] + 3).max(1);
    let volume = grid.voxel_volume();
    let mut data = vec![0.0; (sx * sy * sz) as usize];
    for z in 0..sz {
        for y in 0..sy {
            for x in 0..sx {
                let wx = min[0] - 1 + x;
                let wy = min[1] - 1 + y;
                let wz = min[2] - 1 + z;
                if !grid.is_gas_coord(wx, wy, wz) {
                    continue;
                }
                let cell = grid.gas_cell(wx, wy, wz);
                let i = (x + y * sx + z * sx * sy) as usize;
                data[i] = cell.mass[crate::gas::SOOT] / volume;
            }
        }
    }
    (sx, sy, sz, [min[0] - 1, min[1] - 1, min[2] - 1], data)
}
