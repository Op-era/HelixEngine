@tool
extends VBoxContainer

const BandTimeline := preload("res://addons/helix_engine/editor/band_timeline.gd")
const CurveEdit := preload("res://addons/helix_engine/editor/curve_edit.gd")

var library: HelixMaterialLibrary
var current_name := "softwood"
var helix_material: HelixMaterial

var _preset: OptionButton
var _status: RichTextLabel
var _derived: Label
var _timeline: BandTimeline
var _strength_curve: CurveEdit
var _stiffness_curve: CurveEdit
var _fields: Dictionary = {}


func _ready() -> void:
	library = HelixMaterialLibrary.new()
	_build()
	_load_preset("softwood")


func _build() -> void:
	var title := Label.new()
	title.text = "Helix Material DNA"
	add_child(title)

	_preset = OptionButton.new()
	for name in library.preset_names():
		_preset.add_item(name)
	_preset.item_selected.connect(_on_preset)
	add_child(_preset)

	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.custom_minimum_size = Vector2(320, 220)
	add_child(scroll)
	var form := VBoxContainer.new()
	form.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(form)

	_add_group(form, "Thermal", [
		["density", "kg/m³"],
		["specific_heat", "J/(kg·K)"],
		["conductivity", "W/(m·K)"],
		["emissivity", "1"],
	])
	_add_group(form, "Moisture and fuel", [
		["moisture_capacity", "kg/kg"],
		["latent_moisture_j_kg", "J/kg"],
		["heat_of_combustion", "J/kg"],
		["ignition_temperature", "K"],
		["sav_1_m", "1/m"],
		["packing_ratio", "1"],
		["thickness_m", "m"],
	])
	_add_group(form, "Mechanical", [
		["youngs_modulus", "Pa"],
		["yield_pa", "Pa"],
		["ultimate_pa", "Pa"],
		["modulus_of_rupture_pa", "Pa"],
		["fracture_toughness", "Pa·√m"],
		["tension_pa", "Pa"],
		["compression_pa", "Pa"],
	])
	_add_group(form, "Thermal expansion and shock", [
		["thermal_expansion", "1/K"],
		["max_delta_t_k", "K"],
		["max_cooling_k_per_s", "K/s"],
		["melt_point_k", "K"],
		["boil_point_k", "K"],
		["latent_fusion_j_kg", "J/kg"],
	])
	_add_group(form, "Electrical and magnetic", [
		["resistivity_ohm_m", "Ω·m"],
		["relative_permittivity", "1"],
		["relative_permeability", "1"],
		["curie_temperature_k", "K"],
	])

	var band_label := Label.new()
	band_label.text = "Temperature bands (drag handles)"
	add_child(band_label)
	_timeline = BandTimeline.new()
	_timeline.custom_minimum_size = Vector2(300, 48)
	_timeline.bands_changed.connect(_on_bands)
	add_child(_timeline)

	var curve_label := Label.new()
	curve_label.text = "Strength vs temperature"
	add_child(curve_label)
	_strength_curve = CurveEdit.new()
	_strength_curve.curve_changed.connect(_bake_curves)
	add_child(_strength_curve)
	var stiff_label := Label.new()
	stiff_label.text = "Stiffness vs temperature"
	add_child(stiff_label)
	_stiffness_curve = CurveEdit.new()
	_stiffness_curve.curve_changed.connect(_bake_curves)
	add_child(_stiffness_curve)

	_derived = Label.new()
	_derived.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	add_child(_derived)

	var buttons := HBoxContainer.new()
	add_child(buttons)
	_button(buttons, "Apply", _apply)
	_button(buttons, "Save .tres", _save)
	_button(buttons, "Run benches", _run_benches)

	_status = RichTextLabel.new()
	_status.custom_minimum_size = Vector2(300, 140)
	_status.fit_content = false
	add_child(_status)


func _add_group(form: VBoxContainer, title: String, rows: Array) -> void:
	var label := Label.new()
	label.text = title
	form.add_child(label)
	for row in rows:
		var line := HBoxContainer.new()
		var name := Label.new()
		name.text = "%s [%s]" % [row[0], row[1]]
		name.custom_minimum_size = Vector2(210, 0)
		var edit := LineEdit.new()
		edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		edit.text_submitted.connect(func(_t): _apply())
		line.add_child(name)
		line.add_child(edit)
		form.add_child(line)
		_fields[row[0]] = edit


func _button(parent: Control, text: String, cb: Callable) -> void:
	var b := Button.new()
	b.text = text
	b.pressed.connect(cb)
	parent.add_child(b)


