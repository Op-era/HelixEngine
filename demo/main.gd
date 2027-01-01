extends Node3D

const VOXEL := 0.25

var grid: HelixVoxelGrid
var mesh_instance: MultiMeshInstance3D

func _ready() -> void:
	_build_world()
	_grow_demo()
	_draw_voxels()
	_print_report()

func _build_world() -> void:
	var cam := Camera3D.new()
	cam.position = Vector3(3.1, 2.6, 6.4)
	add_child(cam)
	cam.look_at(Vector3(3.1, 0.7, 1.0))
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
	mesh_instance = MultiMeshInstance3D.new()
	add_child(mesh_instance)

func _fill_plot(x0: int, x1: int, moisture: float, hardness: float) -> void:
	for z in range(0, 9):
		for x in range(x0, x1 + 1):
			for y in range(0, 6):
				grid.set_soil(x, y, z, moisture, hardness, 297.15)

func _plant_row(xs: Array, species: Array) -> void:
	for i in species.size():
		var genome := HelixPlantGenome.new()
		genome.from_species(species[i])
		grid.plant_seed(int(xs[i]), 5, 4, genome)

func _grow_demo() -> void:
	grid = HelixVoxelGrid.new()
	grid.configure(VOXEL, 20.0, 11)
	# Left: soft moist soil. Right: hard dry soil.
	_fill_plot(0, 10, 0.18, 0.22)
	_fill_plot(14, 24, 0.10, 0.90)
	grid.set_weather("calm")
	grid.set_weather_temperature(297.15)
	_plant_row([2, 5, 8], ["cotton", "douglas_fir", "switchgrass"])
	_plant_row([16, 19, 22], ["cotton", "douglas_fir", "switchgrass"])
	# One cotton season plus early fir growth, so both plots still carry a canopy.
	grid.step_growth_days(140.0)

func _color_for(material: String, x: int) -> Color:
	match material:
		"soil":
			return Color(0.36, 0.24, 0.14) if x < 12 else Color(0.55, 0.46, 0.32)
		"green_wood":
			return Color(0.45, 0.28, 0.12)
		"leaf":
			return Color(0.18, 0.55, 0.16)
		"root":
			return Color(0.55, 0.38, 0.18)
		"fruit":
			return Color(0.92, 0.92, 0.86)
		_:
			return Color(0.6, 0.6, 0.6)

func _draw_voxels() -> void:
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
				# Hide buried soil so plants read clearly; keep the surface.
				if mat == "soil" and y < 5:
					continue
				var xf := Transform3D.IDENTITY
				xf.origin = Vector3((x + 0.5) * VOXEL, (y + 0.5) * VOXEL, (z + 0.5) * VOXEL)
				positions.append(xf)
				colors.append(_color_for(mat, x))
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

func _print_report() -> void:
	print("HELIX_DEMO plants=", grid.plant_count())
	for i in range(1, grid.plant_count() + 1):
		var s: Dictionary = grid.plant_state(i)
		print(
			"HELIX_DEMO id=", s.get("id"),
			" species=", s.get("species"),
			" stage=", s.get("stage"),
			" height_m=", s.get("height_m"),
			" root_depth_m=", s.get("root_depth_m"),
			" failure=", s.get("failure")
		)
	print("HELIX_DEMO ok")
