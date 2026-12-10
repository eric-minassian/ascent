//! The exhaust a launch leaves in the air: the ground cloud raised at the pad and the column it
//! trails up through the lower atmosphere.
//!
//! The exhaust leaves the engines as a jet. It reaches the ground if it penetrates that far against
//! its buoyancy: Turner's (1966) forced plumes go 2.46·M^¾/B^½, M its momentum and B its buoyancy
//! flux. Turned out of the flame trench or across the deck it is still a jet: each parcel of it
//! takes in air along its path at the rate Ricou & Spalding (1961) measured, 0.32 of the exhaust's
//! mass per momentum diameter, slowing as it does. Once its buoyancy outruns what momentum it has
//! left it is a thermal: it takes in air through its surface at α of its speed through the air
//! (Morton, Taylor & Turner 1956) and rises on the difference between its weight and the air it
//! displaces. Thermals that run into one another merge, and the ground cloud takes in the column
//! it rises through, as the Range's REEDM counts it.
//!
//! Exhaust released too high to reach the ground stops where its jet gives out and stays there as
//! a stretch of the column, entraining and drifting on the wind.
//!
//! Each parcel carries dry air, exhaust gases, water, the deluge's drops and solids, and its
//! enthalpy. Its temperature comes from that enthalpy with the water split between vapour and
//! condensate at saturation (over ice below the homogeneous freezing point), so the exhaust's water
//! condenses as the parcel cools by mixing and by climbing, and the latent heat goes where it
//! should. The deluge's drops evaporate at the rate vapour diffuses off them and fall out. What
//! condenses shares itself among the nuclei there are: the exhaust's alumina and soot, and the
//! air's own aerosol.

use crate::atmosphere::{Atmosphere, ice_saturation_pressure, saturation_pressure};
use crate::constants::G0;
use crate::mission::Pad;
use crate::vehicle::Propellant;
use glam::DVec3;
use serde::Serialize;
use std::f64::consts::PI;

// Gas constants and specific heats, J/(kg K).
const R_AIR: f64 = 287.05;
const R_VAPOUR: f64 = 461.52;
const CP_AIR: f64 = 1_005.0;
const CP_VAPOUR: f64 = 1_870.0;
const C_LIQUID: f64 = 4_186.0;
/// Latent heat of vaporisation at 0 °C, J/kg. Vapour's enthalpy is c_pv·T + `L0` against liquid's
/// c_l·T, so the latent heat falls with temperature as Kirchhoff's law has it.
const L_VAPOUR: f64 = 2.501e6;
const L0: f64 = L_VAPOUR - (CP_VAPOUR - C_LIQUID) * 273.15;
/// Mass share of oxygen in dry air.
const AIR_OXYGEN: f64 = 0.2314;
/// Specific heats of the solids, J/(kg K): alumina and soot over a few hundred kelvin.
const C_ALUMINA: f64 = 950.0;
const C_SOOT: f64 = 710.0;
/// Reference temperature heats of reaction are quoted at, K.
const T_REF: f64 = 298.15;

/// Air taken in per unit path by a jet, per momentum diameter, as a share of its own mass (Ricou &
/// Spalding 1961).
const JET_ENTRAINMENT: f64 = 0.32;
/// A thermal's entrainment coefficient: the inflow speed through its surface over its speed through
/// the air, which makes its radius grow by α per unit rise. Morton, Taylor & Turner (1956) measured
/// 0.285 in the laboratory; Titan IV ground clouds grew by 0.33 per metre climbed (ACTA's fit to
/// launch imagery). Turbulent thermals carry next to no added mass (Ruggaber), so none is given.
const ALPHA: f64 = 0.3;
/// How far a buoyant jet fired against its buoyancy gets, in Morton lengths M^¾/B^½ (Turner 1966).
const PENETRATION: f64 = 2.46;

/// What burning a kilogram of one kind of propellant completely, with the air's oxygen for what its
/// own oxidiser leaves unburnt, leaves behind: kg, and J.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Products {
    pub water: f64,
    /// Gases other than water: carbon dioxide, nitrogen, hydrogen chloride.
    pub gas: f64,
    /// Their Σm·R and Σm·c_p, J/K.
    pub gas_r: f64,
    pub gas_cp: f64,
    pub alumina: f64,
    pub soot: f64,
    /// Oxygen taken from the air.
    pub oxygen: f64,
    /// Heat released, products at 25 °C with their water as vapour, from propellants as loaded.
    pub heat: f64,
}

/// Liquid propellants by mass: fuel share of the propellant at a typical first-stage mixture ratio,
/// the fuel's carbon and hydrogen shares, its lower heating value (J/kg) and the heat it takes to
/// bring fuel and oxygen from their tanks to gas at 25 °C (J/kg of each).
struct Liquid {
    mixture_ratio: f64,
    carbon: f64,
    hydrogen: f64,
    heating_value: f64,
    fuel_warming: f64,
    /// Soot's share of the exhaust (see the plume's optics: 0.2% for kerosene, a thirtieth of that
    /// for methane).
    soot: f64,
}

/// Liquid oxygen boiled at 90 K (213 kJ/kg) and warmed as gas to 25 °C.
const OXYGEN_WARMING: f64 = 404e3;

// Merlin 1D runs at O/F 2.36 and RD-180 at 2.72; RP-1 is about CH₁.₉₅ and gives 43.2 MJ/kg.
const KEROLOX: Liquid = Liquid {
    mixture_ratio: 2.5,
    carbon: 0.8594,
    hydrogen: 0.1406,
    heating_value: 43.2e6,
    fuel_warming: 0.0,
    soot: 0.002,
};
// BE-4 and Raptor burn methane at about 3.5; liquid methane boils at 112 K (510 kJ/kg).
const METHALOX: Liquid = Liquid {
    mixture_ratio: 3.5,
    carbon: 0.7487,
    hydrogen: 0.2513,
    heating_value: 50.0e6,
    fuel_warming: 0.91e6,
    soot: 0.000_07,
};
// Vulcain 2.1 and LE-9 run near O/F 5.9; liquid hydrogen boils at 20 K (446 kJ/kg) and warms by
// about 3.9 MJ/kg to 25 °C.
const HYDROLOX: Liquid = Liquid {
    mixture_ratio: 5.9,
    carbon: 0.0,
    hydrogen: 1.0,
    heating_value: 119.96e6,
    fuel_warming: 4.35e6,
    soot: 0.0,
};

// Molar masses, kg/mol, and the products' gas constants and specific heats.
const M_WATER: f64 = 0.018_015;
const M_H2: f64 = 0.002_016;
const M_CO2: f64 = 0.044_01;
const M_C: f64 = 0.012_011;
const R_CO2: f64 = 188.92;
const CP_CO2: f64 = 950.0;
const R_N2: f64 = 296.80;
const CP_N2: f64 = 1_040.0;
const R_HCL: f64 = 228.04;
const CP_HCL: f64 = 800.0;

fn liquid(l: &Liquid) -> Products {
    let fuel = 1.0 / (1.0 + l.mixture_ratio);
    let water = fuel * l.hydrogen * M_WATER / M_H2;
    let co2 = fuel * l.carbon * M_CO2 / M_C;
    let soot = l.soot;
    Products {
        water,
        gas: co2,
        gas_r: co2 * R_CO2,
        gas_cp: co2 * CP_CO2,
        alumina: 0.0,
        soot,
        oxygen: water + co2 + soot - 1.0,
        heat: fuel * (l.heating_value - l.fuel_warming) - (1.0 - fuel) * OXYGEN_WARMING,
    }
}

