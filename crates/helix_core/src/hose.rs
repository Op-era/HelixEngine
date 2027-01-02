//! Fire-hose nozzle discharge, reaction, and spray cooling.
//!
//! Discharge is the orifice law `Q = Cd A sqrt(2 ΔP / ρ)`. Reaction is the
//! momentum flux `F = ρ Q v`. Straight-stream and fog patterns differ by
//! droplet diameter, which sets surface area, steam conversion, and the
//! momentum the spray delivers to the hot gas layer.

/// Water density at about 20 °C, kg/m³. NIST / IAPWS.
pub const WATER_RHO: f32 = 998.2;
/// Smooth-bore discharge coefficient. A polished tip is close to 1; 0.98 is
/// the usual engineering value for a smooth-bore nozzle.
pub const SMOOTH_BORE_CD: f32 = 0.98;
/// Latent heat of vaporization of water at 100 °C, J/kg.
pub const LATENT_VAPOR_J_KG: f32 = 2.256e6;
/// Specific heat of liquid water, J/(kg·K).
pub const WATER_CP: f32 = 4184.0;
/// Heat absorbed when 1 kg of water is heated from 20 °C to 100 °C and fully
/// evaporated: 4184*80 + 2.256e6 = 2.591e6 J/kg, reported as 2.6 MJ/kg.
pub const COOLING_J_PER_KG_FROM_20C: f32 = 2.591e6;
/// Straight-stream Sauter diameter, metres. Fire streams are millimetre-scale.
pub const STRAIGHT_DROPLET_M: f32 = 0.0020;
/// Fog-pattern Sauter diameter, metres. Combination-nozzle fog is a few
/// hundred micrometres. Grant, Brenton and Drysdale, NIST, report fire-fighting
/// sprays commonly 200–400 µm.
pub const FOG_DROPLET_M: f32 = 0.00030;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SprayPattern {
    Straight,
    Fog,
}

