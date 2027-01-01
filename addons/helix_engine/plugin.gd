@tool
extends EditorPlugin

const MaterialDock := preload("res://addons/helix_engine/editor/material_dock.gd")
const MaterialInspector := preload("res://addons/helix_engine/editor/material_inspector.gd")

var _dock: Control
var _inspector: EditorInspectorPlugin


func _enter_tree() -> void:
	_dock = MaterialDock.new()
	_dock.name = "Helix Materials"
	add_control_to_dock(DOCK_SLOT_RIGHT_UL, _dock)
	_inspector = MaterialInspector.new()
	add_inspector_plugin(_inspector)


func _exit_tree() -> void:
	if _inspector:
		remove_inspector_plugin(_inspector)
		_inspector = null
	if _dock:
		remove_control_from_docks(_dock)
		_dock.queue_free()
		_dock = null