/// HTPB-bound composite at the usual 69% ammonium perchlorate, 19% aluminium and 12% binder
/// (taken as (C₄H₆)ₙ), burnt to alumina, hydrogen chloride, nitrogen, water and carbon dioxide.
/// Heat from the heats of formation (kJ/mol): NH₄ClO₄ −295.8, Al₂O₃(s) −1,675.7, HCl −92.31,
/// H₂O(g) −241.83, CO₂ −393.51; the binder's is too small to matter.
fn composite() -> Products {
    let (ap, al, binder) = (0.69, 0.19, 0.12);
    let m_ap = 0.117_49;
    let m_al = 0.026_982;
    let m_alumina = 0.101_96;
    let m_cl = 0.035_45;
    let m_hcl = 0.036_46;
    let m_n = 0.014_007;
    let hcl = ap / m_ap * m_hcl;
    let n2 = ap / m_ap * m_n;
    let alumina = al / (2.0 * m_al) * m_alumina;
    let binder_c = binder * 4.0 * M_C / (4.0 * M_C + 6.0 * 0.001_008);
    let co2 = binder_c / M_C * M_CO2;
    // Ammonium perchlorate's four hydrogens and the binder's, less the one each chlorine takes.
    let hydrogen = ap / m_ap * 4.0 * 0.001_008 + (binder - binder_c) - hcl * (1.0 - m_cl / m_hcl);
    let water = hydrogen / M_H2 * M_WATER;
    let formed = alumina / m_alumina * -1_675.7e3
        + hcl / m_hcl * -92.31e3
        + water / M_WATER * -241.83e3
        + co2 / M_CO2 * -393.51e3;
    let heat = ap / m_ap * -295.8e3 - formed;
    let gas = co2 + hcl + n2;
    Products {
        water,
        gas,
        gas_r: co2 * R_CO2 + hcl * R_HCL + n2 * R_N2,
        gas_cp: co2 * CP_CO2 + hcl * CP_HCL + n2 * CP_N2,
        alumina,
        soot: 0.0,
        oxygen: water + gas + alumina - 1.0,
        heat,
    }
}

pub fn products(p: Propellant) -> Products {
    match p {
        Propellant::Kerolox => liquid(&KEROLOX),
        Propellant::Methalox => liquid(&METHALOX),
        Propellant::Hydrolox => liquid(&HYDROLOX),
        Propellant::Solid => composite(),
    }
}

/// Ice: specific heat, J/(kg K), latent heat of fusion at 0 °C, J/kg, and the constant that puts it
/// on the scale above (ice's enthalpy c_i·T + `ICE0`, liquid's c_l·T, apart by the latent heat).
const C_ICE: f64 = 2_106.0;
const L_FUSION: f64 = 3.337e5;
const ICE0: f64 = (C_LIQUID - C_ICE) * 273.15 - L_FUSION;
/// Below this, droplets freeze on their own (homogeneous freezing, −35 °C), K.
const FREEZING: f64 = 238.15;

/// Condensation nuclei per kilogram. Alumina particles about 3.5 µm across (3,950 kg/m³) each take
/// water; soot does in some share, its fresh aggregates (about 1 µm) being hydrophobic until coated;
/// and the air brings its own aerosol, a few hundred per cm³ near the ground.
const ALUMINA_NUCLEI: f64 = 1.1e13;
const SOOT_NUCLEI: f64 = 0.1 * 1.06e15;
const AIR_NUCLEI: f64 = 2.5e8;
/// Extinction efficiency of drops and crystals much larger than the wavelength.
const EXTINCTION_EFFICIENCY: f64 = 2.0;
const WATER_DENSITY: f64 = 1_000.0;
const ICE_DENSITY: f64 = 917.0;

/// Where `f`, rising through the bracket, crosses zero between `lo` and `hi`: Newton's method from
/// `guess`, kept inside a bracket that shrinks around the root (so kinks and steps, where water
/// starts condensing or freezes, can't throw it out).
fn solve(f: impl Fn(f64) -> f64, mut lo: f64, mut hi: f64, guess: f64, tolerance: f64) -> f64 {
    let mut x = guess.clamp(lo, hi);
    for _ in 0..60 {
        let y = f(x);
        if y > 0.0 {
            hi = x;
        } else {
            lo = x;
        }
        let h = 1e-3;
        let slope = (f(x + h) - y) / h;
        let mut next = x - y / slope;
        if !(next > lo && next < hi) {
            next = 0.5 * (lo + hi);
        }
        let done = (next - x).abs() < tolerance || hi - lo < tolerance;
        x = next;
        if done {
            break;
        }
    }
    x
}

/// A parcel of exhaust and air: what it holds, kg, and its enthalpy, J.
#[derive(Clone, Copy, Debug, Default)]
struct Parcel {
    air: f64,
    /// Exhaust gases but water, with their Σm·R and Σm·c_p.
    gas: f64,
    gas_r: f64,
    gas_cp: f64,
    /// Water as vapour and the condensate it forms, in equilibrium.
    water: f64,
    /// Deluge water still in drops, and how many drops: they evaporate and fall at their own pace.
    spray: f64,
    drops: f64,
    alumina: f64,
    soot: f64,
    /// Condensation nuclei.
    nuclei: f64,
    /// On the scale that makes vapour's enthalpy c_pv·T + `L0`, ice's c_i·T + `ICE0` and
    /// everything else's c·T.
    enthalpy: f64,
}

/// A parcel's state at a pressure.
#[derive(Clone, Copy, Debug)]
struct Thermo {
    temperature: f64,
    vapour: f64,
    condensate: f64,
    volume: f64,
    mass: f64,
}

/// Saturation vapour pressure over what condenses at this temperature.
fn condensing_pressure(t: f64) -> f64 {
    if t < FREEZING {
        ice_saturation_pressure(t)
    } else {
        saturation_pressure(t)
    }
}

/// Enthalpy of a kilogram of condensate at this temperature.
fn condensate_enthalpy(t: f64) -> f64 {
    if t < FREEZING { C_ICE * t + ICE0 } else { C_LIQUID * t }
}

impl Parcel {
    fn dry_heat_capacity(&self) -> f64 {
        self.air * CP_AIR + self.gas_cp + self.alumina * C_ALUMINA + self.soot * C_SOOT
    }

    fn dry_gas_constant(&self) -> f64 {
        self.air * R_AIR + self.gas_r
    }

    fn mass(&self) -> f64 {
        self.air + self.gas + self.water + self.spray + self.alumina + self.soot
    }

    /// Vapour the parcel holds at saturation pressure `e` and pressure `p`, kg.
    fn saturated_at(&self, e: f64, p: f64) -> f64 {
        if e >= p {
            return f64::INFINITY;
        }
        e / (p - e) * self.dry_gas_constant() / R_VAPOUR
    }

    /// Temperature and the water's split at a pressure: vapour up to saturation, condensate past
    /// it. `hint` is a temperature to start looking from.
    fn thermo(&self, p: f64, hint: f64) -> Thermo {
        let c = self.dry_heat_capacity() + self.spray * C_LIQUID;
        let w = self.water;
        // With every bit of the water as vapour the temperature follows directly; if the parcel
        // can hold it all there, that's the answer.
        let unsaturated = (self.enthalpy - w * L0) / (c + w * CP_VAPOUR);
        if unsaturated > 120.0 && w <= self.saturated_at(condensing_pressure(unsaturated), p) {
            return Thermo {
                temperature: unsaturated,
                vapour: w,
                condensate: 0.0,
                volume: (self.dry_gas_constant() + w * R_VAPOUR) * unsaturated / p,
                mass: self.mass(),
            };
        }
        let vapour_at = |t: f64| self.saturated_at(condensing_pressure(t), p).min(w);
        let enthalpy = |t: f64| {
            let v = vapour_at(t);
            c * t + v * (CP_VAPOUR * t + L0) + (w - v) * condensate_enthalpy(t) - self.enthalpy
        };
        let t = solve(enthalpy, 120.0, 6_000.0, hint, 1e-5);
        let vapour = vapour_at(t);
        Thermo {
            temperature: t,
            vapour,
            condensate: w - vapour,
            volume: (self.dry_gas_constant() + vapour * R_VAPOUR) * t / p,
            mass: self.mass(),
        }
    }

