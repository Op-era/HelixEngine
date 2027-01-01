extends Node3D

const VOXEL := 0.05

var grid: HelixVoxelGrid
var mesh_instance: MultiMeshInstance3D
var debris_bodies: Array[RigidBody3D] = []
var fire_minutes := 0.0
var steel_heated := false
var reported_fall := false

func _ready() -> void:
	_build_world()
	_build_frame()
	_draw_static()
	print("HELIX_DEMO fracture start voxel_m=", VOXEL)

func _physics_process(delta: float) -> void:
	if grid == null:
		return
	# Accelerate standard-fire minutes so the post chars through in the demo.
	fire_minutes += delta * 40.0
	# Char the posts above the stub so the beam loses support and falls.
	# Char the post tops so the beam loses both supports and falls.
	for y in range(14, 16):
		grid.apply_standard_fire_at(2, y, 2, delta * 40.0)
		grid.apply_standard_fire_at(6, y, 2, delta * 40.0)
	if not steel_heated and fire_minutes > 8.0:
		_heat_steel(delta)
	grid.step_seconds(delta)
	var report: Dictionary = grid.step_fracture()
	if int(report.get("debris_count", 0)) > debris_bodies.size():
		_spawn_new_debris()
		_draw_static()
	if not reported_fall and debris_bodies.size() > 0:
		reported_fall = true
		print("HELIX_DEMO beam_fell debris=", debris_bodies.size(), " fire_min=", fire_minutes)
	if fire_minutes > 90.0 and not steel_heated:
		steel_heated = true
		print("HELIX_DEMO steel_heated")
	if fire_minutes > 85.0:
		print("HELIX_DEMO ok debris=", debris_bodies.size(), " fire_min=", fire_minutes, " steel_k=", grid.get_temperature(12, 7, 2), " steel_mid=", grid.get_material(12, 7, 2), " steel_sag_m=", grid.tip_sag_m(14, 7, 2), " plastic_strain=", grid.max_plastic_strain())
		set_physics_process(false)

func _build_world() -> void:
	var cam := Camera3D.new()
	cam.position = Vector3(0.95, 0.62, 1.55)
	add_child(cam)
	cam.look_at(Vector3(0.38, 0.24, 0.10))
	var light := DirectionalLight3D.new()
	light.rotation_degrees = Vector3(-50, 35, 0)
	add_child(light)
	var env := WorldEnvironment.new()
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.55, 0.72, 0.88)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.7, 0.7, 0.7)
	env.environment = environment
	add_child(env)
	var floor_body := StaticBody3D.new()
	var floor_shape := CollisionShape3D.new()
	var floor_box := BoxShape3D.new()
	floor_box.size = Vector3(4, 0.1, 4)
	floor_shape.shape = floor_box
	floor_body.position = Vector3(0.4, -0.05, 0.1)
	floor_body.add_child(floor_shape)
	add_child(floor_body)
	mesh_instance = MultiMeshInstance3D.new()
	add_child(mesh_instance)

func _build_frame() -> void:
	grid = HelixVoxelGrid.new()
	grid.configure(VOXEL, 20.0, 11)
	grid.set_fracture_enabled(false)
	grid.set_combustion_enabled(true)
	# Ground pad.
	for z in range(0, 6):
		for x in range(0, 12):
			grid.set_material(x, 0, z, "stone")
			grid.anchor_voxel(x, 0, z)
	# Wooden post-and-beam: two posts and a beam. The left post will char through.
	for y in range(1, 16):
		grid.set_material(2, y, 2, "softwood")
		grid.set_moisture(2, y, 2, 0.12)
		grid.set_material(6, y, 2, "softwood")
		grid.set_moisture(6, y, 2, 0.12)
	for x in range(2, 7):
		grid.set_material(x, 16, 2, "softwood")
		grid.set_moisture(x, 16, 2, 0.12)
	# Steel cantilever on a stone pier. Cold capacity holds the tip load;
	# at 873 K the Eurocode factor 0.47 drops capacity below that load.
	for y in range(1, 8):
		grid.set_material(9, y, 2, "stone")
		grid.anchor_voxel(9, 1, 2)
	for x in range(9, 15):
		grid.set_material(x, 7, 2, "steel")
	grid.anchor_voxel(9, 7, 2)
	grid.add_load(14, 7, 2, Vector3(0, -14000, 0))

