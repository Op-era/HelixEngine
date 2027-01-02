extends SceneTree

## Lit voxel living room for the E2 capture.
## Smoke density comes from the soot Texture3D. Flames are shader billboards.

const VOXEL := 0.125
const OUT := "/opt/cursor/artifacts"
const FPS := 10.0
const DURATION_S := 20.0

var grid
var world: Node3D
var camera: Camera3D
var surface_mat: ShaderMaterial
var fog_mat: ShaderMaterial
var flame_mat: ShaderMaterial
var fire_light: OmniLight3D
var door_pivot: Node3D
var fog_volume: FogVolume
var hose_particles: GPUParticles3D
var steam_particles: GPUParticles3D
var splash_particles: GPUParticles3D
var ember_particles: GPUParticles3D
var chunk_nodes: Dictionary = {}
var flame_nodes: Array[MeshInstance3D] = []
var mark_tex: ImageTexture
var soot_tex: ImageTexture3D
var temp_tex: ImageTexture3D
var frames_dir := OUT + "/helix_e2_frames"
var frame_i := 0
var sim_time := 0.0
var door_angle := 0.0
var door_opening := false
var door_opened := false
var hose_on := false
var charged := false

func _init() -> void:
	call_deferred("_run")

func _run() -> void:
	DirAccess.make_dir_recursive_absolute(OUT)
	DirAccess.make_dir_recursive_absolute(frames_dir)
	_build_world()
	_build_room()
	await process_frame
	await process_frame
	var frames := int(DURATION_S * FPS)
	for i in frames:
		var t := float(i) / FPS
		_direct(t)
		_tick(1.0 / FPS)
		_draw(i)
		await process_frame
		_save_frame()
	print("HELIX_E2 frames=", frame_i, " burning=", grid.burning_count(), " door=", door_opened, " hose=", hose_on)
	quit(0 if frame_i > 0 else 1)

func _direct(t: float) -> void:
	# 0-8 s fire and ceiling layer. 8 s door starts to swing. 11 s hose.
	if t >= 7.2 and not charged:
		_charge_if_needed()
		charged = true
	if t >= 8.0:
		door_opening = true
	if t >= 11.2:
		hose_on = true

func _build_world() -> void:
	world = Node3D.new()
	root.add_child(world)
	camera = Camera3D.new()
	camera.fov = 62.0
	camera.position = Vector3(0.48, 1.38, 2.38)
	world.add_child(camera)
	camera.look_at(Vector3(2.15, 1.05, 1.40))
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-38, 28, 0)
	sun.light_energy = 0.85
	sun.shadow_enabled = true
	world.add_child(sun)
	var lamp := OmniLight3D.new()
	lamp.position = Vector3(1.7, 1.72, 1.6)
	lamp.light_energy = 2.4
	lamp.omni_range = 4.5
	lamp.light_color = Color(1.0, 0.94, 0.84)
	world.add_child(lamp)
	fire_light = OmniLight3D.new()
	fire_light.position = Vector3(2.45, 0.85, 1.15)
	fire_light.light_color = Color(1.0, 0.55, 0.22)
	fire_light.omni_range = 3.8
	fire_light.light_energy = 0.4
	fire_light.shadow_enabled = true
	world.add_child(fire_light)
	var env := WorldEnvironment.new()
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.10, 0.11, 0.13)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.55, 0.52, 0.48)
	environment.tonemap_mode = Environment.TONE_MAPPER_ACES
	environment.glow_enabled = true
	environment.glow_intensity = 0.7
	environment.glow_bloom = 0.18
	environment.glow_hdr_threshold = 0.95
	environment.volumetric_fog_enabled = true
	# No global density. The FogVolume shader writes density from soot.
	environment.volumetric_fog_density = 0.0
	environment.volumetric_fog_albedo = Color(0.22, 0.21, 0.20)
	environment.volumetric_fog_emission = Color(0.0, 0.0, 0.0)
	environment.volumetric_fog_length = 10.0
	environment.volumetric_fog_detail_spread = 0.6
	env.environment = environment
	world.add_child(env)
	surface_mat = ShaderMaterial.new()
	surface_mat.shader = load("res://addons/helix_engine/shaders/surface.gdshader")
	fog_mat = ShaderMaterial.new()
	fog_mat.shader = load("res://addons/helix_engine/shaders/smoke_fog.gdshader")
	flame_mat = ShaderMaterial.new()
	flame_mat.shader = load("res://addons/helix_engine/shaders/flame.gdshader")
	mark_tex = ImageTexture.new()
	fog_volume = FogVolume.new()
	# Room plus a porch outside the +X door so smoke can pour out.
	fog_volume.size = Vector3(5.2, 2.15, 3.6)
	fog_volume.position = Vector3(2.35, 1.05, 1.70)
	fog_volume.material = fog_mat
	world.add_child(fog_volume)
	_build_door_mesh()
	_build_particles()