    /// The temperature a wet drop settles at in this parcel: where the heat the gas gives it pays
    /// for what evaporates (the psychrometric balance, heat and vapour diffusing alike).
    fn wet_bulb(&self, th: &Thermo, p: f64, hint: f64) -> f64 {
        let dry = self.air + self.gas + self.alumina + self.soot;
        let cp = self.dry_heat_capacity() / dry;
        let r = th.vapour / dry;
        let balance = |t: f64| {
            let latent = L0 + (CP_VAPOUR - C_LIQUID) * t;
            let saturated = self.saturated_at(saturation_pressure(t), p) / dry;
            latent * (saturated - r).min(1e3) - cp * (th.temperature - t)
        };
        solve(balance, 150.0, th.temperature.max(150.0), hint, 1e-3)
    }

    fn absorb(&mut self, o: &Parcel) {
        self.air += o.air;
        self.gas += o.gas;
        self.gas_r += o.gas_r;
        self.gas_cp += o.gas_cp;
        self.water += o.water;
        self.spray += o.spray;
        self.drops += o.drops;
        self.alumina += o.alumina;
        self.soot += o.soot;
        self.nuclei += o.nuclei;
        self.enthalpy += o.enthalpy;
    }

    /// A kilogram of this parcel's gas and condensate (without the deluge's drops, at `t`) mixed
    /// with a kilogram of `air`, `g` of the way from the air to the parcel (past it for g > 1). None
    /// where that would take more of something than the two have between them.
    fn diluted(&self, air: &Parcel, g: f64, t: f64) -> Option<Parcel> {
        let m = self.mass() - self.spray;
        let enthalpy = self.enthalpy - self.spray * C_LIQUID * t;
        let mix = |own: f64, theirs: f64| theirs + g * (own / m - theirs);
        let out = Parcel {
            air: mix(self.air, air.air),
            gas: mix(self.gas, 0.0),
            gas_r: mix(self.gas_r, 0.0),
            gas_cp: mix(self.gas_cp, 0.0),
            water: mix(self.water, air.water),
            spray: 0.0,
            drops: 0.0,
            alumina: mix(self.alumina, 0.0),
            soot: mix(self.soot, 0.0),
            nuclei: mix(self.nuclei, air.nuclei),
            enthalpy: mix(enthalpy, air.enthalpy),
        };
        (out.air >= 0.0 && out.water >= 0.0 && out.nuclei >= 0.0).then_some(out)
    }
}

/// The air at a height over the pad: pressure, density, temperature, the vapour's share of moist
/// air by mass, and the wind (east, north, up).
#[derive(Clone, Copy, Debug)]
struct Ambient {
    pressure: f64,
    density: f64,
    temperature: f64,
    humidity: f64,
    wind: DVec3,
}

/// The air over the pad, tabulated every `AIR_STEP` m from the ground to `AIR_TOP`: the cloud asks
/// for it at every step of every parcel.
struct Air {
    rows: Vec<Ambient>,
}

const AIR_STEP: f64 = 5.0;
const AIR_TOP: f64 = COLUMN_TOP + 10_000.0;

impl Air {
    fn new(atmosphere: &Atmosphere, pad_alt: f64) -> Self {
        let n = (AIR_TOP / AIR_STEP) as usize + 1;
        let rows = (0..n)
            .map(|i| {
                let z = pad_alt + i as f64 * AIR_STEP;
                let a = atmosphere.at(z);
                let e = atmosphere.vapour_pressure(z).min(0.99 * a.pressure);
                let (east, north) = atmosphere.wind(z);
                let mixing = e / (a.pressure - e) * R_AIR / R_VAPOUR;
                Ambient {
                    pressure: a.pressure,
                    // Moist air: the dry air's partial pressure and the vapour's.
                    density: (a.pressure - e) / (R_AIR * a.temperature) + e / (R_VAPOUR * a.temperature),
                    temperature: a.temperature,
                    humidity: mixing / (1.0 + mixing),
                    wind: DVec3::new(east, north, 0.0),
                }
            })
            .collect();
        Air { rows }
    }

    fn at(&self, height: f64) -> Ambient {
        let x = (height.max(0.0) / AIR_STEP).min((self.rows.len() - 2) as f64);
        let i = x as usize;
        let f = x - i as f64;
        let (a, b) = (&self.rows[i], &self.rows[i + 1]);
        let lerp = |p: f64, q: f64| p + (q - p) * f;
        Ambient {
            pressure: lerp(a.pressure, b.pressure),
            density: lerp(a.density, b.density),
            temperature: lerp(a.temperature, b.temperature),
            humidity: lerp(a.humidity, b.humidity),
            wind: a.wind.lerp(b.wind, f),
        }
    }
}

/// Ambient air of this mass, as a parcel.
fn air_parcel(a: &Ambient, mass: f64) -> Parcel {
    let water = mass * a.humidity;
    let dry = mass - water;
    Parcel {
        air: dry,
        water,
        nuclei: mass * AIR_NUCLEI,
        enthalpy: dry * CP_AIR * a.temperature + water * (CP_VAPOUR * a.temperature + L0),
        ..Parcel::default()
    }
}

/// Terminal fall speed of water drops at sea level (Gunn & Kinzer 1949), diameter mm and m/s.
const FALL: [(f64, f64); 21] = [
    (0.1, 0.27),
    (0.2, 0.72),
    (0.3, 1.17),
    (0.4, 1.62),
    (0.5, 2.06),
    (0.6, 2.47),
    (0.7, 2.87),
    (0.8, 3.27),
    (0.9, 3.67),
    (1.0, 4.03),
    (1.2, 4.64),
    (1.4, 5.17),
    (1.6, 5.65),
    (1.8, 6.09),
    (2.0, 6.49),
    (2.5, 7.42),
    (3.0, 8.06),
    (3.5, 8.58),
    (4.0, 8.83),
    (5.0, 9.09),
    (6.0, 9.17),
];

/// How fast a drop of this radius (m) falls through air of this density, m/s: Stokes's law for the
/// smallest, scaled to meet Gunn & Kinzer's measurements, and faster in thinner air as (ρ₀/ρ)^0.4.
fn fall_speed(radius: f64, density: f64) -> f64 {
    let d = 2e3 * radius;
    let sea = if d <= FALL[0].0 {
        FALL[0].1 * (d / FALL[0].0).powi(2)
    } else {
        let i = FALL.partition_point(|f| f.0 <= d).clamp(1, FALL.len() - 1);
        let ((d0, v0), (d1, v1)) = (FALL[i - 1], FALL[i]);
        (v0 + (v1 - v0) * (d - d0) / (d1 - d0)).min(FALL[FALL.len() - 1].1)
    };
    sea * (1.204 / density).powf(0.4)
}

/// Air's dynamic viscosity, Pa·s (Sutherland's law).
fn viscosity(t: f64) -> f64 {
    1.716e-5 * (t / 273.15).powf(1.5) * (273.15 + 110.4) / (t + 110.4)
}

/// Water vapour's diffusivity in air, m²/s (Pruppacher & Klett's fit).
fn diffusivity(t: f64, p: f64) -> f64 {
    2.11e-5 * (t / 273.15).powf(1.94) * (101_325.0 / p)
}

/// What a parcel is part of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Exhaust turned out along the ground: the ground cloud.
    Ground,
    /// Exhaust left in the air where its jet gave out: a stretch of the column, `length` m long
    /// along `along`.
    Column { along: DVec3, length: f64 },
}

/// A live parcel and how it moves.
#[derive(Clone, Copy, Debug)]
struct Body {
    parcel: Parcel,
    kind: Kind,
    /// East, north, up from the pad, m; m/s.
    position: DVec3,
    velocity: DVec3,
    /// Air a jet parcel takes in per metre it moves through the air, kg/m; none once it's a
    /// thermal.
    jet: Option<f64>,
    /// When it was released, s.
    born: f64,
    thermo: Thermo,
    radius: f64,
    /// The step it can take next, s, and the deluge's drops' last temperature, K.
    dt: f64,
    wet: f64,
}

