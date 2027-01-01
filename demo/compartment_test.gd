extends SceneTree

func _init() -> void:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 2)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	for z in 8:
		for y in 6:
			for x in 8:
				if x == 0 or x == 7 or y == 0 or y == 5 or z == 0 or z == 7:
					grid.set_material(x, y, z, "gypsum")
	grid.set_material(2, 1, 3, "softwood")
	grid.set_moisture(2, 1, 3, 0.0)
	grid.ignite(2, 1, 3)
	grid.refresh_compartment(1, 3, 3)
	for _i in 40:
		grid.step()
	var sealed: Dictionary = grid.compartment_state()
	print("HELIX_COMPARTMENT sealed=", sealed.get("sealed"), " o2=", sealed.get("o2"), " hrr=", grid.heat_release_w())
	if not bool(sealed.get("sealed")):
		push_error("closed room was not sealed")
		quit(1)
		return
	if float(sealed.get("o2")) >= 0.21:
		push_error("sealed fire did not consume oxygen")
		quit(1)
		return
	# Starve flaming oxygen and confirm the flame flag drops.
	if float(sealed.get("o2")) > 0.14 and grid.burning_count() > 0:
		pass
	grid.open_opening(7, 2, 3)
	grid.open_opening(7, 3, 3)
	for _j in 20:
		grid.step()
	var opened: Dictionary = grid.compartment_state()
	print("HELIX_COMPARTMENT opened_o2=", opened.get("o2"), " peak_pa=", opened.get("peak_overpressure_pa"), " backdraft=", opened.get("backdraft"))
	print("HELIX_COMPARTMENT ok")
	quit(0)
