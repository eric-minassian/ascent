//! A vehicle on paper: whether a design describes something that can fly at all, and what the
//! rocket equation says it can do before the flight is simulated.
//!
//! Designs come from the editor and from files people share, so this is where a negative mass or
//! a satellite wider than its fairing stops, with a message, before it reaches the integrator.

use crate::constants::{G0, P_SL};
use crate::mission::{BoosterRecovery, MissionSpec};
use crate::vehicle::{
    DragCurve, EngineSpec, FlightProfile, PayloadShape, PayloadSpec, SideBoosterSpec, StageSpec, VehicleSpec,
};
use serde::Serialize;

/// The most of anything one design can stack: engines on a stage, strap-ons round the core,
/// satellites in a fairing.
const MOST_ENGINES: u32 = 64;
const MOST_STRAP_ONS: u32 = 12;
/// As many stages as any vehicle that has flown (Minotaur V).
const MOST_STAGES: usize = 5;
const MOST_SATELLITES: u32 = 1_000;

fn require(ok: bool, problem: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(problem()) }
}

fn positive(owner: &str, what: &str, x: f64) -> Result<(), String> {
    require(x.is_finite() && x > 0.0, || {
        format!("{owner}: {what} must be more than zero")
    })
}

fn not_negative(owner: &str, what: &str, x: f64) -> Result<(), String> {
    require(x.is_finite() && x >= 0.0, || {
        format!("{owner}: {what} can't be negative")
    })
}

fn count(owner: &str, what: &str, n: u32, most: u32) -> Result<(), String> {
    require((1..=most).contains(&n), || {
        format!("{owner}: {what} must be from 1 to {most}")
    })
}

/// (x, y) points in increasing x, every value a number.
fn curve(owner: &str, what: &str, points: &[[f64; 2]]) -> Result<(), String> {
    require(
        points.iter().flatten().all(|x| x.is_finite()) && points.windows(2).all(|w| w[1][0] > w[0][0]),
        || format!("{owner}: the {what} points must run in increasing order"),
    )
}

pub fn check_engine(e: &EngineSpec) -> Result<(), String> {
    let n = &e.name;
    positive(n, "vacuum thrust", e.thrust_vac)?;
    positive(n, "vacuum specific impulse", e.isp_vac)?;
    if let Some(sl) = e.thrust_sl {
        positive(n, "sea-level thrust", sl)?;
        require(sl <= e.thrust_vac, || {
            format!("{n}: sea-level thrust can't exceed vacuum thrust")
        })?;
    }
    positive(n, "lowest throttle", e.throttle_min)?;
    require(e.throttle_max.is_finite() && e.throttle_max >= e.throttle_min, || {
        format!("{n}: the highest throttle can't be below the lowest")
    })?;
    if let Some(sl) = e.throttle_min_sl {
        require(sl.is_finite() && sl >= e.throttle_min && sl <= e.throttle_max, || {
            format!("{n}: the lowest throttle at sea level must lie between the lowest and highest")
        })?;
    }
    let z = &e.nozzle;
    require(z.expansion.is_finite() && z.expansion > 1.0, || {
        format!("{n}: the nozzle's exit must be wider than its throat")
    })?;
    require(z.gamma.is_finite() && z.gamma > 1.0 && z.gamma < 5.0 / 3.0, || {
        format!("{n}: the exhaust's ratio of specific heats must be between 1 and 5/3")
    })?;
    positive(n, "chamber pressure", z.chamber_pressure)?;
    positive(n, "chamber temperature", z.chamber_temperature)?;
    count(n, "thrust chambers", z.chambers, 8)?;
    if let Some(k) = &e.skirt {
        require(k.from.is_finite() && k.from > 1.0 && k.from < z.expansion, || {
            format!("{n}: the uncooled skirt must start between the throat and the exit")
        })?;
        positive(n, "skirt thickness", k.thickness)?;
        if let Some(f) = &k.film {
            require(f.share.is_finite() && f.share > 0.0 && f.share < 1.0, || {
                format!("{n}: the skirt's film must be a share of the flow between 0 and 1")
            })?;
            positive(n, "film temperature", f.temperature)?;
            positive(n, "film specific heat", f.specific_heat)?;
        }
    }
    Ok(())
}

