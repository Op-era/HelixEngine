extends SceneTree

func _init() -> void:
	var win := Window.new()
	win.title = "Helix Material DNA"
	win.size = Vector2i(760, 980)
	root.add_child(win)
	var dock = load("res://addons/helix_engine/editor/material_dock.gd").new()
	dock.set_anchors_preset(Control.PRESET_FULL_RECT)
	win.add_child(dock)
	await process_frame
	await process_frame
	dock._run_benches()
	await process_frame
	await process_frame
	var img: Image = win.get_texture().get_image()
	DirAccess.make_dir_recursive_absolute("/opt/cursor/artifacts")
	var path := "/opt/cursor/artifacts/helix_material_dock.png"
	var err := img.save_png(path)
	var docs := "res://../docs"
	DirAccess.make_dir_recursive_absolute("/agent/repos/HelixEngine/docs")
	img.save_png("/agent/repos/HelixEngine/docs/helix_material_dock.png")
	print("HELIX_DOCK_SCREENSHOT path=", path, " err=", err, " size=", img.get_width(), "x", img.get_height())
	print("HELIX_DOCK_STATUS ", dock._status.text.replace("\n", " | "))
	quit(0 if err == OK else 1)
