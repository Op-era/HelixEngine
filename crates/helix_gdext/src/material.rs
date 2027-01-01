use godot::prelude::*;

/// Authorable material resource. Built-in materials ship as `.tres` files
/// with these fields. Loading one registers it in the core catalog.
#[derive(GodotClass)]
#[class(base = Resource, init)]
pub struct HelixMaterial {
    base: Base<Resource>,
    #[export]
    material_name: GString,
    #[export]
    behavior_class: GString,
    #[export]
    density: f32,
    #[export]
    specific_heat: f32,
    #[export]
    conductivity: f32,
}

#[godot_api]
impl HelixMaterial {
    #[func]
    fn register(&self) -> i32 {
        let text = self.to_tres_text();
        match helix_core::catalog::load_helix_material_tres(&text) {
            Ok(id) => id.0 as i32,
            Err(_) => -1,
        }
    }

    fn to_tres_text(&self) -> String {
        format!(
            "material_name = \"{}\"\nbehavior_class = \"{}\"\ndensity = {}\nspecific_heat = {}\nconductivity = {}\n",
            self.material_name, self.behavior_class, self.density, self.specific_heat, self.conductivity
        )
    }
}

/// Load a HelixMaterial `.tres` from disk text and register it.
#[derive(GodotClass)]
#[class(init, base = RefCounted)]
pub struct HelixMaterialLibrary;

#[godot_api]
impl HelixMaterialLibrary {
    #[func]
    fn load_tres(&self, text: GString) -> i32 {
        match helix_core::catalog::load_helix_material_tres(&text.to_string()) {
            Ok(id) => id.0 as i32,
            Err(_) => -1,
        }
    }
}
