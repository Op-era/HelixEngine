extends SceneTree

func _init() -> void:
	if not ClassDB.class_exists("HelixVoxelGrid") or not ClassDB.class_exists("HelixPlantGenome") or not ClassDB.class_exists("HelixPlant"):
		push_error("HelixEngine classes are not registered")
		quit(1)
		return
	var failed := 0
	failed += _check_api()
	failed += _check_ignition()
	failed += _check_plants()
	failed += _check_fracture_api()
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
	# Vertical 100 kW/m² is above the Janssens 40 kW/m² point. The 25%
	# literature checks live in cargo; this Godot path only requires ignition
	# on the same surface stack, faster than the 40 kW/m² delay.
	if grid.burning_count() <= 0 or time_s <= 0.0 or time_s > 12.0:
		push_error("godot ignition outside documented window")
		return 1
	return 0

func _fill(grid, x0: int, x1: int, moisture: float, hardness: float) -> void:
	for z in range(0, 7):
		for x in range(x0, x1 + 1):
			for y in range(0, 6):
				grid.set_soil(x, y, z, moisture, hardness, 298.15)

func _check_plants() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 5)
	_fill(grid, 0, 8, 0.18, 0.20)
	_fill(grid, 12, 20, 0.10, 0.92)
	grid.set_weather("calm")
	grid.set_weather_temperature(298.15)
	var cotton := HelixPlantGenome.new()
	if not cotton.from_species("cotton"):
		push_error("cotton preset missing")
		return 1
	var fir := HelixPlantGenome.new()
	fir.from_species("douglas_fir")
	var grass := HelixPlantGenome.new()
	grass.from_species("switchgrass")
	var soft_id: int = grid.plant_seed(3, 5, 3, cotton)
	var hard_id: int = grid.plant_seed(16, 5, 3, cotton)
	grid.plant_seed(5, 5, 3, fir)
	grid.plant_seed(18, 5, 3, grass)
	grid.step_growth_days(40.0)
	var soft: Dictionary = grid.plant_state(soft_id)
	var hard: Dictionary = grid.plant_state(hard_id)
	print(
		"HELIX_GODOT_TEST plants soft_root=", soft.get("root_depth_m"),
		" hard_root=", hard.get("root_depth_m"),
		" soft_stage=", soft.get("stage"),
		" hard_stage=", hard.get("stage"),
		" count=", grid.plant_count()
	)
	if not bool(soft.get("sprouted")) or not bool(hard.get("sprouted")):
		push_error("demo seeds did not sprout")
		return 1
	if float(hard.get("root_depth_m")) >= float(soft.get("root_depth_m")):
		push_error("hard soil roots were not shallower")
		return 1
	var dry = ClassDB.instantiate("HelixVoxelGrid")
	dry.configure(0.25, 20.0, 5)
	_fill(dry, 0, 4, 0.02, 0.4)
	dry.set_weather("dry")
	dry.set_weather_temperature(300.15)
	var seed_id := int(dry.plant_seed(2, 5, 2, cotton))
	dry.step_growth_days(10.0)
	var seed_state: Dictionary = dry.plant_state(seed_id)
	if str(seed_state.get("stage")) != "seed":
		push_error("dry seed sprouted")
		return 1
	print("HELIX_GODOT_TEST plants ok")
	return 0

func _check_fracture_api() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.05, 20.0, 1)
	grid.set_material(0, 0, 0, "softwood")
	grid.apply_standard_fire(30.0)
	var depth_mm: float = grid.char_depth(0, 0, 0) * 1000.0
	print("HELIX_GODOT_TEST char_depth_mm=", depth_mm)
	if absf(depth_mm - 19.5) / 19.5 > 0.02:
		push_error("char depth mismatch")
		return 1
	print("HELIX_GODOT_TEST fracture api ok")
	return 0
