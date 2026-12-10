//! The exhaust behind the engines as a turbulent jet in the air streaming past the vehicle: an
//! integral (top-hat) model of its mass, excess momentum and enthalpy fluxes along its centreline.
//!
//! In the vehicle's frame the air streams past at the airspeed, and the jet takes it in through
//! its edge at 2πb·α·√(ρρₐ)·|u − v|: Morton's (1961) form for jets lighter than the air, with the
//! top hat's α that makes a jet in still air take in Ricou & Spalding's 0.32 of its own mass per
//! momentum diameter. While the shear layer between them is compressible it grows, and takes in
//! air, more slowly, by the factor Papamoschou & Roshko (1988) measured against the convective
//! Mach number |u − v|/(a + aₐ): down to a fifth once that passes about 1. Air streaming across
//! the jet is also swept into it through its breadth, at 2b·ρₐ·v⊥, and of the two it takes in
//! whichever is more (Lee & Chu 2003). What the thrust gives the jet over what it takes to bring
//! the air it gathers up to its speed, Q(u − v), is kept but for buoyancy; its total enthalpy is
//! the chamber's and the air's, with the afterburning's heat let out as the air brings the oxygen
//! for it. In co-flow the excess speed dies away as x^(−2/3) instead of 1/x, so the jet behind a
//! fast vehicle stays narrow and runs on far behind it.
//!
//! The momentum is a vector, and the air brings none over its own: a jet leaving at an angle to
//! the air streaming past (as the vehicle pitches over, or flies through wind) turns into it as it
//! gathers air, and its far end trails behind along the vehicle's path through the air rather than
//! its axis.
//!
//! It is followed until its buoyancy outruns its momentum, where its excess speed falls under
//! √(g′b) and it is a thermal (Morton's jet length), or its momentum is spent. Over the air, what
//! leaves the engines now moves only at the excess speed: by the time it reaches the jet's end it
//! has moved ∫(u − v)/u ds, far less than the jet is long behind a fast vehicle, and the jet's end
//! is what left a while ago from lower down.

use super::{
    AIR_OXYGEN, Air, Ambient, C_ALUMINA, C_LIQUID, C_SOOT, CP_AIR, CP_VAPOUR, Firing, L0, Parcel, Products, R_VAPOUR,
    T_REF, Thermo, air_parcel, condensate_extinction, mixed_products, radiated,
};
use crate::constants::G0;
use glam::DVec3;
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
/// Stations recorded along it, from the exits to its end, spaced evenly in log distance.
pub(super) const STATIONS: usize = 16;

/// The jet's fluxes at one point: of everything in it (with the oxygen it has yet to take from the
/// air counted in its products and owed), kg/s and J/s with the motion's energy in the vehicle's
/// frame, and its momentum over the air's, N, and how much of that its buoyancy gave it; how far
/// along it the point is (m) and where it is behind the vehicle now (east, north and up of the
/// exits, m); and how far what's there has moved over the air since it left the exits (m), and how
/// long ago that was (s).
#[derive(Clone, Copy, Debug)]
struct Point {
    s: f64,
    at: DVec3,
    parcel: Parcel,
    owed: f64,
    excess: DVec3,
    lift: DVec3,
    descent: DVec3,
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
    /// Top-hat radius, m; speed past the vehicle, m/s; momentum flux over the air's, N.
    pub radius: f64,
    pub speed: f64,
    pub excess: f64,
    /// Mass flux, kg/s.
    pub mass: f64,
    /// How far what's here has moved over the air since it left the exits (east, north, up, m),
    /// and how long ago that was, s.
    pub descent: DVec3,
    pub age: f64,
}

/// A firing's jet, from the exits on.
pub(super) struct Jet {
    /// Exhaust, kg/s.
    pub flow: f64,
    /// The air's speed past the vehicle along the jet as it leaves the exits, m/s.
    pub coflow: f64,
    /// The air's velocity past the vehicle, m/s, and the way the jet leaves the exits.
    stream: DVec3,
    along: DVec3,
    height: f64,
    /// How much faster than linearly the exhaust's enthalpy rises with temperature, J/K² per
    /// second of flow.
    hot: f64,
    per_oxygen: f64,
    points: Vec<Point>,
}

impl Jet {
    /// The jet of `f`, followed until it gives out or what leaves now has dropped `ground` m, onto
    /// the ground; None if nothing burns.
    pub fn follow(air: &Air, f: &Firing, ground: f64) -> Option<Jet> {
        Self::trace(air, f, ground, G0)
    }

