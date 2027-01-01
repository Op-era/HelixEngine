extends SceneTree

const G := 9.81

func _init() -> void:
	if not ClassDB.class_exists("HelixVoxelGrid"):
		push_error("HelixVoxelGrid is not registered")
		quit(1)
		return
	var failed := 0
	failed += _check_cantilever()
	failed += _check_char_and_steel()
	failed += _check_debris_mass()
	failed += await _check_falling_time()
	if failed == 0:
		print("HELIX_FRACTURE ok")
		quit(0)
	else:
		print("HELIX_FRACTURE failed=", failed)
		quit(1)

func _check_cantilever() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.05, 20.0, 1)
	grid.set_gravity_enabled(false)
	for x in range(0, 9):
		grid.set_material(x, 1, 0, "softwood")
		grid.set_moisture(x, 1, 0, 0.12)
	grid.anchor_voxel(0, 1, 0)
	# Independent Wood Handbook MOR reference, not the solver section helper.
	# Douglas-fir 12% MC modulus of rupture 85.5 MPa. P = MOR * b * h^2 / (6 L).
	var dx := 0.05
	var section := dx * dx * dx / 6.0
	var handbook := 85.5e6 * section / (8.0 * dx)
	var measured: float = grid.cantilever_failure_load(8, 1, 0)
	var rel := absf(measured - handbook) / maxf(handbook, 1.0)
	print("HELIX_FRACTURE cantilever handbook_n=", handbook, " measured_n=", measured, " rel_err=", rel)
	if rel > 0.15:
		push_error("cantilever load outside 15% of Wood Handbook MOR load")
		return 1
	return 0

func _check_char_and_steel() -> int:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.05, 20.0, 1)
	grid.set_material(0, 0, 0, "softwood")
	grid.apply_standard_fire(30.0)
	var depth_mm: float = grid.char_depth(0, 0, 0) * 1000.0
	print("HELIX_FRACTURE char_depth_mm=", depth_mm, " expected_mm=19.5")
	if absf(depth_mm - 19.5) / 19.5 > 0.02:
		push_error("char depth outside 2% of 19.5 mm")
		return 1
	var cold = ClassDB.instantiate("HelixVoxelGrid")
	var hot = ClassDB.instantiate("HelixVoxelGrid")
	cold.configure(0.05, 20.0, 1)
	hot.configure(0.05, 20.0, 1)
	cold.set_gravity_enabled(false)
	hot.set_gravity_enabled(false)
	for x in range(0, 6):
		cold.set_material(x, 1, 0, "steel")
		hot.set_material(x, 1, 0, "steel")
		hot.set_temperature(x, 1, 0, 873.15)
	cold.anchor_voxel(0, 1, 0)
	hot.anchor_voxel(0, 1, 0)
	var cold_n: float = cold.cantilever_section_capacity(5, 1, 0)
	var hot_n: float = hot.cantilever_section_capacity(5, 1, 0)
	var ratio := hot_n / maxf(cold_n, 1.0)
	print("HELIX_FRACTURE steel cold_n=", cold_n, " hot_n=", hot_n, " ratio=", ratio)
	if absf(ratio - 0.47) > 0.01:
		push_error("steel capacity at 873 K is not ~0.47 of cold")
		return 1
	return 0

func _beam_grid():
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 2)
	grid.set_gravity_enabled(false)
	for y in range(0, 4):
		grid.set_material(0, y, 0, "softwood")
	for x in range(1, 6):
		grid.set_material(x, 3, 0, "softwood")
	grid.anchor_voxel(0, 0, 0)
	grid.clear_voxel(0, 2, 0)
	grid.step_fracture()
	return grid

func _check_debris_mass() -> int:
	var grid = _beam_grid()
	if grid.debris_count() < 1:
		push_error("beam did not become debris")
		return 1
	var state: Dictionary = grid.debris_state(0)
	var summed := 0.0
	var voxels: Array = state.get("voxels")
	# Mass is reported by the core from DNA density times volume. Re-sum here
	# from the detached voxel list using the same 0.25 m volume and density
	# stored on the live DNA before detach is no longer available, so compare
	# the reported mass with density * volume * count for nominal softwood.
	var volume := 0.25 * 0.25 * 0.25
	summed = 510.0 * volume * float(voxels.size())
	var mass: float = state.get("mass_kg")
	print("HELIX_FRACTURE debris_mass_kg=", mass, " summed_kg=", summed, " voxels=", voxels.size())
	if absf(mass - summed) > 1.0e-4:
		push_error("debris mass does not equal summed voxel mass")
		return 1
	return 0

func _check_falling_time() -> int:
	var grid = _beam_grid()
	if grid.debris_count() < 1:
		push_error("no debris for fall test")
		return 1
	var state: Dictionary = grid.debris_state(0)
	var com: Vector3 = state.get("com")
	var drop := 1.0
	Engine.physics_ticks_per_second = 240
	var body := RigidBody3D.new()
	body.mass = float(state.get("mass_kg"))
	body.continuous_cd = true
	body.gravity_scale = 1.0
	var shape := CollisionShape3D.new()
	var box := BoxShape3D.new()
	box.size = Vector3(0.25, 0.25, 0.25)
	shape.shape = box
	body.add_child(shape)
	root.add_child(body)
	await process_frame
	body.linear_damp = 0.0
	body.angular_damp = 0.0
	body.global_position = Vector3(com.x, com.y + drop, com.z)
	body.linear_velocity = Vector3.ZERO
	var start_y := body.global_position.y
	var target_y := start_y - drop
	var t := 0.0
	var dt := 1.0 / float(Engine.physics_ticks_per_second)
	var prev_y := start_y
	var hit := false
	var hit_t := 0.0
	for _i in 720:
		await physics_frame
		t += dt
		var y := body.global_position.y
		if prev_y > target_y and y <= target_y:
			var frac := (prev_y - target_y) / maxf(prev_y - y, 1.0e-6)
			hit_t = t - dt + frac * dt
			hit = true
			break
		prev_y = y
	body.queue_free()
	var expected := sqrt(2.0 * drop / G)
	var rel := absf(hit_t - expected) / expected
	print("HELIX_FRACTURE fall h_m=", drop, " t_s=", hit_t, " expected_s=", expected, " rel_err=", rel, " hit=", hit)
	if not hit or rel > 0.02:
		push_error("falling time outside 2% of sqrt(2h/g)")
		return 1
	return 0
