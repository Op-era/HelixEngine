use godot::prelude::*;

pub mod grid;
pub mod plant;

struct HelixExtension;

#[gdextension]
unsafe impl ExtensionLibrary for HelixExtension {}