impl Body {
    fn new(parcel: Parcel, kind: Kind, position: DVec3, jet: Option<f64>, born: f64, a: &Ambient) -> Self {
        let mut b = Body {
            parcel,
            kind,
            position,
            velocity: a.wind,
            jet,
            born,
            thermo: parcel.thermo(a.pressure, 1_000.0),
            radius: 0.0,
            dt: 1e-3,
            wet: a.temperature,
        };
        b.radius = b.size();
        b
    }

    /// Radius of the sphere holding its volume, or of its slice of the column: a cylinder whose
    /// neighbours carry on from either end.
    fn size(&self) -> f64 {
        let v = self.thermo.volume;
        match self.kind {
            Kind::Ground => radius(v),
            Kind::Column { length, .. } => (v / (PI * length)).sqrt(),
        }
    }

    /// The surface it takes air in through: what of the sphere is above the ground, or the
    /// slice's side.
    fn surface(&self) -> f64 {
        let r = self.radius;
        match self.kind {
            Kind::Ground => 4.0 * PI * r * r * ((r + self.position.z) / (2.0 * r)).clamp(0.0, 1.0),
            Kind::Column { length, .. } => 2.0 * PI * r * length,
        }
    }

    fn spray_radius(&self) -> f64 {
        if self.parcel.drops <= 0.0 {
            return 0.0;
        }
        (3.0 * self.parcel.spray / (4.0 * PI * WATER_DENSITY * self.parcel.drops)).cbrt()
    }
}

/// One drawn piece of the cloud: a capsule from `tail` to `head` (offsets from its body's centre,
/// in that body's radii when they were taken) of radius `radius` (likewise), carried by the body
/// it belongs to and scaled with it.
#[derive(Clone, Copy, Debug)]
struct Lump {
    body: usize,
    head: DVec3,
    tail: DVec3,
    radius: f64,
    /// Until it merges, a lump is its parcel.
    own: bool,
}

/// Fields of each lump in a sample of the record.
pub const CLOUD_FIELDS: [&str; 13] = [
    "headX",
    "headY",
    "headZ",
    "tailX",
    "tailY",
    "tailZ",
    "radius",
    "condensate",
    "spray",
    "alumina",
    "soot",
    "temperature",
    "column",
];
const STRIDE: usize = CLOUD_FIELDS.len();

/// The cloud over time: every lump at every sample. Positions east, north and up from the pad (m);
/// what the lump holds of its parcel, shared among the parcel's lumps by their volumes: the
/// extinction cross-sections of the condensate and of the deluge's drops (m², extinction
/// coefficient times volume), and alumina and soot (kg); the parcel's temperature, K; 1 while the
/// parcel is a slice of the column, else 0. A lump not yet released has radius 0.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudInfo {
    pub lumps: usize,
    pub fields: Vec<&'static str>,
    pub times: Vec<f64>,
    /// The stack's exhaust jet at each firing.
    pub jet: Vec<JetSample>,
}

/// How far behind the engines' exits the exhaust is still a jet: to where it gives out and the
/// column begins, or to the ground while it reaches it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct JetSample {
    /// s from liftoff.
    pub t: f64,
    /// m behind the exits; 0 once it no longer feeds the column.
    pub reach: f64,
    /// Where it ends, east, north and up from the pad, m.
    pub end: [f64; 3],
}

#[derive(Clone, Debug, Default)]
pub struct CloudRecord {
    pub info: CloudInfo,
    pub data: Vec<f32>,
}

/// What the stack burns at one moment, from the flight.
#[derive(Clone, Debug)]
pub struct Firing {
    pub t: f64,
    /// East, north, up of the engines' exits from the pad, m.
    pub position: DVec3,
    /// The vehicle's long axis, nose-ward (east, north, up), and its velocity over the ground, m/s.
    pub axis: DVec3,
    pub velocity: DVec3,
    /// Mass flow per propellant burnt, kg/s, and the summed thrust, N.
    pub flows: Vec<(Propellant, f64)>,
    pub thrust: f64,
    /// Across the engines' exits taken together (area-equivalent), m.
    pub exit_diameter: f64,
}

/// Seconds between parcels released low down; above `SPARSE` m they come half as often, and above
/// `COLUMN_TOP` m none come at all.
pub const RELEASE: f64 = 0.5;
const SPARSE: f64 = 3_000.0;
pub const COLUMN_TOP: f64 = 20_000.0;
/// Share of the exhaust's heat its plume radiates away before mixing: for gas alone, and for a
/// solid motor's alumina-laden plume, up to a quarter (Goldford et al. 1977, NASA CR-2923).
pub const RADIATED_GAS: f64 = 0.1;
pub const RADIATED_SOLID: f64 = 0.25;
/// Directions a jet hitting the open deck spreads along.
const RADIAL: usize = 5;
/// Share of the jet's momentum kept through a turn onto the ground or the deflector.
const TURNED: f64 = 0.7;
/// Drop radius of deluge water the jet carries through the trench (atomised: the Shuttle's ground
/// cloud rained out drops of 200–300 µm, Anderson & Keller 1983), and of water sprayed over the
/// deck, m.
const ATOMISED: f64 = 125e-6;
const SPRAYED: f64 = 0.5e-3;
/// Dissipation rate of the air's own turbulence, m²/s³: what keeps a stalled cloud growing, at
/// the speed (ε·R)^⅓ eddies its own size stir it with.
const TURBULENCE: f64 = 1e-3;
/// Record samples: every quarter second to 30 s, every second to 3 min, every 5 s after.
const SAMPLES: [(f64, f64); 3] = [(30.0, 0.25), (180.0, 1.0), (f64::INFINITY, 5.0)];
/// The cloud is followed this long after liftoff, s.
pub const CLOUD_END: f64 = 1_200.0;
/// The longest step a parcel takes, s.
const MAX_STEP: f64 = 2.0;
/// Mixtures sampled across a parcel for what condenses in it.
const MIXTURES: usize = 8;

/// The jet's momentum diameter: the round jet of air density carrying this mass flow and thrust.
fn momentum_diameter(flow: f64, thrust: f64, density: f64) -> f64 {
    2.0 * flow / (PI * thrust * density).sqrt()
}

/// Exhaust per kilogram burnt, averaged over what's burning.
fn mixed_products(flows: &[(Propellant, f64)]) -> (f64, Products) {
    let total: f64 = flows.iter().map(|f| f.1).sum();
    let mut out = Products {
        water: 0.0,
        gas: 0.0,
        gas_r: 0.0,
        gas_cp: 0.0,
        alumina: 0.0,
        soot: 0.0,
        oxygen: 0.0,
        heat: 0.0,
    };
    if total <= 0.0 {
        return (0.0, out);
    }
    for &(p, flow) in flows {
        let w = flow / total;
        let q = products(p);
        out.water += w * q.water;
        out.gas += w * q.gas;
        out.gas_r += w * q.gas_r;
        out.gas_cp += w * q.gas_cp;
        out.alumina += w * q.alumina;
        out.soot += w * q.soot;
        out.oxygen += w * q.oxygen;
        out.heat += w * q.heat;
    }
    (total, out)
}

/// The exhaust of `burnt` kg after it has burnt out in `air` kg of ambient air, with heat `heat`
/// (J) still in it, and `deluge` kg of water in drops of radius `drop`.
fn exhaust_parcel(q: &Products, burnt: f64, a: &Ambient, air: f64, heat: f64, deluge: f64, drop: f64) -> Parcel {
    let mut p = air_parcel(a, air);
    // The oxygen it burns comes out of the air.
    p.air -= q.oxygen * burnt;
    p.enthalpy -= q.oxygen * burnt * CP_AIR * a.temperature;
    p.gas += q.gas * burnt;
    p.gas_r += q.gas_r * burnt;
    p.gas_cp += q.gas_cp * burnt;
    p.water += q.water * burnt;
    p.alumina += q.alumina * burnt;
    p.soot += q.soot * burnt;
    p.nuclei += (q.alumina * ALUMINA_NUCLEI + q.soot * SOOT_NUCLEI) * burnt;
    if deluge > 0.0 {
        p.spray = deluge;
        p.drops = deluge / (4.0 / 3.0 * PI * drop.powi(3) * WATER_DENSITY);
    }
    let products = (q.gas_cp + q.alumina * C_ALUMINA + q.soot * C_SOOT) * T_REF + q.water * (CP_VAPOUR * T_REF + L0);
    p.enthalpy += burnt * products + heat + deluge * C_LIQUID * a.temperature;
    p
}

