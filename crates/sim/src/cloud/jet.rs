//! The exhaust behind the engines as a turbulent jet in the air streaming past the vehicle: an
//! integral (top-hat) model of its mass, excess momentum and enthalpy fluxes along its axis.
//!
//! In the vehicle's frame the air streams past along the jet at the airspeed v, and the jet takes
//! it in through its edge at 2πb·α·√(ρρₐ)·(u − v): Morton's (1961) form for jets lighter than the
//! air, with the top hat's α that makes a jet in still air take in Ricou & Spalding's 0.32 of its own
//! mass per momentum diameter. While the shear layer between them is compressible it grows, and
//! takes in air, more slowly, by the factor Papamoschou & Roshko (1988) measured against the
//! convective Mach number (u − v)/(a + aₐ): down to a fifth once that passes about 1. What the
//! thrust gives the jet over what it takes to bring the air it gathers up to its speed, Q(u − v),
//! is kept but for buoyancy, which works on it as it runs up or down; its total enthalpy is the
//! chamber's and the air's, with the afterburning's heat let out as the air brings the oxygen for
//! it. In co-flow the excess speed dies away as x^(−2/3) instead of 1/x, so the jet behind a fast
//! vehicle stays narrow and runs on far behind it.
//!
//! It is followed until its buoyancy outruns its momentum, where its excess speed falls under
//! √(g′b) and it is a thermal (Morton's jet length), or its momentum is spent. Over the air, what
//! leaves the engines now moves down the axis only at the excess speed: by the time it reaches the
//! jet's end it has dropped ∫(u − v)/u dx, far less than the jet is long behind a fast vehicle, and
//! the jet's end is what left a while ago from lower down.

use super::{
    AIR_OXYGEN, Air, Ambient, C_ALUMINA, C_LIQUID, C_SOOT, CP_AIR, CP_VAPOUR, Firing, L0, Parcel, Products, R_VAPOUR,
    T_REF, Thermo, air_parcel, condensate_extinction, mixed_products, radiated,
};
use crate::constants::G0;
use std::f64::consts::PI;

/// The top hat's entrainment coefficient: in still air the jet takes in 2α√(πρₐJ) per metre,
/// Ricou & Spalding's 0.32 of its exit flow per momentum diameter.
const ALPHA: f64 = 0.08;
/// Heat let out per kilogram of the air's oxygen the exhaust burns as it mixes, J/kg: carbon
/// monoxide gives 17.7 MJ and hydrogen 15.1 per kilogram of oxygen.
const HEAT_PER_OXYGEN: f64 = 16e6;
/// How much faster than linearly air's enthalpy rises with temperature above 25 °C, J/(kg K²):
/// c_p goes from 1,005 to about 1,215 J/(kg K) by 1,500 K.
const AIR_WARMING: f64 = 0.175;
/// The longest jet followed, m.
const LONGEST: f64 = 6_000.0;
/// An excess speed the jet is as good as stopped at, m/s.
const STALL: f64 = 0.5;
/// Stations recorded along it, from the exits to its end, spaced evenly in log x.
pub(super) const STATIONS: usize = 16;

/// The jet's fluxes at one point: of everything in it (with the oxygen it has yet to take from the
/// air counted in its products and owed), kg/s and J/s with the motion's energy in the vehicle's
/// frame, and its excess momentum, N; and how far down the axis what's there has moved over the
/// air since it left the exits (m), and how long ago that was (s).
#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    parcel: Parcel,
    owed: f64,
    excess: f64,
    descent: f64,
    age: f64,
}

/// What the jet is at one point.
#[derive(Clone, Copy, Debug)]
pub(super) struct State {
    /// What passes each second, with its enthalpy as the air sees it: what it holds and the motion
    /// it has left over the air's.
    pub parcel: Parcel,
    pub thermo: Thermo,
    pub ambient: Ambient,
    /// Top-hat radius, m; speed past the vehicle, m/s; excess momentum flux, N.
    pub radius: f64,
    pub speed: f64,
    pub excess: f64,
    /// Mass flux, kg/s.
    pub mass: f64,
    /// How far down the axis what's here has moved over the air since it left the exits, m, and
    /// how long ago that was, s.
    pub descent: f64,
    pub age: f64,
}

/// A firing's jet, from the exits on.
pub(super) struct Jet {
    /// Exhaust, kg/s.
    pub flow: f64,
    /// The air's speed past the vehicle along the jet, m/s.
    pub coflow: f64,
    height: f64,
    /// The jet runs down the vehicle's axis: this is how far it drops per metre.
    drop: f64,
    /// How much faster than linearly the exhaust's enthalpy rises with temperature, J/K² per
    /// second of flow.
    hot: f64,
    per_oxygen: f64,
    points: Vec<Point>,
}