func _on_preset(index: int) -> void:
	_load_preset(_preset.get_item_text(index))


func _load_preset(name: String) -> void:
	current_name = name
	helix_material = HelixMaterial.new()
	var text := library.tres_for(name)
	if text.is_empty() or not helix_material.from_tres_text(text):
		_status.text = "Could not load preset %s" % name
		return
	_pull_fields()
	_refresh_derived()
	_status.text = "Loaded preset %s" % name


func _pull_fields() -> void:
	for key in _fields.keys():
		var value = helix_material.get(key)
		if typeof(value) == TYPE_FLOAT:
			var number := float(value)
			if absf(number) > 0.0 and absf(number) < 0.001:
				_fields[key].text = String.num_scientific(number)
			else:
				_fields[key].text = str(snappedf(number, 0.0001))
		else:
			_fields[key].text = str(value)
	_timeline.set_bands(helix_material.band_min_k, helix_material.band_max_k, helix_material.band_behavior)
	_strength_curve.set_from_bands(helix_material.band_min_k, helix_material.band_strength, 250.0, 1800.0)
	_stiffness_curve.set_from_bands(helix_material.band_min_k, helix_material.band_stiffness, 250.0, 1800.0)


func _push_fields() -> void:
	for key in _fields.keys():
		var raw: String = _fields[key].text
		if raw.is_valid_float():
			helix_material.set(key, raw.to_float())


func _on_bands(mins: PackedFloat32Array, maxs: PackedFloat32Array) -> void:
	helix_material.band_min_k = mins
	helix_material.band_max_k = maxs
	_bake_curves()


func _bake_curves() -> void:
	helix_material.curve_strength = _strength_curve.sample_kelvin(0.0, 2047.0)
	helix_material.curve_stiffness = _stiffness_curve.sample_kelvin(0.0, 2047.0)


func _apply() -> void:
	_push_fields()
	_bake_curves()
	var id := helix_material.register()
	current_name = str(helix_material.material_name)
	_refresh_derived()
	var warns: PackedStringArray = helix_material.warnings()
	_status.text = "Registered id %d\n%s" % [id, "\n".join(warns)]


func _save() -> void:
	_apply()
	var path := "res://addons/helix_engine/materials/%s.tres" % str(helix_material.material_name)
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		_status.text = "Could not write %s" % path
		return
	file.store_string(helix_material.to_tres_text())
	_status.text = "Saved %s" % path


func _refresh_derived() -> void:
	helix_material.register()
	var d: Dictionary = library.derived_for(str(helix_material.material_name))
	_derived.text = "Diffusivity %s m^2/s\nSpeed of sound %s m/s\nMelt energy %s J/kg" % [
		str(d.get("thermal_diffusivity_m2_s", 0.0)),
		str(d.get("speed_of_sound_m_s", 0.0)),
		str(d.get("melt_energy_j_kg", 0.0)),
	]


func _run_benches() -> void:
	_apply()
	var name := str(helix_material.material_name)
	var drop: Dictionary = library.run_drop(name)
	var cant: Dictionary = library.run_cantilever(name, 8, 0.05)
	var ign25: Dictionary = library.run_ignition(name, 25000.0)
	var ign50: Dictionary = library.run_ignition(name, 50000.0)
	var quench: Dictionary = library.run_quench(name)
	var text := "Drop 1 m: t=%s s (sqrt(2h/g)=%s s), mass=%s kg\n" % [
		str(drop.get("time_s", 0.0)), str(drop.get("expected_s", 0.0)), str(drop.get("mass_kg", 0.0))
	]
	text += "Cantilever 8 x 0.05 m: failure %s N, MOR %s Pa\n" % [
		str(cant.get("failure_load_n", 0.0)), str(cant.get("mor_pa", 0.0))
	]
	text += "Ignition 25 kW/m^2: ignited=%s t=%s s\n" % [str(ign25.get("ignited", false)), str(ign25.get("time_s", 0.0))]
	text += "Ignition 50 kW/m^2: ignited=%s t=%s s\n" % [str(ign50.get("ignited", false)), str(ign50.get("time_s", 0.0))]
	text += "Quench: dT=%s K, limit=%s K, cracked=%s\n" % [
		str(quench.get("delta_t_k", 0.0)), str(quench.get("limit_k", 0.0)), str(quench.get("cracked", false))
	]
	_status.text = text
	print("HELIX_BENCH ", text.replace("\n", " | "))
