extends SceneTree

const VOXEL := 0.125
const OUT := "/opt/cursor/artifacts"
const DOCS := "docs"

var grid
var world: Node3D
var camera: Camera3D
var surface_mat: ShaderMaterial
var fog_mat: ShaderMaterial
var ray_mat: ShaderMaterial
var chunk_nodes: Dictionary = {}
var lod_level: Dictionary = {}
var lod_fade: Dictionary = {}
var mark_tex: ImageTexture
var soot_tex: ImageTexture3D
var temp_tex: ImageTexture3D
var frames_dir := OUT + "/helix_e2_frames"
var frame_i := 0
var sim_time := 0.0
var door_opened := false
var hose_on := false
var bleve_mode := false

func _init() -> void:
	call_deferred("_run")

func _run() -> void:
	DirAccess.make_dir_recursive_absolute(OUT)
	DirAccess.make_dir_recursive_absolute(frames_dir)
	_build_world()
	_build_room()
	await process_frame
	await process_frame
	# 20 s at 10 fps = 200 frames.
	for i in 200:
		_tick(1.0 / 10.0)
		_draw(i)
		await process_frame
		_save_frame()
		if i == 30:
			_capture("helix_e2_smoke_ceiling")
		if i == 70:
			_open_door()
		if i == 90:
			_capture("helix_e2_backdraft")
		if i == 110:
			hose_on = true
		if i == 150:
			_capture("helix_e2_hose_steam")
	_capture("helix_e2_room_end")
	await _run_bleve()
	print("HELIX_E2 frames=", frame_i, " time=", sim_time)
	quit(0 if frame_i > 0 else 1)

func _build_world() -> void:
	world = Node3D.new()
	root.add_child(world)
	camera = Camera3D.new()
	camera.position = Vector3(3.15, 1.28, 2.55)
	world.add_child(camera)
	camera.look_at(Vector3(2.35, 0.55, 1.15))
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-42, 35, 0)
	sun.light_energy = 1.15
	sun.shadow_enabled = true
	world.add_child(sun)
	var lamp := OmniLight3D.new()
	lamp.position = Vector3(1.8, 1.85, 1.6)
	lamp.light_energy = 2.4
	lamp.omni_range = 5.0
	lamp.light_color = Color(1.0, 0.93, 0.82)
	world.add_child(lamp)
	var env := WorldEnvironment.new()
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.18, 0.20, 0.24)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.42, 0.40, 0.38)
	environment.tonemap_mode = Environment.TONE_MAPPER_ACES
	environment.glow_enabled = true
	environment.glow_intensity = 0.55
	environment.glow_bloom = 0.12
	environment.glow_hdr_threshold = 1.15
	environment.volumetric_fog_enabled = true
	environment.volumetric_fog_density = 0.02
	environment.volumetric_fog_albedo = Color(0.2, 0.19, 0.18)
	environment.volumetric_fog_emission = Color(0.0, 0.0, 0.0)
	environment.volumetric_fog_length = 12.0
	env.environment = environment
	world.add_child(env)
	surface_mat = ShaderMaterial.new()
	surface_mat.shader = load("res://addons/helix_engine/shaders/surface.gdshader")
	fog_mat = ShaderMaterial.new()
	fog_mat.shader = load("res://addons/helix_engine/shaders/smoke_fog.gdshader")
	ray_mat = ShaderMaterial.new()
	ray_mat.shader = load("res://addons/helix_engine/shaders/smoke_raymarch.gdshader")
	mark_tex = ImageTexture.new()
	var fog := FogVolume.new()
	fog.size = Vector3(4.2, 2.2, 3.6)
	fog.position = Vector3(2.0, 1.05, 1.7)
	fog.material = fog_mat
	world.add_child(fog)
	var volume := MeshInstance3D.new()
	var box := BoxMesh.new()
	box.size = Vector3(3.6, 1.8, 3.0)
	volume.mesh = box
	volume.position = Vector3(2.0, 1.05, 1.7)
	volume.material_override = ray_mat
	volume.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	world.add_child(volume)