fn check_stage(s: &StageSpec) -> Result<(), String> {
    let n = &s.name;
    positive(n, "dry mass", s.dry_mass)?;
    positive(n, "propellant", s.propellant)?;
    count(n, "engines", s.engine_count, MOST_ENGINES)?;
    positive(n, "diameter", s.diameter)?;
    positive(n, "length", s.length)?;
    for (what, k) in [("grid fins", s.look.grid_fins), ("landing legs", s.look.legs)] {
        require(k.is_none_or(|k| k <= 8), || {
            format!("{n}: it can have at most 8 {what}")
        })?;
    }
    if let Some(g) = &s.vacuum_engines {
        count(n, "vacuum engines", g.count, MOST_ENGINES)?;
        check_engine(&g.engine)?;
    }
    if let Some(st) = &s.staging {
        not_negative(n, "separation delay", st.separation_delay)?;
        not_negative(n, "ignition delay", st.ignition_delay)?;
        not_negative(n, "separation impulse", st.separation_dv)?;
    }
    for j in &s.jettisons {
        positive(n, &format!("{} mass", j.name), j.mass)?;
        not_negative(n, &format!("time to {}", j.name), j.after_ignition)?;
    }
    require(s.jettisons.iter().map(|j| j.mass).sum::<f64>() < s.dry_mass, || {
        format!("{n}: it can't drop more than its dry mass")
    })?;
    check_engine(&s.engine)
}

fn check_strap_ons(b: &SideBoosterSpec) -> Result<(), String> {
    let n = &b.name;
    count(n, "strap-ons", b.count, MOST_STRAP_ONS)?;
    count(n, "engines on each", b.engine_count, MOST_ENGINES)?;
    positive(n, "dry mass", b.dry_mass)?;
    positive(n, "propellant", b.propellant)?;
    positive(n, "diameter", b.diameter)?;
    positive(n, "length", b.length)?;
    require(b.cant_deg.is_finite() && (0.0..45.0).contains(&b.cant_deg), || {
        format!("{n}: the nozzle cant must be from 0° to 45°")
    })?;
    not_negative(n, "time lit on the pad", b.lit_before_liftoff)?;
    curve(n, "thrust curve", &b.thrust_curve)?;
    require(
        b.thrust_curve
            .iter()
            .all(|&[t, f]| (0.0..=1.0).contains(&t) && f >= 0.0),
        || format!("{n}: the thrust curve runs over the burn (0 to 1) at thrusts of zero or more"),
    )?;
    require(b.thrust_curve.is_empty() || burn_share(b) > 0.0, || {
        format!("{n}: the thrust curve has no thrust in it")
    })?;
    if b.liquid() {
        require(b.thrust_curve.is_empty() && b.lit_before_liftoff == 0.0, || {
            format!("{n}: liquid boosters follow the throttle schedule and light with the core")
        })?;
    } else {
        require(b.engine_count == 1 && b.descent_drag.is_none(), || {
            format!("{n}: a solid motor has one nozzle and doesn't fly back")
        })?;
    }
    if let Some(d) = &b.descent_drag {
        check_drag(n, d)?;
    }
    not_negative(n, "lift-to-drag ratio", b.lift_to_drag)?;
    check_engine(&b.engine)
}

fn check_drag(owner: &str, d: &DragCurve) -> Result<(), String> {
    require(!d.points.is_empty(), || {
        format!("{owner}: the drag curve has no points")
    })?;
    curve(owner, "drag curve", &d.points)?;
    require(d.points.iter().all(|&[mach, cd]| mach >= 0.0 && cd >= 0.0), || {
        format!("{owner}: drag coefficients and Mach numbers can't be negative")
    })
}

