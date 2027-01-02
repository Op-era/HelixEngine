//! Optical properties used by smoke, flame, and hot-surface rendering.
//!
//! Extinction follows Mulholland and Croarkin. Incandescence follows Planck's
//! law, converted from CIE XYZ to linear sRGB. Visibility uses the SFPE
//! reflecting-sign constant.

/// Mulholland and Croarkin, *Fire and Materials* 24 (2000): mass-specific
/// extinction of flame-generated soot at 633 nm, 8.7 m²/g = 8700 m²/kg.
pub const SOOT_EXTINCTION_M2_KG: f32 = 8700.0;
/// SFPE visibility constant for a light-reflecting sign.
pub const VISIBILITY_REFLECTING: f32 = 3.0;
/// SFPE visibility constant for a light-emitting sign.
pub const VISIBILITY_EMITTING: f32 = 8.0;
/// Wien displacement constant, m·K. CODATA 2018.
pub const WIEN_M_K: f32 = 2.897_771_955e-3;

const PLANCK_C1: f32 = 3.741_771_85e-16; // 2 h c², W·m²
const PLANCK_C2: f32 = 1.438_776_9e-2; // h c / k, m·K

/// Extinction coefficient K = Km * Cs, 1/m. `soot_kg_m3` is soot mass
/// concentration.
pub fn soot_extinction_1_m(soot_kg_m3: f32) -> f32 {
    SOOT_EXTINCTION_M2_KG * soot_kg_m3.max(0.0)
}

/// Visibility through smoke, metres. `S = C / (Km Cs)`.
pub fn visibility_m(soot_kg_m3: f32, emitting_sign: bool) -> f32 {
    let k = soot_extinction_1_m(soot_kg_m3);
    if k <= 1.0e-9 {
        f32::INFINITY
    } else {
        let c = if emitting_sign {
            VISIBILITY_EMITTING
        } else {
            VISIBILITY_REFLECTING
        };
        c / k
    }
}

/// Spectral radiance of a blackbody, W/(m²·sr·m), Planck's law.
pub fn planck_radiance(wavelength_m: f32, temperature_k: f32) -> f32 {
    let t = temperature_k.max(1.0);
    let l = wavelength_m.max(1.0e-9);
    let x = PLANCK_C2 / (l * t);
    if x > 80.0 {
        return 0.0;
    }
    PLANCK_C1 / (l.powi(5) * (x.exp() - 1.0))
}

/// Wavelength of peak spectral radiance, metres. Wien's law.
pub fn wien_peak_m(temperature_k: f32) -> f32 {
    WIEN_M_K / temperature_k.max(1.0)
}

/// Linear sRGB of a blackbody at `temperature_k`, scaled so 6500 K is near white
/// and a 1000 K surface is a dim red. Values can exceed 1 for hot emitters so
/// bloom can pick them up after tone mapping.
pub fn blackbody_linear_rgb(temperature_k: f32) -> [f32; 3] {
    let t = temperature_k.clamp(400.0, 12_000.0);
    // Coarse spectral integration against CIE 1931 colour-matching lobes
    // approximated by Gaussians centred at 600, 550 and 450 nm.
    let mut xyz = [0.0f32; 3];
    let mut y_ref = 0.0f32;
    let mut i = 0;
    while i < 16 {
        let lambda_nm = 400.0 + i as f32 * 20.0;
        let lambda = lambda_nm * 1.0e-9;
        let s = planck_radiance(lambda, t);
        let s_ref = planck_radiance(lambda, 6500.0);
        xyz[0] += s * cie_x(lambda_nm);
        xyz[1] += s * cie_y(lambda_nm);
        xyz[2] += s * cie_z(lambda_nm);
        y_ref += s_ref * cie_y(lambda_nm);
        i += 1;
    }
    let scale = if y_ref > 0.0 { 1.0 / y_ref } else { 1.0 };
    xyz[0] *= scale;
    xyz[1] *= scale;
    xyz[2] *= scale;
    xyz_to_linear_srgb(xyz)
}

/// Relative luminance of a gray body, `ε σ T^4 / (σ T_ref^4)`, used as the
/// emission strength that drives bloom. `t_ref` is 1000 K so steel at dull-red
/// heat sits near 1.
pub fn emission_strength(temperature_k: f32, emissivity: f32) -> f32 {
    let t = temperature_k.max(1.0);
    let t_ref = 1000.0;
    emissivity.clamp(0.0, 1.0) * (t / t_ref).powi(4)
}

fn cie_x(lambda_nm: f32) -> f32 {
    gauss(lambda_nm, 599.8, 37.9) * 1.056 + gauss(lambda_nm, 442.0, 16.0) * 0.362
}

fn cie_y(lambda_nm: f32) -> f32 {
    gauss(lambda_nm, 568.8, 46.9)
}

fn cie_z(lambda_nm: f32) -> f32 {
    gauss(lambda_nm, 437.0, 11.8) * 1.217
}

fn gauss(x: f32, mu: f32, sigma: f32) -> f32 {
    let d = (x - mu) / sigma;
    (-0.5 * d * d).exp()
}

fn xyz_to_linear_srgb(xyz: [f32; 3]) -> [f32; 3] {
    let r = 3.2406 * xyz[0] - 1.5372 * xyz[1] - 0.4986 * xyz[2];
    let g = -0.9689 * xyz[0] + 1.8758 * xyz[1] + 0.0415 * xyz[2];
    let b = 0.0557 * xyz[0] - 0.2040 * xyz[1] + 1.0570 * xyz[2];
    [r.max(0.0), g.max(0.0), b.max(0.0)]
}

/// Char darkens albedo toward charcoal. `char_fraction` is 0..1.
pub fn char_albedo(base: [f32; 3], char_fraction: f32) -> [f32; 3] {
    let c = char_fraction.clamp(0.0, 1.0);
    let charcoal = [0.04, 0.035, 0.03];
    [
        base[0] * (1.0 - c) + charcoal[0] * c,
        base[1] * (1.0 - c) + charcoal[1] * c,
        base[2] * (1.0 - c) + charcoal[2] * c,
    ]
}

/// Wet porous surfaces darken. Lekner and Dorf, Applied Optics 27 (1988):
/// a wet surface is darker because light is trapped by the water film.
/// The factor 0.55 is a representative darkening at saturation, not a fit
/// to this renderer.
pub fn wet_albedo(base: [f32; 3], wetness: f32) -> [f32; 3] {
    let w = wetness.clamp(0.0, 1.0);
    let darken = 1.0 - 0.45 * w;
    [base[0] * darken, base[1] * darken, base[2] * darken]
}

/// Wet roughness falls because the water film fills micro-facets.
pub fn wet_roughness(dry_roughness: f32, wetness: f32) -> f32 {
    let w = wetness.clamp(0.0, 1.0);
    (dry_roughness * (1.0 - 0.65 * w)).clamp(0.04, 1.0)
}
