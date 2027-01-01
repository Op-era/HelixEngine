//! Material-appropriate failure on the voxel bond network.
//!
//! One mechanism reads per-material DNA parameters:
//! - Ductile metals use a bilinear elastic-plastic law with hardening.
//!   Yield, ultimate strength, and elongation come from the material table
//!   and scale with the existing Eurocode temperature retention. Bonds keep
//!   a permanent plastic strain and the voxels keep a rest offset. A bond
//!   tears only after strain reaches the elongation limit.
//! - Brittle materials crack at the tensile limit with near-zero plastic
//!   strain and split into fragments.
//! - Wood is grain-aware: tension across the grain splits, compression is
//!   moderately ductile, and bending uses the modulus of rupture.
//! - Soft materials deform elastically and viscously and do not shatter.
//!
//! Approximation: each bond is a uniaxial fiber. There is no continuum
//! plasticity, no necking mesh, and no crack-tip singularity. Plastic hinge
//! rotation is lumped at the support bond of a cantilever. This is cheap
//! enough to run with the existing load-path solve.

use crate::material::{material, MaterialId};
use crate::response::strength_retention;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Ductile,
    Brittle,
    Wood,
    Soft,
}

impl FailureKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ductile => "ductile",
            Self::Brittle => "brittle",
            Self::Wood => "wood",
            Self::Soft => "soft",
        }
    }
}

/// Mechanical DNA used by the failure solver. Strengths are pascals.
#[derive(Clone, Copy, Debug)]
pub struct Mechanics {
    pub kind: FailureKind,
    pub yield_pa: f32,
    pub ultimate_pa: f32,
    /// Engineering strain at break, dimensionless.
    pub elongation: f32,
    pub tension_pa: f32,
    pub compression_pa: f32,
    /// Modulus of rupture for wood bending, otherwise 0.
    pub modulus_of_rupture_pa: f32,
}

pub fn mechanics(id: MaterialId) -> Mechanics {
    match id {
        MaterialId::STEEL => Mechanics {
            kind: FailureKind::Ductile,
            // EN 10025-2 S275, thickness <= 16 mm: fy = 275 MPa,
            // Rm = 410-560 MPa. 430 MPa is inside that range.
            yield_pa: 275.0e6,
            ultimate_pa: 430.0e6,
            // EN 10025-2 minimum elongation, L0 = 5.65 sqrt(S0), 3-40 mm:
            // S275 longitudinal 23%, transverse 21%; S355 transverse 20%.
            // The solver uses 20% as the requested structural-steel break strain.
            elongation: 0.20,
            tension_pa: 430.0e6,
            compression_pa: 430.0e6,
            modulus_of_rupture_pa: 0.0,
        },
        MaterialId::ALUMINUM => Mechanics {
            kind: FailureKind::Ductile,
            yield_pa: 90.0e6,
            ultimate_pa: 110.0e6,
            elongation: 0.12,
            tension_pa: 110.0e6,
            compression_pa: 110.0e6,
            modulus_of_rupture_pa: 0.0,
        },
        MaterialId::GLASS => Mechanics {
            kind: FailureKind::Brittle,
            yield_pa: 40.0e6,
            ultimate_pa: 40.0e6,
            elongation: 0.001,
            // NGA / Pilkington: annealed soda-lime mean modulus of rupture
            // about 41 MPa. The table uses 40 MPa.
            tension_pa: 40.0e6,
            compression_pa: 1000.0e6,
            modulus_of_rupture_pa: 40.0e6,
        },
        MaterialId::CONCRETE => Mechanics {
            kind: FailureKind::Brittle,
            yield_pa: 3.0e6,
            ultimate_pa: 3.0e6,
            elongation: 0.0002,
            // Representative structural concrete: tension about 3 MPa,
            // compression about 30 MPa.
            tension_pa: 3.0e6,
            compression_pa: 30.0e6,
            modulus_of_rupture_pa: 3.0e6,
        },
        MaterialId::STONE => Mechanics {
            kind: FailureKind::Brittle,
            yield_pa: 4.8e6,
            ultimate_pa: 4.8e6,
            elongation: 0.0003,
            tension_pa: 4.8e6,
            compression_pa: 130.0e6,
            modulus_of_rupture_pa: 4.8e6,
        },
        MaterialId::SOFTWOOD | MaterialId::HARDWOOD | MaterialId::GREEN_WOOD => {
            let mor = if id == MaterialId::HARDWOOD {
                101.0e6
            } else if id == MaterialId::GREEN_WOOD {
                53.0e6
            } else {
                // Wood Handbook FPL-GTR-282 Table 5-3a, Douglas-fir coast,
                // 12% MC: modulus of rupture 12,400 psi = 85.5 MPa.
                85.5e6
            };
            Mechanics {
                kind: FailureKind::Wood,
                yield_pa: 0.70 * mor,
                ultimate_pa: mor,
                elongation: 0.02,
                tension_pa: mor,
                compression_pa: material(id)
                    .map(|m| m.bond_along_grain)
                    .unwrap_or(50.0e6),
                modulus_of_rupture_pa: mor,
            }
        }
        MaterialId::SOIL | MaterialId::LEAF | MaterialId::FRUIT | MaterialId::ROOT => Mechanics {
            kind: FailureKind::Soft,
            yield_pa: material(id).map(|m| m.yield_strength).unwrap_or(1.0e5),
            ultimate_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e5),
            elongation: 0.35,
            tension_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e5),
            compression_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e5),
            modulus_of_rupture_pa: 0.0,
        },
        _ => Mechanics {
            kind: FailureKind::Brittle,
            yield_pa: material(id).map(|m| m.yield_strength).unwrap_or(1.0e6),
            ultimate_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e6),
            elongation: 0.002,
            tension_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e6),
            compression_pa: material(id).map(|m| m.fracture_strength).unwrap_or(1.0e6),
            modulus_of_rupture_pa: 0.0,
        },
    }
}

