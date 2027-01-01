extends SceneTree

func _init() -> void:
	if not ClassDB.class_exists("HelixVoxelGrid") or not ClassDB.class_exists("HelixPlantGenome"):
		push_error("HelixEngine classes are not registered")
		quit(1)
		return
	var failed := 0
	failed += _check_api()
	failed += _check_ignition()
	if failed == 0:
		print("HELIX_GODOT_TEST ok")
		quit(0)
	else:
		print("HELIX_GODOT_TEST failed=", failed)
		quit(1)

func _check_api() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 3)
	grid.set_material(1, 0, 0, "hardwood")
	grid.set_region(1, 0, 0, 14)
	grid.generate_dna(1, 0, 0)
	var dna: Dictionary = grid.sample_dna(1, 0, 0)
	if str(dna.get("material")) != "hardwood":
		push_error("material mismatch")
		return 1
	if int(dna.get("region")) != 14:
		push_error("region mismatch")
		return 1
	var genome = ClassDB.instantiate("HelixPlantGenome")
	var stress: Dictionary = genome.environment_stress(0.8, 0.9, Vector3(6, 0, 0), 0.05, 250.0)
	if float(stress.get("water")) <= 0.0:
		push_error("plant stress missing")
		return 1
	print("HELIX_GODOT_TEST api ok region=", dna.get("region_name"), " class=", dna.get("class"))
	return 0

func _check_ignition() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.05, 20.0, 1)
	for z in 4:
		for y in 4:
			for x in 4:
				grid.set_material(x, y, z, "softwood")
				grid.set_moisture(x, y, z, 0.0)
			grid.add_face_heat(0, y, z, 0, 100000.0)
	var steps := 0
	while steps < 4000 and grid.burning_count() == 0:
		grid.step()
		steps += 1
	var time_s: float = grid.get_time()
	print("HELIX_GODOT_TEST ignition steps=", steps, " time_s=", time_s, " burning=", grid.burning_count(), " max_k=", grid.max_temperature())
	if grid.burning_count() <= 0 or time_s < 60.0 or time_s > 180.0:
		push_error("godot ignition outside documented window")
		return 1
	return 0
