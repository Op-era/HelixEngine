extends SceneTree

func _init() -> void:
	call_deferred("_run")

func _run() -> void:
	var world := Node3D.new()
	root.add_child(world)
	var cam := Camera3D.new()
	cam.position = Vector3(2.4, 1.15, 2.2)
	world.add_child(cam)
	cam.look_at(Vector3(1.05, 0.4, 1.05))
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-40, 30, 0)
	sun.light_energy = 1.3
	world.add_child(sun)
	var env := WorldEnvironment.new()
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.45, 0.62, 0.82)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.55, 0.55, 0.52)
	environment.tonemap_mode = Environment.TONE_MAPPER_ACES
	environment.glow_enabled = true
	environment.glow_hdr_threshold = 1.1
	env.environment = environment
	world.add_child(env)

	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.125, 20.0, 3)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	grid.set_fracture_enabled(true)
	for z in 20:
		for x in 20:
			grid.set_material(x, 0, z, "concrete")
			grid.anchor_voxel(x, 0, z)
	grid.place_propane_tank(8, 1, 8)
	for x in range(5, 8):
		grid.set_material(x, 1, 8, "softwood")
		grid.set_moisture(x, 1, 8, 0.0)
		grid.ignite(x, 1, 8)

	var mesh_i := MeshInstance3D.new()
	world.add_child(mesh_i)
	var ball := MeshInstance3D.new()
	world.add_child(ball)
	var captured := false
	for i in 90:
		for x in range(7, 10):
			for y in range(1, 5):
				for z in range(7, 10):
					if str(grid.get_material(x, y, z)) == "steel":
						grid.set_temperature(x, y, z, minf(grid.get_temperature(x, y, z) + 22.0, 980.0))
		grid.step()
		_draw_tank(grid, mesh_i)
		var state: Dictionary = grid.bleve_state()
		if bool(state.get("burst")):
			_draw_ball(ball, state, grid.heat_release_w())
			await process_frame
			if not captured:
				_save("helix_e2_bleve")
				print("HELIX_E2_BLEVE D=", state.get("fireball_diameter_m"), " t=", state.get("fireball_duration_s"))
				captured = true
			for _k in 8:
				grid.step()
				_draw_ball(ball, grid.bleve_state(), grid.heat_release_w())
				await process_frame
			quit(0)
			return
		await process_frame
	_save("helix_e2_bleve")
	print("HELIX_E2_BLEVE missed ", grid.bleve_state())
	quit(1)

func _draw_tank(grid, mesh_i: MeshInstance3D) -> void:
	var data: Dictionary = grid.mesh_chunk(0, 0, 0, 0)
	var positions: PackedVector3Array = data.get("positions")
	if positions.is_empty():
		return
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = positions
	arrays[Mesh.ARRAY_NORMAL] = data.get("normals")
	arrays[Mesh.ARRAY_COLOR] = data.get("colors")
	arrays[Mesh.ARRAY_TEX_UV] = data.get("uvs")
	arrays[Mesh.ARRAY_INDEX] = data.get("indices")
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	mesh_i.mesh = mesh
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mesh_i.material_override = mat

func _draw_ball(ball: MeshInstance3D, state: Dictionary, hrr: float) -> void:
	var sphere := SphereMesh.new()
	var radius := 0.55
	sphere.radius = radius
	sphere.height = radius * 2.0
	ball.mesh = sphere
	var origin: Vector3 = state.get("fireball_origin")
	ball.position = Vector3(origin.x, 0.7, origin.z)
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = Color(1.0, 0.5, 0.1)
	mat.emission_enabled = true
	mat.emission = Color(1.0, 0.4, 0.05)
	mat.emission_energy_multiplier = 8.0 + clampf(hrr / 100000.0, 0.0, 4.0)
	ball.material_override = mat

func _save(name: String) -> void:
	var img: Image = root.get_viewport().get_texture().get_image()
	var abs_docs := ProjectSettings.globalize_path("res://").path_join("../docs")
	img.save_png(abs_docs.path_join(name + ".png"))
	img.save_png("/opt/cursor/artifacts/" + name + ".png")