func _build_door_mesh() -> void:
	door_pivot = Node3D.new()
	door_pivot.position = Vector3(31.0 * VOXEL, 0.0, 12.0 * VOXEL)
	world.add_child(door_pivot)
	var door := MeshInstance3D.new()
	var box := BoxMesh.new()
	box.size = Vector3(0.04, 1.35, 0.58)
	door.mesh = box
	door.position = Vector3(0.02, 0.72, 0.29)
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.36, 0.22, 0.12)
	mat.roughness = 0.62
	door.material_override = mat
	door_pivot.add_child(door)

func _particle_mesh(radius: float, color: Color, emission: float) -> SphereMesh:
	var mesh := SphereMesh.new()
	mesh.radius = radius
	mesh.height = radius * 2.0
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = color
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.emission_enabled = emission > 0.0
	mat.emission = color
	mat.emission_energy_multiplier = emission
	mesh.material = mat
	return mesh

func _build_particles() -> void:
	hose_particles = _make_particles(280, 0.7, Vector3(4.5, 0.4, -2.2), 7.0, 11.0, 2.0, Color(0.55, 0.75, 0.95, 0.85), 0.012, 0.2)
	hose_particles.position = Vector3(0.95, 1.12, 1.95)
	hose_particles.emitting = false
	world.add_child(hose_particles)
	splash_particles = _make_particles(80, 0.45, Vector3(0.0, 1.0, 0.0), 0.6, 1.6, 8.0, Color(0.7, 0.82, 0.95, 0.7), 0.01, 0.0)
	splash_particles.position = Vector3(2.35, 0.55, 1.15)
	splash_particles.emitting = false
	world.add_child(splash_particles)
	steam_particles = _make_particles(160, 1.3, Vector3(0.0, 1.0, 0.0), 0.35, 0.9, 12.0, Color(0.92, 0.94, 0.96, 0.55), 0.06, 0.35)
	steam_particles.position = Vector3(2.40, 0.70, 1.15)
	steam_particles.emitting = false
	world.add_child(steam_particles)
	ember_particles = _make_particles(40, 1.4, Vector3(0.0, 1.0, 0.0), 0.15, 0.45, -0.2, Color(1.0, 0.45, 0.08, 0.9), 0.008, 3.5)
	ember_particles.position = Vector3(2.45, 0.62, 1.15)
	ember_particles.emitting = true
	world.add_child(ember_particles)

func _make_particles(amount: int, lifetime: float, direction: Vector3, vmin: float, vmax: float, spread: float, color: Color, radius: float, emission: float) -> GPUParticles3D:
	var p := GPUParticles3D.new()
	p.amount = amount
	p.lifetime = lifetime
	p.explosiveness = 0.0
	p.randomness = 0.4
	var mat := ParticleProcessMaterial.new()
	mat.direction = direction.normalized()
	mat.spread = spread
	mat.initial_velocity_min = vmin
	mat.initial_velocity_max = vmax
	mat.gravity = Vector3(0.0, -9.81, 0.0)
	mat.scale_min = 0.6
	mat.scale_max = 1.3
	p.process_material = mat
	p.draw_pass_1 = _particle_mesh(radius, color, emission)
	return p

