//! Headless material benches. Each rig runs the real voxel sim and returns
//! measured numbers a designer can read before placing the material in a level.

use crate::material::MaterialId;
use crate::structure::falling_time_s;
use crate::{VoxelGrid, GRAVITY};

#[derive(Clone, Debug, Default)]
pub struct DropResult {
    pub height_m: f32,
    pub time_s: f32,
    pub expected_s: f32,
    pub mass_kg: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CantileverResult {
    pub length_m: f32,
    pub section_m3: f32,
    pub failure_load_n: f32,
    pub mor_pa: f32,
}

#[derive(Clone, Debug, Default)]
pub struct IgnitionResult {
    pub flux_w_m2: f32,
    pub ignited: bool,
    pub time_s: f32,
}

#[derive(Clone, Debug, Default)]
pub struct QuenchResult {
    pub delta_t_k: f32,
    pub limit_k: f32,
    pub cracked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MeltResult {
    pub melt_point_k: f32,
    pub plateau_s: f32,
    pub predicted_s: f32,
    pub relative_error: f32,
    pub melted: bool,
}

pub fn drop_1m(id: MaterialId) -> DropResult {
    let mut grid = VoxelGrid::new(0.25);
    grid.set_gravity_enabled(false);
    for y in 0..4 {
        grid.set_material(0, y, 0, id);
    }
    for x in 1..6 {
        grid.set_material(x, 3, 0, id);
    }
    grid.anchor_voxel(0, 0, 0);
    grid.clear_voxel(0, 2, 0);
    let _ = grid.step_fracture();
    let mass = grid.debris.first().map(|c| c.mass_kg).unwrap_or(0.0);
    DropResult {
        height_m: 1.0,
        time_s: falling_time_s(1.0),
        expected_s: (2.0 * 1.0 / GRAVITY).sqrt(),
        mass_kg: mass,
    }
}

pub fn cantilever_to_failure(id: MaterialId, length: i32, voxel_size: f32) -> CantileverResult {
    let mut grid = VoxelGrid::new(voxel_size);
    grid.set_gravity_enabled(false);
    for x in 0..=length {
        grid.set_material(x, 1, 0, id);
        grid.set_grain(x, 1, 0, [1.0, 0.0, 0.0]);
        grid.set_moisture(x, 1, 0, 0.12);
    }
    grid.anchor_voxel(0, 1, 0);
    let load = grid.cantilever_failure_load(length, 1, 0);
    let mor = crate::catalog::profile(id)
        .map(|p| {
            if p.modulus_of_rupture_pa > 0.0 {
                p.modulus_of_rupture_pa
            } else {
                p.tension_pa
            }
        })
        .unwrap_or(0.0);
    CantileverResult {
        length_m: length as f32 * voxel_size,
        section_m3: voxel_size * voxel_size * voxel_size / 6.0,
        failure_load_n: load,
        mor_pa: mor,
    }
}

pub fn ignition_delay(id: MaterialId, flux_w_m2: f32, seconds: f32) -> IgnitionResult {
    // Horizontal cone orientation matches Babrauskas red oak and PMMA.
    // Softwood benches stay on the vertical face used by Janssens.
    let face = if id == MaterialId::HARDWOOD || id == MaterialId::PMMA {
        3
    } else {
        0
    };
    ignition_delay_on_face(id, flux_w_m2, seconds, face)
}

/// Face 0 is −X (vertical). Face 3 is +Y (horizontal, cone orientation).
pub fn ignition_delay_on_face(id: MaterialId, flux_w_m2: f32, seconds: f32, face: u8) -> IgnitionResult {
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = true;
    grid.set_material(0, 1, 0, id);
    grid.set_moisture(0, 1, 0, 0.0);
    grid.add_face_heat(0, 1, 0, face, flux_w_m2);
    let dt = 1.0 / grid.sim_hz;
    let steps = (seconds / dt).ceil() as i32;
    for step in 0..steps {
        grid.step();
        if grid.burning_count() > 0 {
            return IgnitionResult {
                flux_w_m2,
                ignited: true,
                time_s: (step + 1) as f32 * dt,
            };
        }
    }
    IgnitionResult {
        flux_w_m2,
        ignited: false,
        time_s: seconds,
    }
}

pub fn quench(id: MaterialId, hot_k: f32, cold_k: f32) -> QuenchResult {
    let mut grid = VoxelGrid::new(0.05);
    for z in 0..3 {
        for y in 1..4 {
            for x in 0..3 {
                grid.set_material(x, y, z, id);
                grid.set_temperature(x, y, z, hot_k);
            }
        }
    }
    grid.quench_with_water(cold_k);
    grid.set_temperature(1, 2, 1, hot_k);
    grid.step_thermal_mechanics(0.05);
    let delta = grid.max_neighbor_delta_k(1, 2, 1);
    QuenchResult {
        delta_t_k: delta,
        limit_k: crate::catalog::rate_limits(id).max_delta_t_k,
        cracked: !grid.broken_bonds.is_empty(),
    }
}

/// Heat 1 kg of material at `power_w` and measure the melt plateau.
pub fn melt_plateau(id: MaterialId, power_w: f32) -> MeltResult {
    let melt = crate::response::melt_point(id).unwrap_or(0.0);
    let latent = crate::response::latent_fusion(id);
    let mass = 1.0f32;
    let dt = 0.05f32;
    let mut body = crate::response::PhaseBody {
        temperature: 293.15,
        liquid_frac: 0.0,
        vapor_frac: 0.0,
    };
    let mut plateau = 0.0f32;
    let mut melted = false;
    for _ in 0..2_000_000 {
        body = crate::response::apply_phase_heat(id, mass, body, power_w * dt);
        if body.liquid_frac > 0.0 && body.liquid_frac < 0.999 {
            plateau += dt;
        }
        if body.liquid_frac >= 0.999 {
            melted = true;
            break;
        }
        if melt <= 0.0 {
            break;
        }
    }
    let predicted = if power_w > 0.0 {
        mass * latent / power_w
    } else {
        0.0
    };
    let relative_error = if predicted > 0.0 {
        (plateau - predicted).abs() / predicted
    } else {
        0.0
    };
    MeltResult {
        melt_point_k: melt,
        plateau_s: plateau,
        predicted_s: predicted,
        relative_error,
        melted,
    }
}

pub fn axial_failure_load(id: MaterialId, compression: bool) -> f32 {
    let dx = 0.05f32;
    let mut grid = VoxelGrid::new(dx);
    grid.set_gravity_enabled(false);
    if compression {
        for y in 0..4 {
            grid.set_material(0, y, 0, id);
        }
        grid.anchor_voxel(0, 0, 0);
        let mut lo = 0.0f32;
        let mut hi = 2.0e6f32;
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            let mut trial = VoxelGrid::new(dx);
            trial.set_gravity_enabled(false);
            for y in 0..4 {
                trial.set_material(0, y, 0, id);
            }
            trial.anchor_voxel(0, 0, 0);
            trial.add_load(0, 3, 0, [0.0, -mid, 0.0]);
            let report = trial.step_fracture();
            if report.broken_bonds > 0 || !report.detached.is_empty() || report.culled_voxels > 0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    } else {
        for y in 1..5 {
            grid.set_material(0, y, 0, id);
        }
        grid.anchor_voxel(0, 4, 0);
        let mut lo = 0.0f32;
        let mut hi = 2.0e6f32;
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            let mut trial = VoxelGrid::new(dx);
            trial.set_gravity_enabled(false);
            for y in 1..5 {
                trial.set_material(0, y, 0, id);
            }
            trial.anchor_voxel(0, 4, 0);
            trial.add_load(0, 1, 0, [0.0, -mid, 0.0]);
            let report = trial.step_fracture();
            if report.broken_bonds > 0 || !report.detached.is_empty() || report.culled_voxels > 0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }
}