func _build_room() -> void:
	grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(VOXEL, 20.0, 7)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	grid.set_fracture_enabled(true)
	var nx := 32
	var ny := 16
	var nz := 28
	for z in nz:
		for y in ny:
			for x in nx:
				var wall := x == 0 or x == nx - 1 or y == 0 or y == ny - 1 or z == 0 or z == nz - 1
				if wall:
					grid.set_material(x, y, z, "gypsum" if y > 0 else "concrete")
					if y == 0:
						grid.anchor_voxel(x, y, z)
	# Door on +X, closed at start.
	# Furniture: table, couch, shelves, voxelized from boxes.
	_fill_box(6, 1, 8, 12, 2, 12, "softwood")
	_fill_box(6, 3, 8, 12, 3, 12, "hardwood")
	_fill_box(16, 1, 6, 24, 3, 12, "softwood")
	_fill_box(16, 4, 6, 24, 5, 8, "softwood")
	_fill_box(4, 1, 18, 8, 8, 22, "hardwood")
	_fill_box(4, 4, 18, 8, 4, 22, "softwood")
	_fill_box(4, 7, 18, 8, 7, 22, "softwood")
	for x in range(16, 25):
		for z in range(6, 13):
			grid.set_moisture(x, 1, z, 0.0)
			grid.set_moisture(x, 2, z, 0.0)
	# Ignite exposed couch faces. An interior voxel has no adjacent air and
	# the oxygen-limited flame goes out on the first step.
	grid.ignite(16, 3, 8)
	grid.ignite(16, 2, 9)
	grid.ignite(20, 5, 7)
	grid.refresh_compartment(10, 6, 10)
	grid.start_leak(3, 2, 3, "propane", 0.00015)

func _fill_box(x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, mat: String) -> void:
	for z in range(z0, z1 + 1):
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				grid.set_material(x, y, z, mat)
				grid.set_moisture(x, y, z, 0.0)

func _open_door() -> void:
	if door_opened:
		return
	door_opened = true
	for y in range(1, 12):
		for z in range(12, 17):
			grid.open_opening(31, y, z)
	print("HELIX_E2 door_open")

func _tick(dt: float) -> void:
	var steps := 2
	for _i in steps:
		grid.step()
	if hose_on:
		grid.apply_hose(Vector3(3.3, 1.15, 2.4), Vector3(-0.2, -0.05, -0.7), 0.0238125, 344738.0, "fog", dt)
	sim_time += dt

func _draw(frame: int = 0) -> void:
	var hrr: float = grid.heat_release_w()
	surface_mat.set_shader_parameter("heat_release_w", hrr)
	fog_mat.set_shader_parameter("heat_release_w", hrr)
	ray_mat.set_shader_parameter("heat_release_w", hrr)
	if frame % 2 == 0:
		_update_volumes()
		_update_marks()
	if frame % 3 == 0 or door_opened:
		_update_chunks()
	_draw_fireball()
	_draw_flames()
	_draw_hose()

