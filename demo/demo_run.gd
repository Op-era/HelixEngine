extends SceneTree

func _init() -> void:
	var packed: PackedScene = load("res://main.tscn")
	var scene: Node = packed.instantiate()
	root.add_child(scene)
	var frames := 0
	while frames < 480:
		await process_frame
		frames += 1
		var debris_now := 0
		if scene.get("debris_bodies") != null:
			debris_now = scene.debris_bodies.size()
		if debris_now >= 2 and float(scene.get("fire_minutes")) > 80.0:
			break
	var debris := 0
	if scene.get("debris_bodies") != null:
		debris = scene.debris_bodies.size()
	print("HELIX_DEMO_RUN frames=", frames, " debris=", debris, " fall=", scene.get("reported_fall"), " fire_min=", scene.get("fire_minutes"))
	if debris < 2:
		push_error("demo did not drop debris")
		quit(1)
		return
	print("HELIX_DEMO_RUN ok")
	quit(0)
