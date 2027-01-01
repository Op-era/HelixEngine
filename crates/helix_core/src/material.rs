//! Static material table. All quantities are SI.
//!
//! Behavior class and mechanical fields are part of the schema now so later
//! systems (characters, fluids, strands) can reuse the same table without a
//! storage migration. This milestone's heat and bond solvers read the thermal
//! fields and the grain-dependent bond strengths.

/// How a material is expected to move and fail. Solvers dispatch on this later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BehaviorClass {
    /// Hard solids: wood, stone, glass, drywall, and later bone.
    Rigid = 0,
    /// Deformable continua: later flesh and similar tissue.
    Soft = 1,
    /// Oriented fibers: later hair and similar strands.
    Strand = 2,
    /// Packed particles: soil and later rubble.
    Granular = 3,
    /// Liquids: later blood and water.
    Fluid = 4,
}

impl BehaviorClass {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Rigid),
            1 => Some(Self::Soft),
            2 => Some(Self::Strand),
            3 => Some(Self::Granular),
            4 => Some(Self::Fluid),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rigid => "rigid",
            Self::Soft => "soft",
            Self::Strand => "strand",
            Self::Granular => "granular",
            Self::Fluid => "fluid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialId(pub u8);

impl MaterialId {
    pub const EMPTY: Self = Self(0);
    pub const SOFTWOOD: Self = Self(1);
    pub const HARDWOOD: Self = Self(2);
    pub const GYPSUM: Self = Self(3);
    pub const GLASS: Self = Self(4);
    pub const SOIL: Self = Self(5);
    pub const STONE: Self = Self(6);
    pub const STEEL: Self = Self(7);
    pub const ALUMINUM: Self = Self(8);
    pub const CONCRETE: Self = Self(9);
    pub const WATER: Self = Self(10);
    pub const GREEN_WOOD: Self = Self(11);
    pub const LEAF: Self = Self(12);
    pub const ROOT: Self = Self(13);
    pub const FRUIT: Self = Self(14);
    /// Air voxel that can hold vapor. Not a solid.
    pub const AIR: Self = Self(15);
    /// Black PMMA, a cone-calorimeter calibration polymer.
    pub const PMMA: Self = Self(16);
    /// Cooking oil. Floats on water; water on hot oil can slop over.
    pub const OIL: Self = Self(17);
    /// Gasoline / heptane-class liquid fuel.
    pub const GASOLINE: Self = Self(18);

    pub fn is_plant(self) -> bool {
        matches!(
            self,
            Self::GREEN_WOOD | Self::LEAF | Self::ROOT | Self::FRUIT
        )
    }

    pub fn is_soil_like(self) -> bool {
        self == Self::SOIL
    }
}

/// One row of the static material table.
///
/// Thermal units: density kg/m^3, specific heat J/(kg·K), conductivity W/(m·K),
/// ignition temperature K, heat of combustion J/kg, moisture capacity as a
/// mass fraction of dry mass (kg water / kg dry solid).
///
/// Mechanical units: bond strengths and moduli in Pa, damping as a dimensionless
/// ratio. Bond strength is the stress a face-to-face voxel bond can carry.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub id: MaterialId,
    pub name: &'static str,
    pub class: BehaviorClass,
    pub density: f32,
    pub specific_heat: f32,
    pub conductivity: f32,
    pub ignition_temperature: f32,
    pub heat_of_combustion: f32,
    pub moisture_capacity: f32,
    pub bond_along_grain: f32,
    pub bond_across_grain: f32,
    pub youngs_modulus: f32,
    pub yield_strength: f32,
    pub fracture_strength: f32,
    pub damping: f32,
    pub combustible: bool,
}

/// Non-combustible materials use a sentinel ignition temperature far above any
/// temperature this foundation is meant to reach.
pub const NONCOMBUSTIBLE_IGNITION_K: f32 = 1.0e9;