func _update_volumes() -> void:
	var vol: Dictionary = grid.soot_volume()
	var size: Vector3i = vol.get("size")
	var origin: Vector3i = vol.get("origin")
	var density: PackedFloat32Array = vol.get("density")
	if size.x <= 0:
		return
	var soot_img := Image.create(size.x, size.y, false, Image.FORMAT_RF)
	var temp_img_slices: Array[Image] = []
	var soot_slices: Array[Image] = []
	for z in size.z:
		var s := Image.create(size.x, size.y, false, Image.FORMAT_RF)
		var t := Image.create(size.x, size.y, false, Image.FORMAT_RF)
		for y in size.y:
			for x in size.x:
				var i := x + y * size.x + z * size.x * size.y
				var soot := density[i] if i < density.size() else 0.0
				s.set_pixel(x, y, Color(soot, 0, 0))
				var gas: Dictionary = grid.sample_gas(origin.x + x, origin.y + y, origin.z + z)
				t.set_pixel(x, y, Color(float(gas.get("temperature")), 0, 0))
		soot_slices.append(s)
		temp_img_slices.append(t)
	soot_tex = ImageTexture3D.new()
	soot_tex.create(Image.FORMAT_RF, size.x, size.y, size.z, false, soot_slices)
	temp_tex = ImageTexture3D.new()
	temp_tex.create(Image.FORMAT_RF, size.x, size.y, size.z, false, temp_img_slices)
	var origin_m := Vector3(origin.x, origin.y, origin.z) * VOXEL
	var size_m := Vector3(size.x, size.y, size.z) * VOXEL
	for mat in [fog_mat, ray_mat]:
		mat.set_shader_parameter("soot_density", soot_tex)
		mat.set_shader_parameter("gas_temperature", temp_tex)
		mat.set_shader_parameter("volume_origin", origin_m)
		mat.set_shader_parameter("volume_size", size_m)
	var _unused := soot_img

func _update_marks() -> void:
	var res := 64
	var data: PackedFloat32Array = grid.ground_marks(2.0, 1.7, 4.2, res)
	var img := Image.create(res, res, false, Image.FORMAT_RGBA8)
	for z in res:
		for x in res:
			var i := (z * res + x) * 4
			img.set_pixel(x, z, Color(data[i], data[i + 1], data[i + 2], data[i + 3]))
	mark_tex = ImageTexture.create_from_image(img)
	surface_mat.set_shader_parameter("ground_marks", mark_tex)
	surface_mat.set_shader_parameter("mark_origin", Vector2(-0.1, -0.4))
	surface_mat.set_shader_parameter("mark_extent", 4.2)

func _update_chunks() -> void:
	var bounds: Dictionary = grid.occupied_bounds()
	if bounds.is_empty():
		return
	var mn: Vector3i = bounds["min"]
	var mx: Vector3i = bounds["max"]
	var cam := camera.global_position
	for cz in range(mn.z >> 4, (mx.z >> 4) + 1):
		for cy in range(mn.y >> 4, (mx.y >> 4) + 1):
			for cx in range(mn.x >> 4, (mx.x >> 4) + 1):
				var key := "%d,%d,%d" % [cx, cy, cz]
				var center := Vector3((cx * 16 + 8) * VOXEL, (cy * 16 + 8) * VOXEL, (cz * 16 + 8) * VOXEL)
				var dist := cam.distance_to(center)
				var want := 0
				if dist > 16.0:
					want = 2
				elif dist > 8.0:
					want = 1
				if not lod_level.has(key):
					lod_level[key] = want
					_spawn_chunk(key, cx, cy, cz, want, 1.0)
				elif int(lod_level[key]) != want and not lod_fade.has(key):
					lod_fade[key] = {"age": 0.0, "from": lod_level[key], "to": want}
					lod_level[key] = want
				if lod_fade.has(key):
					var fade: Dictionary = lod_fade[key]
					fade["age"] = float(fade["age"]) + 1.0 / 12.0
					var p: float = clampf(float(fade["age"]) / 0.35, 0.0, 1.0)
					_spawn_chunk(key + ":old", cx, cy, cz, int(fade["from"]), 1.0 - p)
					_spawn_chunk(key, cx, cy, cz, int(fade["to"]), p)
					if p >= 1.0:
						lod_fade.erase(key)
						_free_chunk(key + ":old")
				else:
					_spawn_chunk(key, cx, cy, cz, int(lod_level[key]), 1.0)