fn check_profile(owner: &str, p: &FlightProfile) -> Result<(), String> {
    not_negative(owner, "pitch-over time", p.pitch_kick_time)?;
    positive(owner, "pitch-over duration", p.pitch_kick_duration)?;
    if let Some(deg) = p.pitch_kick_deg {
        require(deg.is_finite() && (0.0..90.0).contains(&deg), || {
            format!("{owner}: the pitch-over must be from 0° to 90°")
        })?;
    }
    positive(owner, "first-stage acceleration limit", p.max_accel_g)?;
    if let Some(g) = p.max_accel_g_with_fairing {
        positive(owner, "acceleration limit with the fairing on", g)?;
    }
    if let Some(q) = p.max_q_kpa {
        positive(owner, "dynamic-pressure limit", q)?;
    }
    positive(owner, "upper-stage acceleration limit", p.upper_max_accel_g)?;
    positive(owner, "first-stage cutoff altitude", p.meco_altitude_km)?;
    not_negative(owner, "separation delay", p.separation_delay)?;
    not_negative(owner, "ignition delay", p.ignition_delay)?;
    positive(owner, "fairing heating limit", p.fairing_heating_limit)?;
    not_negative(owner, "separation impulse", p.separation_dv)?;
    not_negative(owner, "strap-on separation delay", p.strap_on_separation_delay)?;
    for (what, points) in [
        ("throttle schedule", &p.throttle_schedule),
        ("core throttle schedule with strap-ons", &p.core_throttle_with_strap_ons),
        ("strap-on throttle schedule", &p.strap_on_throttle_schedule),
    ] {
        curve(owner, what, points)?;
        require(points.iter().all(|&[_, f]| f > 0.0), || {
            format!("{owner}: throttle settings must be more than zero")
        })?;
    }
    Ok(())
}

pub fn check_vehicle(v: &VehicleSpec) -> Result<(), String> {
    let n = &v.name;
    require((2..=MOST_STAGES).contains(&v.stages.len()), || {
        format!("{n} needs from 2 to {MOST_STAGES} stages")
    })?;
    for s in &v.stages {
        check_stage(s)?;
    }
    if let Some(b) = &v.side_boosters {
        check_strap_ons(b)?;
    }
    if let Some(f) = &v.fairing {
        positive(n, "fairing mass", f.mass)?;
        positive(n, "fairing diameter", f.diameter)?;
        positive(n, "fairing length", f.length)?;
    }
    let upper = v.stages.len() - 1;
    require(v.stages[..upper].iter().all(|s| !s.look.nose), || {
        format!("{n}: only the top stage can end in its own nose")
    })?;
    require(v.stages[0].jettisons.is_empty(), || {
        format!("{n}: only stages above the first drop anything partway through their burn")
    })?;
    // The first stage's own flight never lights any: vacuum nozzles can't fire in thick air.
    require(v.stages[..upper].iter().all(|s| s.vacuum_engines.is_none()), || {
        format!("{n}: only the upper stage can carry vacuum engines")
    })?;
    for s in &v.stages {
        require(
            s.vacuum_engines
                .as_ref()
                .is_none_or(|g| g.engine.propellant == s.engine.propellant),
            || {
                format!(
                    "{}: its vacuum engines must burn the same propellant as its main ones",
                    s.name
                )
            },
        )?;
    }
    require(!(v.stages[upper].look.nose && v.fairing.is_some()), || {
        format!("{n}: a top stage with its own nose carries its payload inside, without a fairing")
    })?;
    require(v.flight_profile.hot_staging_engines <= v.stages[0].engine_count, || {
        format!("{n}: hot staging can't keep more engines lit than the first stage has")
    })?;
    check_drag(n, &v.ascent_drag)?;
    if let Some(d) = &v.booster_descent_drag {
        check_drag(n, d)?;
    }
    not_negative(n, "booster lift-to-drag ratio", v.booster_lift_to_drag)?;
    if let Some(d) = &v.upper_descent_drag {
        check_drag(n, d)?;
    }
    for ld in v.upper_lift_to_drag {
        not_negative(n, "upper-stage lift-to-drag ratio", ld)?;
    }
    check_profile(n, &v.flight_profile)
}

pub fn check_payload(p: &PayloadSpec) -> Result<(), String> {
    let n = &p.name;
    positive(n, "mass", p.mass)?;
    count(n, "count", p.count, MOST_SATELLITES)?;
    not_negative(n, "adapter mass", p.adapter_mass)?;
    for x in p.size {
        positive(n, "each dimension", x)?;
    }
    not_negative(n, "drag area", p.drag_area)?;
    not_negative(n, "drag coefficient", p.drag_cd)?;
    not_negative(n, "separation speed", p.separation_speed)?;
    if let Some(e) = &p.propulsion {
        positive(n, "thruster thrust", e.thrust)?;
        positive(n, "thruster specific impulse", e.isp)?;
        not_negative(n, "thruster propellant", e.propellant)?;
    }
    if let Some(km) = p.operational_altitude_km {
        positive(n, "operational altitude", km)?;
    }
    Ok(())
}

