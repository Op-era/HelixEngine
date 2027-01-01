//! Authoring checks for HelixMaterial resources.
//!
//! Out-of-range handbook values warn. They do not block a save. Consistency
//! checks catch bands that overlap or leave gaps, a melt point above the boil
//! point, and a non-positive heat capacity.

use crate::catalog::{profile, MaterialProfile, BAKE_BINS};
use crate::material::{material, MaterialId};

#[derive(Clone, Debug)]
pub struct PropertyRange {
    pub field: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub source: &'static str,
}

/// Plausible engineering ranges drawn from handbook tables. A custom material
/// may sit outside a row; the editor then warns.
pub const REFERENCE_RANGES: &[PropertyRange] = &[
    PropertyRange {
        field: "density",
        unit: "kg/m^3",
        min: 1.0,
        max: 23000.0,
        source: "CRC Handbook / Engineering ToolBox, solids from aerogel to osmium",
    },
    PropertyRange {
        field: "specific_heat",
        unit: "J/(kg·K)",
        min: 100.0,
        max: 5000.0,
        source: "Incropera Table A.1–A.3; Engineering ToolBox specific heat of solids",
    },
    PropertyRange {
        field: "conductivity",
        unit: "W/(m·K)",
        min: 0.02,
        max: 450.0,
        source: "Incropera Table A.1–A.3; Engineering ToolBox thermal conductivity",
    },
    PropertyRange {
        field: "emissivity",
        unit: "1",
        min: 0.02,
        max: 1.0,
        source: "Engineering ToolBox emissivity coefficients of common materials",
    },
    PropertyRange {
        field: "moisture_capacity",
        unit: "kg/kg",
        min: 0.0,
        max: 3.0,
        source: "Wood Handbook FPL-GTR-282 ch. 4, fiber saturation and green moisture",
    },
    PropertyRange {
        field: "latent_moisture_j_kg",
        unit: "J/kg",
        min: 0.0,
        max: 2.6e6,
        source: "Engineering ToolBox, latent heat of vaporization of water",
    },
    PropertyRange {
        field: "heat_of_combustion",
        unit: "J/kg",
        min: 0.0,
        max: 50.0e6,
        source: "SFPE Handbook / Babrauskas, net heat of combustion of common fuels",
    },
    PropertyRange {
        field: "ignition_temperature",
        unit: "K",
        min: 400.0,
        max: 1.0e9,
        source: "Wood Handbook FPL-GTR-282 ch. 18, piloted ignition 300–400 °C",
    },
    PropertyRange {
        field: "sav_1_m",
        unit: "1/m",
        min: 0.0,
        max: 12000.0,
        source: "Anderson 1982 / Rothermel, fine-fuel surface-area-to-volume ratios",
    },
    PropertyRange {
        field: "packing_ratio",
        unit: "1",
        min: 0.0,
        max: 1.0,
        source: "Rothermel 1972, packing ratio beta = rho_b / rho_p",
    },
    PropertyRange {
        field: "thickness_m",
        unit: "m",
        min: 0.0,
        max: 1.0,
        source: "NFDRS 1-h / 10-h / 100-h fuel thickness classes",
    },
    PropertyRange {
        field: "youngs_modulus",
        unit: "Pa",
        min: 1.0e5,
        max: 1.2e12,
        source: "Ashby, Materials Selection; Eurocode steel 210 GPa",
    },
    PropertyRange {
        field: "yield_pa",
        unit: "Pa",
        min: 0.0,
        max: 3.0e9,
        source: "EN 10025-2 structural steel; Wood Handbook clear-wood strengths",
    },
    PropertyRange {
        field: "ultimate_pa",
        unit: "Pa",
        min: 0.0,
        max: 4.0e9,
        source: "EN 10025-2 Rm; CRC Handbook tensile strengths",
    },
    PropertyRange {
        field: "modulus_of_rupture_pa",
        unit: "Pa",
        min: 0.0,
        max: 4.0e8,
        source: "Wood Handbook FPL-GTR-282 Table 5-3a modulus of rupture",
    },
    PropertyRange {
        field: "fracture_toughness",
        unit: "Pa·√m",
        min: 0.0,
        max: 2.0e8,
        source: "Ashby, fracture toughness of metals, ceramics, and wood",
    },
    PropertyRange {
        field: "thermal_expansion",
        unit: "1/K",
        min: 0.0,
        max: 2.0e-4,
        source: "Engineering ToolBox linear thermal expansion; Eurocode steel 12e-6 /K",
    },
    PropertyRange {
        field: "resistivity_ohm_m",
        unit: "Ω·m",
        min: 1.0e-8,
        max: 1.0e16,
        source: "CRC Handbook / IACS copper 1.724e-8 Ω·m; Engineering ToolBox insulators",
    },
    PropertyRange {
        field: "relative_permittivity",
        unit: "1",
        min: 1.0,
        max: 100.0,
        source: "CRC Handbook dielectric constants",
    },
    PropertyRange {
        field: "relative_permeability",
        unit: "1",
        min: 0.9,
        max: 1.0e5,
        source: "CRC Handbook magnetic permeability; iron Curie 1043 K",
    },
];

pub fn derived_numbers(id: MaterialId) -> Option<DerivedNumbers> {
    let mat = material(id)?;
    let profile = profile(id)?;
    Some(derived_from(mat.density, mat.specific_heat, mat.conductivity, mat.youngs_modulus, &profile))
}

