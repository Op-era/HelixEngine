//! Generic, DNA-driven thermal response.
//!
//! Every material uses the same phase-change stepper. A material profile says
//! whether it melts, boils, dehydrates, spalls, softens, or pyrolyzes, and how
//! strength and stiffness fall with temperature. Melted solids become fluid
//! state only; this milestone does not transport fluid or vapor.

use crate::dna::{BOILING_K, LATENT_HEAT_VAPORIZATION};
use crate::material::{material, BehaviorClass, MaterialId};

pub const FREEZING_K: f32 = 273.15;
/// Latent heat of fusion of water, J/kg. Standard value 334 kJ/kg.
pub const LATENT_HEAT_FUSION_WATER: f32 = 334_000.0;
/// Pure aluminum latent heat of fusion, J/kg.
pub const LATENT_HEAT_FUSION_ALUMINUM: f32 = 397_000.0;
pub const ALUMINUM_MELT_K: f32 = 933.0;
/// Structural carbon steel melt, inside the requested 1700–1800 K band.
pub const STEEL_MELT_K: f32 = 1750.0;
pub const LATENT_HEAT_FUSION_STEEL: f32 = 272_000.0;

pub const ICE_SPECIFIC_HEAT: f32 = 2040.0;
pub const WATER_SPECIFIC_HEAT: f32 = 4184.0;
pub const STEAM_SPECIFIC_HEAT: f32 = 2010.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Solid = 0,
    Liquid = 1,
    Vapor = 2,
}

impl Phase {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Liquid,
            2 => Self::Vapor,
            _ => Self::Solid,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Liquid => "liquid",
            Self::Vapor => "vapor",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionKind {
    None,
    PyrolysisChar,
    Dehydration,
    Spalling,
    Softening,
    Melting,
    WaterCycle,
}

impl ReactionKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::PyrolysisChar => "pyrolysis_char",
            Self::Dehydration => "dehydration",
            Self::Spalling => "spalling",
            Self::Softening => "softening",
            Self::Melting => "melting",
            Self::WaterCycle => "water_cycle",
        }
    }
}

/// EN 1993-1-2 Table 3.1, carbon steel. Temperature in °C, factor relative to 20 °C.
const STEEL_STRENGTH: &[(f32, f32)] = &[
    (20.0, 1.000),
    (100.0, 1.000),
    (200.0, 1.000),
    (300.0, 1.000),
    (400.0, 1.000),
    (500.0, 0.780),
    (600.0, 0.470),
    (700.0, 0.230),
    (800.0, 0.110),
    (900.0, 0.060),
    (1000.0, 0.040),
    (1100.0, 0.020),
    (1200.0, 0.000),
];

const STEEL_STIFFNESS: &[(f32, f32)] = &[
    (20.0, 1.000),
    (100.0, 1.000),
    (200.0, 0.900),
    (300.0, 0.800),
    (400.0, 0.700),
    (500.0, 0.600),
    (600.0, 0.310),
    (700.0, 0.130),
    (800.0, 0.090),
    (900.0, 0.0675),
    (1000.0, 0.045),
    (1100.0, 0.0225),
    (1200.0, 0.000),
];

/// Soda-lime glass stays stiff until the strain region, then softens.
/// Temperatures in °C. Softening point of soda-lime glass is about 720 °C.
const GLASS_STIFFNESS: &[(f32, f32)] = &[
    (20.0, 1.0),
    (500.0, 1.0),
    (550.0, 0.7),
    (600.0, 0.35),
    (720.0, 0.05),
    (900.0, 0.0),
];

pub fn reaction_of(id: MaterialId) -> ReactionKind {
    match id {
        MaterialId::SOFTWOOD
        | MaterialId::HARDWOOD
        | MaterialId::GREEN_WOOD
        | MaterialId::LEAF
        | MaterialId::ROOT
        | MaterialId::FRUIT => ReactionKind::PyrolysisChar,
        MaterialId::GYPSUM => ReactionKind::Dehydration,
        MaterialId::GLASS => ReactionKind::Softening,
        MaterialId::CONCRETE => ReactionKind::Spalling,
        MaterialId::STEEL | MaterialId::ALUMINUM => ReactionKind::Melting,
        MaterialId::WATER => ReactionKind::WaterCycle,
        _ => ReactionKind::None,
    }
}

