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
	cam.position = Vector3(3.4, 1.7, 2.6)
	world.add_child(cam)
	cam.look_at(Vector3(1.6, 0.55, 0.95))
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
					g.set_material(x, y, z, "gypsum")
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
	for i in 40:
		grid.step()
		_draw()
		await process_frame
		if i == 36:
			_capture("helix_backdraft_smolder")
		_save_frame()
	# The sealed smolder has not yet filled the room with unburned fuel.
	# Charge the gas the same way as the backdraft test, then open the door.
	_charge_fuel_rich()
	for y in range(1, 5):
		for z in range(3, 5):
			grid.open_opening(7, y, z)
	_draw()
	await process_frame
	_capture("helix_backdraft_door_open")
	var captured_ball := false
	for i in 30:
		grid.step()
		_draw()
		await process_frame
		var state: Dictionary = grid.compartment_state()
		if not captured_ball and float(state.get("fireball_fuel_kg", 0.0)) > 0.0:
			_capture("helix_backdraft_fireball")
			print("HELIX_FIRE_VIEW backdraft peak_pa=", state.get("peak_overpressure_pa"), " delay_s=", state.get("ignition_delay_s"), " fireball_kg=", state.get("fireball_fuel_kg"), " reach_m=", state.get("fireball_reach_m"))
			captured_ball = true
		_save_frame()
	if not captured_ball:
		_capture("helix_backdraft_fireball")
		var state: Dictionary = grid.compartment_state()
		print("HELIX_FIRE_VIEW backdraft peak_pa=", state.get("peak_overpressure_pa"), " delay_s=", state.get("ignition_delay_s"), " fireball_kg=", state.get("fireball_fuel_kg"), " reach_m=", state.get("fireball_reach_m"))

func _charge_fuel_rich() -> void:
	grid.refresh_compartment(1, 3, 3)
	for z in range(1, 7):
		for y in range(1, 5):
			for x in range(1, 7):
				var gas: Dictionary = grid.sample_gas(x, y, z)
				var o2 := float(gas.get("o2"))
				# sample_gas reports volume fraction, not mass. Add fuel vapor
				# and leave the oxygen-starved room fuel-rich.
				if o2 >= 0.0 and str(grid.get_material(x, y, z)) == "empty":
					grid.add_fuel_vapor(x, y, z, 0.0035, 700.0)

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
	var fire: Dictionary = grid.compartment_state()
	var fireball := float(fire.get("fireball_fuel_kg", 0.0)) > 0.0
	for z in 8:
		for y in 6:
			for x in 11:
				var mat := str(grid.get_material(x, y, z)) if x < 8 else "empty"
				# Cut away the roof and the two camera-facing walls so the
				# smolder, the open door, and the fireball are visible.
				if x >= 8:
					if not fireball or y < 1 or y > 4 or z < 2 or z > 5:
						continue
					cells.append([x, y, z, 1100.0, 0.2, true, true])
					continue
				elif mat != "empty" and (y == 5 or x == 7 or z == 7):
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