impl Jet {
    /// The jet of `f`, followed until it gives out or what leaves now has dropped `ground` m down
    /// the axis, onto the ground; None if nothing burns.
    pub fn follow(air: &Air, f: &Firing, ground: f64) -> Option<Jet> {
        let (flow, products) = mixed_products(&f.flows);
        if flow <= 0.0 || f.thrust <= 0.0 {
            return None;
        }
        let height = f.position.z.max(0.0);
        let here = air.at(height);
        let coflow = (f.velocity - here.wind).dot(f.axis).max(0.0);
        // The jet once at the air's pressure carries the whole thrust as momentum.
        let speed = (f.thrust / flow).max(coflow + 1.0);
        let kept = 1.0 - radiated(&f.flows);
        let total = flow * products.heat * kept;
        let owed = products.oxygen.max(0.0) * flow;
        let afterburn = (owed * HEAT_PER_OXYGEN * kept).min(0.5 * total);
        let chamber = total - afterburn;
        let mut parcel = products_parcel(&products, flow);
        // The chamber's gas holds `chamber` over its products at 25 °C at the chamber's temperature;
        // its heat capacity rises from the cold one, as vibration and dissociation take up heat.
        let cold = parcel.dry_heat_capacity() + parcel.water * CP_VAPOUR;
        let span = (f.chamber_temperature - T_REF).max(1.0);
        let hot = (2.0 * (chamber - cold * span) / (span * span)).max(0.0);
        parcel.enthalpy += chamber;
        let mut jet = Jet {
            flow,
            coflow,
            height,
            drop: f.axis.z,
            hot,
            per_oxygen: if owed > 0.0 { afterburn / owed } else { 0.0 },
            points: vec![Point {
                x: 0.0,
                parcel,
                owed,
                excess: flow * (speed - coflow),
                descent: 0.0,
                age: 0.0,
            }],
        };
        let start = 0.5 * f.exit_diameter.max(0.1);
        let mut hint = f.chamber_temperature;
        loop {
            let p = *jet.points.last().expect("starts with the exits");
            let s = jet.state(air, &p, hint);
            hint = s.thermo.temperature;
            let excess = s.speed - coflow;
            let density = s.mass / s.thermo.volume;
            let buoyant = G0 * (s.ambient.density - density) / s.ambient.density;
            let landed = p.descent >= ground;
            if landed || p.x >= LONGEST || excess <= STALL || (buoyant > 0.0 && excess * excess < buoyant * s.radius) {
                break;
            }
            // Its shear layer's convective Mach number, the jet's sound speed between the exhaust's
            // (γ ≈ 1.2) and the air's.
            let share = jet.flow / s.mass;
            let sound = ((1.4 - 0.2 * share) * s.ambient.pressure / density).sqrt();
            let sound_air = (1.4 * s.ambient.pressure / s.ambient.density).sqrt();
            let mc = excess / (sound + sound_air);
            let growth = 0.2 + 0.8 * (-3.0 * mc * mc).exp();
            let intake = 2.0 * PI * s.radius * ALPHA * (density * s.ambient.density).sqrt() * excess * growth;
            // Buoyancy along the jet, which runs down the axis.
            let push = -jet.drop * G0 * (s.ambient.density - density) * PI * s.radius * s.radius;
            let mut dx = (0.05 * p.x.max(start)).min(0.03 * s.mass / intake.max(1e-12));
            if push.abs() > 0.0 {
                dx = dx.min(0.03 * p.excess.abs() / push.abs());
            }
            // No further than the ground, for what leaves now.
            let dx = dx
                .min(LONGEST - p.x)
                .min((ground - p.descent) * s.speed / excess)
                .max(1e-3);
            let mut next = p;
            let mut taken = air_parcel(&s.ambient, intake * dx);
            // The oxygen it burns comes out of the air it takes, and lets the afterburning's heat out.
            let paid = p.owed.min(AIR_OXYGEN * taken.air);
            taken.air -= paid;
            taken.enthalpy += paid * (jet.per_oxygen - CP_AIR * s.ambient.temperature);
            // The air comes in with its speed past the vehicle.
            taken.enthalpy += intake * dx * 0.5 * coflow * coflow;
            next.parcel.absorb(&taken);
            next.owed -= paid;
            next.excess += push * dx;
            next.descent += excess / s.speed * dx;
            next.age += dx / s.speed;
            next.x += dx;
            jet.points.push(next);
            if next.excess <= 0.0 {
                break;
            }
        }
        Some(jet)
    }