/// The Morton length M^¾/B^½ of a jet: how far its momentum carries it before its buoyancy takes
/// over, m. M and B per unit density: thrust over the air's density, and g times the heat flux
/// over the air's heat capacity.
fn morton_length(thrust: f64, buoyancy: f64, density: f64) -> f64 {
    if buoyancy <= 0.0 {
        return f64::INFINITY;
    }
    (thrust / density).powf(0.75) / buoyancy.sqrt()
}

/// What the source needs to know about the pad and the air, per firing.
struct Source<'a> {
    air: &'a Air,
    pad: &'a Pad,
    /// Heat the plume radiates away before it mixes, as a share.
    radiated: f64,
}

impl Source<'_> {
    /// How far the jet goes against its buoyancy in the air at this height, m.
    fn penetration(&self, flow: f64, q: &Products, thrust: f64, height: f64) -> f64 {
        let a = self.air.at(height);
        let heat = flow * q.heat * (1.0 - self.radiated);
        let buoyancy = G0 * heat / (a.density * CP_AIR * a.temperature);
        PENETRATION * morton_length(thrust, buoyancy, a.density)
    }

    /// How far behind the exits the exhaust of `f` is still a jet, m: to where it stops
    /// penetrating, as `release` leaves the column there, or to the ground before that.
    fn reach(&self, f: &Firing) -> f64 {
        let (flow, q) = mixed_products(&f.flows);
        let height = f.position.z.max(0.0);
        if flow <= 0.0 || f.thrust <= 0.0 || height >= COLUMN_TOP {
            return 0.0;
        }
        let ground = if f.axis.z > 1e-3 {
            height / f.axis.z
        } else {
            f64::INFINITY
        };
        self.penetration(flow, &q, f.thrust, height).min(ground)
    }

    /// The bodies the exhaust of `f` over `dt` seconds makes, with the deluge water `trench` and
    /// `deck` (kg/s) it runs into, released at `t`.
    fn release(&self, f: &Firing, dt: f64, trench: f64, deck: f64, t: f64) -> Vec<Body> {
        let (flow, q) = mixed_products(&f.flows);
        if flow <= 0.0 || f.thrust <= 0.0 {
            return Vec::new();
        }
        let height = f.position.z.max(0.0);
        let reach = self.penetration(flow, &q, f.thrust, 0.0);
        let grounded = 1.0 - smoothstep(0.75 * reach, 1.25 * reach, height);
        let heat = flow * q.heat * (1.0 - self.radiated);
        let mut out = Vec::new();
        if grounded > 0.0 {
            self.ground(
                f,
                flow,
                &q,
                heat * grounded * dt,
                grounded * dt,
                trench,
                deck,
                t,
                &mut out,
            );
        }
        if grounded < 1.0 && height < COLUMN_TOP {
            // The jet gives out where it stops penetrating, behind the vehicle; what it took in on
            // the way is in it, and it's left with the wind's speed.
            let depth = self.penetration(flow, &q, f.thrust, height);
            let at = f.position - f.axis * depth;
            let a = self.air.at(at.z);
            let d_s = momentum_diameter(flow, f.thrust, a.density);
            let burnt = flow * (1.0 - grounded) * dt;
            let taken = burnt * (JET_ENTRAINMENT * depth / d_s).max(1.0);
            let air = (taken - burnt).max(q.oxygen * burnt / AIR_OXYGEN);
            let parcel = exhaust_parcel(&q, burnt, &a, air, heat * (1.0 - grounded) * dt, 0.0, SPRAYED);
            // Its slice of the column is as long as the vehicle climbed meanwhile.
            let path = f.velocity * dt;
            let kind = Kind::Column {
                along: path.normalize_or(DVec3::Z),
                length: path.length().max(1.0),
            };
            out.push(Body::new(parcel, kind, at, None, t, &a));
        }
        out
    }

    /// The parcels of what reaches the ground: `heat` J and `seconds` of the firing's flow, which
    /// runs into `trench` and `deck` kg/s of water.
    #[allow(clippy::too_many_arguments)]
    fn ground(
        &self,
        f: &Firing,
        flow: f64,
        q: &Products,
        heat: f64,
        seconds: f64,
        trench: f64,
        deck: f64,
        t: f64,
        out: &mut Vec<Body>,
    ) {
        let height = f.position.z.max(0.0);
        let a = self.air.at(0.0);
        let d_s = momentum_diameter(flow, f.thrust, a.density);
        // The trench takes what of the jet falls within its opening; the rest spreads over the
        // deck. Each part carries off the water it runs into in proportion: the trench's, and the
        // deck's sprayed onto the jet above it.
        let jet_radius = 0.5 * f.exit_diameter + 0.2 * height;
        let into_trench = match self.pad.opening {
            Some(w) if !self.pad.exits.is_empty() => ((0.5 * w / jet_radius).powi(2)).min(1.0),
            _ => 0.0,
        };
        let mut put = |share: f64, path: f64, direction: DVec3, at: DVec3, water: f64, drop: f64| {
            if share <= 0.0 {
                return;
            }
            let burnt = flow * share * seconds;
            // Air taken in along the way down and out, and at least what the exhaust burns.
            let taken = burnt * (JET_ENTRAINMENT * path / d_s).max(1.0);
            let air = (taken - burnt).max(q.oxygen * burnt / AIR_OXYGEN);
            let parcel = exhaust_parcel(q, burnt, &a, air, heat * share, water * share * seconds, drop);
            let mut b = Body::new(parcel, Kind::Ground, at, Some(JET_ENTRAINMENT * burnt / d_s), t, &a);
            b.position.z = b.radius;
            b.velocity = direction * TURNED * f.thrust * share * seconds / b.thermo.mass;
            out.push(b);
        };
        let total_share: f64 = self.pad.exits.iter().map(|e| e.share).sum::<f64>().max(1e-9);
        for e in &self.pad.exits {
            let s = e.share / total_share;
            let dir = azimuth(e.azimuth_deg);
            let path = height + self.pad.depth + e.distance;
            put(into_trench * s, path, dir, dir * e.distance, trench + deck, ATOMISED);
        }
        for i in 0..RADIAL {
            let dir = azimuth(360.0 * (i as f64 + 0.5) / RADIAL as f64);
            let at = DVec3::new(f.position.x, f.position.y, 0.0) + dir * jet_radius;
            let share = (1.0 - into_trench) / RADIAL as f64;
            put(share, height + jet_radius, dir, at, deck, SPRAYED);
        }
    }
}

