//! Optional per-chunk channels for material-class-specific DNA.
//!
//! The common voxel arrays never gain fields when a new class payload appears.
//! A channel is allocated for a chunk only when some voxel in that chunk stores
//! that channel. Later character data (bone cracks, flesh strain, hair tangents,
//! blood fill) should land here.

use std::collections::HashMap;

use crate::grid::CHUNK_VOXELS;

#[derive(Clone, Debug, Default)]
pub struct ExtraChannels {
    scalars: HashMap<String, Vec<f32>>,
    vectors: HashMap<String, Vec<[f32; 3]>>,
}

impl ExtraChannels {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.scalars.is_empty() && self.vectors.is_empty()
    }

    pub fn set_scalar(&mut self, channel: &str, index: usize, value: f32) {
        let slot = self
            .scalars
            .entry(channel.to_string())
            .or_insert_with(|| vec![0.0; CHUNK_VOXELS]);
        if index < slot.len() {
            slot[index] = value;
        }
    }

    pub fn scalar(&self, channel: &str, index: usize) -> Option<f32> {
        self.scalars
            .get(channel)
            .and_then(|v| v.get(index).copied())
    }

    pub fn set_vector(&mut self, channel: &str, index: usize, value: [f32; 3]) {
        let slot = self
            .vectors
            .entry(channel.to_string())
            .or_insert_with(|| vec![[0.0; 3]; CHUNK_VOXELS]);
        if index < slot.len() {
            slot[index] = value;
        }
    }

    pub fn vector(&self, channel: &str, index: usize) -> Option<[f32; 3]> {
        self.vectors
            .get(channel)
            .and_then(|v| v.get(index).copied())
    }

    pub fn has_channel(&self, channel: &str) -> bool {
        self.scalars.contains_key(channel) || self.vectors.contains_key(channel)
    }

    pub fn channel_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .scalars
            .keys()
            .chain(self.vectors.keys())
            .cloned()
            .collect();
        names.sort();
        names
    }
}

/// Channel names reserved for later behavior classes. Not simulated in this milestone.
pub mod channels {
    pub const RIGID_CRACK: &str = "rigid.crack";
    pub const SOFT_STRAIN: &str = "soft.strain";
    pub const STRAND_TANGENT: &str = "strand.tangent";
    pub const GRANULAR_PACKING: &str = "granular.packing";
    pub const FLUID_FILL: &str = "fluid.fill";
    pub const FLUID_VELOCITY: &str = "fluid.velocity";
    /// Soil compaction / hardness, 0 loose to 1 rock-hard.
    pub const SOIL_HARDNESS: &str = "soil.hardness";
    /// Snow or ice load sitting on a plant voxel, kg.
    pub const SNOW_LOAD: &str = "plant.snow_kg";
}