    /// `follow` under `gravity`, m/s².
    fn trace(air: &Air, f: &Firing, ground: f64, gravity: f64) -> Option<Jet> {
        let (flow, products) = mixed_products(&f.flows);
        if flow <= 0.0 || f.thrust <= 0.0 {
            return None;
        }
        let height = f.position.z.max(0.0);
        let here = air.at(height);
        let stream = here.wind - f.velocity;
        let along = -f.axis.normalize_or(DVec3::Z);
        let coflow = stream.dot(along).max(0.0);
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
            stream,
            along,
            height,
            hot,
            per_oxygen: if owed > 0.0 { afterburn / owed } else { 0.0 },
            points: vec![Point {
                s: 0.0,
                at: DVec3::ZERO,
                parcel,
                owed,
                excess: flow * (along * speed - stream),
                lift: DVec3::ZERO,
                descent: DVec3::ZERO,
                age: 0.0,
            }],
        };
        let start = 0.5 * f.exit_diameter.max(0.1);
        let mut hint = f.chamber_temperature;
        loop {
            let p = *jet.points.last().expect("starts with the exits");
            let s = jet.state(air, &p, hint);
            hint = s.thermo.temperature;
            // Its velocity over the air's, and past the vehicle.
            let over = p.excess / s.mass;
            let excess = over.length();
            let heading = (jet.stream + over) / s.speed;
            let density = s.mass / s.thermo.volume;
            let buoyant = gravity * (s.ambient.density - density) / s.ambient.density;
            // It is a jet while what the thrust gave it outruns what buoyancy does, on its way: a jet
            // running down slows against its buoyancy, one running level isn't held back by it.
            let forced = p.excess - p.lift;
            let driven = p.excess.dot(forced.normalize_or_zero()) / s.mass;
            let landed = -p.descent.z >= ground;
            if landed || p.s >= LONGEST || driven <= STALL || (buoyant > 0.0 && driven * driven < buoyant * s.radius) {
                break;
            }
            // Its shear layer's convective Mach number, the jet's sound speed between the exhaust's
            // (γ ≈ 1.2) and the air's.
            let share = jet.flow / s.mass;
            let sound = ((1.4 - 0.2 * share) * s.ambient.pressure / density).sqrt();
            let sound_air = (1.4 * s.ambient.pressure / s.ambient.density).sqrt();
            let mc = excess / (sound + sound_air);
            let growth = 0.2 + 0.8 * (-3.0 * mc * mc).exp();
            let shear = 2.0 * PI * s.radius * ALPHA * (density * s.ambient.density).sqrt() * excess * growth;
            let across = (jet.stream - heading * jet.stream.dot(heading)).length();
            let swept = 2.0 * s.radius * s.ambient.density * across;
            let intake = shear.max(swept);
            let push = DVec3::Z * gravity * (s.ambient.density - density) * PI * s.radius * s.radius;
            let mut ds = (0.05 * p.s.max(start)).min(0.03 * s.mass / intake.max(1e-12));
            if push.z.abs() > 0.0 {
                ds = ds.min(0.03 * p.excess.length() / push.z.abs());
            }
            // No further than the ground, for what leaves now: it sinks over the air at this much a
            // metre down the jet.
            let sinking = -over.z / s.speed;
            if sinking > 0.0 {
                ds = ds.min((ground + p.descent.z) / sinking);
            }
            let ds = ds.min(LONGEST - p.s).max(1e-3);
            let mut next = p;
            let mut taken = air_parcel(&s.ambient, intake * ds);
            // The oxygen it burns comes out of the air it takes, and lets the afterburning's heat out.
            let paid = p.owed.min(AIR_OXYGEN * taken.air);
            taken.air -= paid;
            taken.enthalpy += paid * (jet.per_oxygen - CP_AIR * s.ambient.temperature);
            // The air comes in with its speed past the vehicle.
            taken.enthalpy += intake * ds * 0.5 * jet.stream.length_squared();
            next.parcel.absorb(&taken);
            next.owed -= paid;
            next.excess += push * ds;
            next.lift += push * ds;
            next.descent += over / s.speed * ds;
            next.age += ds / s.speed;
            next.at += heading * ds;
            next.s += ds;
            jet.points.push(next);
            if next.excess.dot(p.excess) <= 0.0 {
                break;
            }
        }
        Some(jet)
    }

    /// How far along it the jet gives out (or what leaves now reaches the ground), m.
    pub fn length(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.s)
    }

    /// How far down what leaves now sinks over the air before it gives out or lands, m.
    pub fn drop(&self) -> f64 {
        self.points.last().map_or(0.0, |p| -p.descent.z)
    }

    /// m along the jet where what leaves now has sunk `depth` m.
    pub fn where_dropped(&self, depth: f64) -> f64 {
        let Some(i) = self.points.iter().position(|p| -p.descent.z >= depth) else {
            return self.length();
        };
        if i == 0 {
            return 0.0;
        }
        let (a, b) = (&self.points[i - 1], &self.points[i]);
        let (da, db) = (-a.descent.z, -b.descent.z);
        let f = if db > da { (depth - da) / (db - da) } else { 0.0 };
        a.s + (b.s - a.s) * f
    }

    /// How far what's `s` m along the jet has moved over the air since it left the exits (east,
    /// north, up, m), and how long ago that was, s.
    pub fn trail(&self, s: f64) -> (DVec3, f64) {
        let p = self.point(s);
        (p.descent, p.age)
    }

    /// The way the jet leaves the exits.
    pub fn along(&self) -> DVec3 {
        self.along
    }

    /// The first m along the jet where `f` falls to 0 or below, between the points it was followed
    /// at; None if it never does.
    pub fn first_where(&self, f: impl Fn(f64) -> f64) -> Option<f64> {
        let mut last: Option<(f64, f64)> = None;
        for p in &self.points {
            let v = f(p.s);
            if v <= 0.0 {
                return Some(match last {
                    Some((s, u)) if u > v => s + (p.s - s) * u / (u - v),
                    _ => p.s,
                });
            }
            last = Some((p.s, v));
        }
        None
    }

    /// The jet `s` m along it (no further than its end).
    pub fn at(&self, air: &Air, s: f64) -> State {
        self.state(air, &self.point(s), 1_000.0)
    }

    /// The jet `s` m along it with what it still owes the air burnt: in the oxygen of air it takes
    /// in there, if it hasn't yet taken enough.
    pub fn burnt(&self, air: &Air, s: f64) -> State {
        let mut p = self.point(s);
        if p.owed > 0.0 {
            let ambient = air.at(self.height + p.at.z);
            let mut taken = air_parcel(&ambient, p.owed / AIR_OXYGEN / (1.0 - ambient.humidity));
            taken.air -= p.owed;
            taken.enthalpy += p.owed * (self.per_oxygen - CP_AIR * ambient.temperature);
            p.parcel.absorb(&taken);
            p.owed = 0.0;
        }
        self.state(air, &p, 1_000.0)
    }

    fn point(&self, s: f64) -> Point {
        let n = self.points.len();
        if n == 1 {
            return self.points[0];
        }
        let i = self.points.partition_point(|p| p.s <= s).clamp(1, n - 1);
        let (a, b) = (&self.points[i - 1], &self.points[i]);
        let f = if b.s > a.s {
            ((s - a.s) / (b.s - a.s)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Point {
            s: a.s + (b.s - a.s) * f,
            at: a.at.lerp(b.at, f),
            parcel: lerp_parcel(&a.parcel, &b.parcel, f),
            owed: a.owed + (b.owed - a.owed) * f,
            excess: a.excess.lerp(b.excess, f),
            lift: a.lift.lerp(b.lift, f),
            descent: a.descent.lerp(b.descent, f),
            age: a.age + (b.age - a.age) * f,
        }
    }

    /// Stations from the exits to `reach` m along the jet: m behind the exits down their axis, top-hat
    /// radius (m), speed past the vehicle (m/s), the exhaust's share of the mass, temperature (K), the
    /// extinction cross-section of what has condensed per kilogram of exhaust (m²/kg), and where the
    /// jet is, east, north and up of the exits (m), as `place` puts what's that far along it.
    pub fn stations(&self, air: &Air, reach: f64, exit_diameter: f64, place: impl Fn(f64) -> DVec3) -> Vec<[f32; 9]> {
        if reach <= 0.0 {
            return Vec::new();
        }
        let first = (0.25 * exit_diameter.max(0.1)).min(0.5 * reach);
        let mut behind = 0.0_f64;
        (0..STATIONS)
            .map(|i| {
                let s = first * (reach / first).powf(i as f64 / (STATIONS - 1) as f64);
                let state = self.at(air, s);
                let at = place(s);
                // A jet turned through a right angle would come back up its axis; it is recorded as
                // getting no nearer the exits.
                behind = behind.max(at.dot(self.along));
                let condensate = condensate_extinction(&state.parcel, &state.thermo, &state.ambient)
                    * state.thermo.volume
                    / self.flow;
                [
                    behind as f32,
                    state.radius as f32,
                    state.speed as f32,
                    (self.flow / state.mass) as f32,
                    state.thermo.temperature as f32,
                    condensate as f32,
                    at.x as f32,
                    at.y as f32,
                    at.z as f32,
                ]
            })
            .collect()
    }

    fn state(&self, air: &Air, p: &Point, hint: f64) -> State {
        let ambient = air.at(self.height + p.at.z);
        let mass = p.parcel.mass() - p.owed;
        let over = p.excess / mass;
        let speed = (self.stream + over).length();
        // The air sees what's left of its motion over the air's own.
        let mut parcel = p.parcel;
        parcel.enthalpy -= 0.5 * mass * (speed * speed - over.length_squared());
        let mut held = parcel;
        held.enthalpy -= 0.5 * mass * over.length_squared();
        let thermo = hot_thermo(&held, self.hot + AIR_WARMING * held.air, ambient.pressure, hint);
        State {
            parcel,
            thermo,
            ambient,
            radius: (thermo.volume / (PI * speed.max(1e-3))).sqrt(),
            speed,
            excess: p.excess.length(),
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
    fn without_buoyancy_a_jet_slows_as_one_over_x_in_still_air_and_as_x_to_the_minus_two_thirds_in_coflow() {
        // Far behind the exits, once it's about as dense as the air: in still air the jet keeps its
        // momentum flux ρu²b² as it widens in proportion to x, so its speed falls as 1/x; behind a
        // fast vehicle it keeps ρU·Δu·b² while taking in air only at its excess speed Δu, so it
        // widens as x^⅓ and Δu falls as x^(−2/3).
        let air = Air::new(&Atmosphere::default(), 0.0);
        let slope = |jet: &Jet, x0: f64, x1: f64| {
            let excess = |x: f64| jet.at(&air, x).speed - jet.coflow;
            (excess(x1) / excess(x0)).ln() / (x1 / x0).ln()
        };
        let still = Jet::trace(&air, &level(0.0), f64::INFINITY, 0.0).expect("burns");
        let k = slope(&still, 4_000.0, 6_000.0);
        assert!((-1.05..-0.95).contains(&k), "still air: x^{k:.3}");
        let flying = Jet::trace(&air, &level(300.0), f64::INFINITY, 0.0).expect("burns");
        let k = slope(&flying, 4_000.0, 6_000.0);
        assert!((-0.72..-0.64).contains(&k), "co-flow: x^{k:.3}");
    }

    #[test]
    fn a_hot_jet_in_still_air_rises_and_gives_way_to_its_buoyancy_a_few_morton_lengths_out() {
        // Its momentum flux M = T/ρₐ and buoyancy flux F = gH/(ρₐc_pTₐ) for the heat H it lets out
        // set the length M^¾/F^½ past which a buoyant jet is more plume than jet; it is a plume
        // throughout past about five of them (Papanicolaou & List 1988).
        let air = Air::new(&Atmosphere::default(), 0.0);
        let f = level(0.0);
        let jet = Jet::follow(&air, &f, f64::INFINITY).expect("burns");
        let a = air.at(f.position.z);
        let (flow, products) = mixed_products(&f.flows);
        let heat = flow * products.heat * (1.0 - radiated(&f.flows));
        let m = f.thrust / a.density;
        let b = G0 * heat / (a.density * CP_AIR * a.temperature);
        let morton = m.powf(0.75) / b.sqrt();
        let out = jet.length() / morton;
        assert!(
            (1.0..6.0).contains(&out),
            "{:.0} m, {out:.1} Morton lengths of {morton:.0} m",
            jet.length()
        );
        let end = jet.points.last().expect("starts at the exits").at;
        assert!(end.z > 0.0 && end.x < 0.0, "ends at {end}");
    }

    #[test]
    fn a_jet_leaving_at_an_angle_to_the_air_turns_into_it() {
        // Flying 8° off its axis, level, as through a crosswind: the jet leaves down its axis and
        // ends up trailing along the vehicle's path through the air.
        let air = Air::new(&Atmosphere::default(), 0.0);
        let angle = 8f64.to_radians();
        let mut f = level(300.0);
        f.velocity = DVec3::new(angle.cos(), angle.sin(), 0.0) * 300.0;
        let jet = Jet::follow(&air, &f, f64::INFINITY).expect("burns");
        let off = |a: DVec3, b: DVec3| a.angle_between(b).to_degrees();
        let heading = |i: usize| {
            let (a, b) = (&jet.points[i], &jet.points[i + 1]);
            (b.at - a.at).normalize()
        };
        let level = |v: DVec3| DVec3::new(v.x, v.y, 0.0);
        let n = jet.points.len();
        let first = off(heading(0), -f.axis);
        let last = off(level(heading(n - 2)), -f.velocity);
        assert!(first < 0.1, "leaves {first:.2}° off its axis");
        assert!(last < 0.5, "ends {last:.2}° off its path through the air");
        // It turns away from the side the air comes from, and its buoyancy lifts it.
        let end = jet.points[n - 1].at;
        assert!(end.y < 0.0 && end.z > 0.0, "{end}");
        // Where it stands behind the vehicle is where what left the exits has got to over the air,
        // carried back past the vehicle as long as it took.
        for p in &jet.points {
            let carried = p.descent + jet.stream * p.age;
            assert!(
                p.at.distance(carried) < 1e-6 * p.s.max(1.0),
                "{} vs {carried} at {:.0} m",
                p.at,
                p.s
            );
        }
    }
}