/// Unit vector along the ground toward an azimuth, deg from north.
fn azimuth(deg: f64) -> DVec3 {
    let (s, c) = deg.to_radians().sin_cos();
    DVec3::new(s, c, 0.0)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn radius(volume: f64) -> f64 {
    (3.0 * volume / (4.0 * PI)).cbrt()
}

/// Exhaust from `firings` (in time order, `RELEASE` s apart or closer) turned into the cloud.
/// `heat_lost` is the share of the exhaust's heat radiated by the plume before it mixes.
pub fn simulate(atmosphere: &Atmosphere, pad: &Pad, pad_alt: f64, firings: &[Firing], heat_lost: f64) -> CloudRecord {
    run(atmosphere, pad, pad_alt, firings, heat_lost, &mut |_, _, _| {})
}

/// Sees the parcels and the air at every sample.
type Watch<'a> = &'a mut dyn FnMut(f64, &[Option<Body>], &Air);

/// The cloud's record; `watch` sees the parcels and the air at every sample.
fn run(
    atmosphere: &Atmosphere,
    pad: &Pad,
    pad_alt: f64,
    firings: &[Firing],
    heat_lost: f64,
    watch: Watch,
) -> CloudRecord {
    let (Some(first), Some(last)) = (firings.first(), firings.last()) else {
        return CloudRecord::default();
    };
    let air = Air::new(atmosphere, pad_alt);
    let source = Source {
        air: &air,
        pad,
        radiated: heat_lost,
    };
    let mut bodies: Vec<Option<Body>> = Vec::new();
    let mut lumps: Vec<Lump> = Vec::new();
    let mut times = Vec::new();
    let mut data: Vec<Vec<[f32; STRIDE]>> = Vec::new();
    let mut t = first.t;
    let mut next_release = first.t;
    let mut next_sample = first.t;
    let mut fi = 0;
    loop {
        while next_release <= t + 1e-9 && next_release <= last.t {
            while fi + 1 < firings.len() && firings[fi + 1].t <= next_release + 1e-9 {
                fi += 1;
            }
            let f = &firings[fi];
            let interval = if f.position.z > SPARSE { 2.0 * RELEASE } else { RELEASE };
            let (trench, deck) = pad.water_at(next_release);
            for b in source.release(f, interval, trench, deck, next_release) {
                lumps.push(Lump {
                    body: bodies.len(),
                    head: DVec3::ZERO,
                    tail: DVec3::ZERO,
                    radius: 1.0,
                    own: true,
                });
                bodies.push(Some(b));
            }
            next_release += interval;
        }
        if t >= next_sample - 1e-9 {
            times.push(t);
            data.push(sample(&air, &bodies, &lumps, t));
            watch(t, &bodies, &air);
            next_sample = t + SAMPLES.iter().find(|s| t < s.0).map_or(5.0, |s| s.1);
        }
        if t >= CLOUD_END {
            break;
        }
        // Parcels step on their own between releases and samples, each as finely as it needs;
        // they meet only here.
        let mut next = next_sample.min(t + MAX_STEP);
        if next_release <= last.t {
            next = next.min(next_release);
        }
        for b in bodies.iter_mut().flatten() {
            advance(b, &air, next - t);
        }
        t = next;
        merge(&mut bodies, &mut lumps, &air, t);
    }
    let n = lumps.len();
    let mut flat = Vec::with_capacity(data.len() * n * STRIDE);
    for row in &data {
        for i in 0..n {
            flat.extend_from_slice(row.get(i).unwrap_or(&[0.0; STRIDE]));
        }
    }
    CloudRecord {
        info: CloudInfo {
            lumps: n,
            fields: CLOUD_FIELDS.to_vec(),
            times,
            jet: firings
                .iter()
                .map(|f| {
                    let reach = source.reach(f);
                    JetSample {
                        t: f.t,
                        reach,
                        end: (f.position - f.axis * reach).to_array(),
                    }
                })
                .collect(),
        },
        data: flat,
    }
}

/// Air the parcel takes in, kg/s: along its path while it's a jet, through its surface once it's a
/// thermal, and by the air's own eddies either way.
fn entrainment(b: &Body, a: &Ambient) -> f64 {
    let rel = (b.velocity - a.wind).length();
    let surface = b.surface();
    let stirring = (TURBULENCE * b.radius).cbrt();
    let flow = match b.jet {
        Some(per_metre) => per_metre * rel,
        None => ALPHA * a.density * surface * rel,
    };
    flow + ALPHA * a.density * surface * stirring
}

fn advance(b: &mut Body, air: &Air, span: f64) {
    let mut left = span;
    while left > 1e-9 {
        let dt = b.dt.min(left);
        step(b, air, dt);
        left -= dt;
    }
}

/// Moves a parcel on by `dt` and sets the step it can take next: short enough that it moves no
/// more than a tenth of its size through the air, grows by no more than a twentieth, and loses no
/// more than a fifth of its spray.
fn step(b: &mut Body, air: &Air, dt: f64) {
    let a = air.at(b.position.z);
    let th = b.thermo;
    let rel = b.velocity - a.wind;
    let taken = entrainment(b, &a) * dt;
    // Climbing, the parcel expands with the air's falling pressure: dH = V·dp.
    let work = -th.volume * a.density * G0 * b.velocity.z * dt;
    let buoyancy = G0 * (a.density * th.volume - th.mass);
    // The entrained air brings the wind's momentum and none upward.
    b.velocity += (DVec3::Z * buoyancy * dt - rel * taken) / th.mass;
    b.position += b.velocity * dt;
    if b.position.z < 0.0 {
        // The ground turns it aside.
        b.position.z = 0.0;
        b.velocity.z = b.velocity.z.max(0.0);
    }
    b.parcel.absorb(&air_parcel(&a, taken));
    b.parcel.enthalpy += work;
    let spray_time = spray(b, &a, dt);
    b.thermo = b.parcel.thermo(a.pressure, th.temperature);
    b.radius = b.size();
    // A jet becomes a thermal once its buoyancy could carry it as fast as its momentum still does,
    // or already carries it faster.
    if b.jet.is_some() {
        let th = &b.thermo;
        let lightness = (a.density * th.volume - th.mass).max(0.0) / (a.density * th.volume);
        let lift = (G0 * lightness * b.radius).sqrt();
        let along = (b.velocity - a.wind).truncate().length();
        if along < (2.0 * lift).max(b.velocity.z) {
            b.jet = None;
        }
    }
    let rel = (b.velocity - a.wind).length() + 1e-6;
    let mut next = (0.1 * b.radius / rel).min(0.05 * b.thermo.mass / entrainment(b, &a).max(1e-9));
    next = next.min(0.2 * spray_time).min(MAX_STEP);
    b.dt = next.max(1e-4);
}

/// The deluge's drops evaporate, at the rate vapour diffuses off them at the wet-bulb temperature,
/// ventilated as they fall (the d² law with Frössling's 1 + 0.3·Re^½·Sc^⅓), and no further than
/// would saturate the parcel at that temperature; and they fall out of its bottom. Returns how
/// long the spray would last at these rates, s.
fn spray(b: &mut Body, a: &Ambient, dt: f64) -> f64 {
    if b.parcel.spray <= 0.0 || b.parcel.drops <= 0.0 {
        return f64::INFINITY;
    }
    let th = b.thermo;
    let r = b.spray_radius();
    let fall = fall_speed(r, a.density);
    let p = &mut b.parcel;
    let wet = p.wet_bulb(&th, a.pressure, b.wet);
    b.wet = wet;
    let film = 0.5 * (th.temperature + wet);
    let surface = saturation_pressure(wet).min(a.pressure) / (R_VAPOUR * wet);
    let around = th.vapour / th.volume;
    let mut lifetime = f64::INFINITY;
    if surface > around {
        let reynolds = 2.0 * r * fall * a.density / viscosity(film);
        let vent = 1.0 + 0.3 * reynolds.sqrt() * 0.63_f64.cbrt();
        lifetime = WATER_DENSITY * r * r / (3.0 * diffusivity(film, a.pressure) * (surface - around) * vent);
        let room = (p.saturated_at(saturation_pressure(wet), a.pressure) - th.vapour).max(0.0);
        let gone = (p.spray * (1.0 - (-dt / lifetime).exp())).min(room).min(p.spray);
        // Smaller drops, as many of them, until they're gone.
        p.spray -= gone;
        p.water += gone;
        if p.spray <= 1e-9 * p.mass() {
            p.water += p.spray;
            p.spray = 0.0;
            p.drops = 0.0;
        }
    }
    let out = (0.75 * fall / b.radius * dt).min(1.0);
    let lost = p.spray * out;
    p.enthalpy -= lost * C_LIQUID * th.temperature;
    p.spray -= lost;
    p.drops -= p.drops * out;
    lifetime.min(b.radius / fall)
}

/// Thermals that have run into each other become one: what they hold and their momentum add up.
/// The ground cloud takes in a stretch of column once it has wholly engulfed it; the column's
/// stretches, side by side along it, stay apart, as does the column above the cloud (merging what
/// rose from different heights into one parcel would mix air of different potential temperature).
fn merge(bodies: &mut [Option<Body>], lumps: &mut [Lump], air: &Air, t: f64) {
    let n = bodies.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let (Some(a), Some(b)) = (&bodies[i], &bodies[j]) else {
                continue;
            };
            if a.jet.is_some() || b.jet.is_some() {
                continue;
            }
            let apart = a.position.distance(b.position);
            let engulfs = |cloud: &Body, column: &Body| match column.kind {
                Kind::Column { length, .. } => apart + column.radius + 0.5 * length < cloud.radius,
                Kind::Ground => false,
            };
            let joins = match (a.kind, b.kind) {
                (Kind::Ground, Kind::Ground) => apart < a.radius.max(b.radius),
                (Kind::Ground, Kind::Column { .. }) => engulfs(a, b),
                (Kind::Column { .. }, Kind::Ground) => engulfs(b, a),
                _ => false,
            };
            if !joins {
                continue;
            }
            let (a, b) = (*a, *b);
            let (ma, mb) = (a.thermo.mass, b.thermo.mass);
            let mut parcel = a.parcel;
            parcel.absorb(&b.parcel);
            let position = (a.position * ma + b.position * mb) / (ma + mb);
            let velocity = (a.velocity * ma + b.velocity * mb) / (ma + mb);
            let hint = (a.thermo.temperature * ma + b.thermo.temperature * mb) / (ma + mb);
            let thermo = parcel.thermo(air.at(position.z).pressure, hint);
            let mut merged = Body {
                parcel,
                kind: Kind::Ground,
                position,
                velocity,
                jet: None,
                born: a.born.min(b.born),
                thermo,
                radius: 0.0,
                dt: a.dt.min(b.dt),
                wet: a.wet.min(b.wet),
            };
            merged.radius = merged.size();
            // Every lump either carried keeps its place and size, now carried by the merged one.
            for l in lumps.iter_mut().filter(|l| l.body == i || l.body == j) {
                let owner = if l.body == i { &a } else { &b };
                let (head, tail, r) = place(l, owner, t);
                l.head = (head - merged.position) / merged.radius;
                l.tail = (tail - merged.position) / merged.radius;
                l.radius = r / merged.radius;
                l.body = i;
                l.own = false;
            }
            bodies[i] = Some(merged);
            bodies[j] = None;
        }
    }
}