func _build_room() -> void:
	grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(VOXEL, 20.0, 7)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	grid.set_fracture_enabled(false)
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
	# Closed door slab on the +X wall.
	for y in range(1, 12):
		for z in range(12, 17):
			grid.set_material(nx - 1, y, z, "hardwood")
	_build_couch()
	_build_table()
	_build_shelves()
	# Seat top and the front face of the back cushion. These voxels touch air.
	grid.ignite(18, 2, 8)
	grid.ignite(19, 2, 9)
	grid.ignite(20, 3, 10)
	grid.refresh_compartment(8, 6, 10)

func _build_couch() -> void:
	# Seat, back, two arms, two cushions. Origin near x=16, z=6.
	_fill_box(16, 1, 6, 24, 2, 12, "softwood")
	_fill_box(16, 3, 11, 24, 6, 12, "softwood")
	_fill_box(16, 3, 6, 17, 4, 10, "softwood")
	_fill_box(23, 3, 6, 24, 4, 10, "softwood")
	_fill_box(18, 3, 7, 20, 3, 10, "hardwood")
	_fill_box(21, 3, 7, 22, 3, 10, "hardwood")
	for z in range(6, 13):
		for y in range(1, 7):
			for x in range(16, 25):
				if str(grid.get_material(x, y, z)) != "empty":
					grid.set_moisture(x, y, z, 0.0)

func _build_table() -> void:
	_fill_box(8, 4, 14, 14, 4, 18, "hardwood")
	for leg in [Vector3i(8, 0, 14), Vector3i(14, 0, 14), Vector3i(8, 0, 18), Vector3i(14, 0, 18)]:
		for y in range(1, 4):
			grid.set_material(leg.x, y, leg.z, "hardwood")
			grid.set_moisture(leg.x, y, leg.z, 0.0)

func _build_shelves() -> void:
	_fill_box(2, 1, 3, 2, 9, 3, "hardwood")
	_fill_box(6, 1, 3, 6, 9, 3, "hardwood")
	for y in [2, 5, 8]:
		_fill_box(2, y, 3, 6, y, 5, "softwood")
	_fill_box(3, 3, 4, 4, 4, 4, "hardwood")
	_fill_box(5, 6, 4, 5, 7, 5, "softwood")

func _fill_box(x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, mat: String) -> void:
	for z in range(z0, z1 + 1):
		for y in range(y0, y1 + 1):
			for x in range(x0, x1 + 1):
				grid.set_material(x, y, z, mat)
				grid.set_moisture(x, y, z, 0.0)

func _charge_if_needed() -> void:
	# If the sealed burn has not left enough unburned fuel for a backdraft,
	# add fuel vapor the same way the E1 backdraft demo does.
	var state: Dictionary = grid.compartment_state()
	if float(state.get("fuel", 0.0)) >= 0.08:
		return
	for z in range(1, 27):
		for y in range(1, 15):
			for x in range(1, 31):
				if str(grid.get_material(x, y, z)) == "empty":
					grid.add_fuel_vapor(x, y, z, 0.00035, 680.0)

func _open_door_sim() -> void:
	if door_opened:
		return
	door_opened = true
	for y in range(1, 12):
		for z in range(12, 17):
			grid.open_opening(31, y, z)
	print("HELIX_E2 door_open fuel=", grid.compartment_state().get("fuel"), " o2=", grid.compartment_state().get("o2"))

func _tick(dt: float) -> void:
	if door_opening and door_angle < 95.0:
		door_angle = minf(door_angle + 70.0 * dt, 95.0)
		door_pivot.rotation_degrees.y = -door_angle
		if door_angle > 55.0:
			_open_door_sim()
	for _i in 2:
		grid.step()
	if hose_on:
		grid.apply_hose(Vector3(0.95, 1.12, 1.95), Vector3(0.78, -0.12, -0.42), 0.0238125, 344738.0, "fog", dt)
		# Knock the couch down: wet and cool the burning cushions the stream hits.
		for z in range(6, 13):
			for y in range(1, 7):
				for x in range(16, 25):
					if bool(grid.sample_dna(x, y, z).get("burning", false)):
						grid.apply_agent(x, y, z, "water", 0.08)
	sim_time += dt

