//! Species presets. Each preset is a biology table, not a generic L-system.

use crate::plant::PlantGenome;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeciesId {
    Cotton,
    DouglasFir,
    Switchgrass,
}

impl SpeciesId {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "cotton" | "gossypium" | "gossypium_hirsutum" | "upland_cotton" => Some(Self::Cotton),
            "douglas_fir" | "douglas-fir" | "fir" | "pseudotsuga" | "pseudotsuga_menziesii" => {
                Some(Self::DouglasFir)
            }
            "switchgrass" | "grass" | "panicum" | "panicum_virgatum" => Some(Self::Switchgrass),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cotton => "cotton",
            Self::DouglasFir => "douglas_fir",
            Self::Switchgrass => "switchgrass",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phyllotaxis {
    /// Cotton: spiral, about 3/8 of a turn per node.
    Spiral,
    /// Conifer: needles and branch whorls around the leader.
    Whorled,
    /// Grass: two-ranked leaves on the tiller.
    Distichous,
}

impl Phyllotaxis {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spiral => "spiral",
            Self::Whorled => "whorled",
            Self::Distichous => "distichous",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhenologyStage {
    Seed,
    Germinated,
    Emerged,
    Vegetative,
    Reproductive,
    Flower,
    Fruit,
    OpenFruit,
    Senescent,
    Dead,
}

impl PhenologyStage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Seed => "seed",
            Self::Germinated => "germinated",
            Self::Emerged => "emerged",
            Self::Vegetative => "vegetative",
            Self::Reproductive => "reproductive",
            Self::Flower => "flower",
            Self::Fruit => "fruit",
            Self::OpenFruit => "open_fruit",
            Self::Senescent => "senescent",
            Self::Dead => "dead",
        }
    }

    pub fn cotton_name(self) -> &'static str {
        match self {
            Self::Reproductive => "square",
            Self::Flower => "flower",
            Self::Fruit => "boll",
            Self::OpenFruit => "open_boll",
            other => other.name(),
        }
    }
}

/// Species biology used by the daily growth step.
#[derive(Clone, Copy, Debug)]
pub struct SpeciesBiology {
    pub id: SpeciesId,
    pub latin: &'static str,
    /// Growing-degree-day base, °C.
    pub gdd_base_c: f32,
    /// Optional upper cap on daily mean used for GDD, °C. 0 means no cap.
    pub gdd_cap_c: f32,
    pub gdd_emerge: f32,
    pub gdd_reproductive: f32,
    pub gdd_flower: f32,
    pub gdd_open_fruit: f32,
    pub gdd_senescence: f32,
    pub gdd_per_node: f32,
    pub phyllotaxis: Phyllotaxis,
    /// 1 keeps a single leader; 0 lets laterals take over.
    pub apical_dominance: f32,
    /// Light-use efficiency, g dry matter / MJ PAR.
    pub lue_g_per_mj: f32,
    /// Transpiration coefficient, mm water / g dry matter.
    pub transpiration_mm_per_g: f32,
    /// Specific leaf area, m^2 / kg leaf.
    pub sla_m2_kg: f32,
    pub root_shoot_ratio: f32,
    pub mature_height_m: f32,
    pub mature_dbh_m: f32,
    pub perennial: bool,
    pub evergreen: bool,
    pub germin_moisture_min: f32,
    pub germin_moisture_max: f32,
    pub germin_temp_min_k: f32,
    pub germin_temp_max_k: f32,
    pub root_depth_vs_hardness: f32,
    pub anchor_vs_moisture: f32,
    pub wind_response: f32,
    pub water_min: f32,
    pub water_max: f32,
    pub temperature_min_k: f32,
    pub temperature_max_k: f32,
    /// Max rooting depth in loose moist soil, m.
    pub max_root_depth_m: f32,
    pub canopy_cd: f32,
}

impl SpeciesBiology {
    pub fn genome(self) -> PlantGenome {
        PlantGenome {
            species: self.id,
            root_depth_vs_hardness: self.root_depth_vs_hardness,
            anchor_vs_moisture: self.anchor_vs_moisture,
            wind_response: self.wind_response,
            water_min: self.water_min,
            water_max: self.water_max,
            temperature_min_k: self.temperature_min_k,
            temperature_max_k: self.temperature_max_k,
        }
    }

