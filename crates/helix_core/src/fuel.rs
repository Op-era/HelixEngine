//! Fuel geometry drives ignition, burn rate, moisture timelag, and spread.
//!
//! Grass burns quickly because its surface-area-to-volume ratio is high and
//! its packing is low, not because of the material name. A solid piece of the
//! same cellulose burns slowly.

use crate::grid::{split_coord, VoxelGrid};
use crate::material::MaterialId;

/// Anderson 1982 fuel model 1 surface-area-to-volume ratio, 1/m.
pub const FM1_SAV_1_M: f32 = 11_483.0;
/// Anderson 1982 fuel model 1 moisture of extinction.
pub const FM1_MOISTURE_EXTINCTION: f32 = 0.12;

impl VoxelGrid {
    pub fn set_fuel_geometry(&mut self, x: i32, y: i32, z: i32, sav_1_m: f32, packing: f32, thickness_m: f32) {
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.sav_1_m[index] = sav_1_m.max(0.0);
            chunk.packing[index] = packing.max(0.0);
            chunk.thickness_m[index] = thickness_m.max(1.0e-5);
        }
    }

    pub fn fuel_geometry(&self, x: i32, y: i32, z: i32) -> (f32, f32, f32) {
        let (coord, index) = split_coord(x, y, z);
        self.chunks
            .get(&coord)
            .map(|c| (c.sav_1_m[index], c.packing[index], c.thickness_m[index]))
            .unwrap_or((0.0, 0.0, 0.05))
    }

    /// NFDRS timelag class from characteristic thickness.
    pub fn fuel_timelag_h(&self, x: i32, y: i32, z: i32) -> f32 {
        let thickness = self.fuel_geometry(x, y, z).2;
        if thickness < 0.006 {
            1.0
        } else if thickness < 0.025 {
            10.0
        } else if thickness < 0.076 {
            100.0
        } else {
            1000.0
        }
    }

    /// Move fuel moisture toward equilibrium with the Fosberg/NFDRS timelag.
    pub fn step_fuel_moisture(&mut self, equilibrium: f32, dt_h: f32) {
        for [x, y, z] in self.occupied_voxels() {
            let id = self.get_material(x, y, z);
            let combustible = crate::material::material(id)
                .map(|m| m.combustible)
                .unwrap_or(false);
            if !combustible {
                continue;
            }
            let tau = self.fuel_timelag_h(x, y, z).max(0.05);
            let moisture = self.moisture(x, y, z);
            let next = moisture + (equilibrium - moisture) * (1.0 - (-dt_h / tau).exp());
            self.set_moisture(x, y, z, next);
        }
    }

    pub fn ignite_fuel(&mut self, x: i32, y: i32, z: i32) {
        let (coord, index) = split_coord(x, y, z);
        if let Some(chunk) = self.chunks.get_mut(&coord) {
            if chunk.fuel_mass[index] > 0.0 {
                chunk.flags[index] |= crate::grid::FLAG_BURNING;
                self.burning_voxels.insert((x, y, z));
            }
        }
    }

    /// Burn mass in proportion to exposed area and oxygen access.
    pub fn step_fuel_burn(&mut self, dt: f32) {
        for [x, y, z] in self.occupied_voxels() {
            let (coord, index) = split_coord(x, y, z);
            let Some(chunk) = self.chunks.get_mut(&coord) else { continue };
            if chunk.flags[index] & crate::grid::FLAG_BURNING == 0 {
                continue;
            }
            let sav = chunk.sav_1_m[index].max(1.0);
            let packing = chunk.packing[index].clamp(0.005, 1.0);
            let oxygen = (1.0 - packing).max(0.05);
            // Fine, loosely packed fuel loses mass much faster than a solid block.
            let rate = 0.00002 * sav * oxygen;
            let burned = (rate * dt).min(chunk.fuel_mass[index]);
            chunk.fuel_mass[index] -= burned;
            if chunk.fuel_mass[index] <= 1.0e-6 {
                chunk.fuel_mass[index] = 0.0;
                chunk.flags[index] &= !crate::grid::FLAG_BURNING;
            }
        }
    }

    /// Spread fire through a fuel bed. Moisture at or above extinction stops spread.
    pub fn step_fuel_spread(&mut self, dt: f32, wind_m_s: f32, extinction: f32) -> f32 {
        let voxels = self.occupied_voxels();
        let mut ignite = Vec::new();
        let mut rate = 0.0;
        for [x, y, z] in &voxels {
            let (coord, index) = split_coord(*x, *y, *z);
            let Some(chunk) = self.chunks.get(&coord) else { continue };
            if chunk.flags[index] & crate::grid::FLAG_BURNING == 0 {
                continue;
            }
            let (sav, packing, _) = self.fuel_geometry(*x, *y, *z);
            rate = spread_rate_m_s(sav, packing, self.moisture(*x, *y, *z), wind_m_s, extinction);
            if rate <= 0.0 {
                continue;
            }
            let reach = rate * dt;
            if reach < self.voxel_size * 0.15 {
                continue;
            }
            for dx in 1..=2 {
                let nx = x + dx;
                if self.get_material(nx, *y, *z) == MaterialId::EMPTY {
                    continue;
                }
                if self.moisture(nx, *y, *z) >= extinction {
                    continue;
                }
                ignite.push((nx, *y, *z));
            }
        }
        for (x, y, z) in ignite {
            self.ignite_fuel(x, y, z);
        }
        rate
    }
}