    /// Where it gives out (or what leaves now reaches the ground), m behind the exits.
    pub fn length(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.x)
    }

    /// How far down the axis what leaves now gets over the air before it gives out or lands, m.
    pub fn descent(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.descent)
    }

    /// m behind the exits where what leaves now has dropped `descent` m.
    pub fn where_dropped(&self, descent: f64) -> f64 {
        let i = self.points.partition_point(|p| p.descent < descent);
        if i == 0 {
            return 0.0;
        }
        let Some(b) = self.points.get(i) else {
            return self.length();
        };
        let a = &self.points[i - 1];
        let f = if b.descent > a.descent {
            (descent - a.descent) / (b.descent - a.descent)
        } else {
            0.0
        };
        a.x + (b.x - a.x) * f
    }

    /// The jet `x` m behind the exits (no further than its end).
    pub fn at(&self, air: &Air, x: f64) -> State {
        self.state(air, &self.point(x), 1_000.0)
    }

    /// The jet `x` m behind the exits with what it still owes the air burnt: in the oxygen of air
    /// it takes in there, if it hasn't yet taken enough.
    pub fn burnt(&self, air: &Air, x: f64) -> State {
        let mut p = self.point(x);
        if p.owed > 0.0 {
            let ambient = air.at(self.height - p.x * self.drop);
            let mut taken = air_parcel(&ambient, p.owed / AIR_OXYGEN / (1.0 - ambient.humidity));
            taken.air -= p.owed;
            taken.enthalpy += p.owed * (self.per_oxygen - CP_AIR * ambient.temperature);
            p.parcel.absorb(&taken);
            p.owed = 0.0;
        }
        self.state(air, &p, 1_000.0)
    }

    fn point(&self, x: f64) -> Point {
        let n = self.points.len();
        if n == 1 {
            return self.points[0];
        }
        let i = self.points.partition_point(|p| p.x <= x).clamp(1, n - 1);
        let (a, b) = (&self.points[i - 1], &self.points[i]);
        let f = if b.x > a.x {
            ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Point {
            x: a.x + (b.x - a.x) * f,
            parcel: lerp_parcel(&a.parcel, &b.parcel, f),
            owed: a.owed + (b.owed - a.owed) * f,
            excess: a.excess + (b.excess - a.excess) * f,
            descent: a.descent + (b.descent - a.descent) * f,
            age: a.age + (b.age - a.age) * f,
        }
    }

    /// Stations from the exits to `reach` m behind them: m behind them, top-hat radius (m), speed
    /// past the vehicle (m/s), the exhaust's share of the mass, temperature (K), and the extinction
    /// cross-section of what has condensed per kilogram of exhaust (m²/kg).
    pub fn stations(&self, air: &Air, reach: f64, exit_diameter: f64) -> Vec<[f32; 6]> {
        if reach <= 0.0 {
            return Vec::new();
        }
        let first = (0.25 * exit_diameter.max(0.1)).min(0.5 * reach);
        (0..STATIONS)
            .map(|i| {
                let x = first * (reach / first).powf(i as f64 / (STATIONS - 1) as f64);
                let s = self.at(air, x);
                let condensate = condensate_extinction(&s.parcel, &s.thermo, &s.ambient) * s.thermo.volume / self.flow;
                [
                    x as f32,
                    s.radius as f32,
                    s.speed as f32,
                    (self.flow / s.mass) as f32,
                    s.thermo.temperature as f32,
                    condensate as f32,
                ]
            })
            .collect()
    }

    fn state(&self, air: &Air, p: &Point, hint: f64) -> State {
        let ambient = air.at(self.height - p.x * self.drop);
        let mass = p.parcel.mass() - p.owed;
        let speed = self.coflow + p.excess.max(0.0) / mass;
        // The air sees what's left of its motion over the air's own.
        let mut parcel = p.parcel;
        parcel.enthalpy -= 0.5 * mass * (speed * speed - (speed - self.coflow).powi(2));
        let mut held = parcel;
        held.enthalpy -= 0.5 * mass * (speed - self.coflow).powi(2);
        let thermo = hot_thermo(&held, self.hot + AIR_WARMING * held.air, ambient.pressure, hint);
        State {
            parcel,
            thermo,
            ambient,
            radius: (thermo.volume / (PI * speed)).sqrt(),
            speed,
            excess: p.excess,
            mass,
            descent: p.descent,
            age: p.age,
        }
    }
}