pub fn melt_point(id: MaterialId) -> Option<f32> {
    match id {
        MaterialId::WATER => Some(FREEZING_K),
        MaterialId::ALUMINUM => Some(ALUMINUM_MELT_K),
        MaterialId::STEEL => Some(STEEL_MELT_K),
        _ => None,
    }
}

pub fn latent_fusion(id: MaterialId) -> f32 {
    match id {
        MaterialId::WATER => LATENT_HEAT_FUSION_WATER,
        MaterialId::ALUMINUM => LATENT_HEAT_FUSION_ALUMINUM,
        MaterialId::STEEL => LATENT_HEAT_FUSION_STEEL,
        _ => 0.0,
    }
}

pub fn boil_point(id: MaterialId) -> Option<f32> {
    if id == MaterialId::WATER {
        Some(BOILING_K)
    } else {
        None
    }
}

pub fn strength_retention(id: MaterialId, temperature_k: f32) -> f32 {
    let c = temperature_k - 273.15;
    match id {
        MaterialId::STEEL => interpolate(STEEL_STRENGTH, c),
        MaterialId::ALUMINUM => {
            if temperature_k >= ALUMINUM_MELT_K {
                0.0
            } else if temperature_k <= 293.15 {
                1.0
            } else {
                (1.0 - (temperature_k - 293.15) / (ALUMINUM_MELT_K - 293.15)).clamp(0.0, 1.0)
            }
        }
        MaterialId::GLASS => interpolate(GLASS_STIFFNESS, c),
        MaterialId::WATER => {
            if temperature_k < FREEZING_K {
                1.0
            } else {
                0.0
            }
        }
        _ => 1.0,
    }
}

pub fn stiffness_retention(id: MaterialId, temperature_k: f32) -> f32 {
    let c = temperature_k - 273.15;
    match id {
        MaterialId::STEEL => interpolate(STEEL_STIFFNESS, c),
        MaterialId::GLASS => interpolate(GLASS_STIFFNESS, c),
        MaterialId::ALUMINUM => strength_retention(id, temperature_k),
        _ => 1.0,
    }
}

fn interpolate(curve: &[(f32, f32)], x: f32) -> f32 {
    if x <= curve[0].0 {
        return curve[0].1;
    }
    for pair in curve.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if x <= x1 {
            let t = (x - x0) / (x1 - x0);
            return y0 + (y1 - y0) * t;
        }
    }
    curve[curve.len() - 1].1
}

