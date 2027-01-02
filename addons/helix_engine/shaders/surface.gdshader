shader_type spatial;
render_mode cull_back, diffuse_burley, specular_schlick_ggx;

uniform float heat_release_w = 0.0;
uniform float fade = 1.0;
uniform float fade_dir = 1.0;
uniform sampler2D ground_marks : hint_default_black;
uniform vec2 mark_origin = vec2(0.0);
uniform float mark_extent = 8.0;

varying vec4 v_color;
varying vec2 v_uv;
varying vec3 v_world;

float hash12(vec2 p) {
	vec3 p3 = fract(vec3(p.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

vec3 blackbody(float kelvin) {
	float t = clamp(kelvin, 800.0, 12000.0) / 100.0;
	vec3 c;
	if (t <= 66.0) {
		c.r = 1.0;
		c.g = clamp(0.39008157876 * log(t) - 0.63184144378, 0.0, 1.0);
	} else {
		c.r = clamp(1.29293618606 * pow(t - 60.0, -0.1332047592), 0.0, 1.0);
		c.g = clamp(1.12989086089 * pow(t - 60.0, -0.0755148492), 0.0, 1.0);
	}
	if (t >= 66.0) {
		c.b = 1.0;
	} else if (t <= 19.0) {
		c.b = 0.0;
	} else {
		c.b = clamp(0.54320678911 * log(t - 10.0) - 1.19625408914, 0.0, 1.0);
	}
	return c;
}

void vertex() {
	v_color = COLOR;
	v_uv = UV;
	v_world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float dither = hash12(FRAGCOORD.xy);
	float threshold = fade_dir > 0.0 ? fade : 1.0 - fade;
	if (dither > threshold) {
		discard;
	}
	float kelvin = v_uv.x * 2000.0;
	float moisture = v_uv.y;
	float wet = clamp(moisture / 0.30, 0.0, 1.0);
	vec3 albedo = v_color.rgb * (1.0 - 0.45 * wet);
	vec2 mark_uv = (v_world.xz - mark_origin) / mark_extent + vec2(0.5);
	vec4 marks = texture(ground_marks, mark_uv);
	albedo = mix(albedo, vec3(0.05, 0.04, 0.035), marks.r * 0.85);
	albedo = mix(albedo, vec3(0.08, 0.08, 0.08), marks.g * 0.7);
	albedo = mix(albedo, vec3(0.55, 0.52, 0.48), marks.b * 0.65);
	albedo *= 1.0 - 0.35 * marks.a;
	ALBEDO = albedo;
	ROUGHNESS = mix(0.78, 0.22, wet + marks.a * 0.5);
	METALLIC = v_color.a > 0.75 && kelvin < 500.0 ? 0.65 : 0.0;
	float emit = 0.0;
	if (kelvin > 780.0) {
		float flicker = 0.82 + 0.18 * clamp(heat_release_w / 250000.0, 0.0, 1.0);
		emit = v_color.a * pow(kelvin / 1000.0, 4.0) * flicker;
		EMISSION = blackbody(kelvin) * emit;
	}
}