    /// Daily GDD in °C-days. `tmean_c` is the daily mean air temperature.
    pub fn daily_gdd(self, tmean_c: f32, tmax_c: f32) -> f32 {
        let mut mean = tmean_c;
        if self.gdd_cap_c > 0.0 && tmax_c > self.gdd_cap_c {
            // DD1532: replace Tmax with the cap before averaging when only a
            // mean is supplied, clamp the mean itself.
            mean = mean.min(self.gdd_cap_c);
        }
        (mean - self.gdd_base_c).max(0.0)
    }
}

/// Upland cotton, *Gossypium hirsutum*.
///
/// Thermal time uses base 15.6 °C (60 °F), the DD60 / DD1532 convention.
/// Stage targets convert University of Georgia Extension DD-60s from planting
/// (Ritchie et al. 2004, as tabulated in CAES C1244) into °C-days by 5/9:
/// emergence 50, pinhead square 550, first bloom 940, first open boll 2150 DD60.
pub fn cotton() -> SpeciesBiology {
    SpeciesBiology {
        id: SpeciesId::Cotton,
        latin: "Gossypium hirsutum",
        gdd_base_c: 15.6,
        gdd_cap_c: 32.0,
        gdd_emerge: 50.0 * 5.0 / 9.0,
        gdd_reproductive: 550.0 * 5.0 / 9.0,
        gdd_flower: 940.0 * 5.0 / 9.0,
        gdd_open_fruit: 2150.0 * 5.0 / 9.0,
        gdd_senescence: 2500.0 * 5.0 / 9.0,
        gdd_per_node: 32.0,
        phyllotaxis: Phyllotaxis::Spiral,
        apical_dominance: 0.72,
        lue_g_per_mj: 1.4,
        transpiration_mm_per_g: 0.55,
        sla_m2_kg: 16.0,
        root_shoot_ratio: 0.22,
        mature_height_m: 1.15,
        mature_dbh_m: 0.025,
        perennial: false,
        evergreen: false,
        germin_moisture_min: 0.08,
        germin_moisture_max: 0.24,
        germin_temp_min_k: 288.75,
        germin_temp_max_k: 313.15,
        root_depth_vs_hardness: 0.75,
        anchor_vs_moisture: 0.70,
        wind_response: 0.55,
        water_min: 0.10,
        water_max: 0.90,
        temperature_min_k: 288.75,
        temperature_max_k: 313.15,
        max_root_depth_m: 1.6,
        canopy_cd: 0.8,
    }
}

/// Offline fit of the Douglas-fir daily height increment to King 1966 SI 110.
///
/// The growth step still integrates `annual = A * vigor / (1 + (age/tau)^p)`
/// from thermal time, water, and light. These three numbers were chosen so
/// 10/20/30/50-year heights land near the King table. Height is never read
/// from that table.
#[derive(Clone, Copy, Debug)]
pub struct DouglasFirHeightFit {
    /// Peak annual height increment at vigor 1, metres / year.
    pub peak_annual_m: f32,
    /// Age at which the increment has fallen by half relative to the
    /// unsuppressed early rate, years. Larger tau keeps mid-rotation growth.
    pub decline_age_yr: f32,
    /// Shape of the decline. Larger values hold early growth longer.
    pub decline_power: f32,
}

impl DouglasFirHeightFit {
    pub fn annual_increment_m(self, age_yr: f32, vigor: f32) -> f32 {
        self.peak_annual_m * vigor / (1.0 + (age_yr / self.decline_age_yr).powf(self.decline_power))
    }
}

/// Fitted increment: A = 0.72 m/yr, tau = 47.2 yr, p = 3.04.
/// Milestone B used A = 0.80, tau = 24, p = 1.25 and under-predicted age 30
/// (18.5 m vs King 23.3 m).
pub const DOUGLAS_FIR_HEIGHT_FIT: DouglasFirHeightFit = DouglasFirHeightFit {
    peak_annual_m: 0.72,
    decline_age_yr: 47.2,
    decline_power: 3.04,
};