pub const MATERIALS: &[Material] = &[
    Material {
        id: MaterialId::SOFTWOOD,
        name: "softwood",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, softwoods (fir, pine) at 300 K.
        density: 510.0,
        specific_heat: 1380.0,
        conductivity: 0.12,
        // Janssens, Fire Safety Science 7: Douglas-fir piloted ignition surface
        // temperature 349–369 °C. The table uses 350 °C.
        ignition_temperature: 623.15,
        // SFPE / Babrauskas net heat of combustion for wood, about 17.5 MJ/kg.
        heat_of_combustion: 17.5e6,
        // Wood Handbook ch. 4: fiber saturation averages about 30% moisture content.
        moisture_capacity: 0.30,
        // Wood Handbook Table 5-3a, Douglas-fir, 12% MC: compression parallel
        // 50,000 kPa, compression perpendicular 6,000 kPa.
        bond_along_grain: 50.0e6,
        bond_across_grain: 6.0e6,
        // Same table: modulus of elasticity 13,600 MPa.
        youngs_modulus: 13.6e9,
        yield_strength: 50.0e6,
        fracture_strength: 50.0e6,
        damping: 0.03,
        combustible: true,
    },
    Material {
        id: MaterialId::HARDWOOD,
        name: "hardwood",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, hardwoods (oak, maple) at 300 K.
        density: 720.0,
        specific_heat: 1255.0,
        conductivity: 0.16,
        // Brandforsk timber review: critical surface temperature for piloted
        // ignition often cited near 350 °C.
        ignition_temperature: 623.15,
        heat_of_combustion: 17.5e6,
        moisture_capacity: 0.30,
        // Wood Handbook Table 5-3a, white oak, 12% MC: compression parallel
        // 51,300 kPa, compression perpendicular 7,400 kPa, MOE 12,300 MPa.
        bond_along_grain: 51.3e6,
        bond_across_grain: 7.4e6,
        youngs_modulus: 12.3e9,
        yield_strength: 51.3e6,
        fracture_strength: 51.3e6,
        damping: 0.03,
        combustible: true,
    },
    Material {
        id: MaterialId::GYPSUM,
        name: "gypsum",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, gypsum or plaster board: 800 kg/m^3, 0.17 W/(m·K).
        density: 800.0,
        // FSRI Materials and Products Database, gypsum wallboard, unconditioned,
        // specific heat 1062 J/(kg·K) at 20 °C.
        specific_heat: 1062.0,
        conductivity: 0.17,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        // Free moisture only. Calcination of bound water is a later refinement.
        moisture_capacity: 0.05,
        // Gypsum Association GA-235: typical compressive strength of 1/2 in
        // regular board 2400 kPa. Treated as isotropic.
        bond_along_grain: 2.4e6,
        bond_across_grain: 2.4e6,
        // Cramer, Friday, White, Sriprutkiat (USDA FPL / Wisconsin): ambient
        // apparent MOE of Type X board 1.7–2.5 GPa. 2.1 GPa is inside that band.
        youngs_modulus: 2.1e9,
        yield_strength: 2.4e6,
        fracture_strength: 2.4e6,
        damping: 0.04,
        combustible: false,
    },
    Material {
        id: MaterialId::GLASS,
        name: "glass",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, plate glass (soda lime) at 300 K.
        density: 2500.0,
        specific_heat: 750.0,
        conductivity: 1.4,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.0,
        // Ashby, Materials Selection in Mechanical Design, soda-lime glass
        // tensile strength 31–35 MPa. Midpoint used; glass is brittle and isotropic.
        bond_along_grain: 33.0e6,
        bond_across_grain: 33.0e6,
        // Ashby: soda-lime Young's modulus 68–72 GPa.
        youngs_modulus: 70.0e9,
        yield_strength: 33.0e6,
        fracture_strength: 33.0e6,
        damping: 0.01,
        combustible: false,
    },
    Material {
        id: MaterialId::SOIL,
        name: "soil",
        class: BehaviorClass::Granular,
        // Incropera, Table A.3, soil at 300 K.
        density: 2050.0,
        specific_heat: 1840.0,
        conductivity: 0.52,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        // Representative field-capacity moisture for a loam. Soil moisture varies
        // widely; this is a storage capacity, not a thermal-table constant.
        moisture_capacity: 0.25,
        // Cohesion of a moist loam is far below rock. 50 kPa is a representative
        // bond for packed soil voxels, not a universal soil constant.
        bond_along_grain: 5.0e4,
        bond_across_grain: 5.0e4,
        // Billen, UC Davis GEL 56: soils typically 10–200 MPa. 50 MPa is mid-range
        // for a firm soil.
        youngs_modulus: 50.0e6,
        yield_strength: 5.0e4,
        fracture_strength: 5.0e4,
        damping: 0.15,
        combustible: false,
    },
    Material {
        id: MaterialId::STONE,
        name: "stone",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, Barre granite at 300 K.
        density: 2630.0,
        specific_heat: 775.0,
        conductivity: 2.79,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.01,
        // Engineering ToolBox: granite tension 4.8 MPa, compression 130 MPa.
        // Voxel bonds use the tensile value, which governs splitting.
        bond_along_grain: 4.8e6,
        bond_across_grain: 4.8e6,
        // Dyno Nobel rock table via Engineers Edge: granite Young's modulus 25–70 GPa.
        youngs_modulus: 50.0e9,
        yield_strength: 4.8e6,
        fracture_strength: 4.8e6,
        damping: 0.02,
        combustible: false,
    },
    Material {
        id: MaterialId::STEEL,
        name: "steel",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.1, plain carbon steel at 300 K.
        density: 7854.0,
        specific_heat: 434.0,
        conductivity: 60.5,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.0,
        // Eurocode 3 design yield is grade-dependent. 250 MPa is a common
        // structural grade and is scaled by the EN 1993-1-2 retention curve.
        bond_along_grain: 250.0e6,
        bond_across_grain: 250.0e6,
        youngs_modulus: 210.0e9,
        yield_strength: 250.0e6,
        fracture_strength: 250.0e6,
        damping: 0.02,
        combustible: false,
    },
    Material {
        id: MaterialId::ALUMINUM,
        name: "aluminum",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.1, pure aluminum at 300 K. Melting point 933 K.
        density: 2702.0,
        specific_heat: 903.0,
        conductivity: 237.0,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.0,
        bond_along_grain: 90.0e6,
        bond_across_grain: 90.0e6,
        youngs_modulus: 69.0e9,
        yield_strength: 90.0e6,
        fracture_strength: 90.0e6,
        damping: 0.01,
        combustible: false,
    },
    Material {
        id: MaterialId::CONCRETE,
        name: "concrete",
        class: BehaviorClass::Rigid,
        // Incropera, Table A.3, concrete (stone mix) at 300 K.
        density: 2300.0,
        specific_heat: 880.0,
        conductivity: 1.4,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.08,
        bond_along_grain: 3.0e6,
        bond_across_grain: 3.0e6,
        youngs_modulus: 30.0e9,
        yield_strength: 3.0e6,
        fracture_strength: 3.0e6,
        damping: 0.05,
        combustible: false,
    },
    Material {
        id: MaterialId::WATER,
        name: "water",
        class: BehaviorClass::Fluid,
        // Liquid water near room temperature. Ice uses the Incropera ice row
        // inside the phase stepper: 920 kg/m^3 is not used for the liquid fill.
        density: 998.0,
        specific_heat: 4184.0,
        conductivity: 0.60,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.0,
        bond_along_grain: 0.0,
        bond_across_grain: 0.0,
        youngs_modulus: 2.2e9,
        yield_strength: 0.0,
        fracture_strength: 0.0,
        damping: 0.2,
        combustible: false,
    },
    Material {
        id: MaterialId::GREEN_WOOD,
        name: "green_wood",
        class: BehaviorClass::Rigid,
        // Living sapwood is wetter and slightly less dense than air-dry
        // structural softwood. Density 450 kg/m^3 sits in the green Douglas-fir
        // / cotton-stem range used by forest and crop models.
        density: 450.0,
        specific_heat: 1600.0,
        conductivity: 0.15,
        // Green wood holds more water than air-dry lumber, so piloted ignition
        // is delayed relative to the dry softwood table row. 300 °C is retained
        // as the dry-surface ignition temperature once moisture has left.
        ignition_temperature: 573.15,
        heat_of_combustion: 17.5e6,
        moisture_capacity: 0.80,
        // Green wood is weaker than dry clear wood. Bonds use 70% of the
        // Wood Handbook Douglas-fir 12% MC compression values.
        bond_along_grain: 35.0e6,
        bond_across_grain: 4.2e6,
        youngs_modulus: 9.0e9,
        yield_strength: 35.0e6,
        fracture_strength: 35.0e6,
        damping: 0.04,
        combustible: true,
    },
    Material {
        id: MaterialId::LEAF,
        name: "leaf",
        class: BehaviorClass::Soft,
        density: 300.0,
        specific_heat: 1800.0,
        conductivity: 0.10,
        ignition_temperature: 553.15,
        heat_of_combustion: 16.0e6,
        moisture_capacity: 1.50,
        bond_along_grain: 1.5e6,
        bond_across_grain: 1.5e6,
        youngs_modulus: 20.0e6,
        yield_strength: 1.5e6,
        fracture_strength: 1.5e6,
        damping: 0.12,
        combustible: true,
    },
    Material {
        id: MaterialId::ROOT,
        name: "root",
        class: BehaviorClass::Rigid,
        density: 400.0,
        specific_heat: 1700.0,
        conductivity: 0.14,
        ignition_temperature: 573.15,
        heat_of_combustion: 16.5e6,
        moisture_capacity: 0.90,
        bond_along_grain: 18.0e6,
        bond_across_grain: 3.0e6,
        youngs_modulus: 4.0e9,
        yield_strength: 18.0e6,
        fracture_strength: 18.0e6,
        damping: 0.06,
        combustible: true,
    },
    Material {
        id: MaterialId::FRUIT,
        name: "fruit",
        class: BehaviorClass::Soft,
        // Cotton bolls, cones, and grass seed heads. Density is a moist fruit
        // value, not dry lint.
        density: 350.0,
        specific_heat: 1900.0,
        conductivity: 0.09,
        ignition_temperature: 553.15,
        heat_of_combustion: 16.0e6,
        moisture_capacity: 1.20,
        bond_along_grain: 0.8e6,
        bond_across_grain: 0.8e6,
        youngs_modulus: 8.0e6,
        yield_strength: 0.8e6,
        fracture_strength: 0.8e6,
        damping: 0.14,
        combustible: true,
    },
    Material {
        id: MaterialId::AIR,
        name: "air",
        class: BehaviorClass::Fluid,
        density: 1.161,
        specific_heat: 1007.0,
        conductivity: 0.0263,
        ignition_temperature: NONCOMBUSTIBLE_IGNITION_K,
        heat_of_combustion: 0.0,
        moisture_capacity: 0.0,
        bond_along_grain: 0.0,
        bond_across_grain: 0.0,
        youngs_modulus: 1.0e5,
        yield_strength: 0.0,
        fracture_strength: 0.0,
        damping: 0.2,
        combustible: false,
    },
    Material {
        id: MaterialId::PMMA,
        name: "pmma",
        class: BehaviorClass::Rigid,
        // Babrauskas, NBSIR 82-2611: black PMMA density 1184 kg/m³.
        density: 1190.0,
        specific_heat: 1460.0,
        conductivity: 0.19,
        // Piloted ignition of black PMMA is commonly near 300–330 °C.
        ignition_temperature: 590.15,
        // Huggett / SFPE: PMMA net heat of combustion about 24.9 MJ/kg.
        heat_of_combustion: 24.9e6,
        moisture_capacity: 0.0,
        bond_along_grain: 70.0e6,
        bond_across_grain: 70.0e6,
        youngs_modulus: 3.0e9,
        yield_strength: 70.0e6,
        fracture_strength: 70.0e6,
        damping: 0.04,
        combustible: true,
    },
    Material {
        id: MaterialId::OIL,
        name: "oil",
        class: BehaviorClass::Fluid,
        density: 910.0,
        specific_heat: 1970.0,
        conductivity: 0.17,
        // Vegetable cooking oil fire point is above the flash point; piloted
        // ignition of the vapor is represented at the fire point, about 360 °C.
        ignition_temperature: 633.15,
        heat_of_combustion: 39.6e6,
        moisture_capacity: 0.0,
        bond_along_grain: 0.0,
        bond_across_grain: 0.0,
        youngs_modulus: 1.0e5,
        yield_strength: 0.0,
        fracture_strength: 0.0,
        damping: 0.2,
        combustible: true,
    },
    Material {
        id: MaterialId::GASOLINE,
        name: "gasoline",
        class: BehaviorClass::Fluid,
        density: 740.0,
        specific_heat: 2220.0,
        conductivity: 0.12,
        ignition_temperature: 553.15,
        heat_of_combustion: 43.7e6,
        moisture_capacity: 0.0,
        bond_along_grain: 0.0,
        bond_across_grain: 0.0,
        youngs_modulus: 1.0e5,
        yield_strength: 0.0,
        fracture_strength: 0.0,
        damping: 0.2,
        combustible: true,
    },
];

pub fn material(id: MaterialId) -> Option<&'static Material> {
    MATERIALS
        .iter()
        .find(|m| m.id == id)
        .or_else(|| crate::catalog::dynamic_material(id))
}

pub fn material_by_name(name: &str) -> Option<&'static Material> {
    if let Some(mat) = MATERIALS.iter().find(|m| m.name.eq_ignore_ascii_case(name)) {
        return Some(mat);
    }
    let id = crate::catalog::id_by_name(name)?;
    material(id)
}

/// Hankinson-style interpolation. `cos_theta` is the absolute cosine of the
/// angle between the bond axis and the grain. 1 is along the grain, 0 is across.
pub fn bond_strength(along: f32, across: f32, cos_theta: f32) -> f32 {
    let c = cos_theta.clamp(0.0, 1.0);
    let c2 = c * c;
    let s2 = 1.0 - c2;
    let denom = along * s2 + across * c2;
    if denom <= 0.0 {
        0.0
    } else {
        along * across / denom
    }
}
