shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_never, blend_mix;

uniform sampler3D soot_density;
uniform sampler3D gas_temperature;
uniform vec3 volume_origin = vec3(0.0);
uniform vec3 volume_size = vec3(1.0);
uniform float extinction_m2_kg = 8700.0;
uniform float heat_release_w = 0.0;
uniform int steps = 24;

varying vec3 v_world;

void vertex() {
	v_world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 ray_origin = CAMERA_POSITION_WORLD;
	vec3 ray_dir = normalize(v_world - ray_origin);
	vec3 inv = 1.0 / ray_dir;
	vec3 t0 = (volume_origin - ray_origin) * inv;
	vec3 t1 = (volume_origin + volume_size - ray_origin) * inv;
	vec3 tmin = min(t0, t1);
	vec3 tmax = max(t0, t1);
	float enter = max(max(tmin.x, tmin.y), tmin.z);
	float exit = min(min(tmax.x, tmax.y), tmax.z);
	enter = max(enter, 0.0);
	if (exit <= enter) {
		discard;
	}
	float dt = (exit - enter) / float(steps);
	vec3 color = vec3(0.0);
	float transmit = 1.0;
	for (int i = 0; i < steps; i++) {
		float t = enter + (float(i) + 0.5) * dt;
		vec3 p = ray_origin + ray_dir * t;
		vec3 uvw = (p - volume_origin) / max(volume_size, vec3(0.001));
		float soot = texture(soot_density, uvw).r;
		float kelvin = texture(gas_temperature, uvw).r;
		float k = extinction_m2_kg * max(soot, 0.0);
		float absorb = 1.0 - exp(-k * dt);
		vec3 scatter = vec3(0.16, 0.15, 0.14);
		if (kelvin > 750.0) {
			float flicker = 0.85 + 0.15 * clamp(heat_release_w / 200000.0, 0.0, 1.0);
			scatter += vec3(1.0, 0.45, 0.12) * flicker * clamp((kelvin - 750.0) / 600.0, 0.0, 3.0);
		}
		color += transmit * absorb * scatter;
		transmit *= 1.0 - absorb;
		if (transmit < 0.02) {
			break;
		}
	}
	ALBEDO = color;
	ALPHA = 1.0 - transmit;
}
