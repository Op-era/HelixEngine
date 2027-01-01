use godot::prelude::*;

mod grid;
mod plant;

struct HelixExtension;

#[gdextension]
unsafe impl ExtensionLibrary for HelixExtension {}
