//! Coarse wind field. Cells are larger than voxels. Gusts are seeded noise.

use crate::noise::unit3;

#[derive(Clone, Debug)]
pub struct WindField {
    /// Mean wind velocity, m/s. +X is east, so a west wind blows toward +X.
    pub velocity: [f32; 3],
    pub gust_amplitude: f32,
    /// Wind cell edge length in voxels. Must be greater than 1 to stay coarser than the grid.
    pub cell_voxels: i32,
    pub seed: u32,
    pub time_s: f32,
}

impl Default for WindField {
    fn default() -> Self {
        Self {
            velocity: [0.0, 0.0, 0.0],
            gust_amplitude: 0.0,
            cell_voxels: 4,
            seed: 1,
            time_s: 0.0,
        }
    }
}

impl WindField {
    pub fn set(&mut self, velocity: [f32; 3], gust_amplitude: f32) {
        self.velocity = velocity;
        self.gust_amplitude = gust_amplitude.max(0.0);
        if self.cell_voxels < 2 {
            self.cell_voxels = 2;
        }
    }

    pub fn sample(&self, x: i32, y: i32, z: i32) -> [f32; 3] {
        let cell = self.cell_voxels.max(2);
        let cx = x.div_euclid(cell);
        let cy = y.div_euclid(cell);
        let cz = z.div_euclid(cell);
        let t_bucket = (self.time_s * 2.0).floor() as i32;
        let n = unit3(self.seed, cx, cy.wrapping_add(t_bucket), cz, 17) - 0.5;
        let gust = 1.0 + self.gust_amplitude * n * 2.0;
        [
            self.velocity[0] * gust,
            self.velocity[1] * gust,
            self.velocity[2] * gust,
        ]
    }

    pub fn speed(&self) -> f32 {
        let v = self.velocity;
        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
    }
}