/// Whether the payload can ride on this vehicle: a satellite inside a fairing wide enough for it,
/// or in the bay of a top stage with its own nose; a capsule alone on top of the upper stage.
pub fn check_fit(v: &VehicleSpec, p: &PayloadSpec) -> Result<(), String> {
    if let Some(top) = v.stages.last().filter(|s| s.look.nose) {
        return match p.shape {
            PayloadShape::Capsule => Err(format!(
                "{} ends in its own nose, with no room on top for {}",
                v.name, p.name
            )),
            PayloadShape::Satellite if p.diameter() > top.diameter => Err(format!(
                "{} is {:.1} m across and {}'s payload bay {:.1} m",
                p.name,
                p.diameter(),
                v.name,
                top.diameter
            )),
            PayloadShape::Satellite => Ok(()),
        };
    }
    match (&v.fairing, p.shape) {
        (Some(_), PayloadShape::Capsule) => Err(format!(
            "{} flies uncovered on top of the upper stage, and {} carries a payload fairing",
            p.name, v.name
        )),
        (None, PayloadShape::Satellite) => Err(format!("{} has no payload fairing to carry {} in", v.name, p.name)),
        (None, PayloadShape::Capsule) if p.count > 1 => {
            Err(format!("Only one {} fits on top of the upper stage", p.name))
        }
        (Some(f), PayloadShape::Satellite) if p.diameter() > f.diameter => Err(format!(
            "{} is {:.1} m across and {}'s fairing {:.1} m",
            p.name,
            p.diameter(),
            v.name,
            f.diameter
        )),
        _ => Ok(()),
    }
}

/// Everything a mission's vehicle and payload must be before they can fly.
pub fn check(v: &VehicleSpec, p: &PayloadSpec) -> Result<(), String> {
    check_vehicle(v)?;
    check_payload(p)?;
    check_fit(v, p)
}

/// A recovery's burns on no more engines than the stage has, stepping down as it lands.
fn check_landing(owner: &str, rec: &BoosterRecovery, engines: u32) -> Result<(), String> {
    let fits = |n: u32| (1..=engines).contains(&n);
    let mut counts = vec![rec.landing_engines];
    if let Some(li) = &rec.landing_ignition {
        counts.push(li.engines);
        if let Some(step) = &li.then {
            counts.push(step.engines);
            require(li.engines > step.engines && step.engines > rec.landing_engines, || {
                format!("{owner}: each step of the landing burn must leave fewer engines lit")
            })?;
        }
    }
    require(counts.into_iter().all(fits), || {
        format!("{owner}: the landing burn can light from 1 to {engines} engines")
    })
}

/// A mission's recoveries and burns, against the stages that fly them.
pub fn check_mission(m: &MissionSpec) -> Result<(), String> {
    let v = &m.vehicle;
    let first = &v.stages[0];
    let upper = &v.stages[v.stages.len() - 1];
    if let Some(rec) = &m.recovery {
        let n = &first.name;
        check_landing(n, rec, first.engine_count)?;
        require((1..=first.engine_count).contains(&rec.boostback_engines), || {
            format!("{n}: the boostback can light from 1 to {} engines", first.engine_count)
        })?;
        if let Some(eb) = &rec.entry_burn {
            require((1..=first.engine_count).contains(&eb.engines), || {
                format!("{n}: the entry burn can light from 1 to {} engines", first.engine_count)
            })?;
        }
    }
    if let Some(b) = &v.side_boosters {
        for rec in &m.side_recovery {
            check_landing(&b.name, rec, b.engine_count)?;
        }
    }
    if let Some(rec) = &m.upper_recovery {
        let n = &upper.name;
        require(v.stages.len() > 1, || {
            format!("{n}: only an upper stage flies home from orbit")
        })?;
        check_landing(n, &rec.landing(), upper.engine_count)?;
        positive(n, "flip rate", rec.flip_rate_deg)?;
    }
    for plan in m.burns.iter().chain(&m.disposal) {
        if let Some(k) = plan.engines {
            require((1..=upper.engine_count).contains(&k), || {
                format!(
                    "{}: {} can light from 1 to {} engines",
                    upper.name, plan.name, upper.engine_count
                )
            })?;
        }
    }
    Ok(())
}

