@tool
extends Control

signal bands_changed(mins: PackedFloat32Array, maxs: PackedFloat32Array)

var mins := PackedFloat32Array()
var maxs := PackedFloat32Array()
var behaviors := PackedStringArray()
var t_min := 250.0
var t_max := 1800.0
var _drag := -1

const COLORS := {
	"solid": Color(0.35, 0.55, 0.85),
	"softening": Color(0.85, 0.7, 0.25),
	"plastic": Color(0.8, 0.5, 0.2),
	"melting": Color(0.9, 0.35, 0.2),
	"liquid": Color(0.2, 0.55, 0.85),
	"boiling": Color(0.3, 0.75, 0.9),
	"pyrolysis": Color(0.45, 0.3, 0.2),
	"burning": Color(0.9, 0.25, 0.1),
	"ash": Color(0.5, 0.5, 0.5),
}


func set_bands(next_mins: PackedFloat32Array, next_maxs: PackedFloat32Array, next_behaviors: PackedStringArray) -> void:
	mins = next_mins
	maxs = next_maxs
	behaviors = next_behaviors
	queue_redraw()


func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.12, 0.13, 0.16))
	if mins.is_empty():
		return
	for i in mins.size():
		var x0 := _x_of(mins[i])
		var x1 := _x_of(maxs[i] if i < maxs.size() else mins[i])
		var behavior := behaviors[i] if i < behaviors.size() else "solid"
		var color: Color = COLORS.get(behavior, Color(0.4, 0.4, 0.45))
		draw_rect(Rect2(Vector2(x0, 8), Vector2(maxf(x1 - x0, 2.0), size.y - 16)), color)
		draw_string(ThemeDB.fallback_font, Vector2(x0 + 4, 22), behavior, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, Color.WHITE)
		draw_line(Vector2(x0, 0), Vector2(x0, size.y), Color.WHITE, 1.0)


func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		_drag = _handle_at(event.position.x)
	elif event is InputEventMouseButton and not event.pressed:
		_drag = -1
	elif event is InputEventMouseMotion and _drag >= 0:
		var t := _t_of(event.position.x)
		if _drag < mins.size():
			mins[_drag] = t
			if _drag > 0:
				maxs[_drag - 1] = t
		bands_changed.emit(mins, maxs)
		queue_redraw()


func _handle_at(x: float) -> int:
	for i in mins.size():
		if absf(_x_of(mins[i]) - x) <= 6.0:
			return i
	return -1


func _x_of(t: float) -> float:
	return clampf((t - t_min) / maxf(t_max - t_min, 1.0), 0.0, 1.0) * size.x


func _t_of(x: float) -> float:
	return t_min + clampf(x / maxf(size.x, 1.0), 0.0, 1.0) * (t_max - t_min)
