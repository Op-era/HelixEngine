extends SceneTree

func _init() -> void:
	var packed: PackedScene = load("res://main.tscn")
	var scene: Node = packed.instantiate()
	root.add_child(scene)
	var frames := 0
	while frames < 900:
		await process_frame
		frames += 1
		if scene.debris_bodies.size() >= 1 and float(scene.grid.tip_sag_m(14, 7, 2)) > 0.0 and float(scene.fire_minutes) > 80.0:
			break
	# Let the detached pieces fall before the capture.
	for _i in 90:
		await process_frame
	var img: Image = root.get_viewport().get_texture().get_image()
	var path := "/opt/cursor/artifacts/helix_fracture_collapse.png"
	DirAccess.make_dir_recursive_absolute("/opt/cursor/artifacts")
	var err := img.save_png(path)
	print("HELIX_SCREENSHOT path=", path, " err=", err, " size=", img.get_width(), "x", img.get_height(), " debris=", scene.debris_bodies.size())
	quit(0 if err == OK else 1)