func _heat_steel(delta: float) -> void:
	for x in range(9, 15):
		var t: float = grid.get_temperature(x, 7, 2)
		grid.set_temperature(x, 7, 2, minf(t + 400.0 * delta, 873.15))

func _spawn_new_debris() -> void:
	for i in range(debris_bodies.size(), grid.debris_count()):
		var state: Dictionary = grid.debris_state(i)
		if not bool(state.get("found", false)):
			continue
		var body := RigidBody3D.new()
		body.mass = float(state.get("mass_kg"))
		body.continuous_cd = bool(state.get("ccd", true))
		body.center_of_mass_mode = RigidBody3D.CENTER_OF_MASS_MODE_CUSTOM
		var com: Vector3 = state.get("com")
		body.center_of_mass = com
		var inertia: Vector3 = state.get("inertia")
		body.inertia = inertia
		var boxes: Array = state.get("boxes")
		for piece in boxes:
			var shape := CollisionShape3D.new()
			var box := BoxShape3D.new()
			var mn: Vector3 = piece.get("min")
			var mx: Vector3 = piece.get("max")
			box.size = mx - mn
			shape.shape = box
			shape.position = (mn + mx) * 0.5
			body.add_child(shape)
		var vis := MultiMeshInstance3D.new()
		var tint := Color(0.55, 0.58, 0.62) if float(state.get("mass_kg")) > 2.0 else Color(0.45, 0.28, 0.12)
		vis.multimesh = _voxel_multimesh(state, tint)
		var draw := StandardMaterial3D.new()
		draw.vertex_color_use_as_albedo = true
		vis.material_override = draw
		body.add_child(vis)
		body.linear_velocity = Vector3(0.0, -0.05, 0.25)
		add_child(body)
		body.global_position = Vector3.ZERO
		debris_bodies.append(body)
		print("HELIX_DEMO debris id=", state.get("id"), " mass_kg=", state.get("mass_kg"), " voxels=", state.get("voxel_count"), " ccd=", state.get("ccd"))

func _voxel_multimesh(state: Dictionary, color: Color) -> MultiMesh:
	var voxels: Array = state.get("voxels")
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	var box := BoxMesh.new()
	box.size = Vector3(VOXEL * 0.92, VOXEL * 0.92, VOXEL * 0.92)
	mm.mesh = box
	mm.instance_count = voxels.size()
	for i in voxels.size():
		var v: Vector3i = voxels[i]
		var xf := Transform3D.IDENTITY
		xf.origin = Vector3((v.x + 0.5) * VOXEL, (v.y + 0.5) * VOXEL, (v.z + 0.5) * VOXEL)
		mm.set_instance_transform(i, xf)
		mm.set_instance_color(i, color)
	return mm

func _color_for(material: String, burning: bool) -> Color:
	if burning:
		return Color(0.95, 0.35, 0.08)
	match material:
		"stone":
			return Color(0.45, 0.45, 0.48)
		"softwood":
			return Color(0.62, 0.42, 0.22)
		"steel":
			return Color(0.55, 0.58, 0.62)
		_:
			return Color(0.6, 0.6, 0.6)

func _draw_static() -> void:
	var bounds: Dictionary = grid.occupied_bounds()
	if bounds.is_empty():
		return
	var mn: Vector3i = bounds["min"]
	var mx: Vector3i = bounds["max"]
	var positions: Array[Transform3D] = []
	var colors: Array[Color] = []
	for z in range(mn.z, mx.z + 1):
		for y in range(mn.y, mx.y + 1):
			for x in range(mn.x, mx.x + 1):
				var mat: String = grid.get_material(x, y, z)
				if mat == "empty":
					continue
				var dna: Dictionary = grid.sample_dna(x, y, z)
				var xf := Transform3D.IDENTITY
				xf.origin = Vector3((x + 0.5) * VOXEL, (y + 0.5) * VOXEL, (z + 0.5) * VOXEL)
				positions.append(xf)
				colors.append(_color_for(mat, bool(dna.get("burning", false))))
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	var box := BoxMesh.new()
	box.size = Vector3(VOXEL * 0.92, VOXEL * 0.92, VOXEL * 0.92)
	mm.mesh = box
	mm.instance_count = positions.size()
	for i in positions.size():
		mm.set_instance_transform(i, positions[i])
		mm.set_instance_color(i, colors[i])
	mesh_instance.multimesh = mm
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mesh_instance.material_override = mat