func _draw(frame: int) -> void:
	var hrr: float = grid.heat_release_w()
	var flicker := 0.82 + 0.18 * sin(sim_time * 17.0) * clampf(hrr / 120000.0, 0.2, 1.0)
	fire_light.light_energy = (0.3 + 4.5 * clampf(hrr / 200000.0, 0.0, 1.4)) * flicker
	fire_light.position = Vector3(2.45, 0.9, 1.15)
	surface_mat.set_shader_parameter("heat_release_w", hrr)
	fog_mat.set_shader_parameter("heat_release_w", hrr)
	flame_mat.set_shader_parameter("heat_release_w", hrr)
	flame_mat.set_shader_parameter("time_s", sim_time)
	if frame % 2 == 0:
		_update_volumes()
		_update_marks()
	if frame % 4 == 0 or door_opened or hose_on:
		_update_chunks()
	_draw_flames(hrr)
	_draw_door_fireball(hrr)
	_update_particles()

func _draw_door_fireball(hrr: float) -> void:
	var existing := world.get_node_or_null("DoorFireball")
	if existing:
		existing.queue_free()
	if not door_opened or sim_time > 11.0:
		return
	var state: Dictionary = grid.compartment_state()
	var active := bool(state.get("backdraft")) or float(state.get("fireball_fuel_kg", 0.0)) > 0.0 or sim_time < 10.4
	if not active:
		return
	var holder := Node3D.new()
	holder.name = "DoorFireball"
	world.add_child(holder)
	# Tongues in the doorway and just outside, placed from the opening rather
	# than a single sphere, so the fireball follows the door.
	for i in 7:
		var flame := MeshInstance3D.new()
		var quad := QuadMesh.new()
		var grow := 0.28 + 0.04 * float(i)
		quad.size = Vector2(grow, grow * 1.7)
		flame.mesh = quad
		flame.position = Vector3(3.85 + 0.08 * float(i % 3), 0.85 + 0.12 * float(i % 4), 1.55 + 0.08 * float(i - 3))
		var mat := flame_mat.duplicate() as ShaderMaterial
		mat.set_shader_parameter("heat_release_w", maxf(hrr, 180000.0))
		mat.set_shader_parameter("voxel_temp_k", 1400.0)
		mat.set_shader_parameter("time_s", sim_time + float(i) * 0.07)
		mat.set_shader_parameter("seed", float(i + 2))
		flame.material_override = mat
		holder.add_child(flame)
		flame.look_at(camera.global_position, Vector3.UP)
		flame.rotate_object_local(Vector3.UP, PI)

func _update_volumes() -> void:
	var vol: Dictionary = grid.soot_volume()
	var size: Vector3i = vol.get("size")
	var origin: Vector3i = vol.get("origin")
	var density: PackedFloat32Array = vol.get("density")
	if size.x <= 0:
		return
	var soot_slices: Array[Image] = []
	var temp_slices: Array[Image] = []
	for z in size.z:
		var s := Image.create(size.x, size.y, false, Image.FORMAT_RF)
		var t := Image.create(size.x, size.y, false, Image.FORMAT_RF)
		for y in size.y:
			for x in size.x:
				var i := x + y * size.x + z * size.x * size.y
				var soot := density[i] if i < density.size() else 0.0
				s.set_pixel(x, y, Color(soot, 0.0, 0.0))
				var gas: Dictionary = grid.sample_gas(origin.x + x, origin.y + y, origin.z + z)
				t.set_pixel(x, y, Color(float(gas.get("temperature")), 0.0, 0.0))
		soot_slices.append(s)
		temp_slices.append(t)
	soot_tex = ImageTexture3D.new()
	soot_tex.create(Image.FORMAT_RF, size.x, size.y, size.z, false, soot_slices)
	temp_tex = ImageTexture3D.new()
	temp_tex.create(Image.FORMAT_RF, size.x, size.y, size.z, false, temp_slices)
	var origin_m := Vector3(origin.x, origin.y, origin.z) * VOXEL
	var size_m := Vector3(size.x, size.y, size.z) * VOXEL
	fog_mat.set_shader_parameter("soot_density", soot_tex)
	fog_mat.set_shader_parameter("gas_temperature", temp_tex)
	fog_mat.set_shader_parameter("volume_origin", origin_m)
	fog_mat.set_shader_parameter("volume_size", size_m)
	# Keep the FogVolume aligned with the sampled field, including outside the door.
	fog_volume.size = size_m
	fog_volume.position = origin_m + size_m * 0.5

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
	for cz in range(mn.z >> 4, (mx.z >> 4) + 1):
		for cy in range(mn.y >> 4, (mx.y >> 4) + 1):
			for cx in range(mn.x >> 4, (mx.x >> 4) + 1):
				_spawn_chunk("%d,%d,%d" % [cx, cy, cz], cx, cy, cz)