/// The share of a solid's burn time it would take at full rated thrust: the area under its
/// thrust curve, 1 without one.
fn burn_share(b: &SideBoosterSpec) -> f64 {
    let p = &b.thrust_curve;
    if p.is_empty() {
        return 1.0;
    }
    p.windows(2)
        .map(|w| 0.5 * (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]))
        .sum()
}

/// One burn on paper.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Burn {
    pub name: String,
    /// At full throttle, s.
    pub duration: f64,
    pub start_mass: f64,
    pub end_mass: f64,
    /// The rocket equation's velocity change in vacuum, m/s.
    pub delta_v: f64,
}

/// What a design can do before it flies: liftoff thrust against weight, and the rocket equation
/// through each burn at vacuum specific impulse, without the losses to gravity, drag and steering
/// that the simulated flight takes.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performance {
    pub liftoff_mass: f64,
    /// Sea-level thrust as the vehicle rises, strap-ons included, N.
    pub liftoff_thrust: f64,
    pub thrust_to_weight: f64,
    pub burns: Vec<Burn>,
    /// Over all the burns, m/s.
    pub delta_v: f64,
}

/// Full-throttle mass flow and vacuum exhaust velocity of a stage's engines, vacuum engines
/// included.
fn stage_flow(s: &StageSpec) -> (f64, f64) {
    let groups =
        std::iter::once((&s.engine, s.engine_count)).chain(s.vacuum_engines.as_ref().map(|g| (&g.engine, g.count)));
    let (flow, thrust) = groups.fold((0.0, 0.0), |(flow, thrust), (e, n)| {
        let f = e.mass_flow() * e.throttle_max * n as f64;
        (flow + f, thrust + f * e.isp_vac * G0)
    });
    (flow, thrust / flow)
}

/// The rocket equation from `start` down to `end` kg; nothing if no mass goes.
fn delta_v(exhaust_velocity: f64, start: f64, end: f64) -> f64 {
    if end > 0.0 && start > end {
        exhaust_velocity * (start / end).ln()
    } else {
        0.0
    }
}

