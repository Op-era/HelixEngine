shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_never, blend_add;

uniform float heat_release_w = 80000.0;
uniform float voxel_temp_k = 1100.0;
uniform float time_s = 0.0;
uniform float seed = 1.0;

varying vec2 v_uv;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	float a = hash(i);
	float b = hash(i + vec2(1.0, 0.0));
	float c = hash(i + vec2(0.0, 1.0));
	float d = hash(i + vec2(1.0, 1.0));
	vec2 u = f * f * (3.0 - 2.0 * f);
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

vec3 blackbody(float kelvin) {
	float t = clamp(kelvin, 900.0, 1800.0) / 100.0;
	vec3 c;
	c.r = 1.0;
	c.g = clamp(0.39008157876 * log(t) - 0.63184144378, 0.0, 1.0);
	c.b = clamp(0.54320678911 * log(max(t - 10.0, 1.0)) - 1.19625408914, 0.0, 1.0);
	return c;
}

void vertex() {
	v_uv = UV;
	// Rise and sway with heat release. The billboard stays camera-facing.
	float hrr = clamp(heat_release_w / 180000.0, 0.15, 1.6);
	float sway = sin(time_s * 9.0 + seed * 6.0) * 0.04 * hrr;
	VERTEX.x += sway * UV.y;
	VERTEX.y += 0.08 * hrr * UV.y;
}

void fragment() {
	vec2 uv = v_uv;
	float rise = time_s * (1.4 + 0.8 * clamp(heat_release_w / 200000.0, 0.0, 1.0));
	vec2 p = vec2(uv.x * 3.0 + seed, uv.y * 2.2 - rise);
	float n = noise(p) * 0.65 + noise(p * 2.3 + 4.0) * 0.35;
	float width = mix(0.38, 0.06, uv.y);
	float body = smoothstep(width, width * 0.25, abs(uv.x - 0.5 + (n - 0.5) * 0.35));
	float tip = smoothstep(1.0, 0.15, uv.y);
	float flame = body * tip * smoothstep(0.0, 0.12, uv.y);
	flame *= 0.55 + 0.45 * n;
	if (flame < 0.04) {
		discard;
	}
	float kelvin = mix(950.0, voxel_temp_k, flame);
	float energy = flame * (2.4 + 3.2 * clamp(heat_release_w / 150000.0, 0.0, 1.5));
	ALBEDO = blackbody(kelvin) * energy;
	EMISSION = blackbody(kelvin) * energy;
	ALPHA = flame;
}