/// Cheap spread rate from fuel geometry. Compared in tests with the
/// independent Rothermel prediction, not used as that prediction.
pub fn spread_rate_m_s(sav_1_m: f32, packing: f32, moisture: f32, wind_m_s: f32, extinction: f32) -> f32 {
    if moisture >= extinction || sav_1_m <= 0.0 {
        return 0.0;
    }
    let moisture_factor = (1.0 - moisture / extinction).max(0.0);
    let fine = (sav_1_m / FM1_SAV_1_M).clamp(0.01, 2.0);
    let open = (1.0 - packing).clamp(0.05, 1.0);
    let wind = 1.0 + 0.55 * wind_m_s.max(0.0);
    0.44 * fine * open * moisture_factor * wind
}

/// Anderson 1982 fuel model 2, timber grass and understory.
pub const FM2_SAV_1_M: f32 = 3000.0 * 3.28084; // 3000 1/ft -> 1/m
pub const FM2_MOISTURE_EXTINCTION: f32 = 0.15;
pub const FM2_DEPTH_M: f32 = 0.3048;
/// Anderson INT-122: FM2 at 8% dead moisture and 5 mi/h is 35 chains/hour.
pub const FM2_ANDERSON_ROS_M_S: f32 = 35.0 * 66.0 * 0.3048 / 3600.0;

