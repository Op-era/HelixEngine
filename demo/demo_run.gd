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
		var sag_now := 0.0
		if scene.get("grid") != null:
			sag_now = float(scene.grid.tip_sag_m(14, 7, 2))
		if debris_now >= 1 and sag_now > 0.0 and float(scene.get("fire_minutes")) > 80.0:
			break
	var debris := 0
	if scene.get("debris_bodies") != null:
		debris = scene.debris_bodies.size()
	var sag := 0.0
	if scene.get("grid") != null:
		sag = float(scene.grid.tip_sag_m(14, 7, 2))
	print("HELIX_DEMO_RUN frames=", frames, " debris=", debris, " fall=", scene.get("reported_fall"), " fire_min=", scene.get("fire_minutes"), " steel_sag_m=", sag)
	if debris < 1 or not bool(scene.get("reported_fall")):
		push_error("demo did not drop the wooden beam")
		quit(1)
		return
	if sag <= 0.0:
		push_error("heated steel did not keep a permanent sag")
		quit(1)
		return
	print("HELIX_DEMO_RUN ok")
	quit(0)
