extends SceneTree

func _init() -> void:
	var grid = ClassDB.instantiate("HelixVoxelGrid")
	grid.configure(0.25, 20.0, 4)
	grid.set_gas_enabled(true)
	grid.set_combustion_enabled(true)
	for z in 6:
		for x in 6:
			grid.set_material(x, 0, z, "concrete")
	grid.start_leak(2, 1, 2, "propane", 0.01)
	for _i in 8:
		grid.step()
	var gas: Dictionary = grid.sample_gas(2, 1, 2)
	print("HELIX_E2_TEST propane=", gas.get("propane"), " vis=", grid.smoke_visibility_m(0.0001))
	if float(gas.get("propane")) <= 0.0:
		push_error("propane leak did not enter the gas cell")
		quit(1)
		return
	grid.apply_hose(Vector3(0.4, 0.6, 0.4), Vector3(1, 0, 0), 0.0238125, 344738.0, "straight", 0.05)
	var hose: Dictionary = grid.hose_state()
	print("HELIX_E2_TEST reaction_n=", hose.get("reaction_n"), " flow=", hose.get("flow_kg_s"))
	if float(hose.get("reaction_n")) < 250.0:
		push_error("hose reaction below published order")
		quit(1)
		return
	grid.place_propane_tank(4, 1, 4)
	var bleve: Dictionary = grid.bleve_state()
	print("HELIX_E2_TEST tank_p=", bleve.get("pressure_pa"), " hoop=", bleve.get("hoop_pa"))
	if float(bleve.get("pressure_pa")) < 500000.0:
		push_error("propane tank pressure is not in the Antoine range")
		quit(1)
		return
	print("HELIX_E2_TEST ok")
	quit(0)
