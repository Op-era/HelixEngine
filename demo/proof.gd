extends SceneTree

func _init() -> void:
	print("HELIX_PROOF start")
	if not ClassDB.class_exists("HelixVoxelGrid"):
		push_error("HelixVoxelGrid is not registered")
		quit(1)
		return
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
	print("HELIX_PROOF class=HelixVoxelGrid")
	print("HELIX_PROOF steps=", steps, " time=", grid.get_time(), " burning=", grid.burning_count(), " max_k=", grid.max_temperature())
	print("HELIX_PROOF material=", grid.get_material(0, 0, 0), " region=", grid.get_region(0, 0, 0))
	if grid.burning_count() <= 0:
		push_error("demo block did not ignite")
		quit(1)
		return
	print("HELIX_PROOF ok")
	quit(0)