/// Live behavior class. Fully melted solids and liquid or vapor water are fluid.
pub fn live_class(id: MaterialId, phase: Phase) -> BehaviorClass {
    let base = material(id)
        .map(|m| m.class)
        .unwrap_or(BehaviorClass::Rigid);
    match phase {
        Phase::Liquid | Phase::Vapor => BehaviorClass::Fluid,
        Phase::Solid => base,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PhaseBody {
    pub temperature: f32,
    /// 0 = fully solid, 1 = fully liquid. Unused vapor stays 0 for metals.
    pub liquid_frac: f32,
    /// 0 = no vapor, 1 = fully vapor. Water only.
    pub vapor_frac: f32,
}

impl PhaseBody {
    pub fn phase(self) -> Phase {
        if self.vapor_frac >= 0.999 {
            Phase::Vapor
        } else if self.liquid_frac >= 0.999 {
            Phase::Liquid
        } else {
            Phase::Solid
        }
    }
}

/// Apply heat `joules` to `mass` kg of a phase-changing material.
/// Positive heat warms, melts, then boils. Negative heat cools, condenses, then freezes.
pub fn apply_phase_heat(id: MaterialId, mass: f32, body: PhaseBody, joules: f32) -> PhaseBody {
    if mass <= 0.0 {
        return body;
    }
    let mut h = enthalpy_j(id, mass, body) + joules;
    body_from_enthalpy(id, mass, h.max(min_enthalpy(id, mass)))
}

pub fn enthalpy_j(id: MaterialId, mass: f32, body: PhaseBody) -> f32 {
    let solid_c = solid_cp(id);
    let liquid_c = liquid_cp(id);
    let vapor_c = vapor_cp(id);
    let melt = melt_point(id).unwrap_or(0.0);
    let boil = boil_point(id).unwrap_or(0.0);
    let lf = latent_fusion(id);
    let lv = if id == MaterialId::WATER {
        LATENT_HEAT_VAPORIZATION
    } else {
        0.0
    };

    let h_melt = solid_c * melt;
    let h_liquid = |t: f32| h_melt + lf + liquid_c * (t - melt);
    if body.vapor_frac > 0.0 && boil > 0.0 {
        let h_boil = h_liquid(boil);
        let h_vapor = h_boil + lv + vapor_c * (body.temperature - boil);
        let mixed = h_boil * (1.0 - body.vapor_frac) + h_vapor * body.vapor_frac;
        return mass * mixed;
    }
    if body.liquid_frac > 0.0 && melt > 0.0 {
        let h_solid = h_melt;
        let mixed =
            h_solid * (1.0 - body.liquid_frac) + h_liquid(body.temperature) * body.liquid_frac;
        return mass * mixed;
    }
    mass * solid_c * body.temperature
}

fn min_enthalpy(id: MaterialId, mass: f32) -> f32 {
    mass * solid_cp(id) * 1.0
}

fn body_from_enthalpy(id: MaterialId, mass: f32, enthalpy: f32) -> PhaseBody {
    let h = enthalpy / mass;
    let solid_c = solid_cp(id);
    let liquid_c = liquid_cp(id);
    let vapor_c = vapor_cp(id);
    let Some(melt) = melt_point(id) else {
        return PhaseBody {
            temperature: (h / solid_c).max(1.0),
            liquid_frac: 0.0,
            vapor_frac: 0.0,
        };
    };
    let lf = latent_fusion(id);
    let h_solid_end = solid_c * melt;
    if h <= h_solid_end {
        return PhaseBody {
            temperature: (h / solid_c).max(1.0),
            liquid_frac: 0.0,
            vapor_frac: 0.0,
        };
    }
    let h_liquid_start = h_solid_end + lf;
    if h < h_liquid_start {
        return PhaseBody {
            temperature: melt,
            liquid_frac: ((h - h_solid_end) / lf).clamp(0.0, 1.0),
            vapor_frac: 0.0,
        };
    }
    let Some(boil) = boil_point(id) else {
        return PhaseBody {
            temperature: melt + (h - h_liquid_start) / liquid_c,
            liquid_frac: 1.0,
            vapor_frac: 0.0,
        };
    };
    let h_boil_start = h_liquid_start + liquid_c * (boil - melt);
    if h <= h_boil_start {
        return PhaseBody {
            temperature: melt + (h - h_liquid_start) / liquid_c,
            liquid_frac: 1.0,
            vapor_frac: 0.0,
        };
    }
    let lv = LATENT_HEAT_VAPORIZATION;
    let h_vapor_start = h_boil_start + lv;
    if h < h_vapor_start {
        return PhaseBody {
            temperature: boil,
            liquid_frac: 1.0,
            vapor_frac: ((h - h_boil_start) / lv).clamp(0.0, 1.0),
        };
    }
    PhaseBody {
        temperature: boil + (h - h_vapor_start) / vapor_c,
        liquid_frac: 1.0,
        vapor_frac: 1.0,
    }
}

fn solid_cp(id: MaterialId) -> f32 {
    if id == MaterialId::WATER {
        ICE_SPECIFIC_HEAT
    } else {
        material(id).map(|m| m.specific_heat).unwrap_or(1000.0)
    }
}

fn liquid_cp(id: MaterialId) -> f32 {
    if id == MaterialId::WATER {
        WATER_SPECIFIC_HEAT
    } else {
        material(id).map(|m| m.specific_heat).unwrap_or(1000.0)
    }
}

fn vapor_cp(id: MaterialId) -> f32 {
    if id == MaterialId::WATER {
        STEAM_SPECIFIC_HEAT
    } else {
        liquid_cp(id)
    }
}