pub fn performance(v: &VehicleSpec, p: &PayloadSpec) -> Performance {
    let liftoff_mass = v.liftoff_mass(p.total_mass());
    let sb = v.side_boosters.as_ref();
    let mut liftoff_thrust = v.stages.first().map_or(0.0, |s| {
        s.engine.thrust(s.engine.throttle_max, P_SL) * s.engine_count as f64
    });
    let mut burns = Vec::new();
    let mut mass = liftoff_mass;

    for (i, s) in v.stages.iter().enumerate() {
        let (flow, c) = stage_flow(s);
        let mut left = s.propellant;
        // Strap-ons burn alongside the first stage until they burn out and drop away.
        if let (0, Some(b)) = (i, sb) {
            let burnt = b.burnt_by_liftoff();
            let level = b.burn_curve().level(burnt / b.propellant);
            let axial = b.cant_deg.to_radians().cos();
            liftoff_thrust += b.engine.thrust(level, P_SL) * (b.count * b.engine_count) as f64 * axial;
            let strap_prop = (b.propellant - burnt) * b.count as f64;
            let each = b.engine.mass_flow() * b.engine_count as f64;
            let strap_time = (b.propellant / (each * burn_share(b)) - b.lit_before_liftoff).max(0.0);
            // Should the core run dry first, the strap-ons drop with it.
            let time = strap_time.min(left / flow);
            let strap_flow = if strap_time > 0.0 { strap_prop / strap_time } else { 0.0 };
            let (core_burnt, strap_burnt) = (flow * time, strap_flow * time);
            let c_both = (flow * c + strap_flow * b.engine.isp_vac * G0 * axial) / (flow + strap_flow);
            let end = mass - core_burnt - strap_burnt;
            burns.push(Burn {
                name: format!("{} with {} × {}", s.name, b.count, b.name),
                duration: time,
                start_mass: mass,
                end_mass: end,
                delta_v: delta_v(c_both, mass, end),
            });
            left -= core_burnt;
            mass = end - (b.dry_mass * b.count as f64 + (strap_prop - strap_burnt));
        }
        let end = mass - left;
        burns.push(Burn {
            name: s.name.clone(),
            duration: left / flow,
            start_mass: mass,
            end_mass: end,
            delta_v: delta_v(c, mass, end),
        });
        // The fairing goes at the first staging, about where most flights drop it.
        mass = end - s.dry_mass - if i == 0 { v.fairing_mass() } else { 0.0 };
    }
    Performance {
        liftoff_mass,
        liftoff_thrust,
        thrust_to_weight: liftoff_thrust / (liftoff_mass * G0),
        delta_v: burns.iter().map(|b| b.delta_v).sum(),
        burns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::mission::LandingTarget;

    #[test]
    fn every_catalog_mission_is_a_valid_design() {
        for m in catalog::missions() {
            assert_eq!(check(&m.vehicle, &m.payload), Ok(()), "{}", m.id);
        }
    }

    #[test]
    fn the_catalog_offers_each_engine_and_motor_once() {
        let engines = catalog::engines();
        for (i, e) in engines.iter().enumerate() {
            assert!(!engines[..i].contains(e), "{} twice", e.name);
            assert_eq!(check_engine(e), Ok(()));
        }
        // Both of New Glenn's BE-4 ratings, as different engines.
        assert_eq!(engines.iter().filter(|e| e.name == "BE-4").count(), 2);
        let motors: Vec<String> = catalog::strap_ons().into_iter().map(|b| b.name).collect();
        assert_eq!(
            motors,
            ["Falcon Heavy side booster", "GEM 63", "GEM 63XL", "P120C", "SRB-3"]
        );
    }

    #[test]
    fn nonsense_is_turned_back_with_what_is_wrong() {
        let m = catalog::mission("starlink-10-50").expect("preset");
        let mut v = m.vehicle.clone();
        v.stages[1].propellant = -5.0;
        let e = check(&v, &m.payload).unwrap_err();
        assert!(e.contains("propellant must be more than zero"), "{e}");

        let mut v = m.vehicle.clone();
        v.stages[0].engine.thrust_vac = f64::NAN;
        assert!(check(&v, &m.payload).unwrap_err().contains("vacuum thrust"));

        let mut v = m.vehicle.clone();
        v.stages[0].engine_count = 0;
        assert!(check(&v, &m.payload).unwrap_err().contains("engines must be from 1"));

        let mut p = m.payload.clone();
        p.size = [9.0, 2.0, 0.3];
        let e = check(&m.vehicle, &p).unwrap_err();
        assert!(e.contains("9.0 m across"), "{e}");

        let ship = catalog::mission("starship-flight-15").expect("preset");
        let mut v = ship.vehicle.clone();
        v.stages[0].vacuum_engines = v.stages[1].vacuum_engines.clone();
        let e = check(&v, &ship.payload).unwrap_err();
        assert!(e.contains("only the upper stage can carry vacuum engines"), "{e}");

        let mut v = ship.vehicle.clone();
        v.stages[1].vacuum_engines.as_mut().expect("Raptor Vacuums").engine = m.vehicle.stages[1].engine.clone();
        let e = check(&v, &ship.payload).unwrap_err();
        assert!(e.contains("same propellant"), "{e}");
    }

    #[test]
    fn the_rocket_equation_runs_through_each_burn() {
        let m = catalog::mission("starlink-10-50").expect("preset");
        let (v, p) = (&m.vehicle, &m.payload);
        let perf = performance(v, p);
        assert_eq!(perf.burns.len(), 2);
        let s2 = &v.stages[1];
        let start = s2.wet_mass() + p.total_mass();
        let want = s2.engine.isp_vac * G0 * (start / (start - s2.propellant)).ln();
        assert!((perf.burns[1].delta_v - want).abs() < 1e-6);
        assert!((perf.burns[0].start_mass - v.liftoff_mass(p.total_mass())).abs() < 1e-6);
        // A Falcon 9 lifting Starlinks: about 1.3-1.5 g off the pad and 9-11 km/s on paper.
        assert!((1.2..1.6).contains(&perf.thrust_to_weight), "{}", perf.thrust_to_weight);
        assert!((9_000.0..11_500.0).contains(&perf.delta_v), "{}", perf.delta_v);
        let burn = s2.burn_time();
        assert!((perf.burns[1].duration - burn / s2.engine.throttle_max).abs() < 1e-6);
    }

    /// What the editor does to a vehicle it copies: the pitch-over fitted to the real vehicle's
    /// flights is solved for instead, and a drone ship waits where the booster comes down.
    #[test]
    fn edited_designs_fly_with_a_solved_pitch_over() {
        let mut m = catalog::mission("starlink-10-50").expect("preset");
        m.vehicle.stages[1].propellant *= 1.1;
        if let Some(LandingTarget::DroneShip { downrange_km, .. }) = m.recovery.as_mut().map(|r| &mut r.target) {
            *downrange_km = None;
        }
        let r = crate::simulate(&m).expect("flies");
        assert_eq!(r.summary.outcome, "success", "{:?}", r.summary.warnings);
        assert!(r.summary.landing.as_ref().is_some_and(|l| l.success));

        // Atlas V 521: two solids instead of five lift 14 of the 551's 27 satellites, and run dry
        // short of orbit with 20.
        let mut m = catalog::mission("amazon-leo-la-07").expect("preset");
        m.vehicle.side_boosters.as_mut().expect("solids").count = 2;
        m.vehicle.flight_profile.pitch_kick_deg = None;
        m.payload.count = 14;
        let r = crate::simulate(&m).expect("flies");
        assert_eq!(r.summary.outcome, "success", "{:?}", r.summary.warnings);
        m.payload.count = 20;
        let r = crate::simulate(&m).expect("flies");
        assert_eq!(r.summary.outcome, "failure");
        assert!(r.summary.warnings.iter().any(|w| w.contains("ran out of propellant")));
    }

    #[test]
    fn a_stack_too_heavy_to_rise_stays_on_the_pad() {
        use crate::record::{STRIDE, field};
        let mut m = catalog::mission("amazon-leo-la-07").expect("preset");
        m.vehicle.stages[0].propellant *= 4.0;
        assert!(performance(&m.vehicle, &m.payload).thrust_to_weight < 1.0);
        let r = crate::simulate(&m).expect("runs");
        assert_eq!(r.summary.outcome, "failure");
        assert_eq!(r.summary.warnings.len(), 1, "{:?}", r.summary.warnings);
        assert!(r.summary.warnings[0].starts_with("Liftoff thrust"));
        assert_eq!(r.bodies.len(), 1);
        assert_eq!(r.bodies[0].end_reason, "Pad abort");
        assert_eq!(
            r.events.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["padAbort"]
        );
        assert!(r.summary.max_q.is_none() && r.summary.max_accel_g.is_none());
        let (t, alt, speed, engines, solids) = (
            field("t"),
            field("alt"),
            field("speed"),
            field("engines"),
            field("strapOn"),
        );
        let (x, ax) = (field("x"), field("ax"));
        let rows: Vec<&[f64]> = r.tracks[0].chunks(STRIDE).collect();
        assert!(rows.len() > 20);
        for row in rows {
            assert!(row[alt].abs() < 1.0 && row[speed] < 1e-6, "{row:?}");
            // It stands upright.
            let r = glam::DVec3::new(row[x], row[x + 1], row[x + 2]);
            let axis = glam::DVec3::new(row[ax], row[ax + 1], row[ax + 2]);
            assert!(axis.dot(r.normalize()) > 0.9999, "{row:?}");
            // The core runs on the hold-downs, then shuts down; the solids never light.
            assert_eq!(row[engines] > 0.0, row[t] < 3.0, "{row:?}");
            assert_eq!(row[solids], 0.0);
        }
    }

    #[test]
    fn strap_ons_burn_alongside_the_core_then_drop() {
        let m = catalog::mission("amazon-leo-la-07").expect("preset");
        let (v, p) = (&m.vehicle, &m.payload);
        let b = v.side_boosters.as_ref().expect("Atlas V 551 has solids");
        let perf = performance(v, p);
        assert_eq!(perf.burns.len(), 3);
        let solids = &perf.burns[0];
        // GEM 63s burn 108 s from ignition, a second of it on the pad.
        assert!((106.0..108.0).contains(&solids.duration), "{}", solids.duration);
        let dropped = solids.end_mass - perf.burns[1].start_mass;
        assert!((dropped - b.dry_mass * b.count as f64).abs() < 1.0, "{dropped}");
        // The core alone then burns what the solids' phase left it.
        let core = &v.stages[0];
        let flow = core.engine.mass_flow() * core.engine.throttle_max * core.engine_count as f64;
        let burnt = flow * (solids.duration + perf.burns[1].duration);
        assert!((burnt - core.propellant).abs() < 1.0);
        assert!(perf.thrust_to_weight > 1.0);
    }
}
