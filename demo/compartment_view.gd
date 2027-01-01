extends SceneTree

const VOXEL := 0.25
const OUT := "/opt/cursor/artifacts"

var grid
var world: Node3D
var mesh_instance: MultiMeshInstance3D
var frames_dir := OUT + "/helix_fire_frames"
var frame_i := 0

func _init() -> void:
	call_deferred("_run")

func _run() -> void:
	DirAccess.make_dir_recursive_absolute(OUT)
	DirAccess.make_dir_recursive_absolute(frames_dir)
	_build_world()
	await process_frame
	await process_frame
	await _run_backdraft()
	await _run_flashover()
	print("HELIX_FIRE_VIEW frames=", frame_i)
	quit(0 if frame_i > 0 else 1)

func _build_world() -> void:
	world = Node3D.new()
	root.add_child(world)
	var cam := Camera3D.new()
	cam.position = Vector3(3.1, 1.8, 2.8)
	world.add_child(cam)
	cam.look_at(Vector3(1.15, 0.55, 0.95))
	var light := DirectionalLight3D.new()
	light.rotation_degrees = Vector3(-40, 30, 0)
	light.light_energy = 1.2
	world.add_child(light)
	var env := WorldEnvironment.new()
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.12, 0.13, 0.16)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.45, 0.42, 0.4)
	env.environment = environment
	world.add_child(env)
	mesh_instance = MultiMeshInstance3D.new()
	world.add_child(mesh_instance)

func _make_room(door_open: bool):
	var g = ClassDB.instantiate("HelixVoxelGrid")
	g.configure(VOXEL, 20.0, 4)
	g.set_gas_enabled(true)
	g.set_combustion_enabled(true)
	for z in 8:
		for y in 6:
			for x in 8:
				if x == 0 or x == 7 or y == 0 or y == 5 or z == 0 or z == 7:
					var mat := "gypsum"
					if x == 0 and y >= 2 and y <= 3 and z >= 3 and z <= 4:
						mat = "glass"
					g.set_material(x, y, z, mat)
	if door_open:
		for y in range(1, 5):
			for z in range(3, 5):
				g.clear_voxel(7, y, z)
	for x in range(2, 4):
		for z in range(2, 4):
			g.set_material(x, 1, z, "softwood")
			g.set_moisture(x, 1, z, 0.0)
	for x in range(4, 6):
		g.set_material(x, 1, 5, "hardwood")
		g.set_moisture(x, 1, 5, 0.0)
	g.ignite(2, 1, 2)
	g.refresh_compartment(1, 3, 3)
	return g

func _run_backdraft() -> void:
	grid = _make_room(false)
	for i in 50:
		grid.step()
		_draw()
		await process_frame
		if i == 36:
			_capture("helix_backdraft_smolder")
		if i == 40:
			grid.open_opening(7, 2, 3)
			grid.open_opening(7, 3, 3)
			grid.open_opening(7, 2, 4)
			grid.open_opening(7, 3, 4)
			_draw()
			await process_frame
			_capture("helix_backdraft_door_open")
		if i == 44:
			_capture("helix_backdraft_fireball")
		_save_frame()

func _run_flashover() -> void:
	grid = _make_room(true)
	for i in 70:
		grid.step()
		_draw()
		await process_frame
		if i == 20 or i == 45 or i == 69:
			_capture("helix_flashover_%02d" % i)
		_save_frame()

func _draw() -> void:
	var cells: Array = []
	for z in 8:
		for y in 6:
			for x in 8:
				var mat := str(grid.get_material(x, y, z))
				# Cut away the roof and the two camera-facing walls so the
				# smolder, the open door, and the fireball are visible.
				if mat != "empty" and (y == 5 or x == 7 or z == 7):
					continue
				var gas: Dictionary = grid.sample_gas(x, y, z)
				var temp := float(gas.get("temperature"))
				var fuel := float(gas.get("fuel"))
				var solid_t := float(grid.get_temperature(x, y, z))
				var burning := mat != "empty" and solid_t > 480.0
				if mat == "empty":
					if temp < 360.0 and fuel < 0.04:
						continue
					cells.append([x, y, z, temp, fuel, temp > 520.0 or fuel > 0.06, true])
				else:
					cells.append([x, y, z, solid_t, 0.0, burning, false])
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.mesh = BoxMesh.new()
	(mm.mesh as BoxMesh).size = Vector3(VOXEL * 0.92, VOXEL * 0.92, VOXEL * 0.92)
	var draw_mat := StandardMaterial3D.new()
	draw_mat.vertex_color_use_as_albedo = true
	draw_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mm.mesh.material = draw_mat
	mm.instance_count = cells.size()
	for i in cells.size():
		var c = cells[i]
		var xf := Transform3D(Basis(), Vector3(c[0] * VOXEL, c[1] * VOXEL, c[2] * VOXEL))
		mm.set_instance_transform(i, xf)
		var color := Color(0.72, 0.7, 0.66)
		if c[6]:
			var heat := clampf((float(c[3]) - 320.0) / 500.0, 0.0, 1.0)
			if c[5]:
				color = Color(1.0, 0.55 + 0.35 * heat, 0.08)
			else:
				color = Color(0.25 + 0.4 * heat, 0.08, 0.05)
		elif c[5]:
			color = Color(1.0, 0.72, 0.12)
		elif str(grid.get_material(c[0], c[1], c[2])) == "glass":
			color = Color(0.55, 0.75, 0.85)
		elif float(c[3]) > 340.0:
			color = Color(0.55, 0.28, 0.16)
		mm.set_instance_color(i, color)
	mesh_instance.multimesh = mm

func _capture(name: String) -> void:
	_draw()
	# Give the renderer a frame to draw the updated multimesh.
	var img: Image = root.get_viewport().get_texture().get_image()
	var path := "res://../docs/%s.png" % name
	var abs_docs := ProjectSettings.globalize_path("res://").path_join("../docs")
	DirAccess.make_dir_recursive_absolute(abs_docs)
	var err := img.save_png(abs_docs.path_join(name + ".png"))
	img.save_png(OUT.path_join(name + ".png"))
	print("HELIX_FIRE_VIEW capture ", name, " err=", err, " size=", img.get_width(), "x", img.get_height())

func _save_frame() -> void:
	var img: Image = root.get_viewport().get_texture().get_image()
	img.save_png(frames_dir.path_join("frame_%04d.png" % frame_i))
	frame_i += 1
