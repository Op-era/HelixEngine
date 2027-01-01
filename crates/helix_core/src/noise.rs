//! Seeded value noise used to vary per-voxel DNA. Deterministic for a given seed.

pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn hash3(seed: u32, x: i32, y: i32, z: i32, salt: u32) -> u32 {
    let mut h = seed ^ salt.wrapping_mul(0x9e37_79b9);
    h ^= hash_u32(x as u32);
    h = h.rotate_left(13) ^ hash_u32(y as u32);
    h = h.rotate_left(11) ^ hash_u32(z as u32);
    hash_u32(h)
}

/// Uniform sample in [0, 1).
pub fn unit3(seed: u32, x: i32, y: i32, z: i32, salt: u32) -> f32 {
    (hash3(seed, x, y, z, salt) >> 8) as f32 / 16_777_216.0
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
