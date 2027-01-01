extends SceneTree

func _init() -> void:
	if not ClassDB.class_exists("HelixMaterial") or not ClassDB.class_exists("HelixMaterialLibrary"):
		push_error("HelixMaterial classes are not registered")
		quit(1)
		return
	var failed := 0
	failed += _round_trip_lead()
	failed += _benches()
	failed += _guardrails()
	if failed == 0:
		print("HELIX_AUTHORING ok")
		quit(0)
	else:
		print("HELIX_AUTHORING failed=", failed)
		quit(1)

func _round_trip_lead() -> int:
	var mat := HelixMaterial.new()
	mat.material_name = "lead"
	mat.behavior_class = "rigid"
	mat.density = 11340.0
	mat.specific_heat = 129.0
	mat.conductivity = 35.3
	mat.emissivity = 0.28
	mat.ductility_class = "ductile"
	mat.failure_mode = "bend"
	mat.youngs_modulus = 16.0e9
	mat.yield_pa = 12.0e6
	mat.ultimate_pa = 18.0e6
	mat.tension_pa = 18.0e6
	mat.compression_pa = 18.0e6
	mat.elongation = 0.30
	mat.melt_point_k = 600.65
	mat.boil_point_k = 2022.0
	mat.latent_fusion_j_kg = 23070.0
	mat.max_delta_t_k = 400.0
	mat.band_min_k = PackedFloat32Array([0.0, 600.65])
	mat.band_max_k = PackedFloat32Array([600.65, 2022.0])
	mat.band_reaction = PackedStringArray(["none", "melting"])
	mat.band_behavior = PackedStringArray(["solid", "melting"])
	mat.band_strength = PackedFloat32Array([1.0, 0.0])
	mat.band_stiffness = PackedFloat32Array([1.0, 0.0])
	mat.band_failure = PackedStringArray(["bend", "flow"])
	var text := mat.to_tres_text()
	var path := "user://lead_roundtrip.tres"
	var file := FileAccess.open(path, FileAccess.WRITE)
	file.store_string(text)
	file.close()
	var loaded := FileAccess.get_file_as_string(path)
	var again := HelixMaterial.new()
	if not again.from_tres_text(loaded):
		push_error("lead tres did not reload")
		return 1
	var id := again.register()
	var lib := HelixMaterialLibrary.new()
	var melt: Dictionary = lib.run_melt("lead", 400.0)
	print("HELIX_AUTHORING lead id=", id, " melt_k=", melt.get("melt_point_k"), " plateau_s=", melt.get("plateau_s"), " predicted_s=", melt.get("predicted_s"), " rel_err=", melt.get("relative_error"))
	if absf(float(again.melt_point_k) - 600.65) > 0.05:
		push_error("lead melt point did not round-trip")
		return 1
	if float(melt.get("relative_error", 1.0)) > 0.02:
		push_error("lead latent plateau outside 2%")
		return 1
	return 0

func _benches() -> int:
	var lib := HelixMaterialLibrary.new()
	var drop: Dictionary = lib.run_drop("softwood")
	var cant: Dictionary = lib.run_cantilever("softwood", 8, 0.05)
	var ign25: Dictionary = lib.run_ignition("softwood", 25000.0)
	var ign50: Dictionary = lib.run_ignition("softwood", 50000.0)
	var quench: Dictionary = lib.run_quench("glass")
	print("HELIX_AUTHORING drop t_s=", drop.get("time_s"), " mass_kg=", drop.get("mass_kg"))
	print("HELIX_AUTHORING cantilever_n=", cant.get("failure_load_n"), " mor_pa=", cant.get("mor_pa"))
	print("HELIX_AUTHORING ign25_s=", ign25.get("time_s"), " ign50_s=", ign50.get("time_s"))
	print("HELIX_AUTHORING quench delta_k=", quench.get("delta_t_k"), " cracked=", quench.get("cracked"))
	if float(cant.get("failure_load_n", 0.0)) <= 0.0:
		return 1
	if not bool(ign25.get("ignited", false)):
		return 1
	return 0

func _guardrails() -> int:
	var lib := HelixMaterialLibrary.new()
	var derived: Dictionary = lib.derived_for("softwood")
	print("HELIX_AUTHORING diffusivity=", derived.get("thermal_diffusivity_m2_s"), " sound=", derived.get("speed_of_sound_m_s"))
	if float(derived.get("thermal_diffusivity_m2_s", 0.0)) <= 0.0:
		return 1
	var bad := HelixMaterial.new()
	bad.material_name = "bad_heat"
	bad.specific_heat = 0.0
	bad.density = 1000.0
	bad.conductivity = 1.0
	bad.melt_point_k = 900.0
	bad.boil_point_k = 800.0
	var warns: PackedStringArray = bad.warnings()
	print("HELIX_AUTHORING warnings=", warns)
	if warns.is_empty():
		push_error("expected consistency warnings")
		return 1
	return 0