func _spawn_chunk(key: String, cx: int, cy: int, cz: int, level: int, fade: float) -> void:
	var mesh_data: Dictionary = grid.mesh_chunk(cx, cy, cz, level)
	var positions: PackedVector3Array = mesh_data.get("positions")
	if positions.is_empty():
		_free_chunk(key)
		return
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = positions
	arrays[Mesh.ARRAY_NORMAL] = mesh_data.get("normals")
	arrays[Mesh.ARRAY_COLOR] = mesh_data.get("colors")
	arrays[Mesh.ARRAY_TEX_UV] = mesh_data.get("uvs")
	arrays[Mesh.ARRAY_INDEX] = mesh_data.get("indices")
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var node: MeshInstance3D
	if chunk_nodes.has(key):
		node = chunk_nodes[key]
	else:
		node = MeshInstance3D.new()
		world.add_child(node)
		chunk_nodes[key] = node
	node.mesh = mesh
	var mat := surface_mat.duplicate() as ShaderMaterial
	mat.set_shader_parameter("fade", fade)
	mat.set_shader_parameter("fade_dir", 1.0)
	mat.set_shader_parameter("heat_release_w", grid.heat_release_w())
	mat.set_shader_parameter("ground_marks", mark_tex)
	node.material_override = mat

func _free_chunk(key: String) -> void:
	if chunk_nodes.has(key):
		chunk_nodes[key].queue_free()
		chunk_nodes.erase(key)

func _draw_fireball() -> void:
	var state: Dictionary = grid.compartment_state()
	var ball: Dictionary = grid.bleve_state()
	var existing := world.get_node_or_null("Fireball")
	var show := float(state.get("fireball_fuel_kg", 0.0)) > 0.0 or bool(ball.get("fireball"))
	if not show:
		if existing:
			existing.queue_free()
		return
	var mesh_i: MeshInstance3D
	if existing:
		mesh_i = existing
	else:
		mesh_i = MeshInstance3D.new()
		mesh_i.name = "Fireball"
		world.add_child(mesh_i)
	var sphere := SphereMesh.new()
	var radius := 0.55
	if bool(ball.get("fireball")):
		radius = maxf(0.4, float(ball.get("fireball_diameter_m")) * 0.08)
		mesh_i.position = ball.get("fireball_origin")
	else:
		mesh_i.position = Vector3(4.15, 1.1, 1.8)
		radius = 0.45 + 0.25 * float(state.get("fireball_reach_m", 0.0))
	sphere.radius = radius
	sphere.height = radius * 2.0
	mesh_i.mesh = sphere
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = Color(1.0, 0.55, 0.12)
	mat.emission_enabled = true
	mat.emission = Color(1.0, 0.42, 0.08)
	mat.emission_energy_multiplier = 6.0 + 4.0 * clampf(grid.heat_release_w() / 200000.0, 0.0, 1.0)
	mesh_i.material_override = mat

func _draw_flames() -> void:
	var existing := world.get_node_or_null("Flames")
	if existing:
		existing.queue_free()
	var holder := Node3D.new()
	holder.name = "Flames"
	world.add_child(holder)
	var bounds: Dictionary = grid.occupied_bounds()
	if bounds.is_empty():
		return
	var mn: Vector3i = bounds["min"]
	var mx: Vector3i = bounds["max"]
	var hrr: float = grid.heat_release_w()
	var flicker := 0.85 + 0.15 * clampf(hrr / 200000.0, 0.0, 1.0)
	var drawn := 0
	for z in range(mn.z, mx.z + 1):
		for y in range(mn.y, mx.y + 1):
			for x in range(mn.x, mx.x + 1):
				var dna: Dictionary = grid.sample_dna(x, y, z)
				if not bool(dna.get("burning", false)):
					continue
				if y <= 0:
					continue
				if drawn >= 18:
					break
				drawn += 1
				var flame := MeshInstance3D.new()
				var sphere := SphereMesh.new()
				sphere.radius = 0.035 * flicker
				sphere.height = 0.16 * flicker
				flame.mesh = sphere
				flame.position = Vector3((x + 0.5) * VOXEL, (y + 0.95) * VOXEL, (z + 0.5) * VOXEL)
				var mat := StandardMaterial3D.new()
				mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
				mat.albedo_color = Color(1.0, 0.55, 0.12)
				mat.emission_enabled = true
				var rgb: Vector3 = grid.blackbody_rgb(maxf(float(dna.get("temperature")), 1100.0))
				mat.emission = Color(rgb.x, rgb.y, rgb.z)
				mat.emission_energy_multiplier = 4.5 * flicker
				flame.material_override = mat
				holder.add_child(flame)

