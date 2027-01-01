@tool
extends EditorInspectorPlugin

const UNITS := {
	"density": "kg/m³",
	"specific_heat": "J/(kg·K)",
	"conductivity": "W/(m·K)",
	"emissivity": "1",
	"ignition_temperature": "K",
	"heat_of_combustion": "J/kg",
	"moisture_capacity": "kg/kg",
	"latent_moisture_j_kg": "J/kg",
	"youngs_modulus": "Pa",
	"yield_pa": "Pa",
	"ultimate_pa": "Pa",
	"tension_pa": "Pa",
	"compression_pa": "Pa",
	"modulus_of_rupture_pa": "Pa",
	"fracture_toughness": "Pa·√m",
	"thermal_expansion": "1/K",
	"thermal_expansion_across": "1/K",
	"melt_point_k": "K",
	"boil_point_k": "K",
	"latent_fusion_j_kg": "J/kg",
	"latent_vapor_j_kg": "J/kg",
	"sav_1_m": "1/m",
	"thickness_m": "m",
	"resistivity_ohm_m": "Ω·m",
	"max_delta_t_k": "K",
	"max_cooling_k_per_s": "K/s",
}


func _can_handle(object: Object) -> bool:
	return object is HelixMaterial or (object != null and object.get_class() == "HelixMaterial")


func _parse_property(object: Object, type: Variant.Type, name: String, hint_type: PropertyHint, hint_string: String, usage_flags: int, wide: bool) -> bool:
	if UNITS.has(name):
		var label := Label.new()
		label.text = "%s  [%s]" % [name, UNITS[name]]
		label.modulate = Color(0.75, 0.82, 0.9)
		add_custom_control(label)
	return false