/// Temperature-scaled mechanics. Metals use the existing retention curve.
pub fn mechanics_at(id: MaterialId, temperature_k: f32) -> Mechanics {
    let mut m = mechanics(id);
    let k = strength_retention(id, temperature_k);
    m.yield_pa *= k;
    m.ultimate_pa *= k;
    m.tension_pa *= k;
    m.compression_pa *= k;
    m.modulus_of_rupture_pa *= k;
    m
}

/// Bilinear stress from total strain. Returns (stress, plastic strain).
pub fn bilinear_stress(mech: &Mechanics, youngs: f32, strain: f32) -> (f32, f32) {
    let e = youngs.max(1.0);
    let eps_y = mech.yield_pa / e;
    if strain <= eps_y {
        return (e * strain, 0.0);
    }
    let span = (mech.elongation - eps_y).max(1.0e-6);
    let hardening = (mech.ultimate_pa - mech.yield_pa).max(0.0) / span;
    let plastic = (strain - eps_y).min(mech.elongation);
    let stress = (mech.yield_pa + hardening * plastic).min(mech.ultimate_pa);
    (stress, plastic)
}

/// Strain produced by a uniaxial stress on the bilinear curve.
pub fn bilinear_strain(mech: &Mechanics, youngs: f32, stress: f32) -> f32 {
    let e = youngs.max(1.0);
    if stress <= mech.yield_pa {
        return stress / e;
    }
    let eps_y = mech.yield_pa / e;
    let hardening = ((mech.ultimate_pa - mech.yield_pa) / (mech.elongation - eps_y).max(1.0e-6))
        .max(1.0);
    let extra = ((stress - mech.yield_pa) / hardening).max(0.0);
    (eps_y + extra).min(mech.elongation)
}

/// Plastic section modulus of a rectangle, Z = b h^2 / 4.
pub fn plastic_modulus_m3(width_m: f32, depth_m: f32) -> f32 {
    width_m * depth_m * depth_m / 4.0
}

/// Elastic section modulus of a rectangle, S = b h^2 / 6.
pub fn elastic_modulus_m3(width_m: f32, depth_m: f32) -> f32 {
    width_m * depth_m * depth_m / 6.0
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BondPlastic {
    pub plastic_strain: f32,
    pub plastic_rotation: f32,
    pub dissipated_j: f32,
}

/// Update one ductile bond from the current elastic demand.
/// Returns true when the bond tears.
pub fn advance_ductile_bond(
    state: &mut BondPlastic,
    mech: &Mechanics,
    youngs: f32,
    stress_pa: f32,
    bond_volume_m3: f32,
) -> bool {
    if mech.kind != FailureKind::Ductile && mech.kind != FailureKind::Wood {
        return stress_pa > mech.tension_pa;
    }
    let strain = bilinear_strain(mech, youngs, stress_pa.max(0.0));
    let eps_y = mech.yield_pa / youngs.max(1.0);
    if strain > eps_y {
        let new_plastic = (strain - eps_y).max(state.plastic_strain);
        let d_plastic = (new_plastic - state.plastic_strain).max(0.0);
        // Plastic work density is about fy * d(eps_p).
        state.dissipated_j += mech.yield_pa * d_plastic * bond_volume_m3.max(0.0);
        state.plastic_strain = new_plastic;
        state.plastic_rotation = state.plastic_strain;
    }
    state.plastic_strain >= mech.elongation || strain >= mech.elongation
}