func _draw_hose() -> void:
	var existing := world.get_node_or_null("HoseStream")
	if not hose_on:
		if existing:
			existing.queue_free()
		return
	var node: MeshInstance3D
	if existing:
		node = existing
	else:
		node = MeshInstance3D.new()
		node.name = "HoseStream"
		world.add_child(node)
	var cyl := CylinderMesh.new()
	cyl.top_radius = 0.03
	cyl.bottom_radius = 0.08
	cyl.height = 1.6
	node.mesh = cyl
	node.position = Vector3(2.7, 1.05, 2.0)
	node.rotation_degrees = Vector3(70, 20, 0)
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.65, 0.78, 0.9, 0.45)
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.emission_enabled = true
	mat.emission = Color(0.7, 0.82, 0.95)
	mat.emission_energy_multiplier = 0.4
	node.material_override = mat

func _run_bleve() -> void:
	bleve_mode = true
	for child in chunk_nodes.values():
		child.queue_free()
	chunk_nodes.clear()
	grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.125, 20.0, 3)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	grid.set_fracture_enabled(true)
	for z in 20:
		for x in 20:
			grid.set_material(x, 0, z, "concrete")
			grid.anchor_voxel(x, 0, z)
	grid.place_propane_tank(8, 1, 8)
	for x in range(6, 11):
		grid.set_material(x, 1, 6, "softwood")
		grid.set_moisture(x, 1, 6, 0.0)
		grid.ignite(x, 1, 6)
	camera.position = Vector3(2.6, 1.3, 2.4)
	camera.look_at(Vector3(1.05, 0.45, 1.05))
	for i in 80:
		for x in range(7, 10):
			for y in range(1, 5):
				for z in range(7, 10):
					if str(grid.get_material(x, y, z)) == "steel":
						grid.set_temperature(x, y, z, minf(grid.get_temperature(x, y, z) + 18.0, 980.0))
		grid.step()
		_draw(i)
		await process_frame
		_save_frame()
		var state: Dictionary = grid.bleve_state()
		if bool(state.get("burst")) and i > 4:
			_capture("helix_e2_bleve")
			print("HELIX_E2 bleve D=", state.get("fireball_diameter_m"), " t=", state.get("fireball_duration_s"), " hoop=", state.get("hoop_pa"), " strength=", state.get("strength_pa"))
			for _k in 18:
				grid.step()
				_draw(i)
				await process_frame
				_save_frame()
			return
	_capture("helix_e2_bleve")
	print("HELIX_E2 bleve missed ", grid.bleve_state())

func _capture(name: String) -> void:
	_draw(0)
	var img: Image = root.get_viewport().get_texture().get_image()
	var abs_docs := ProjectSettings.globalize_path("res://").path_join("../docs")
	DirAccess.make_dir_recursive_absolute(abs_docs)
	img.save_png(abs_docs.path_join(name + ".png"))
	img.save_png(OUT.path_join(name + ".png"))
	print("HELIX_E2 capture ", name, " ", img.get_width(), "x", img.get_height())

func _save_frame() -> void:
	var img: Image = root.get_viewport().get_texture().get_image()
	img.save_png(frames_dir.path_join("frame_%04d.png" % frame_i))
	frame_i += 1