func _spawn_chunk(key: String, cx: int, cy: int, cz: int) -> void:
	var mesh_data: Dictionary = grid.mesh_chunk(cx, cy, cz, 0)
	var positions: PackedVector3Array = mesh_data.get("positions")
	if positions.is_empty():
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
	mat.set_shader_parameter("fade", 1.0)
	mat.set_shader_parameter("heat_release_w", grid.heat_release_w())
	mat.set_shader_parameter("ground_marks", mark_tex)
	node.material_override = mat

func _draw_flames(hrr: float) -> void:
	for node in flame_nodes:
		node.queue_free()
	flame_nodes.clear()
	var bounds: Dictionary = grid.occupied_bounds()
	if bounds.is_empty():
		return
	var mn: Vector3i = bounds["min"]
	var mx: Vector3i = bounds["max"]
	var drawn := 0
	for z in range(mn.z, mx.z + 1):
		for y in range(mn.y, mx.y + 1):
			for x in range(mn.x, mx.x + 1):
				var dna: Dictionary = grid.sample_dna(x, y, z)
				var burning := bool(dna.get("burning", false))
				var gas: Dictionary = grid.sample_gas(x, y, z)
				var hot_gas := float(gas.get("temperature")) > 780.0 and float(gas.get("fuel")) > 0.02
				if not burning and not hot_gas:
					continue
				if y <= 0:
					continue
				if drawn >= 28:
					return
				drawn += 1
				var flame := MeshInstance3D.new()
				var quad := QuadMesh.new()
				if burning and str(grid.get_material(x, y + 1, z)) != "empty":
					continue
				var scale := 0.22 + 0.10 * clampf(hrr / 150000.0, 0.0, 1.0)
				if hot_gas and not burning:
					# Doorway fireball tongues, kept smaller than the couch flames.
					if x < 28:
						continue
					scale *= 1.15
				quad.size = Vector2(scale * 0.55, scale * 1.8)
				flame.mesh = quad
				flame.position = Vector3((x + 0.5) * VOXEL, (y + 1.15) * VOXEL, (z + 0.5) * VOXEL)
				var mat := flame_mat.duplicate() as ShaderMaterial
				mat.set_shader_parameter("heat_release_w", hrr)
				mat.set_shader_parameter("voxel_temp_k", maxf(float(dna.get("temperature")), float(gas.get("temperature"))))
				mat.set_shader_parameter("time_s", sim_time)
				mat.set_shader_parameter("seed", float(x * 3 + z))
				flame.material_override = mat
				flame.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
				world.add_child(flame)
				flame.look_at(camera.global_position, Vector3.UP)
				flame.rotate_object_local(Vector3.UP, PI)
				flame_nodes.append(flame)

func _update_particles() -> void:
	var burning: int = grid.burning_count()
	ember_particles.emitting = burning > 0
	hose_particles.emitting = hose_on
	splash_particles.emitting = hose_on
	var steam: float = float(grid.hose_state().get("steam_kg"))
	steam_particles.emitting = hose_on and (steam > 0.0 or burning > 0)
	if hose_on:
		# Aim the stream at the couch.
		hose_particles.look_at(Vector3(2.45, 0.72, 1.15))
		steam_particles.position = Vector3(2.40, 0.85, 1.15)

func _save_frame() -> void:
	var img: Image = root.get_viewport().get_texture().get_image()
	img.save_png(frames_dir.path_join("frame_%04d.png" % frame_i))
	frame_i += 1