/// Independent Rothermel evaluation for a one-size dead fuel bed.
/// `sigma_1_ft` is the characteristic SAV in 1/ft, `w0_ton_acre` the ovendry
/// load, `depth_ft` the bed depth, `mx` the moisture of extinction.
pub fn rothermel_ros_m_s(
    sigma_1_ft: f32,
    w0_ton_acre: f32,
    depth_ft: f32,
    mx: f32,
    moisture: f32,
    wind_m_s: f32,
) -> f32 {
    let sigma = sigma_1_ft;
    let w0 = w0_ton_acre * 2000.0 / 43560.0;
    let rho_p = 32.0f32;
    let rho_b = w0 / depth_ft.max(1.0e-3);
    let beta = rho_b / rho_p;
    let beta_op = 3.348 * sigma.powf(-0.8189);
    let a = 133.0 * sigma.powf(-0.7913);
    let gamma_max = sigma.powf(1.5) / (495.0 + 0.0594 * sigma.powf(1.5));
    let ratio = beta / beta_op.max(1.0e-6);
    let gamma = gamma_max * ratio.powf(a) * (a * (1.0 - ratio)).exp();
    let r = (moisture / mx.max(1.0e-4)).min(1.0);
    let eta_m = (1.0 - 2.59 * r + 5.11 * r * r - 3.52 * r * r * r).max(0.0);
    let eta_s = 0.174 * 0.010f32.powf(-0.19);
    let wn = w0 * (1.0 - 0.0555);
    let ir = gamma * wn * 8000.0 * eta_m * eta_s;
    let xi = ((0.792 + 0.681 * sigma.sqrt()) * (beta + 0.1)).exp() / (192.0 + 0.2595 * sigma);
    let qig = 250.0 + 1116.0 * moisture;
    let eps = (-138.0 / sigma).exp();
    let c = 7.47 * (-0.133 * sigma.powf(0.55)).exp();
    let b = 0.02526 * sigma.powf(0.54);
    let e = 0.715 * (-3.59e-4 * sigma).exp();
    let wind_ft_min = wind_m_s * 196.85;
    let phi_w = c * wind_ft_min.powf(b) * ratio.max(1.0e-4).powf(-e);
    let ros_ft_min = ir * xi * (1.0 + phi_w) / (rho_b * eps * qig);
    ros_ft_min * 0.00508
}

pub fn rothermel_fm2_ros_m_s(moisture: f32, wind_m_s: f32) -> f32 {
    // Dead 1-h load dominates the FM2 characteristic SAV. Live fuel is omitted
    // so this remains a dead-fuel Rothermel check, not a copy of the spread stepper.
    rothermel_ros_m_s(3000.0, 2.00, 1.0, 0.15, moisture, wind_m_s)
}

/// Rothermel 1972 rate of spread for Anderson fuel model 1, m/s.
/// English-unit evaluation converted to SI. Inputs: moisture fraction and
/// midflame wind in m/s.
pub fn rothermel_fm1_ros_m_s(moisture: f32, wind_m_s: f32) -> f32 {
    let sigma = 3500.0f32; // 1/ft
    let w0 = 0.74f32 * 2000.0 / 43560.0; // lb/ft^2
    let depth = 1.0f32;
    let rho_p = 32.0f32;
    let rho_b = w0 / depth;
    let beta = rho_b / rho_p;
    let beta_op = 3.348 * sigma.powf(-0.8189);
    let a = 133.0 * sigma.powf(-0.7913);
    let gamma_max = sigma.powf(1.5) / (495.0 + 0.0594 * sigma.powf(1.5));
    let ratio = beta / beta_op;
    let gamma = gamma_max * ratio.powf(a) * (a * (1.0 - ratio)).exp();
    let mx = 0.12f32;
    let r = (moisture / mx).min(1.0);
    let eta_m = (1.0 - 2.59 * r + 5.11 * r * r - 3.52 * r * r * r).max(0.0);
    let eta_s = 0.174 * 0.010f32.powf(-0.19);
    let wn = w0 * (1.0 - 0.0555);
    let ir = gamma * wn * 8000.0 * eta_m * eta_s;
    let xi = ((0.792 + 0.681 * sigma.sqrt()) * (beta + 0.1)).exp() / (192.0 + 0.2595 * sigma);
    let qig = 250.0 + 1116.0 * moisture;
    let eps = (-138.0 / sigma).exp();
    let c = 7.47 * (-0.133 * sigma.powf(0.55)).exp();
    let b = 0.02526 * sigma.powf(0.54);
    let e = 0.715 * (-3.59e-4 * sigma).exp();
    let wind_ft_min = wind_m_s * 196.85;
    let phi_w = c * wind_ft_min.powf(b) * ratio.powf(-e);
    let ros_ft_min = ir * xi * (1.0 + phi_w) / (rho_b * eps * qig);
    ros_ft_min * 0.00508
}