/// The products of burning `flow` kg/s of propellant, at 25 °C.
pub(super) fn products_parcel(q: &Products, flow: f64) -> Parcel {
    Parcel {
        gas: q.gas * flow,
        gas_r: q.gas_r * flow,
        gas_cp: q.gas_cp * flow,
        water: q.water * flow,
        alumina: q.alumina * flow,
        soot: q.soot * flow,
        nuclei: (q.alumina * super::ALUMINA_NUCLEI + q.soot * super::SOOT_NUCLEI) * flow,
        enthalpy: flow
            * ((q.gas_cp + q.alumina * C_ALUMINA + q.soot * C_SOOT) * T_REF + q.water * (CP_VAPOUR * T_REF + L0)),
        ..Parcel::default()
    }
}

fn lerp_parcel(a: &Parcel, b: &Parcel, f: f64) -> Parcel {
    let l = |p: f64, q: f64| p + (q - p) * f;
    Parcel {
        air: l(a.air, b.air),
        gas: l(a.gas, b.gas),
        gas_r: l(a.gas_r, b.gas_r),
        gas_cp: l(a.gas_cp, b.gas_cp),
        water: l(a.water, b.water),
        spray: l(a.spray, b.spray),
        drops: l(a.drops, b.drops),
        alumina: l(a.alumina, b.alumina),
        soot: l(a.soot, b.soot),
        nuclei: l(a.nuclei, b.nuclei),
        enthalpy: l(a.enthalpy, b.enthalpy),
    }
}

/// A parcel's state with `hot` J/K² more enthalpy, ½·hot·(T − 25 °C)², above 25 °C than its
/// constant heat capacities give: hot gas holds more heat per kelvin than cold. Below that, and
/// wherever water condenses, the constant ones are near enough.
fn hot_thermo(p: &Parcel, hot: f64, pressure: f64, hint: f64) -> Thermo {
    let cold = p.thermo(pressure, hint);
    if hot <= 0.0 || cold.temperature <= T_REF || cold.condensate > 0.0 {
        return cold;
    }
    let c = p.dry_heat_capacity() + p.spray * C_LIQUID + p.water * CP_VAPOUR;
    let above = p.enthalpy - p.water * L0 - c * T_REF;
    let rise = 2.0 * above / (c + (c * c + 2.0 * hot * above).sqrt());
    let temperature = T_REF + rise;
    Thermo {
        temperature,
        vapour: p.water,
        condensate: 0.0,
        volume: (p.dry_gas_constant() + p.water * R_VAPOUR) * temperature / pressure,
        mass: p.mass(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::Atmosphere;
    use crate::vehicle::Propellant;
    use glam::DVec3;

    /// An F9-like first stage's nine engines firing level 3 km up, past the air at `speed` m/s.
    fn level(speed: f64) -> Firing {
        Firing {
            t: 0.0,
            position: DVec3::new(0.0, 0.0, 3_000.0),
            axis: DVec3::X,
            velocity: DVec3::X * speed,
            flows: vec![(Propellant::Kerolox, 2_500.0)],
            thrust: 7.6e6,
            exit_diameter: 3.7,
            chamber_temperature: 3_670.0,
        }
    }

    #[test]
    fn a_jet_slows_as_one_over_x_in_still_air_and_as_x_to_the_minus_two_thirds_in_coflow() {
        // Far behind the exits, once it's about as dense as the air: in still air the jet keeps its
        // momentum flux ρu²b² as it widens in proportion to x, so its speed falls as 1/x; behind a
        // fast vehicle it keeps ρU·Δu·b² while taking in air only at its excess speed Δu, so it
        // widens as x^⅓ and Δu falls as x^(−2/3).
        let air = Air::new(&Atmosphere::default(), 0.0);
        let slope = |jet: &Jet, x0: f64, x1: f64| {
            let excess = |x: f64| jet.at(&air, x).speed - jet.coflow;
            (excess(x1) / excess(x0)).ln() / (x1 / x0).ln()
        };
        let still = Jet::follow(&air, &level(0.0), f64::INFINITY).expect("burns");
        let end = still.length();
        assert!(end < LONGEST, "its buoyancy takes over at {end:.0} m");
        let k = slope(&still, 0.75 * end, end);
        assert!((-1.1..-0.95).contains(&k), "still air: x^{k:.3}");
        let flying = Jet::follow(&air, &level(300.0), f64::INFINITY).expect("burns");
        let k = slope(&flying, 4_000.0, 6_000.0);
        assert!((-0.72..-0.64).contains(&k), "co-flow: x^{k:.3}");
    }
}
