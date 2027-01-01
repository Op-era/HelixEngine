extends SceneTree

func _init() -> void:
	DirAccess.make_dir_recursive_absolute("/opt/cursor/artifacts")
	var backdraft := _run_case(false, "/opt/cursor/artifacts/helix_backdraft.png")
	var flash := _run_case(true, "/opt/cursor/artifacts/helix_flashover.png")
	print("HELIX_FIRE_DEMO backdraft=", backdraft, " flashover=", flash)
	quit(0 if backdraft and flash else 1)

func _run_case(door_open: bool, path: String) -> bool:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 4)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	for z in 8:
		for y in 6:
			for x in 8:
				if x == 0 or x == 7 or y == 0 or y == 5 or z == 0 or z == 7:
					grid.set_material(x, y, z, "gypsum")
	if door_open:
		grid.clear_voxel(7, 2, 3)
		grid.clear_voxel(7, 3, 3)
	# Wooden table and couch.
	for x in range(2, 4):
		for z in range(2, 4):
			grid.set_material(x, 1, z, "softwood")
			grid.set_moisture(x, 1, z, 0.0)
	for x in range(4, 6):
		grid.set_material(x, 1, 5, "hardwood")
		grid.set_moisture(x, 1, 5, 0.0)
	grid.ignite(2, 1, 2)
	grid.refresh_compartment(1, 3, 3)
	var saw_smolder := false
	for i in 80:
		grid.step()
		var state: Dictionary = grid.compartment_state()
		if not door_open and float(state.get("o2")) < 0.14:
			saw_smolder = true
		if not door_open and i == 50:
			grid.open_opening(7, 2, 3)
			grid.open_opening(7, 3, 3)
			grid.open_opening(7, 2, 4)
			grid.open_opening(7, 3, 4)
	var end: Dictionary = grid.compartment_state()
	print(
		"HELIX_FIRE_DEMO case door_open=", door_open,
		" o2=", end.get("o2"),
		" layer_k=", end.get("upper_layer_k"),
		" flashover=", end.get("flashover"),
		" backdraft=", end.get("backdraft"),
		" peak_pa=", end.get("peak_overpressure_pa"),
		" smolder=", saw_smolder,
		" warnings hot_door=", end.get("hot_door"),
		" oily=", end.get("oily_windows")
	)
	_write_plot(path, grid, door_open)
	if door_open:
		return bool(end.get("flashover")) or float(end.get("upper_layer_k")) > 500.0
	return saw_smolder or bool(end.get("backdraft"))

func _write_plot(path: String, grid, door_open: bool) -> void:
	var img := Image.create(640, 360, false, Image.FORMAT_RGB8)
	img.fill(Color(0.08, 0.08, 0.1))
	for z in 8:
		for x in 8:
			var t: float = grid.get_temperature(x, 1, z)
			var gas: Dictionary = grid.sample_gas(x, 3, z)
			var heat := clampf((float(gas.get("temperature")) - 293.0) / 700.0, 0.0, 1.0)
			var solid := t > 320.0
			var color := Color(0.15 + heat, 0.12, 0.12 + 0.4 * float(gas.get("soot")))
			if solid:
				color = Color(0.7, 0.25, 0.08)
			if str(grid.get_material(x, 1, z)) == "gypsum":
				color = Color(0.75, 0.75, 0.72)
			for py in 8:
				for px in 8:
					img.set_pixel(40 + x * 28 + px, 40 + z * 28 + py, color)
	var label := "flashover door open" if door_open else "backdraft door opened late"
	print("HELIX_FIRE_DEMO wrote ", path, " ", label, " err=", img.save_png(path))