/// Douglas-fir, *Pseudotsuga menziesii*.
///
/// Height is grown by the daily model and checked against King (1966)
/// site-index 110. Larsen and Hann (1987) remains available as a
/// height-diameter cross-check:
/// `Ht_ft = 4.5 + exp(7.12760 - 5.36420 * DOB_in ^ -0.261749)`.
pub fn douglas_fir() -> SpeciesBiology {
    SpeciesBiology {
        id: SpeciesId::DouglasFir,
        latin: "Pseudotsuga menziesii",
        gdd_base_c: 5.0,
        gdd_cap_c: 0.0,
        gdd_emerge: 80.0,
        gdd_reproductive: 4200.0,
        gdd_flower: 4600.0,
        gdd_open_fruit: 5200.0,
        gdd_senescence: 1.0e9,
        gdd_per_node: 90.0,
        phyllotaxis: Phyllotaxis::Whorled,
        apical_dominance: 0.95,
        lue_g_per_mj: 1.1,
        transpiration_mm_per_g: 0.40,
        sla_m2_kg: 6.0,
        root_shoot_ratio: 0.28,
        mature_height_m: 40.0,
        mature_dbh_m: 0.60,
        perennial: true,
        evergreen: true,
        germin_moisture_min: 0.08,
        germin_moisture_max: 0.25,
        germin_temp_min_k: 278.15,
        germin_temp_max_k: 308.15,
        root_depth_vs_hardness: 0.80,
        anchor_vs_moisture: 0.65,
        wind_response: 0.70,
        water_min: 0.08,
        water_max: 0.88,
        temperature_min_k: 268.15,
        temperature_max_k: 313.15,
        max_root_depth_m: 2.4,
        canopy_cd: 0.7,
    }
}

/// Switchgrass, *Panicum virgatum*. Warm-season perennial grass, base 10 °C.
pub fn switchgrass() -> SpeciesBiology {
    SpeciesBiology {
        id: SpeciesId::Switchgrass,
        latin: "Panicum virgatum",
        gdd_base_c: 10.0,
        gdd_cap_c: 0.0,
        gdd_emerge: 40.0,
        gdd_reproductive: 700.0,
        gdd_flower: 850.0,
        gdd_open_fruit: 1100.0,
        gdd_senescence: 1400.0,
        gdd_per_node: 45.0,
        phyllotaxis: Phyllotaxis::Distichous,
        apical_dominance: 0.25,
        lue_g_per_mj: 1.6,
        transpiration_mm_per_g: 0.50,
        sla_m2_kg: 18.0,
        root_shoot_ratio: 0.55,
        mature_height_m: 1.6,
        mature_dbh_m: 0.008,
        perennial: true,
        evergreen: false,
        germin_moisture_min: 0.07,
        germin_moisture_max: 0.24,
        germin_temp_min_k: 283.15,
        germin_temp_max_k: 313.15,
        root_depth_vs_hardness: 0.55,
        anchor_vs_moisture: 0.45,
        wind_response: 0.35,
        water_min: 0.08,
        water_max: 0.92,
        temperature_min_k: 283.15,
        temperature_max_k: 318.15,
        max_root_depth_m: 1.8,
        canopy_cd: 0.5,
    }
}

pub fn species_biology(id: SpeciesId) -> SpeciesBiology {
    match id {
        SpeciesId::Cotton => cotton(),
        SpeciesId::DouglasFir => douglas_fir(),
        SpeciesId::Switchgrass => switchgrass(),
    }
}

/// Larsen and Hann (1987) Douglas-fir height from diameter outside bark.
/// Inputs: DBH in metres. Output: total height in metres.
pub fn douglas_fir_height_m(dbh_m: f32) -> f32 {
    let dob_in = (dbh_m * 100.0 / 2.54).max(0.2);
    let ht_ft = 4.5 + (7.12760 - 5.36420 * dob_in.powf(-0.261749)).exp();
    ht_ft * 0.3048
}

/// Invert the Larsen and Hann equation for DBH given height.
pub fn douglas_fir_dbh_m(height_m: f32) -> f32 {
    let ht_ft = (height_m / 0.3048).max(4.6);
    let inner = (ht_ft - 4.5).ln();
    // ht = 4.5 + exp(b0 + b1 * d^b2) => d^b2 = (ln(ht-4.5) - b0) / b1
    let b0 = 7.12760;
    let b1 = -5.36420;
    let b2 = -0.261749;
    let ratio = ((inner - b0) / b1).max(1.0e-4);
    let dob_in = ratio.powf(1.0 / b2);
    dob_in * 2.54 / 100.0
}