impl SprayPattern {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "straight" | "solid" | "stream" => Some(Self::Straight),
            "fog" | "spray" => Some(Self::Fog),
            _ => None,
        }
    }

    pub fn droplet_m(self) -> f32 {
        match self {
            Self::Straight => STRAIGHT_DROPLET_M,
            Self::Fog => FOG_DROPLET_M,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct NozzleDischarge {
    pub diameter_m: f32,
    pub pressure_pa: f32,
    pub cd: f32,
    pub speed_m_s: f32,
    pub flow_m3_s: f32,
    pub flow_kg_s: f32,
    pub reaction_n: f32,
}

/// `Q = Cd A sqrt(2 ΔP / ρ)`, `v = Q / A`, `F = ρ Q v`.
pub fn nozzle_discharge(diameter_m: f32, pressure_pa: f32, cd: f32) -> NozzleDischarge {
    let d = diameter_m.max(1.0e-4);
    let area = std::f32::consts::PI * 0.25 * d * d;
    let dp = pressure_pa.max(0.0);
    let speed = (2.0 * dp / WATER_RHO).sqrt();
    let flow = cd.max(0.0) * area * speed;
    let reaction = WATER_RHO * flow * speed;
    NozzleDischarge {
        diameter_m: d,
        pressure_pa: dp,
        cd,
        speed_m_s: speed,
        flow_m3_s: flow,
        flow_kg_s: flow * WATER_RHO,
        reaction_n: reaction,
    }
}

/// Surface area of `mass_kg` of spherical droplets of diameter `d`, m².
/// `A = 6 m / (ρ d)`.
pub fn droplet_area_m2(mass_kg: f32, droplet_m: f32) -> f32 {
    6.0 * mass_kg.max(0.0) / (WATER_RHO * droplet_m.max(1.0e-6))
}

/// Fraction of spray mass that evaporates while crossing a hot layer.
/// Smaller droplets have more area per mass, so fog converts more of its
/// water to steam than a straight stream of the same mass.
pub fn steam_fraction(pattern: SprayPattern, gas_k: f32, path_m: f32) -> f32 {
    if gas_k < 373.15 {
        return 0.0;
    }
    let d_ref = STRAIGHT_DROPLET_M;
    let area_ratio = d_ref / pattern.droplet_m();
    let heat = ((gas_k - 373.15) / 400.0).clamp(0.0, 1.5);
    let path = (path_m / 2.0).clamp(0.0, 1.5);
    (0.12 * area_ratio * heat * path).clamp(0.0, 0.95)
}

/// Last nozzle shot, kept so GDScript can read reaction and cooling.
#[derive(Clone, Debug, Default)]
pub struct HoseRuntime {
    pub flowing: bool,
    pub pattern_fog: bool,
    pub diameter_m: f32,
    pub pressure_pa: f32,
    pub reaction_n: f32,
    pub flow_kg_s: f32,
    pub steam_kg: f32,
    pub cooled_j: f32,
}

/// Inches to metres.
pub fn inches_to_m(inches: f32) -> f32 {
    inches * 0.0254
}

/// psi to pascals.
pub fn psi_to_pa(psi: f32) -> f32 {
    psi * 6894.757
}

impl crate::grid::VoxelGrid {
    /// Discharge a hose for `dt` seconds. `origin` and `direction` are metres.
    pub fn apply_hose(
        &mut self,
        origin: [f32; 3],
        direction: [f32; 3],
        diameter_m: f32,
        pressure_pa: f32,
        pattern: SprayPattern,
        dt: f32,
    ) {
        let shot = nozzle_discharge(diameter_m, pressure_pa, SMOOTH_BORE_CD);
        self.hose.flowing = dt > 0.0;
        self.hose.pattern_fog = pattern == SprayPattern::Fog;
        self.hose.diameter_m = diameter_m;
        self.hose.pressure_pa = pressure_pa;
        self.hose.reaction_n = shot.reaction_n;
        self.hose.flow_kg_s = shot.flow_kg_s;
        if dt <= 0.0 || shot.flow_kg_s <= 0.0 {
            return;
        }
        let mass = shot.flow_kg_s * dt;
        self.water.injected_kg += mass as f64;
        let dir = normalize(direction);
        let speed = shot.speed_m_s;
        let droplet = pattern.droplet_m();
        // Split the shot into a few parcels so the stream can fall and splash.
        let parcels = if pattern == SprayPattern::Fog { 4 } else { 2 };
        let each = mass / parcels as f32;
        let voxel = self.voxel_size;
        let mut steam = 0.0;
        let mut cooled = 0.0;
        for i in 0..parcels {
            let t = (i as f32 + 0.5) / parcels as f32;
            let spread = if pattern == SprayPattern::Fog { 0.18 } else { 0.03 };
            let px = origin[0] + dir[0] * t * 1.2 + (i as f32 - 3.5) * spread * 0.15;
            let py = origin[1] + dir[1] * t * 1.2;
            let pz = origin[2] + dir[2] * t * 1.2;
            let ix = (px / voxel).floor() as i32;
            let iy = (py / voxel).floor() as i32;
            let iz = (pz / voxel).floor() as i32;
            let gas_k = self.gas_temperature(ix, iy, iz);
            let path = t * 2.0;
            let frac = steam_fraction(pattern, gas_k, path);
            let vapor = each * frac;
            let liquid = each - vapor;
            if vapor > 0.0 && self.is_gas_coord(ix, iy, iz) {
                self.add_gas_species(ix, iy, iz, crate::gas::H2O, vapor, gas_k.max(373.15));
                self.water.vaporized_kg += vapor as f64;
                steam += vapor;
                // Cool the gas by the heat the evaporated water absorbed.
                let joules = vapor * COOLING_J_PER_KG_FROM_20C;
                cooled += joules;
                if let Some(cell) = self.gas.cells.get_mut(&(ix, iy, iz)) {
                    let cap = cell.total_mass().max(1.0e-4) * crate::gas::CP_GAS;
                    cell.temperature = (cell.temperature - joules / cap).max(self.ambient_k);
                }
                // Fog pushes air along the stream.
                if pattern == SprayPattern::Fog {
                    self.wind.set(
                        [
                            dir[0] * speed * 0.04,
                            dir[1] * speed * 0.04,
                            dir[2] * speed * 0.04,
                        ],
                        0.0,
                    );
                }
            }
            if liquid > 0.0 {
                self.water.drops.push(crate::water::Drop {
                    x: px,
                    y: py,
                    z: pz,
                    vx: dir[0] * speed * 0.15,
                    vy: dir[1] * speed * 0.15,
                    vz: dir[2] * speed * 0.15,
                    mass_kg: liquid,
                    temperature_k: 293.15,
                    droplet_m: droplet,
                });
            }
            // Straight stream wets and cools the solid it hits.
            if pattern == SprayPattern::Straight && !self.is_gas_coord(ix, iy, iz) {
                self.apply_agent(ix, iy, iz, crate::extinguish::Agent::Water, liquid.max(each * 0.25));
            }
        }
        self.hose.steam_kg = steam;
        self.hose.cooled_j = cooled;
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1.0e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}
