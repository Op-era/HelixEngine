shader_type fog;

uniform sampler3D soot_density;
uniform sampler3D gas_temperature;
uniform vec3 volume_origin = vec3(0.0);
uniform vec3 volume_size = vec3(1.0);
uniform float extinction_m2_kg = 8700.0;
uniform float heat_release_w = 0.0;

vec3 blackbody(float kelvin) {
	float t = clamp(kelvin, 800.0, 4000.0) / 100.0;
	vec3 c;
	c.r = 1.0;
	c.g = clamp(0.39008157876 * log(max(t, 1.0)) - 0.63184144378, 0.0, 1.0);
	c.b = 0.0;
	return c;
}

void fog() {
	vec3 uvw = (WORLD_POSITION - volume_origin) / max(volume_size, vec3(0.001));
	if (any(lessThan(uvw, vec3(0.0))) || any(greaterThan(uvw, vec3(1.0)))) {
		DENSITY = 0.0;
	} else {
		float soot = texture(soot_density, uvw).r;
		float kelvin = texture(gas_temperature, uvw).r;
		// Optical density from Mulholland extinction. Godot fog density is
		// an artistic scale; K (1/m) / 4 keeps a sooty layer opaque over a
		// metre or two, matching S = 3 / K for a reflecting sign.
		float k = extinction_m2_kg * max(soot, 0.0);
		// Density comes only from the soot field. Clear air stays clear.
		DENSITY = clamp(k * 0.22, 0.0, 1.8);
		ALBEDO = vec3(0.16, 0.15, 0.14);
		if (kelvin > 850.0 && soot > 0.0002) {
			float flicker = 0.85 + 0.15 * clamp(heat_release_w / 200000.0, 0.0, 1.0);
			EMISSION = blackbody(kelvin) * flicker * clamp((kelvin - 850.0) / 800.0, 0.0, 1.2);
		}
	}
}
