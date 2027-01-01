//! Fuel chemistry used by compartment combustion and extinguishing.
//!
//! Stoichiometric oxygen follows Huggett: about 13.1 MJ released per kg of
//! O2 consumed. Product yields are engineering values for the named fuel,
//! not per-species ignition fudge factors.

use crate::material::MaterialId;

/// Huggett's oxygen-consumption constant, J per kg O2.
pub const HUGGETT_J_PER_KG_O2: f32 = 13.1e6;
/// Flaming stops near this oxygen volume fraction.
pub const FLAME_O2_LIMIT: f32 = 0.14;
/// Smoldering continues below the flaming limit.
pub const SMOLDER_O2_LIMIT: f32 = 0.08;
/// Fleischmann: backdraft needs unburned fuel mass fraction above about 10%.
pub const BACKDRAFT_FUEL_FRACTION: f32 = 0.10;

#[derive(Clone, Copy, Debug)]
pub struct FuelChemistry {
    /// kg O2 per kg fuel at complete combustion.
    pub oxygen_kg_per_kg: f32,
    pub co2_kg_per_kg: f32,
    pub h2o_kg_per_kg: f32,
    pub soot_yield_flame: f32,
    pub soot_yield_smolder: f32,
    pub co_yield_flame: f32,
    pub co_yield_smolder: f32,
    /// Fraction of pyrolyzed mass that can leave as unburned fuel vapor.
    pub pyrolysis_vapor_yield: f32,
    pub flash_point_k: f32,
    pub fire_point_k: f32,
    /// NFPA 12 design CO2 volume fraction. 0 means the fuel is not a
    /// surface-fire flooding case.
    pub co2_design_fraction: f32,
    pub liquid: bool,
    /// Density relative to water. Oil floats; gasoline floats.
    pub floats_on_water: bool,
}

pub fn chemistry(id: MaterialId) -> FuelChemistry {
    match id {
        MaterialId::PMMA => FuelChemistry {
            oxygen_kg_per_kg: 24.9e6 / HUGGETT_J_PER_KG_O2,
            co2_kg_per_kg: 2.12,
            h2o_kg_per_kg: 0.70,
            soot_yield_flame: 0.02,
            soot_yield_smolder: 0.04,
            co_yield_flame: 0.01,
            co_yield_smolder: 0.08,
            pyrolysis_vapor_yield: 0.95,
            flash_point_k: 553.15,
            fire_point_k: 590.15,
            co2_design_fraction: 0.34,
            liquid: false,
            floats_on_water: false,
        },
        MaterialId::OIL => FuelChemistry {
            oxygen_kg_per_kg: 39.6e6 / HUGGETT_J_PER_KG_O2,
            co2_kg_per_kg: 2.8,
            h2o_kg_per_kg: 1.2,
            soot_yield_flame: 0.08,
            soot_yield_smolder: 0.12,
            co_yield_flame: 0.02,
            co_yield_smolder: 0.10,
            pyrolysis_vapor_yield: 0.90,
            // Cooking oil flash point about 315 °C, fire point about 360 °C.
            flash_point_k: 588.15,
            fire_point_k: 633.15,
            co2_design_fraction: 0.34,
            liquid: true,
            floats_on_water: true,
        },
        MaterialId::GASOLINE => FuelChemistry {
            oxygen_kg_per_kg: 43.7e6 / HUGGETT_J_PER_KG_O2,
            co2_kg_per_kg: 3.1,
            h2o_kg_per_kg: 1.4,
            soot_yield_flame: 0.04,
            soot_yield_smolder: 0.06,
            co_yield_flame: 0.015,
            co_yield_smolder: 0.08,
            pyrolysis_vapor_yield: 1.0,
            flash_point_k: 228.15,
            fire_point_k: 553.15,
            // NFPA 12 Table 5.3.2.2: gasoline design concentration 34%.
            co2_design_fraction: 0.34,
            liquid: true,
            floats_on_water: true,
        },
        _ => FuelChemistry {
            // Wood and other cellulosic fuels. 17.5 MJ/kg / 13.1 MJ/kg O2.
            oxygen_kg_per_kg: 17.5e6 / HUGGETT_J_PER_KG_O2,
            co2_kg_per_kg: 1.5,
            h2o_kg_per_kg: 0.55,
            soot_yield_flame: 0.015,
            soot_yield_smolder: 0.06,
            co_yield_flame: 0.01,
            co_yield_smolder: 0.12,
            pyrolysis_vapor_yield: 0.70,
            flash_point_k: 573.15,
            fire_point_k: 623.15,
            // NFPA 12 deep-seated wood / Class A flooding is higher than the
            // 34% surface-fire floor. 50% is the usual wood design value.
            co2_design_fraction: 0.50,
            liquid: false,
            floats_on_water: false,
        },
    }
}