/// Where a lump is now: its capsule's head and tail (m from the pad) and radius (m).
fn place(l: &Lump, b: &Body, t: f64) -> (DVec3, DVec3, f64) {
    if l.own {
        return match b.kind {
            // Streaked back along its path over the time between releases, as the stream it's part
            // of, but no further back than where it was released.
            Kind::Ground => {
                let tail = b.position - b.velocity * RELEASE.min(t - b.born).max(0.0);
                (b.position, tail, b.radius)
            }
            Kind::Column { along, length } => {
                let half = along * 0.5 * length;
                (b.position + half, b.position - half, b.radius)
            }
        };
    }
    (
        b.position + l.head * b.radius,
        b.position + l.tail * b.radius,
        l.radius * b.radius,
    )
}

/// Extinction coefficient of what's condensed in a parcel, m⁻¹. The parcel is no more mixed than
/// turbulence makes it: it holds every mixture from the air around it to twice its own departure
/// from that air (or as far as its makeup allows), evenly, so its moister, cooler fringes may fog
/// where its mean would be clear, as a breath does. In each, the condensate shares itself among the
/// nuclei there.
fn condensate_extinction(b: &Body, a: &Ambient) -> f64 {
    let around = air_parcel(a, 1.0);
    let mut sum = 0.0;
    let mut count = 0;
    let mut hint = b.thermo.temperature;
    for k in 0..MIXTURES {
        let g = 2.0 * (k as f64 + 0.5) / MIXTURES as f64;
        let Some(mix) = b.parcel.diluted(&around, g, b.thermo.temperature) else {
            continue;
        };
        let th = mix.thermo(a.pressure, hint);
        hint = th.temperature;
        count += 1;
        if th.condensate <= 0.0 || mix.nuclei <= 0.0 {
            continue;
        }
        let density = if th.temperature < FREEZING {
            ICE_DENSITY
        } else {
            WATER_DENSITY
        };
        let r = (3.0 * th.condensate / (4.0 * PI * density * mix.nuclei)).cbrt();
        sum += 0.75 * EXTINCTION_EFFICIENCY * th.condensate / (density * r) / th.volume;
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

fn sample(air: &Air, bodies: &[Option<Body>], lumps: &[Lump], t: f64) -> Vec<[f32; STRIDE]> {
    let placed: Vec<Option<(DVec3, DVec3, f64)>> = lumps
        .iter()
        .map(|l| bodies[l.body].as_ref().map(|b| place(l, b, t)))
        .collect();
    // The volume each parcel's lumps fill between them, to share out what it holds.
    let mut filled = vec![0.0; bodies.len()];
    for (l, p) in lumps.iter().zip(&placed) {
        if let Some((head, tail, r)) = p {
            filled[l.body] += capsule_volume(*head, *tail, *r);
        }
    }
    let state: Vec<Option<(f64, f64)>> = bodies
        .iter()
        .map(|b| {
            b.map(|b| {
                let a = air.at(b.position.z);
                let r = b.spray_radius();
                let spray = if r > 0.0 {
                    0.75 * EXTINCTION_EFFICIENCY * b.parcel.spray / (WATER_DENSITY * r)
                } else {
                    0.0
                };
                (condensate_extinction(&b, &a) * b.thermo.volume, spray)
            })
        })
        .collect();
    lumps
        .iter()
        .zip(&placed)
        .map(|(l, p)| {
            let (Some(b), Some((condensate, spray)), Some((head, tail, r))) = (bodies[l.body], state[l.body], *p)
            else {
                return [0.0; STRIDE];
            };
            let share = capsule_volume(head, tail, r) / filled[l.body];
            [
                head.x as f32,
                head.y as f32,
                head.z as f32,
                tail.x as f32,
                tail.y as f32,
                tail.z as f32,
                r as f32,
                (condensate * share) as f32,
                (spray * share) as f32,
                (b.parcel.alumina * share) as f32,
                (b.parcel.soot * share) as f32,
                b.thermo.temperature as f32,
                if matches!(b.kind, Kind::Column { .. }) {
                    1.0
                } else {
                    0.0
                },
            ]
        })
        .collect()
}

fn capsule_volume(head: DVec3, tail: DVec3, r: f64) -> f64 {
    PI * r * r * (head.distance(tail) + 4.0 / 3.0 * r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::{TrenchExit, Water, WaterInto};

    /// Virtual potential temperature at a height, K.
    fn theta_v(air: &Air, z: f64) -> f64 {
        let a = air.at(z);
        let mixing = a.humidity / (1.0 - a.humidity);
        a.temperature * (1.0 + 0.608 * mixing / (1.0 + mixing)) * (100_000.0 / a.pressure).powf(R_AIR / CP_AIR)
    }

    #[test]
    fn a_lone_thermal_rises_as_far_as_theory_says() {
        // Morton, Taylor & Turner (1956): a thermal growing as r = α·z from its virtual origin in
        // air of constant stability N² climbs to (8·F/(α³·N²))^¼, F its buoyancy g′V over 4π/3.
        let air = Air::new(&Atmosphere::default(), 0.0);
        let (r0, excess) = (200.0, 8.0);
        let z0 = r0 / ALPHA;
        let a = air.at(z0);
        let mut parcel = air_parcel(&a, a.density * 4.0 / 3.0 * PI * r0.powi(3));
        parcel.enthalpy += (parcel.dry_heat_capacity() + parcel.water * CP_VAPOUR) * excess;
        let mut b = Body::new(parcel, Kind::Ground, DVec3::new(0.0, 0.0, z0), None, 0.0, &a);
        let buoyancy = G0 * (a.density * b.thermo.volume - b.thermo.mass);
        let (lo, hi) = (z0, z0 + 1_500.0);
        let n2 = G0 / theta_v(&air, 0.5 * (lo + hi)) * (theta_v(&air, hi) - theta_v(&air, lo)) / (hi - lo);
        let theory = (8.0 * buoyancy / (4.0 / 3.0 * PI) / (ALPHA.powi(3) * n2)).powf(0.25);
        let mut top: f64 = 0.0;
        for _ in 0..1_200 {
            advance(&mut b, &air, 1.0);
            top = top.max(b.position.z);
        }
        // The air's own eddies stir it a little faster than its climb alone would, so it stops a
        // few percent short.
        assert!(
            top < theory && top > 0.85 * theory,
            "climbed to {top:.0} m, theory {theory:.0} m"
        );
    }

    /// A Shuttle at LC-39A, as it flew: three RS-25s lit 6.6 s before the two solid boosters,
    /// climbing at 5.3 m/s², and the pad's 57 m³/s of water at its peak.
    fn shuttle() -> (Pad, Vec<Firing>, f64) {
        let exit = |azimuth_deg| TrenchExit {
            azimuth_deg,
            distance: 60.0,
            width: 17.7,
            height: 12.8,
            share: 0.5,
        };
        let pad = Pad {
            opening: Some(12.0),
            depth: 18.0,
            exits: vec![exit(0.0), exit(180.0)],
            water: vec![
                Water {
                    into: WaterInto::Trench,
                    rate: 16_000.0,
                    start: -4.0,
                    end: 10.0,
                },
                Water {
                    into: WaterInto::Deck,
                    rate: 41_000.0,
                    start: 0.0,
                    end: 20.0,
                },
            ],
        };
        let mut firings = Vec::new();
        let mut t = -6.6;
        while t < 120.0 {
            let up = if t > 0.0 { 0.5 * 5.3 * t * t } else { 0.0 };
            if up > COLUMN_TOP {
                break;
            }
            let mut flows = vec![(Propellant::Hydrolox, 1_400.0)];
            let mut thrust = 5.6e6;
            if t >= 0.0 {
                flows.push((Propellant::Solid, 8_600.0));
                thrust += 25.0e6;
            }
            firings.push(Firing {
                t,
                position: DVec3::new(0.0, 0.0, up),
                axis: DVec3::Z,
                velocity: DVec3::Z * 5.3 * t.max(0.0),
                flows,
                thrust,
                exit_diameter: if t >= 0.0 { 6.69 } else { 3.98 },
            });
            t += RELEASE;
        }
        (pad, firings, RADIATED_GAS + (RADIATED_SOLID - RADIATED_GAS) * 0.86)
    }

    /// A Florida afternoon: the ground heated to 302 K, the air mixed dry-adiabatically to 1 km
    /// and standard above, a 290 K dew point at the surface (the mixing ratio holding through the
    /// mixed layer, drier above), a 3 m/s breeze from the west.
    fn florida_afternoon() -> Atmosphere {
        let mut levels = Vec::new();
        let (mut p, mut z) = (101_500.0, 0.0);
        let temperature = |z: f64| {
            if z < 1_000.0 {
                302.0 - 9.8e-3 * z
            } else {
                292.2 - 6.5e-3 * (z - 1_000.0)
            }
        };
        while z <= 12_000.0 {
            levels.push([z, temperature(z), p]);
            // Hydrostatic over the next 50 m at the mean temperature.
            p *= (-G0 * 50.0 / (R_AIR * temperature(z + 25.0))).exp();
            z += 50.0;
        }
        let dewpoints = (0..=24)
            .map(|i| {
                let z = i as f64 * 500.0;
                [
                    z,
                    if z < 1_000.0 {
                        290.0 - 1.8e-3 * z
                    } else {
                        288.2 - 6e-3 * (z - 1_000.0)
                    },
                ]
            })
            .collect();
        Atmosphere::new(Some(crate::atmosphere::Sounding {
            station: "Test".into(),
            released: "Afternoon".into(),
            levels,
            winds: vec![[0.0, 3.0, 0.0], [12_000.0, 3.0, 0.0]],
            dewpoints,
        }))
    }

    #[test]
    fn a_shuttle_ground_cloud_settles_where_measured_ones_did() {
        let (pad, firings, radiated) = shuttle();
        // The biggest of the ground cloud's thermals, sample by sample.
        let mut track = Vec::new();
        run(
            &florida_afternoon(),
            &pad,
            0.0,
            &firings,
            radiated,
            &mut |t, bodies, _| {
                let ground = bodies.iter().flatten().filter(|b| b.kind == Kind::Ground);
                if let Some(b) = ground.max_by(|a, b| a.thermo.mass.total_cmp(&b.thermo.mass)) {
                    track.push((t, b.position.z, b.radius));
                }
            },
        );
        // Measured Shuttle clouds topped out at 1.3–3.5 km with their bases at 0.6–1 km within
        // 4–6 minutes (NASA TM-74044, TP-2258); Titan IV clouds' centres settled at 1.0–1.9 km.
        let &(_, centre, radius) = track
            .iter()
            .filter(|x| x.0 < 600.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("a ground cloud");
        let (top, base) = (centre + radius, centre - radius);
        let settled = track.iter().find(|x| x.1 >= 0.9 * centre).expect("rises").0;
        let report = format!("centre {centre:.0} m, top {top:.0} m, base {base:.0} m, 90% up at {settled:.0} s");
        assert!((900.0..2_000.0).contains(&centre), "{report}");
        assert!((1_300.0..3_500.0).contains(&top), "{report}");
        assert!((400.0..1_000.0).contains(&base), "{report}");
        assert!((180.0..480.0).contains(&settled), "{report}");
    }

    #[test]
    fn the_jet_runs_into_the_ground_then_gives_out_in_the_air() {
        let (pad, firings, radiated) = shuttle();
        let record = run(&florida_afternoon(), &pad, 0.0, &firings, radiated, &mut |_, _, _| {});
        let jet = &record.info.jet;
        assert_eq!(jet.len(), firings.len());
        // On the pad the exhaust runs into the ground just below the exits.
        let on_pad = firings.iter().position(|f| f.t >= 0.0).expect("lifts off");
        let height = firings[on_pad].position.z;
        let j = &jet[on_pad];
        assert!((j.reach - height).abs() < 1e-9, "{} m from {height} m up", j.reach);
        assert!(j.end[2].abs() < 1e-9, "ends {} m up", j.end[2]);
        // At the top it gives out in the air, where the column starts.
        let (j, f) = (&jet[firings.len() - 1], &firings[firings.len() - 1]);
        let ground = f.position.z / f.axis.z;
        assert!(
            j.reach > 0.0 && j.reach < ground,
            "{} m with the ground {ground} m off",
            j.reach
        );
        assert!((f.position.z - j.end[2] - j.reach * f.axis.z).abs() < 1e-6);
    }

    #[test]
    fn the_cloud_keeps_all_the_exhaust_it_was_given() {
        // The Shuttle's first half minute, all of it below where releases thin out.
        let (pad, mut firings, radiated) = shuttle();
        firings.retain(|f| f.t <= 30.0);
        assert!(firings.iter().all(|f| f.position.z < SPARSE));
        let (mut gas, mut alumina) = (0.0, 0.0);
        for f in &firings {
            let (flow, q) = mixed_products(&f.flows);
            gas += q.gas * flow * RELEASE;
            alumina += q.alumina * flow * RELEASE;
        }
        let mut held = (0.0, 0.0);
        run(
            &florida_afternoon(),
            &pad,
            0.0,
            &firings,
            radiated,
            &mut |_, bodies, _| {
                held = bodies
                    .iter()
                    .flatten()
                    .fold((0.0, 0.0), |s, b| (s.0 + b.parcel.gas, s.1 + b.parcel.alumina));
            },
        );
        assert!((held.0 / gas - 1.0).abs() < 1e-9, "gas {} of {gas}", held.0);
        assert!((held.1 / alumina - 1.0).abs() < 1e-9, "alumina {} of {alumina}", held.1);
    }
}
