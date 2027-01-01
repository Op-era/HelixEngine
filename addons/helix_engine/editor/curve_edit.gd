@tool
extends Control

signal curve_changed

var curve := Curve.new()
var y_max := 1.2


func _ready() -> void:
	if curve.point_count == 0:
		curve.add_point(Vector2(0.0, 1.0))
		curve.add_point(Vector2(1.0, 1.0))
	custom_minimum_size = Vector2(240, 90)


func set_from_bands(mins: PackedFloat32Array, values: PackedFloat32Array, _t0: float, _t1: float) -> void:
	curve = Curve.new()
	curve.min_value = 0.0
	curve.max_value = y_max
	if mins.is_empty():
		curve.add_point(Vector2(0.0, 1.0))
		curve.add_point(Vector2(1.0, 1.0))
	else:
		for i in mins.size():
			var x := clampf(mins[i] / 2047.0, 0.0, 1.0)
			var y := values[i] if i < values.size() else 1.0
			curve.add_point(Vector2(x, y))
	queue_redraw()


func sample_kelvin(t0: float, t1: float) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	out.resize(2048)
	for i in 2048:
		var x := clampf((float(i) - t0) / maxf(t1 - t0, 1.0), 0.0, 1.0)
		out[i] = curve.sample(x)
	return out


func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.1, 0.11, 0.13))
	var prev := Vector2.ZERO
	for i in 64:
		var x := float(i) / 63.0
		var y := curve.sample(x)
		var p := Vector2(x * size.x, size.y - (y / y_max) * size.y)
		if i > 0:
			draw_line(prev, p, Color(0.4, 0.85, 0.55), 2.0)
		prev = p
	for i in curve.point_count:
		var pt := curve.get_point_position(i)
		var p := Vector2(pt.x * size.x, size.y - (pt.y / y_max) * size.y)
		draw_circle(p, 4.0, Color.WHITE)


func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		var x := clampf(event.position.x / maxf(size.x, 1.0), 0.0, 1.0)
		var y := clampf((size.y - event.position.y) / maxf(size.y, 1.0) * y_max, 0.0, y_max)
		var nearest := -1
		var best := 0.04
		for i in curve.point_count:
			var d := absf(curve.get_point_position(i).x - x)
			if d < best:
				best = d
				nearest = i
		if nearest >= 0:
			curve.set_point_value(nearest, y)
		else:
			curve.add_point(Vector2(x, y))
		curve_changed.emit()
		queue_redraw()