#[derive(Clone, Copy, Debug)]
pub struct DerivedNumbers {
    pub thermal_diffusivity_m2_s: f32,
    pub speed_of_sound_m_s: f32,
    pub melt_energy_j_kg: f32,
}

pub fn derived_from(
    density: f32,
    specific_heat: f32,
    conductivity: f32,
    youngs: f32,
    profile: &MaterialProfile,
) -> DerivedNumbers {
    let rho = density.max(1.0e-6);
    let cp = specific_heat.max(1.0e-6);
    DerivedNumbers {
        thermal_diffusivity_m2_s: conductivity / (rho * cp),
        speed_of_sound_m_s: (youngs.max(0.0) / rho).sqrt(),
        melt_energy_j_kg: if profile.melt_point_k > 0.0 {
            specific_heat * (profile.melt_point_k - 293.15).max(0.0) + profile.latent_fusion_j_kg
        } else {
            0.0
        },
    }
}

pub fn warnings_for(id: MaterialId) -> Vec<String> {
    let Some(mat) = material(id) else {
        return vec!["material is not registered".into()];
    };
    let Some(profile) = profile(id) else {
        return vec!["material profile is not registered".into()];
    };
    let mut warnings = Vec::new();
    let values = [
        ("density", mat.density),
        ("specific_heat", mat.specific_heat),
        ("conductivity", mat.conductivity),
        ("emissivity", profile.emissivity),
        ("moisture_capacity", mat.moisture_capacity),
        ("latent_moisture_j_kg", profile.latent_moisture_j_kg),
        ("heat_of_combustion", mat.heat_of_combustion),
        ("ignition_temperature", mat.ignition_temperature),
        ("sav_1_m", profile.sav_1_m),
        ("packing_ratio", profile.packing_ratio),
        ("thickness_m", profile.thickness_m),
        ("youngs_modulus", mat.youngs_modulus),
        ("yield_pa", profile.yield_pa),
        ("ultimate_pa", profile.ultimate_pa),
        ("modulus_of_rupture_pa", profile.modulus_of_rupture_pa),
        ("fracture_toughness", profile.fracture_toughness),
        ("thermal_expansion", profile.thermal_expansion),
        ("resistivity_ohm_m", profile.resistivity_ohm_m),
        ("relative_permittivity", profile.relative_permittivity),
        ("relative_permeability", profile.relative_permeability),
    ];
    for (field, value) in values {
        if let Some(range) = REFERENCE_RANGES.iter().find(|r| r.field == field) {
            if value < range.min || value > range.max {
                warnings.push(format!(
                    "{field} {value} {} is outside {}..{} ({})",
                    range.unit, range.min, range.max, range.source
                ));
            }
        }
    }
    warnings.extend(consistency_warnings(&profile, mat.specific_heat));
    warnings
}

pub fn consistency_warnings(profile: &MaterialProfile, specific_heat: f32) -> Vec<String> {
    let mut warnings = Vec::new();
    if specific_heat <= 0.0 {
        warnings.push("specific heat must be greater than zero".into());
    }
    if profile.melt_point_k > 0.0
        && profile.boil_point_k > 0.0
        && profile.melt_point_k >= profile.boil_point_k
    {
        warnings.push(format!(
            "melt point {} K is not below boil point {} K",
            profile.melt_point_k, profile.boil_point_k
        ));
    }
    if profile.bands.is_empty() {
        warnings.push("material has no temperature bands".into());
        return warnings;
    }
    let mut bands = profile.bands.clone();
    bands.sort_by(|a, b| a.min_k.partial_cmp(&b.min_k).unwrap_or(std::cmp::Ordering::Equal));
    for band in &bands {
        if band.max_k <= band.min_k {
            warnings.push(format!(
                "band {}–{} K has a non-positive width",
                band.min_k, band.max_k
            ));
        }
    }
    for pair in bands.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if b.min_k + 0.05 < a.max_k {
            warnings.push(format!(
                "bands overlap: {}–{} K and {}–{} K",
                a.min_k, a.max_k, b.min_k, b.max_k
            ));
        } else if b.min_k > a.max_k + 0.05 {
            warnings.push(format!(
                "bands leave a gap between {} K and {} K",
                a.max_k, b.min_k
            ));
        }
    }
    if profile.curve_strength.len() > 0 && profile.curve_strength.len() < BAKE_BINS {
        warnings.push("strength curve is shorter than the 1 K bake table".into());
    }
    warnings
}

pub fn bake_curve_samples(samples: &[(f32, f32)]) -> Vec<f32> {
    let mut out = vec![1.0; BAKE_BINS];
    if samples.is_empty() {
        return out;
    }
    for bin in 0..BAKE_BINS {
        let t = bin as f32;
        out[bin] = interpolate_samples(samples, t);
    }
    out
}

fn interpolate_samples(samples: &[(f32, f32)], x: f32) -> f32 {
    if x <= samples[0].0 {
        return samples[0].1;
    }
    for pair in samples.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if x <= x1 {
            let span = (x1 - x0).max(1.0e-6);
            let t = ((x - x0) / span).clamp(0.0, 1.0);
            return y0 + (y1 - y0) * t;
        }
    }
    samples[samples.len() - 1].1
}
