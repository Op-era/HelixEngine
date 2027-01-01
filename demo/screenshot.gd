extends SceneTree

func _init() -> void:
	var packed: PackedScene = load("res://main.tscn")
	var scene: Node = packed.instantiate()
	root.add_child(scene)
	await process_frame
	await process_frame
	await process_frame
	var img: Image = root.get_viewport().get_texture().get_image()
	var path := "/opt/cursor/artifacts/helix_plants_two_conditions.png"
	DirAccess.make_dir_recursive_absolute("/opt/cursor/artifacts")
	var err := img.save_png(path)
	print("HELIX_SCREENSHOT path=", path, " err=", err, " size=", img.get_width(), "x", img.get_height())
	quit(0 if err == OK else 1)
