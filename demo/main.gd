extends Node

func _ready() -> void:
	var grid := HelixVoxelGrid.new()
	grid.configure(0.25, 20.0, 7)
	grid.set_material(0, 0, 0, "softwood")
	grid.generate_dna(0, 0, 0)
	grid.set_temperature(0, 0, 0, 320.0)
	grid.step()
	var dna: Dictionary = grid.sample_dna(0, 0, 0)
	print("HELIX_DEMO loaded material=", dna.get("material"), " region=", dna.get("region_name"), " temperature=", grid.get_temperature(0, 0, 0), " time=", grid.get_time())
