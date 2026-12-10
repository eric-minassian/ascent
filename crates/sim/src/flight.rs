//! The flight program: liftoff, pitch-over and gravity turn, staging, closed-loop insertion,
//! coast and restart burns, deployment and disposal; then, on their own, the recovered booster,
//! strap-ons, fairing halves and every satellite.

use crate::atmosphere::{Atmosphere, Sounding};
use crate::cloud;
use crate::constants::{G0, MU_EARTH, OMEGA_EARTH, R_EQ};
use crate::dynamics::{
    self, BodyConfig, Command, Environment, State, Steering, StrapOns, evaluate, in_plane, local_frame, rk4,
};
use crate::frames::{
    Geodetic, OMEGA_VEC, ecef_to_eci, ecef_to_geodetic, eci_to_ecef, enu_basis, geodetic_to_ecef, relative_velocity,
    surface_distance,
};
use crate::gravity::GravityModel;
use crate::guidance::{self, Frame, InsertionTarget, UpperStage};
use crate::mission::{BoosterRecovery, BurnGoal, BurnPlan, BurnTrigger, LandingTarget, MissionSpec, TargetOrbit};
use crate::orbit::{self, Elements};
use crate::record::{
    BodyInfo, BodyKind, Compared, Comparison, Event, FIELDS, Landing, Part, Peak, RunInfo, Shape, SimResult, Snapshot,
    Summary, Track, Weather, field,
};
use crate::skirt::{self, Wall};
use crate::time::Epoch;
use crate::vehicle::{DragCurve, FairingSpec, PayloadShape, PayloadSpec, SideBoosterSpec, StageLook};
use glam::DVec3;
use std::cell::Cell;
use std::f64::consts::PI;

mod ship;

/// Integration step through powered and atmospheric flight, s.
const H_FINE: f64 = 0.05;
/// Sample spacing for playback: Hermite interpolation of position and velocity fills the gaps.
const SAMPLE_FINE: f64 = 0.5;
/// How long the engines of a stack too heavy to rise run before shutting down, s: about as long as
/// Falcon 9's run on the hold-downs from ignition at T-3 s.
const PAD_HOLD: f64 = 3.0;
/// How long a pad abort is shown for, s.
const PAD_ABORT_END: f64 = 15.0;
const SAMPLE_COAST: f64 = 5.0;
const SAMPLE_PAYLOAD: f64 = 20.0;
/// Guidance re-solve interval for the upper stage, s.
const GUIDANCE_CYCLE: f64 = 2.0;
/// Below this time to go the steering is frozen: cutoff conditions stop being controllable.
const GUIDANCE_FREEZE: f64 = 12.0;
/// Upper stage and debris below this height are taken to break up on re-entry, m.
const REENTRY_ALT: f64 = 80_000.0;
/// The exhaust jet is followed to `cloud::JET_TOP` or the first stage's cutoff, or this long after
/// liftoff for a vehicle that never gets there, s.
const CLOUD_SOURCE_END: f64 = 300.0;

pub fn simulate(m: &MissionSpec) -> Result<SimResult, String> {
    Plan::new(m)?.run()
}

/// The pole of the great circle a pitch-over along `azimuth` (relative to the rotating Earth, rad)
/// sets off on from the pad at `r0`: inertial at liftoff, the plane the gravity turn keeps to.
fn turn_plane(r0: DVec3, azimuth: f64) -> DVec3 {
    let (_, _, _, east, north, _) = local_frame(r0);
    r0.normalize()
        .cross(north * azimuth.cos() + east * azimuth.sin())
        .normalize()
}

/// What the run is built from: the mission plus everything derived from it before liftoff.
struct Plan<'m> {
    m: &'m MissionSpec,
    env: Environment,
    site: Geodetic,
    /// Launch pad, inertial, at liftoff.
    r0: DVec3,
    /// Launch azimuth relative to the rotating Earth (what the pitch-over aims along), rad.
    azimuth: f64,
    /// The plane the first stage's gravity turn keeps to (see `turn_plane`).
    turn_plane: DVec3,
    /// Re-aimed as the guidance learns where cutoff will be (see `retarget`).
    target: Cell<InsertionTarget>,
    /// Mean true anomaly the orbit is entered at, rad: where cutoff falls relative to perigee.
    insertion_anomaly: Cell<f64>,
    inclination_reachable: bool,
    /// First-stage propellant kept for recovery, kg.
    reserve: f64,
    /// Liquid strap-on propellant kept for their recovery, kg, all of them together.
    side_reserve: f64,
    warnings: Vec<String>,
}

struct Output {
    bodies: Vec<BodyInfo>,
    tracks: Vec<Track>,
    events: Vec<Event>,
    summary: Summary,
}

/// How far a burn is from its goal: negative until it's met, given the step's steering.
type Metric = Box<dyn Fn(&State, &Steering) -> f64>;
type Steer = Box<dyn Fn(&State) -> Steering>;

/// A body flown through a phase of its own: the output body it records into, its configuration,
/// and its time and state, which the phase advances.
struct Leg {
    id: usize,
    cfg: BodyConfig,
    t: f64,
    s: State,
}

impl Output {
    fn add_body(
        &mut self,
        name: impl Into<String>,
        kind: BodyKind,
        parent: Option<usize>,
        start: f64,
        track: Track,
        parts: Vec<Part>,
    ) -> usize {
        let id = self.bodies.len();
        self.bodies.push(BodyInfo {
            id,
            name: name.into(),
            kind,
            parent,
            start,
            end: start,
            end_reason: String::new(),
            shapes: vec![Shape { from: start, parts }],
        });
        self.tracks.push(track);
        id
    }

    fn event(&mut self, t: f64, body: usize, kind: &str, label: impl Into<String>, detail: impl Into<String>) {
        self.events.push(Event {
            t,
            body,
            kind: kind.into(),
            label: label.into(),
            detail: detail.into(),
        });
    }

    fn reshape(&mut self, body: usize, from: f64, parts: Vec<Part>) {
        self.bodies[body].shapes.push(Shape { from, parts });
    }

    fn end(&mut self, body: usize, t: f64, reason: impl Into<String>) {
        self.bodies[body].end = t;
        self.bodies[body].end_reason = reason.into();
    }
}

fn record(env: &Environment, track: &mut Track, cfg: &BodyConfig, cmd: &Command, t: f64, s: &State) {
    let (_, d) = evaluate(env, cfg, cmd, t, s);
    track.push(env, t, s, &d);
}

fn record_if_due(env: &Environment, track: Option<&mut Track>, cfg: &BodyConfig, cmd: &Command, t: f64, s: &State) {
    if let Some(tr) = track
        && tr.due(t)
    {
        record(env, tr, cfg, cmd, t, s);
    }
}

fn altitude(r: DVec3) -> f64 {
    ecef_to_geodetic(r).alt
}

/// Above this apogee an orbit is a departure, described by its C3: J2 alone moves the osculating
/// apogee of a near-escape orbit by hundreds of thousands of kilometres between perigee and 1,000 km.
const DEPARTURE_APOGEE_KM: f64 = 100_000.0;

/// Characteristic energy, km²/s²: the square of the speed left far from Earth, so with the zonal
/// terms in the potential. Leaving them out would misjudge it by up to 0.06 km²/s² in low orbit.
fn c3(g: &GravityModel, r: DVec3, v: DVec3) -> f64 {
    (v.length_squared() - 2.0 * g.potential(r)) / 1e6
}

/// How a vehicle that came down softly on `target` ends.
fn end_of_landing(target: &LandingTarget) -> &'static str {
    match target {
        LandingTarget::Tower { .. } => "Caught",
        LandingTarget::Splashdown { .. } => "Splashed down",
        _ => "Landed",
    }
}

/// Fastest a vehicle can come down onto legs or into the tower's arms and survive, m/s.
const SOFT_LANDING_SPEED: f64 = 4.0;

/// Farthest a landing burn steers for its target, m: tilted its 35° at most for the ten seconds
/// or so it lasts, it moves the stage a few hundred metres.
const MAX_DIVERT: f64 = 1_000.0;

/// `from` turned toward `to` by at most `angle` rad.
fn turn_toward(from: DVec3, to: DVec3, angle: f64) -> DVec3 {
    let between = from.angle_between(to);
    if between <= angle || between < 1e-9 {
        return to;
    }
    let axis = from.cross(to).normalize_or(from.any_orthonormal_vector());
    glam::DQuat::from_axis_angle(axis, angle) * from
}

/// `s` moved `height` m along the long axis `axis`: where a piece that sat that far up the stack
/// starts on its own. Each body's track follows its own base, as the stack's follows the first
/// stage's, so a stage or fairing set free starts where it sat rather than at the bottom.
fn up_the_stack(s: State, axis: DVec3, height: f64) -> State {
    State {
        r: s.r + axis * height,
        ..s
    }
}

/// "Second-stage cutoff", "Third-stage ignition": what stage `k` (from 0) does.
fn stage_label(k: usize, what: &str) -> String {
    match ["First", "Second", "Third", "Fourth", "Fifth"].get(k) {
        Some(nth) => format!("{nth}-stage {what}"),
        None => format!("Stage {} {what}", k + 1),
    }
}

/// "1 engine", "3 engines".
fn engines(n: u32) -> String {
    format!("{n} engine{}", if n == 1 { "" } else { "s" })
}

fn schedule(points: &[[f64; 2]], t: f64) -> f64 {
    points.iter().rfind(|p| t >= p[0]).map_or(1.0, |p| p[1])
}

/// The result of first-stage flight up to main engine cutoff.
struct Stage1 {
    t: f64,
    s: State,
    cfg: BodyConfig,
    /// Liquid strap-on cutoff, if any.
    beco: Option<f64>,
    /// Strap-on separation, if any; `aux` is the propellant they take with them.
    side_sep: Option<(f64, State)>,
    /// Fairing jettison during the first-stage burn, if any.
    fairing_sep: Option<(f64, State)>,
    /// The steering law in force at cutoff, when the first stage flew closed-loop.
    guidance: Option<(Frame, guidance::Params)>,
    failure: Option<String>,
    warning: Option<String>,
}

/// Everything separated from the upper stage, flown after it.
enum Spawn {
    SideBoosters {
        t: f64,
        s: State,
    },
    Booster {
        t: f64,
        s: State,
    },
    /// Stage `k`, spent and dropped between the first and the one that goes on, weighing `dry`
    /// with its propellant gone.
    Stage {
        k: usize,
        t: f64,
        s: State,
        dry: f64,
    },
    Fairings {
        t: f64,
        s: State,
    },
    /// Each satellite's release.
    Payloads(Vec<(f64, State)>),
}

#[derive(Clone, Copy)]
struct Target {
    geo: Geodetic,
    ecef: DVec3,
}

/// A stage flying itself back: what it weighs and burns, its engines, and how it falls.
#[derive(Clone)]
struct Returner {
    cfg: BodyConfig,
    engines: u32,
    /// Lift-to-drag ratio its grid fins trim to.
    lift_to_drag: f64,
    /// Engines still burning from hot staging, at their lowest throttle, until the turn is done.
    hot_staging_engines: u32,
}

/// How a booster flight ended.
struct BoosterRun {
    t: f64,
    s: State,
    landed_at: Geodetic,
    vertical_speed: f64,
    horizontal_speed: f64,
    /// Height above the ground the landing burn lit at.
    ignition_agl: Option<f64>,
    events: Vec<(f64, &'static str, String, String)>,
    reason: String,
}

/// Where a booster is in its recovery, for predicting the rest of it.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    BeforeEntry,
    /// In the entry burn, holding this tilt off retrograde for the rest of it.
    Entry(DVec3),
    Glide,
    /// In the landing burn on this many engines.
    Landing(u32),
}

/// Lowest perigee a mission may target, km: below it an orbit decays within a revolution or so.
const MIN_PERIGEE_KM: f64 = 120.0;

/// Osculating less mean perigee and apogee heights (km) and inclination (deg) at `s` and `at`:
/// how far a height or inclination given as a catalogue would give it moves when aimed at
/// osculating from here. Zero where SGP4 doesn't apply.
fn mean_offset(s: &State, at: Epoch) -> [f64; 3] {
    orbit::mean_elements(s.r, s.v, at).map_or([0.0; 3], |mean| {
        let osc = Elements::from_state(s.r, s.v);
        [
            osc.perigee_km - mean.perigee_km,
            osc.apogee_km - mean.apogee_km,
            osc.inclination - mean.inclination,
        ]
    })
}

/// What the insertion guidance and the pitch-over aim at for a target orbit.
struct Aim {
    target: InsertionTarget,
    /// Launch azimuth relative to the rotating Earth, rad.
    azimuth: f64,
    /// The inclination is below the pad's latitude; the plane is the nearest one there is.
    unreachable: bool,
}

/// Furthest from perigee a mission's apogee time may put cutoff, rad.
const MAX_INSERTION_ANOMALY: f64 = 2.0;

/// When a coast from (t, s) reaches its first apogee, if it does within a couple of revolutions
/// and stays out of the atmosphere.
fn first_apogee(env: &Environment, cfg: &BodyConfig, t: f64, s: State) -> Option<f64> {
    const STEP: f64 = 10.0;
    let cmd = Command::coast(Steering::InertialPrograde);
    let radial = |s: &State| s.r.dot(s.v);
    let (mut t, mut s) = (t, s);
    for _ in 0..2_000 {
        if altitude(s.r) < REENTRY_ALT {
            return None;
        }
        let next = rk4(env, cfg, &cmd, t, &s, STEP);
        if radial(&s) > 0.0 && radial(&next) <= 0.0 {
            let (mut lo, mut hi) = (0.0, STEP);
            for _ in 0..25 {
                let mid = 0.5 * (lo + hi);
                if radial(&rk4(env, cfg, &cmd, t, &s, mid)) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return Some(t + 0.5 * (lo + hi));
        }
        (t, s) = (t + STEP, next);
    }
    None
}

/// Aims at `o` as if its elements were osculating at cutoff, which `Plan::retarget` refines.
fn aim(o: &TargetOrbit, r0: DVec3) -> Result<Aim, String> {
    let rp = R_EQ + o.perigee_km * 1000.0;
    let ra = R_EQ + o.apogee_km * 1000.0;
    let r_ins = (R_EQ + o.insertion_km.unwrap_or(o.perigee_km) * 1000.0).clamp(rp, ra);
    let (v_ins, climb) =
        orbit::conditions_at_radius(rp, ra, r_ins, MU_EARTH).ok_or("The insertion height isn't on the target orbit")?;
    let fpa = if o.insertion_before_perigee { -climb } else { climb };

    let up = r0.normalize();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let inc = o.inclination_deg.to_radians();
    let (normal, beta, unreachable) = match o.raan_deg {
        // A plane fixed in space (r0 is inertial, x toward the equinox), followed from the pad
        // along its direction of motion there.
        Some(raan) => {
            let raan = raan.to_radians();
            let normal = DVec3::new(inc.sin() * raan.sin(), -inc.sin() * raan.cos(), inc.cos());
            let dir = normal.cross(up);
            (normal, dir.dot(east).atan2(dir.dot(north)), false)
        }
        // The plane through the pad at liftoff with the target inclination (spherical Earth,
        // geocentric latitude): sin β = cos i / cos φ.
        None => {
            let lat_c = (r0.z / r0.length()).asin();
            let ratio = inc.cos() / lat_c.cos();
            let mut beta = ratio.clamp(-1.0, 1.0).asin();
            if !o.northbound {
                beta = PI - beta;
            }
            let dir = east * beta.sin() + north * beta.cos();
            (up.cross(dir).normalize(), beta, ratio.abs() > 1.0)
        }
    };
    // Aim the pitch-over so the ground-relative velocity, plus the pad's own eastward speed,
    // points along the plane at orbital speed, unless the range sets the azimuth.
    let v_pad = OMEGA_EARTH * r0.x.hypot(r0.y);
    Ok(Aim {
        target: InsertionTarget {
            radius: r_ins,
            fpa,
            energy: orbit::energy_of(rp, ra, MU_EARTH),
            normal,
            free_node: o.raan_deg.is_none() && !unreachable,
            mu: MU_EARTH,
        },
        azimuth: o.launch_azimuth_deg.map_or_else(
            || (v_ins * beta.sin() - v_pad).atan2(v_ins * beta.cos()),
            f64::to_radians,
        ),
        unreachable,
    })
}

impl<'m> Plan<'m> {
    /// Moves the insertion target so the orbit's mean elements, rather than its osculating ones
    /// at cutoff, come out as the mission gives them: the target becomes the osculating state of
    /// those mean elements at the cutoff the guidance has just predicted. Where SGP4 doesn't apply
    /// the target stays osculating. `coast` is what the stage coasts as after cutoff.
    fn retarget(&self, p: &guidance::Prediction, coast: &BodyConfig) {
        if !p.reached {
            return;
        }
        let at = self.env.epoch.plus(p.t);
        let Some(now) = orbit::mean_elements(p.state.r, p.state.v, at) else {
            return;
        };
        let o = &self.m.orbit;
        let (rp, ra) = (R_EQ + o.perigee_km * 1000.0, R_EQ + o.apogee_km * 1000.0);
        let a = 0.5 * (rp + ra);
        let e = (ra - rp) / (ra + rp);
        // Argument of latitude at cutoff. In a plane fixed beforehand, measured from that plane's
        // node, where the prediction still lies off it while the guidance yaws in.
        let u = (now.arg_perigee + now.true_anomaly).to_radians()
            + o.raan_deg.map_or(0.0, |raan| {
                let (raan, inc) = (raan.to_radians(), o.inclination_deg.to_radians());
                let node = DVec3::new(raan.cos(), raan.sin(), 0.0);
                let normal = DVec3::new(inc.sin() * raan.sin(), -inc.sin() * raan.cos(), inc.cos());
                let r = p.state.r;
                let in_target = r.dot(normal.cross(node)).atan2(r.dot(node));
                let osc = Elements::from_state(r, p.state.v);
                crate::frames::wrap_pi(in_target - (osc.arg_perigee + osc.true_anomaly).to_radians())
            });
        // Entered at mean true anomaly ν: perigee where the argument of latitude is u − ν.
        let entered_at = |nu: f64| {
            let mean = Elements {
                semi_major_axis: a,
                eccentricity: e,
                // Unless it's out of reach from the pad, when the plane is the nearest one there is.
                inclination: if self.inclination_reachable {
                    o.inclination_deg
                } else {
                    now.inclination
                },
                raan: o.raan_deg.unwrap_or(now.raan),
                arg_perigee: (u - nu).to_degrees(),
                true_anomaly: nu.to_degrees(),
                ..now
            };
            orbit::osculating_state(&mean, at)
        };
        // Where along the orbit cutoff falls: at perigee unless an insertion height is given, or
        // wherever puts the first apogee on time.
        let nu = match (o.apogee_at, o.insertion_km) {
            (Some(when), _) => {
                // Newton's method on the apogee the coast from each aim reaches: entering the
                // orbit dν later brings apogee dν/n sooner. On a nearly circular orbit a few
                // hundredths of a degree of flight-path angle move it by minutes, and the J2
                // field moves it as much, so the coast is flown, not taken from the elements.
                // Warm-started from the last cycle's aim, it takes one step once settled.
                let n = (MU_EARTH / a.powi(3)).sqrt();
                let mut nu = self.insertion_anomaly.get();
                for _ in 0..4 {
                    let Some(t) = entered_at(nu)
                        .and_then(|(r, v)| first_apogee(&self.env, coast, p.t, State { r, v, ..p.state }))
                    else {
                        break;
                    };
                    nu = (nu + (t - when) * n).clamp(-MAX_INSERTION_ANOMALY, MAX_INSERTION_ANOMALY);
                    if (t - when).abs() < 0.05 {
                        break;
                    }
                }
                self.insertion_anomaly.set(nu);
                nu
            }
            (None, Some(km)) => {
                let r = (R_EQ + km * 1000.0).clamp(rp, ra);
                let nu = if e > 1e-9 {
                    ((a * (1.0 - e * e) / r - 1.0) / e).clamp(-1.0, 1.0).acos()
                } else {
                    0.0
                };
                if o.insertion_before_perigee { -nu } else { nu }
            }
            (None, None) => 0.0,
        };
        let Some((r, v)) = entered_at(nu) else {
            return;
        };
        self.target.set(InsertionTarget {
            radius: r.length(),
            fpa: (r.dot(v) / (r.length() * v.length())).asin(),
            energy: 0.5 * v.length_squared() - MU_EARTH / r.length(),
            normal: r.cross(v).normalize(),
            free_node: self.target.get().free_node,
            mu: MU_EARTH,
        });
    }

    fn new(m: &'m MissionSpec) -> Result<Self, String> {
        let v = &m.vehicle;
        if m.recovery.is_some() && v.booster_descent_drag.is_none() {
            return Err(format!("{}'s first stage isn't built to land", v.name));
        }
        if !m.side_recovery.is_empty() {
            let Some(b) = v
                .side_boosters
                .as_ref()
                .filter(|b| b.liquid() && b.descent_drag.is_some())
            else {
                return Err(format!("{}'s strap-ons aren't built to land", v.name));
            };
            if m.side_recovery.len() as u32 > b.count {
                return Err(format!(
                    "{} has {} strap-ons, and {} are flown back",
                    v.name,
                    b.count,
                    m.side_recovery.len()
                ));
            }
        }
        crate::design::check(v, &m.payload)?;
        crate::design::check_mission(m)?;
        let epoch = Epoch::parse_iso(&m.launch_time)
            .ok_or_else(|| format!("Launch time {:?} isn't an ISO 8601 UTC time", m.launch_time))?;
        let mut env = Environment::new(epoch);
        env.atmosphere = Atmosphere::new(m.weather.clone());
        if let Some(later) = &m.landing_weather {
            let released = |s: &Sounding| {
                Epoch::parse_iso(&s.released)
                    .ok_or_else(|| format!("The {} sounding's release {:?} isn't a UTC time", s.station, s.released))
            };
            let first = m.weather.as_ref().map(released).transpose()?.unwrap_or(epoch);
            let then = released(later)?;
            if then.j2000 <= first.j2000 {
                return Err("The landing's sounding has to be released after the launch's".into());
            }
            let from = 0.5 * (first.j2000 + then.j2000) - epoch.j2000;
            env.later = Some((from, Atmosphere::new(Some(later.clone()))));
        }
        let site = Geodetic::from_degrees(m.site.lat, m.site.lon, m.site.alt);
        let r0 = ecef_to_eci(geodetic_to_ecef(site), env.theta(0.0));
        let mut warnings = Vec::new();

        let o = &m.orbit;
        if o.apogee_km < o.perigee_km {
            return Err("The target apogee is below the perigee".into());
        }
        // A perigee too low to stay up is a mistake unless a burn raises it later or the stage
        // is meant to come back down, as Starship's ascents do.
        if o.perigee_km < MIN_PERIGEE_KM && m.burns.is_empty() && m.upper_recovery.is_none() {
            return Err("The target perigee is too low to stay in orbit (under 120 km)".into());
        }
        if o.apogee_at.is_some() && o.insertion_km.is_some() {
            return Err("Give either the cutoff height or the time of the first apogee, not both".into());
        }
        let aim = aim(o, r0)?;
        if aim.unreachable {
            warnings.push(format!(
                "{:.1}° can't be reached directly from {:.1}° latitude; flying the lowest reachable inclination instead",
                o.inclination_deg,
                (r0.z / r0.length()).asin().to_degrees().abs()
            ));
        }
        let reserve = m
            .recovery
            .as_ref()
            .map_or(0.0, |r| r.reserve_kg)
            .clamp(0.0, v.stages[0].propellant);
        let side_reserve = v.side_boosters.as_ref().map_or(0.0, |b| {
            m.side_recovery
                .iter()
                .map(|r| r.reserve_kg.clamp(0.0, b.propellant))
                .sum()
        });
        Ok(Self {
            m,
            env,
            site,
            r0,
            azimuth: aim.azimuth,
            turn_plane: turn_plane(r0, aim.azimuth),
            target: Cell::new(aim.target),
            insertion_anomaly: Cell::new(0.0),
            inclination_reachable: !aim.unreachable,
            reserve,
            side_reserve,
            warnings,
        })
    }

    fn stack_config(&self) -> BodyConfig {
        let v = &self.m.vehicle;
        let s1 = &v.stages[0];
        let sb = v.side_boosters.as_ref();
        BodyConfig {
            fixed_mass: s1.dry_mass
                + v.wet_mass_from(1)
                + v.fairing_mass()
                + self.m.payload.total_mass()
                + sb.map_or(0.0, |b| b.dry_mass * b.count as f64),
            engine: Some(s1.engine.clone()),
            vacuum_engines: None,
            strap_ons: sb.map(|b| StrapOns {
                engine: b.engine.clone(),
                count: b.count * b.engine_count,
                liquid: b.liquid(),
                propellant: b.propellant * b.count as f64,
                curve: b.burn_curve(),
                axial: b.cant_deg.to_radians().cos(),
                // Slender bodies with nose cones, like the core: the same drag coefficient over
                // their own cross-sections.
                area: b.count as f64 * PI * b.diameter * b.diameter / 4.0,
            }),
            drag: v.ascent_drag.clone(),
            ref_area: v.reference_area(&self.m.payload),
        }
    }

    /// Stage `k` (from 1) burning, carrying the stages above it, the fairing and the payload.
    fn upper_stage(&self, k: usize) -> UpperStage {
        let v = &self.m.vehicle;
        let stage = &v.stages[k];
        UpperStage {
            cfg: BodyConfig {
                fixed_mass: stage.dry_mass + v.wet_mass_from(k + 1) + v.fairing_mass() + self.m.payload.total_mass(),
                engine: Some(stage.engine.clone()),
                vacuum_engines: stage.vacuum_engines.clone(),
                strap_ons: None,
                drag: v.ascent_drag.clone(),
                ref_area: v.reference_area_from(k, &self.m.payload),
            },
            engines: stage.engine_count,
            throttle_max: stage.engine.throttle_max,
            throttle_min: stage.engine.throttle_min,
            accel_limit: v.flight_profile.upper_max_accel_g * G0,
            accel_limit_with_fairing: None,
            // run() sets when it may go, once it knows when the upper stage lights.
            fairing: v.fairing.as_ref().map(|f| guidance::Fairing {
                mass: f.mass,
                heating_limit: v.flight_profile.fairing_heating_limit,
                not_before: f64::NEG_INFINITY,
            }),
            // Set when it lights.
            lit: f64::INFINITY,
            jettisons: stage.jettisons.clone(),
        }
    }

    /// The first stage's command; `strapped` says liquid strap-ons burn alongside it.
    #[allow(clippy::too_many_arguments)]
    fn stage1_command(
        &self,
        t: f64,
        s: &State,
        cfg: &BodyConfig,
        kick: f64,
        turning: &mut bool,
        fairing_on: bool,
        strapped: bool,
    ) -> Command {
        let v = &self.m.vehicle;
        let p = &v.flight_profile;
        let s1 = &v.stages[0];
        let mass = cfg.mass(s);
        let ambient = self.env.air(t).at(altitude(s.r).max(0.0)).pressure;
        let strap_throttle = match (cfg.strap_ons.as_ref(), strapped) {
            (Some(so), true) => schedule(&p.strap_on_throttle_schedule, t)
                .clamp(so.engine.throttle_floor(ambient), so.engine.throttle_max),
            _ => 0.0,
        };
        let strap = cfg.strap_ons.as_ref().map_or(0.0, |so| {
            so.engine.thrust_vac * so.level(s.aux, strap_throttle) * so.count as f64 * so.axial
        });
        let max_g = match p.max_accel_g_with_fairing {
            Some(g) if fairing_on => g.min(p.max_accel_g),
            _ => p.max_accel_g,
        };
        let limit = (max_g * G0 * mass - strap) / s1.thrust_vac();
        let q_limit = p.max_q_kpa.map_or(f64::INFINITY, |kpa| {
            self.q_hold_throttle(kpa * 1000.0, cfg, t, s, strap_throttle)
        });
        let planned = if strapped && !p.core_throttle_with_strap_ons.is_empty() {
            &p.core_throttle_with_strap_ons
        } else {
            &p.throttle_schedule
        };
        let throttle = schedule(planned, t)
            .min(limit)
            .min(q_limit)
            .clamp(s1.engine.throttle_floor(ambient), s1.engine.throttle_max);
        let kick_end = p.pitch_kick_time + p.pitch_kick_duration;
        let steering = if t < p.pitch_kick_time {
            Steering::PitchAzimuth {
                pitch: 0.0,
                azimuth: self.azimuth,
            }
        } else if t < kick_end {
            Steering::PitchAzimuth {
                pitch: kick * (t - p.pitch_kick_time) / p.pitch_kick_duration,
                azimuth: self.azimuth,
            }
        } else if *turning {
            Steering::PlanePrograde {
                normal: self.turn_plane,
            }
        } else {
            // Hold the kick attitude until the airflow has turned as far, then fly at zero angle
            // of attack in pitch: a gravity turn, in the plane the pitch-over set off in.
            let (_, _, _, _, _, up) = local_frame(s.r);
            let vr = in_plane(relative_velocity(s.r, s.v), self.turn_plane, t).normalize_or(up);
            if vr.dot(up).clamp(-1.0, 1.0).acos() >= kick {
                *turning = true;
                Steering::PlanePrograde {
                    normal: self.turn_plane,
                }
            } else {
                Steering::PitchAzimuth {
                    pitch: kick,
                    azimuth: self.azimuth,
                }
            }
        };
        Command {
            strap_throttle,
            ..Command::burn(s1.engine_count, throttle, steering)
        }
    }

    /// The first-stage throttle that holds dynamic pressure at `q_max`, Pa. Along the flight path
    /// the vehicle may gain speed only as fast as the air thins (dq/dt = 0 gives
    /// dv/dt = v·v_up / 2H for density scale height H), plus a correction that closes on the
    /// limit over a couple of seconds; well below it, that asks for more than full thrust.
    fn q_hold_throttle(&self, q_max: f64, cfg: &BodyConfig, t: f64, s: &State, strap_throttle: f64) -> f64 {
        let s1 = &self.m.vehicle.stages[0];
        let probe = Command::burn(s1.engine_count, 1.0, Steering::Prograde);
        let (_, d) = evaluate(&self.env, cfg, &probe, t, s);
        let rho = d.atm.density;
        if rho <= 0.0 || d.q <= 0.0 {
            return f64::INFINITY;
        }
        let air_speed = (2.0 * d.q / rho).sqrt();
        let above = self.env.air(t).at(d.alt.max(0.0) + 100.0).density;
        if above <= 0.0 || above >= rho {
            return f64::INFINITY;
        }
        let scale_height = 100.0 / (rho / above).ln();
        let (_, _, _, _, _, up) = local_frame(s.r);
        let v_up = d.v_rel.dot(up);
        let sin_gamma = v_up / d.v_rel.length().max(1.0);
        const CLOSE: f64 = 2.0;
        let want = air_speed * v_up / (2.0 * scale_height) + (q_max - d.q) / (rho * air_speed * CLOSE);
        let drag = d.q * cfg.drag.cd(d.mach) * cfg.drag_area();
        let strap = cfg.strap_ons.as_ref().map_or(0.0, |so| {
            so.engine.thrust(so.level(s.aux, strap_throttle), d.atm.pressure) * so.count as f64 * so.axial
        });
        let gravity = d.gravity.length();
        let thrust = d.mass * (want + gravity * sin_gamma) + drag - strap;
        let per_engine = thrust / s1.engine_count as f64;
        (per_engine + d.atm.pressure * s1.engine.exit_area()) / s1.engine.thrust_vac
    }

    /// Where the range has the first stage come down, Earth-fixed, if it comes down at all.
    fn drop_point(&self) -> Option<DVec3> {
        let g = self.m.orbit.first_stage_drop.filter(|_| self.m.recovery.is_none())?;
        Some(geodetic_to_ecef(Geodetic {
            lat: g.lat.to_radians(),
            lon: g.lon.to_radians(),
            alt: 0.0,
        }))
    }

    /// The stages from `k` up as guidance flies them after the one burning now, each lighting its
    /// staging's coast after the one below cuts off. Whichever of them reaches the orbit is the
    /// last to burn.
    fn later(&self, k: usize) -> Vec<guidance::Later> {
        let v = &self.m.vehicle;
        (k..v.stages.len())
            .map(|j| {
                let staging = v.staging(j);
                guidance::Later {
                    stage: self.upper_stage(j),
                    coast: staging.separation_delay + staging.ignition_delay,
                    prop: v.stages[j].propellant,
                    fairing_after_ignition: v.flight_profile.fairing_after_ignition.filter(|_| j == 1),
                }
            })
            .collect()
    }

    /// The first stage's remaining burn for guidance that starts before staging.
    fn booster_leg(&self, cfg: &BodyConfig, fairing_on: bool) -> UpperStage {
        let v = &self.m.vehicle;
        let p = &v.flight_profile;
        let s1 = &v.stages[0];
        UpperStage {
            cfg: BodyConfig {
                fixed_mass: cfg.fixed_mass + self.reserve,
                ..cfg.clone()
            },
            engines: s1.engine_count,
            throttle_max: s1.engine.throttle_max,
            throttle_min: s1.engine.throttle_min,
            accel_limit: p.max_accel_g * G0,
            accel_limit_with_fairing: p.max_accel_g_with_fairing.map(|g| g * G0),
            fairing: v.fairing.as_ref().filter(|_| fairing_on).map(|f| guidance::Fairing {
                mass: f.mass,
                heating_limit: p.fairing_heating_limit,
                not_before: if p.fairing_after_ignition.is_some() {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                },
            }),
            lit: 0.0,
            jettisons: Vec::new(),
        }
    }

    /// Re-plans the steering law from (t, s) to insertion, through the rest of the first-stage
    /// burn and over its drop point if it has one; warm-started from `prev` when there is one.
    /// Also says whether the plan meets the drop point.
    fn guide_booster(
        &self,
        cfg: &BodyConfig,
        fairing_on: bool,
        drop: Option<DVec3>,
        (t, s): (f64, State),
        prev: Option<(Frame, guidance::Params)>,
    ) -> (Frame, guidance::Params, bool) {
        let booster = self.booster_leg(cfg, fairing_on);
        let later = self.later(1);
        let target = self.target.get();
        let frame = prev.map_or_else(|| Frame::new(s.r, target.normal, t), |p| p.0);
        let problem = guidance::Problem {
            env: &self.env,
            stage: &booster,
            later: &later,
            drop,
            frame: &frame,
            target: &target,
            h: GUIDANCE_CYCLE,
        };
        let usable = State {
            prop: (s.prop - self.reserve).max(0.0),
            ..s
        };
        let sol = match prev {
            Some((_, x)) => guidance::solve(&problem, x, t, usable, 2),
            None => guidance::initial_solve(&problem, t, usable),
        };
        self.retarget(&sol.prediction, &self.coasting_after_cutoff());
        (frame, sol.x, guidance::meets_drop(&problem, &sol))
    }

    /// What the vehicle coasts as after it reaches orbit, as far as guidance looks ahead: the
    /// last stage, its fairing gone.
    fn coasting_after_cutoff(&self) -> BodyConfig {
        self.upper_stage(self.m.vehicle.stages.len() - 1).after_cutoff()
    }

    /// Stage `k`'s dry mass once spent, flying as `up`: less what it has dropped.
    fn spent_dry_mass(&self, k: usize, up: &UpperStage) -> f64 {
        let stage = &self.m.vehicle.stages[k];
        let dropped: f64 =
            stage.jettisons.iter().map(|j| j.mass).sum::<f64>() - up.jettisons.iter().map(|j| j.mass).sum::<f64>();
        stage.dry_mass - dropped
    }

    /// `stage` without its fairing, unless the fairing is still `on`.
    fn without_fairing(&self, mut stage: UpperStage, on: bool) -> UpperStage {
        if !on && let Some(f) = stage.fairing.take() {
            stage.cfg.fixed_mass -= f.mass;
        }
        stage
    }

    /// Splits the stack at `s` between stage `k - 1`, spent, its `dry` mass and the state's
    /// propellant left, and the rest, which flies on as `rest` with stage `k` firing: momentum
    /// conserved, the pushers' impulse along the stack's `axis`. Returns the spent stage's state
    /// and the rest's, whose base sat on top of the spent one.
    fn separate(&self, s: &State, dry: f64, rest: &UpperStage, k: usize, axis: DVec3) -> (State, State) {
        let v = &self.m.vehicle;
        let dv = v.staging(k).separation_dv;
        let spent = dry + s.prop;
        let ahead = rest.cfg.fixed_mass + v.stages[k].propellant;
        let total = spent + ahead;
        (
            State {
                r: s.r,
                v: s.v - axis * dv * ahead / total,
                prop: s.prop,
                aux: 0.0,
            },
            State {
                r: s.r + axis * v.stages[k - 1].length,
                v: s.v + axis * dv * spent / total,
                prop: v.stages[k].propellant,
                aux: 0.0,
            },
        )
    }

    /// Records stage `k - 1` dropping away at (t, s), `s` being the rest's state: the stack's
    /// track jumps from the spent stage's base to the rest's, and the body goes on as `up`, drawn
    /// as what's left, pointing along `steering`.
    #[allow(clippy::too_many_arguments)]
    fn staged(
        &self,
        out: &mut Output,
        upper: usize,
        (t, s): (f64, &State),
        (up, k): (&UpperStage, usize),
        fairing_on: bool,
        steering: Steering,
    ) {
        out.tracks[upper].jump();
        out.event(
            t,
            upper,
            "stageSep",
            "Stage separation",
            self.m.vehicle.stages[k - 1].name.clone(),
        );
        out.reshape(upper, t, self.upper_parts(k, fairing_on, self.m.payload.count));
        record(
            &self.env,
            &mut out.tracks[upper],
            &up.cfg,
            &Command::coast(steering),
            t,
            s,
        );
    }

    /// The stack on the pad at liftoff, fuelled, its solids already burning if they light early.
    fn on_the_pad(&self) -> State {
        let v = &self.m.vehicle;
        State {
            r: self.r0,
            v: OMEGA_VEC.cross(self.r0),
            prop: v.stages[0].propellant,
            aux: v
                .side_boosters
                .as_ref()
                .map_or(0.0, |b| (b.propellant - b.burnt_by_liftoff()) * b.count as f64),
        }
    }

    /// Why the stack can't rise off the pad at full thrust, if it can't.
    fn too_heavy(&self) -> Option<String> {
        let s1 = &self.m.vehicle.stages[0];
        let up = Steering::PitchAzimuth {
            pitch: 0.0,
            azimuth: self.azimuth,
        };
        let cmd = Command::burn(s1.engine_count, s1.engine.throttle_max, up);
        let (_, d) = evaluate(&self.env, &self.stack_config(), &cmd, 0.0, &self.on_the_pad());
        (d.thrust <= d.mass * G0).then(|| {
            format!(
                "Liftoff thrust ({:.0} kN) is less than the vehicle's weight ({:.0} kN)",
                d.thrust / 1e3,
                d.mass * G0 / 1e3
            )
        })
    }

    /// A stack too heavy to rise: its engines run on the hold-downs, come up short and shut down
    /// before any strap-ons light, and it stays on the pad.
    fn pad_abort(self, why: String) -> SimResult {
        let v = &self.m.vehicle;
        let s1 = &v.stages[0];
        let mut out = Output {
            bodies: Vec::new(),
            tracks: Vec::new(),
            events: Vec::new(),
            summary: Summary::default(),
        };
        out.summary.outcome = "failure".into();
        out.summary.warnings = self.warnings.clone();
        out.summary.warnings.push(why.clone());
        out.summary.liftoff_mass = v.liftoff_mass(self.m.payload.total_mass());
        out.summary.payload_mass = self.m.payload.total_mass();
        out.summary.launch_azimuth_deg = self.azimuth.to_degrees().rem_euclid(360.0);
        let upper = out.add_body(
            v.name.clone(),
            BodyKind::Upper,
            None,
            0.0,
            Track::new(self.site, SAMPLE_FINE),
            self.parts_stack(true, true),
        );
        out.event(0.0, upper, "padAbort", "Pad abort", why);
        // Unlit solids are only weight.
        let mut cfg = self.stack_config();
        let fuelled = self.on_the_pad();
        if cfg.strap_ons.take().is_some() {
            cfg.fixed_mass += fuelled.aux;
        }
        let flow = s1.engine.mass_flow() * s1.engine.throttle_max * s1.engine_count as f64;
        let pad = geodetic_to_ecef(self.site);
        // Standing on the pad: inertial prograde would be Earth's spin, laying the stack flat.
        let up = Steering::PitchAzimuth {
            pitch: 0.0,
            azimuth: self.azimuth,
        };
        let steps = (PAD_ABORT_END / SAMPLE_FINE).round() as usize;
        for i in 0..=steps {
            let t = i as f64 * SAMPLE_FINE;
            let r = ecef_to_eci(pad, self.env.theta(t));
            let lit = t < PAD_HOLD;
            let state = State {
                r,
                v: OMEGA_VEC.cross(r),
                prop: fuelled.prop - flow * t.min(PAD_HOLD),
                aux: 0.0,
            };
            let cmd = if lit {
                Command::burn(s1.engine_count, s1.engine.throttle_max, up)
            } else {
                Command::coast(up)
            };
            record(&self.env, &mut out.tracks[upper], &cfg, &cmd, t, &state);
        }
        out.end(upper, PAD_ABORT_END, "Pad abort");
        // The engines light at t = 0 here, so no hold-down before it.
        let mut result = self.finish(out, 0.0);
        // Nothing flew: no dynamic pressure but the wind's, and the pad, not the engines, holds it up.
        result.summary.max_q = None;
        result.summary.max_accel_g = None;
        result
    }

    /// Flies the stack from liftoff to main engine cutoff; `guided` lets closed-loop guidance
    /// take over the first stage where the vehicle's profile says it does.
    fn fly_stage1(&self, kick: f64, mut track: Option<&mut Track>, guided: bool) -> Stage1 {
        let v = &self.m.vehicle;
        let s1 = &v.stages[0];
        let mut cfg = self.stack_config();
        let mut s = self.on_the_pad();
        let mut t = 0.0;
        let mut turning = false;
        let mut beco = None;
        let mut side_sep = None;
        let mut fairing_sep = None;
        let side_delay = v.flight_profile.strap_on_separation_delay.max(0.0);
        // Free-molecular heating is low on the pad too: the fairing goes only once it has passed
        // its peak.
        let mut heating_peaked = false;
        let mut law: Option<(Frame, guidance::Params)> = None;
        let mut drop = self.drop_point();
        let mut warning = None;
        let mut next_guidance = f64::NEG_INFINITY;
        let guidance_after = v.flight_profile.booster_guidance_after.filter(|_| guided);
        let limit = v.flight_profile.fairing_heating_limit;
        let fairing_on = |sep: Option<(f64, State)>| v.fairing.is_some() && sep.is_none();
        loop {
            // Liquid strap-ons shut down with what they keep to fly back on, and go once they've
            // run down.
            if beco.is_none() && cfg.strap_ons.as_ref().is_some_and(|so| so.liquid) && s.aux <= self.side_reserve + 1e-6
            {
                beco = Some(t);
            }
            if let (Some(tb), Some(sb)) = (beco, &v.side_boosters)
                && cfg.strap_ons.is_some()
                && t >= tb + side_delay - 1e-9
            {
                cfg.fixed_mass -= sb.dry_mass * sb.count as f64;
                cfg.strap_ons = None;
                side_sep = Some((t, s));
                s.aux = 0.0;
            }
            let start = guidance_after.map(|after| match (&v.side_boosters, side_sep) {
                (None, _) => after,
                (Some(_), Some((ts, _))) => ts + after,
                (Some(_), None) => f64::INFINITY,
            });
            if start.is_some_and(|start| t >= start) && t >= next_guidance {
                next_guidance = t + GUIDANCE_CYCLE;
                // Hold the last plan through the final seconds before cutoff.
                let left = (s.prop - self.reserve) / (s1.engine.mass_flow() * s1.engine_count as f64);
                if law.is_none() || left > GUIDANCE_FREEZE {
                    let first = law.is_none();
                    let (frame, x, met) = self.guide_booster(&cfg, fairing_on(fairing_sep), drop, (t, s), law);
                    law = Some((frame, x));
                    // A drop point out of reach from the outset is given up rather than chased.
                    if first && !met && drop.take().is_some() {
                        warning = Some(
                            "The first stage can't come down at its drop point: guidance flew to orbit without it"
                                .into(),
                        );
                    }
                }
            }
            let strapped = cfg.strap_ons.is_some() && beco.is_none();
            let mut cmd = self.stage1_command(t, &s, &cfg, kick, &mut turning, fairing_on(fairing_sep), strapped);
            if let Some((frame, x)) = &law {
                cmd.steering = frame.booster_steering(*x);
            }
            record_if_due(&self.env, track.as_deref_mut(), &cfg, &cmd, t, &s);
            let (core, mut cutoff) = dynamics::step_to_depletion(&cfg, &cmd, &s, H_FINE, self.reserve);
            if core <= 1e-9 {
                break;
            }
            // Land exactly on the strap-ons' cutoff and separation.
            let mut h = core;
            if strapped {
                h = h.min(dynamics::step_to_strap_cutoff(&cfg, &cmd, &s, H_FINE, self.side_reserve).0);
            }
            if let Some(tb) = beco.filter(|_| cfg.strap_ons.is_some()) {
                h = h.min((tb + side_delay - t).max(0.0));
            }
            if h <= 1e-9 {
                continue;
            }
            cutoff &= h >= core;
            s = rk4(&self.env, &cfg, &cmd, t, &s, h);
            t += h;
            // A solid motor's thrust tails off toward nothing rather than stopping: call it burnt
            // out below 0.5% of peak, and the last sliver of propellant goes with the casings.
            if let Some(so) = cfg.strap_ons.as_ref().filter(|so| !so.liquid)
                && so.level(s.aux, 1.0) <= 0.005
                && let Some(sb) = &v.side_boosters
            {
                cfg.fixed_mass -= sb.dry_mass * sb.count as f64;
                cfg.strap_ons = None;
                s.aux = 0.0;
                side_sep = Some((t, s));
            }
            if let Some(f) = &v.fairing
                && fairing_sep.is_none()
                && v.flight_profile.fairing_after_ignition.is_none()
            {
                let heating = guidance::fairing_heating(&self.env, t, &s);
                heating_peaked |= heating > limit;
                if heating_peaked && heating <= limit {
                    cfg.fixed_mass -= f.mass;
                    fairing_sep = Some((t, s));
                }
            }
            if cutoff {
                break;
            }
            if altitude(s.r) < self.site.alt - 50.0 || t > 1500.0 {
                return Stage1 {
                    t,
                    s,
                    cfg,
                    beco,
                    side_sep,
                    fairing_sep,
                    guidance: None,
                    failure: Some("The vehicle fell back before first-stage cutoff".into()),
                    warning,
                };
            }
        }
        // Strap-ons still on at cutoff go with it, rather than staying on the stack.
        if let Some(sb) = &v.side_boosters
            && cfg.strap_ons.take().is_some()
        {
            cfg.fixed_mass -= sb.dry_mass * sb.count as f64;
            if sb.liquid() {
                beco.get_or_insert(t);
            }
            side_sep = Some((t, s));
            s.aux = 0.0;
        }
        Stage1 {
            t,
            s,
            cfg,
            beco,
            side_sep,
            fairing_sep,
            guidance: law,
            failure: None,
            warning,
        }
    }

    /// Solves the pitch-over angle so the gravity turn reaches the profile's cutoff altitude.
    fn tune_kick(&self) -> (f64, Option<String>) {
        let profile = &self.m.vehicle.flight_profile;
        if let Some(deg) = profile.pitch_kick_deg {
            return (deg.to_radians(), None);
        }
        let target = profile.meco_altitude_km * 1000.0;
        let alt_at = |kick: f64| {
            let r = self.fly_stage1(kick, None, false);
            if r.failure.is_some() {
                f64::NEG_INFINITY
            } else {
                altitude(r.s.r)
            }
        };
        let (mut lo, mut hi) = (0.05f64.to_radians(), 30f64.to_radians());
        if alt_at(lo) < target {
            return (
                lo,
                Some(format!(
                    "The first stage can't loft to the {:.0} km cutoff altitude",
                    target / 1000.0
                )),
            );
        }
        if alt_at(hi) > target {
            return (
                hi,
                Some(format!(
                    "The first stage climbs past the {:.0} km cutoff altitude even pitching over {:.0}°",
                    target / 1000.0,
                    hi.to_degrees()
                )),
            );
        }
        for _ in 0..36 {
            let mid = 0.5 * (lo + hi);
            if alt_at(mid) > target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (0.5 * (lo + hi), None)
    }

    /// The whole stack, with or without its strap-ons and fairing.
    fn parts_stack(&self, with_side: bool, with_fairing: bool) -> Vec<Part> {
        let v = &self.m.vehicle;
        let mut parts = Vec::new();
        if with_side && let Some(b) = &v.side_boosters {
            parts.push(Part {
                kind: "sideBoosters",
                label: b.name.clone(),
                diameter: b.diameter,
                length: b.length,
                count: b.count,
                engines: b.engine_count,
                propellant: Some(b.engine.propellant),
                exhaust: Some(v.stages.len()),
                vacuum_engines: 0,
                vacuum_exhaust: None,
                look: StageLook::default(),
            });
        }
        parts.push(self.stage_part(0));
        parts.extend(self.upper_parts(1, with_fairing, self.m.payload.count));
        parts
    }

    fn fairing_part(f: &FairingSpec) -> Part {
        Part {
            kind: "fairing",
            label: "Fairing".into(),
            diameter: f.diameter,
            length: f.length,
            count: 1,
            engines: 0,
            propellant: None,
            exhaust: None,
            vacuum_engines: 0,
            vacuum_exhaust: None,
            look: StageLook {
                finish: f.finish,
                ..StageLook::default()
            },
        }
    }

    fn stage_part(&self, i: usize) -> Part {
        let s = &self.m.vehicle.stages[i];
        Part {
            kind: "stage",
            label: s.name.clone(),
            diameter: s.diameter,
            length: s.length,
            count: 1,
            engines: s.engine_count,
            propellant: Some(s.engine.propellant),
            exhaust: Some(i),
            vacuum_engines: s.vacuum_engines.as_ref().map_or(0, |g| g.count),
            vacuum_exhaust: s.vacuum_engines.as_ref().map(|_| self.vacuum_exhaust_index(i)),
            look: s.look.clone(),
        }
    }

    /// Where stage `i`'s vacuum engines' exhaust sits in `RunInfo::exhausts`: after the stages'
    /// own and the strap-ons'.
    fn vacuum_exhaust_index(&self, i: usize) -> usize {
        let v = &self.m.vehicle;
        v.stages.len()
            + usize::from(v.side_boosters.is_some())
            + v.stages[..i].iter().filter(|s| s.vacuum_engines.is_some()).count()
    }

    /// The stages from `base` up and what rides on them: the fairing while it's on, then
    /// whichever satellites are still aboard. A top stage that carries them inside shows only
    /// itself.
    fn upper_parts(&self, base: usize, with_fairing: bool, payloads: u32) -> Vec<Part> {
        let covered = usize::from(with_fairing && self.fairing_encloses());
        let mut parts: Vec<Part> = (base..self.m.vehicle.stages.len() - covered)
            .map(|i| self.stage_part(i))
            .collect();
        if self.carries_inside() {
            return parts;
        }
        match &self.m.vehicle.fairing {
            Some(f) if with_fairing => parts.push(Self::fairing_part(f)),
            _ if payloads > 0 => parts.push(self.payload_stack_part(payloads)),
            _ => {}
        }
        parts
    }

    /// The upper stage ends in its own nose with the payload inside, as Starship's does.
    fn carries_inside(&self) -> bool {
        self.m.vehicle.stages.last().is_some_and(|s| s.look.nose)
    }

    /// Length of the stages from `base` up, m: where what rides on them starts.
    fn upper_length(&self, base: usize) -> f64 {
        self.m.vehicle.stages[base..].iter().map(|s| s.length).sum()
    }

    /// The fairing covers the top stage as well as the payload.
    fn fairing_encloses(&self) -> bool {
        self.m.vehicle.fairing.as_ref().is_some_and(|f| f.encloses_upper_stage)
    }

    /// How far up the stages from `base` the fairing's base sits, m: on top of the stages, or of
    /// the one below the top when the fairing covers that.
    fn fairing_base(&self, base: usize) -> f64 {
        let stages = &self.m.vehicle.stages;
        let below = stages.len() - usize::from(self.fairing_encloses());
        stages[base.min(below)..below].iter().map(|s| s.length).sum()
    }

    /// How far up the stages from `base` the satellite in stack position `slot` (from the bottom)
    /// sits, m: in its bay, below the nose, on a top stage that carries them inside.
    fn payload_base(&self, base: usize, slot: u32) -> f64 {
        let v = &self.m.vehicle;
        let top = v.stages.last().expect("an upper stage");
        let below = self.upper_length(base) - top.length;
        if self.carries_inside() {
            return below + top.length - top.diameter;
        }
        let p = &self.m.payload;
        let spacing = match &v.fairing {
            Some(_) => self.payload_stack_part(p.count).length / p.count.max(1) as f64,
            None => 0.0,
        };
        below + top.length + spacing * slot as f64
    }

    fn payload_stack_part(&self, count: u32) -> Part {
        let p = &self.m.payload;
        let Some(f) = &self.m.vehicle.fairing else {
            return Self::payload_part(p);
        };
        // Flat-panel satellites stack face to face; anything else sits in the fairing's volume.
        let height = (p.size[2] * count as f64).min(f.length * 0.8);
        Part {
            kind: "payload",
            label: p.name.clone(),
            diameter: p.diameter().min(f.diameter * 0.9),
            length: height,
            count,
            engines: 0,
            propellant: None,
            exhaust: None,
            vacuum_engines: 0,
            vacuum_exhaust: None,
            look: StageLook::default(),
        }
    }

    /// One payload on its own: in the stack when it flies uncovered, or after release.
    fn payload_part(p: &PayloadSpec) -> Part {
        let (kind, diameter, length) = match p.shape {
            PayloadShape::Satellite => ("satellite", p.size[1], p.size[0]),
            PayloadShape::Capsule => ("capsule", p.diameter(), p.size[2]),
        };
        Part {
            kind,
            label: p.name.clone(),
            diameter,
            length,
            count: 1,
            engines: 0,
            propellant: None,
            exhaust: None,
            vacuum_engines: 0,
            vacuum_exhaust: None,
            look: StageLook::default(),
        }
    }

    fn snapshot(&self, cfg: &BodyConfig, t: f64, s: &State) -> Snapshot {
        let (_, d) = evaluate(&self.env, cfg, &Command::coast(Steering::Prograde), t, s);
        let lon = crate::frames::wrap_pi(d.lon_inertial - self.env.theta(t));
        let (_, _, up) = enu_basis(d.lat, d.lon_inertial);
        let speed = d.v_rel.length();
        Snapshot {
            t,
            alt_km: d.alt / 1000.0,
            speed,
            inertial_speed: s.v.length(),
            fpa: (d.v_rel.dot(up) / speed.max(1e-9)).clamp(-1.0, 1.0).asin().to_degrees(),
            downrange_km: surface_distance(
                self.site,
                Geodetic {
                    lat: d.lat,
                    lon,
                    alt: 0.0,
                },
            ) / 1000.0,
            mass: d.mass,
            prop: s.prop + s.aux,
        }
    }

    fn run(self) -> Result<SimResult, String> {
        if let Some(why) = self.too_heavy() {
            return Ok(self.pad_abort(why));
        }
        let m = self.m;
        let v = &m.vehicle;
        let profile = &v.flight_profile;
        let (kick, kick_warning) = self.tune_kick();
        let mut out = Output {
            bodies: Vec::new(),
            tracks: Vec::new(),
            events: Vec::new(),
            summary: Summary::default(),
        };
        out.summary.warnings = self.warnings.clone();
        out.summary.warnings.extend(kick_warning);
        out.summary.liftoff_mass = v.liftoff_mass(m.payload.total_mass());
        out.summary.payload_mass = m.payload.total_mass();
        out.summary.launch_azimuth_deg = self.azimuth.to_degrees().rem_euclid(360.0);
        out.summary.pitch_kick_deg = Some(kick.to_degrees());

        let upper = out.add_body(
            v.name.clone(),
            BodyKind::Upper,
            None,
            0.0,
            Track::new(self.site, SAMPLE_FINE),
            self.parts_stack(true, true),
        );
        out.event(
            0.0,
            upper,
            "liftoff",
            "Liftoff",
            format!("{} from {}", v.name, m.site.name),
        );

        let st1 = self.fly_stage1(kick, Some(&mut out.tracks[upper]), true);
        out.summary.warnings.extend(st1.warning.clone());
        let mut spawns = Vec::new();
        if let (Some(t), Some(b)) = (st1.beco, &v.side_boosters) {
            out.event(
                t,
                upper,
                "beco",
                "Side booster engine cutoff",
                format!("{} × {}", b.count, engines(b.engine_count)),
            );
        }
        // Strap-ons and (on some vehicles) the fairing come off during the first-stage burn, in
        // either order.
        let mut drops: Vec<(f64, State, bool)> = st1.side_sep.map(|(t, s)| (t, s, true)).into_iter().collect();
        drops.extend(st1.fairing_sep.map(|(t, s)| (t, s, false)));
        drops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut side_on, mut fairing_on) = (v.side_boosters.is_some(), v.fairing.is_some());
        for (t, s, side) in drops {
            if side {
                side_on = false;
                let liquid = v.side_boosters.as_ref().is_some_and(|b| b.liquid());
                out.event(
                    t,
                    upper,
                    "sideBoosterSep",
                    if liquid {
                        "Side booster separation"
                    } else {
                        "Strap-on separation"
                    },
                    v.side_boosters
                        .as_ref()
                        .map_or(String::new(), |b| format!("{} × {}", b.count, b.name)),
                );
                spawns.push(Spawn::SideBoosters { t, s });
            } else {
                fairing_on = false;
                out.event(
                    t,
                    upper,
                    "fairingSep",
                    "Fairing separation",
                    format!("{:.0} km", altitude(s.r) / 1000.0),
                );
                // Flying a gravity turn, the stack points along its path through the air.
                let axis = dynamics::steering_direction(&Steering::Prograde, t, s.r, s.v);
                spawns.push(Spawn::Fairings {
                    t,
                    s: up_the_stack(s, axis, self.fairing_base(0)),
                });
            }
            out.reshape(upper, t, self.parts_stack(side_on, fairing_on));
        }
        if let Some(f) = st1.failure {
            out.summary.outcome = "failure".into();
            out.summary.warnings.push(f.clone());
            out.end(upper, st1.t, f);
            return Ok(self.finish(out, self.m.vehicle.flight_profile.hold_down));
        }

        // Main engine cutoff, then the stack coasts briefly before separating.
        let mut t = st1.t;
        let mut s = st1.s;
        let meco = self.snapshot(&st1.cfg, t, &s);
        out.event(
            t,
            upper,
            "meco",
            "Main engine cutoff",
            format!("{:.0} km, {:.0} km/h", meco.alt_km, meco.speed * 3.6),
        );
        record(
            &self.env,
            &mut out.tracks[upper],
            &st1.cfg,
            &Command::coast(Steering::Prograde),
            t,
            &s,
        );
        out.summary.meco = Some(meco);
        let t_sep = t + v.staging(1).separation_delay;
        while t < t_sep - 1e-9 {
            let h = H_FINE.min(t_sep - t);
            let cmd = self.hot_staging_command(t, &s, Steering::Prograde);
            record_if_due(&self.env, Some(&mut out.tracks[upper]), &st1.cfg, &cmd, t, &s);
            s = rk4(&self.env, &st1.cfg, &cmd, t, &s, h);
            t += h;
        }
        // The upper stage's base sat on top of the first stage: the track holds the stack up to
        // this instant and the upper stage alone from it.
        record(
            &self.env,
            &mut out.tracks[upper],
            &st1.cfg,
            &self.hot_staging_command(t, &s, Steering::Prograde),
            t,
            &s,
        );
        // Flying a gravity turn, the stack points along its path through the air.
        let axis = relative_velocity(s.r, s.v).normalize_or(s.r.normalize());
        let mut up = self.without_fairing(self.upper_stage(1), fairing_on);
        let (booster_state, rest) = self.separate(&s, v.stages[0].dry_mass, &up, 1, axis);
        s = rest;
        spawns.push(Spawn::Booster { t, s: booster_state });
        self.staged(&mut out, upper, (t, &s), (&up, 1), fairing_on, Steering::Prograde);

        // Each stage from the second lights once the one below has cleared and burns under
        // closed-loop guidance until the orbit is reached or it's spent, when the next one takes
        // over, carrying on with the first stage's plan if it had one.
        let mut k = 1;
        let mut target = self.target.get();
        let frame = st1.guidance.map_or_else(|| Frame::new(s.r, target.normal, t), |g| g.0);
        let mut law = st1.guidance.map(|g| g.1);
        let reached = loop {
            // Into the second stage the stack coasts along its path, as it flew the gravity turn;
            // between later stages it holds the guidance's attitude.
            let coast = Command::coast(match law {
                Some(x) if k > 1 => frame.steering(x),
                _ => Steering::Prograde,
            });
            let t_ign = t + v.staging(k).ignition_delay;
            while t < t_ign - 1e-9 {
                let h = H_FINE.min(t_ign - t);
                record_if_due(&self.env, Some(&mut out.tracks[upper]), &up.cfg, &coast, t, &s);
                s = rk4(&self.env, &up.cfg, &coast, t, &s, h);
                t += h;
            }
            let (kind, label) = if k == 1 {
                ("ses1", "Second-stage ignition".to_string())
            } else {
                ("stageIgnition", stage_label(k, "ignition"))
            };
            out.event(t, upper, kind, label, v.stages[k].engine.name.clone());
            up.lit = t;
            if k == 1
                && let (Some(f), Some(after)) = (up.fairing.as_mut(), profile.fairing_after_ignition)
            {
                f.not_before = t + after;
            }

            let later = self.later(k + 1);
            let problem = guidance::Problem {
                env: &self.env,
                stage: &up,
                later: &later,
                drop: None,
                frame: &frame,
                target: &target,
                h: GUIDANCE_CYCLE,
            };
            let mut sol = match law {
                Some(x) => guidance::solve(&problem, x, t, s, 10),
                None => guidance::initial_solve(&problem, t, s),
            };
            let mut next_update = t + GUIDANCE_CYCLE;
            let hit = loop {
                if t >= next_update {
                    next_update = t + GUIDANCE_CYCLE;
                    if sol.prediction.t - t > GUIDANCE_FREEZE {
                        // Re-aim from the last prediction, then solve for the new aim.
                        self.retarget(&sol.prediction, &self.coasting_after_cutoff());
                        target = self.target.get();
                        sol = guidance::solve(
                            &guidance::Problem {
                                env: &self.env,
                                stage: &up,
                                later: &later,
                                drop: None,
                                frame: &frame,
                                target: &target,
                                h: GUIDANCE_CYCLE,
                            },
                            sol.x,
                            t,
                            s,
                            2,
                        );
                    }
                }
                for j in up.jettison_due(t) {
                    out.event(t, upper, "jettison", j.name, format!("{:.0} kg", j.mass));
                }
                if up.drop_fairing_if_due(&self.env, t, &s) {
                    out.event(
                        t,
                        upper,
                        "fairingSep",
                        "Fairing separation",
                        format!("{:.0} km", altitude(s.r) / 1000.0),
                    );
                    out.reshape(upper, t, self.upper_parts(k, false, self.m.payload.count));
                    let axis = dynamics::steering_direction(&frame.steering(sol.x), t, s.r, s.v);
                    spawns.push(Spawn::Fairings {
                        t,
                        s: up_the_stack(s, axis, self.fairing_base(k)),
                    });
                }
                let cmd = Command::burn(up.engines, up.throttle(&s), frame.steering(sol.x));
                record_if_due(&self.env, Some(&mut out.tracks[upper]), &up.cfg, &cmd, t, &s);
                let (next, h, hit) = guidance::step_to_energy(&self.env, &up.cfg, &cmd, t, &s, 0.1, &target);
                s = next;
                t += h;
                if hit || s.prop <= 1e-6 {
                    break hit;
                }
                if altitude(s.r) < 0.0 {
                    out.summary.outcome = "failure".into();
                    out.summary.warnings.push("The upper stage fell back to Earth".into());
                    out.end(upper, t, "Impact");
                    return Ok(self.fly_spawns(out, spawns, upper));
                }
            };
            law = Some(sol.x);
            if hit || k + 1 == v.stages.len() {
                break hit;
            }

            // Spent short of orbit: it burns out, and the next stage goes on without it.
            let steering = frame.steering(sol.x);
            let burnout = Command::coast(steering);
            record(&self.env, &mut out.tracks[upper], &up.cfg, &burnout, t, &s);
            let at = self.snapshot(&up.cfg, t, &s);
            out.event(
                t,
                upper,
                "stageCutoff",
                stage_label(k, "cutoff"),
                format!("{:.0} km, {:.0} km/h", at.alt_km, at.speed * 3.6),
            );
            let t_sep = t + v.staging(k + 1).separation_delay;
            while t < t_sep - 1e-9 {
                let h = H_FINE.min(t_sep - t);
                record_if_due(&self.env, Some(&mut out.tracks[upper]), &up.cfg, &burnout, t, &s);
                s = rk4(&self.env, &up.cfg, &burnout, t, &s, h);
                t += h;
            }
            record(&self.env, &mut out.tracks[upper], &up.cfg, &burnout, t, &s);
            let on = up.fairing.is_some();
            let next = self.without_fairing(self.upper_stage(k + 1), on);
            let axis = dynamics::steering_direction(&steering, t, s.r, s.v);
            let dry = self.spent_dry_mass(k, &up);
            let (spent, rest) = self.separate(&s, dry, &next, k + 1, axis);
            spawns.push(Spawn::Stage { k, t, s: spent, dry });
            s = rest;
            up = next;
            k += 1;
            self.staged(&mut out, upper, (t, &s), (&up, k), on, steering);
        };
        let after = Command::coast(Steering::InertialPrograde);
        record(&self.env, &mut out.tracks[upper], &up.cfg, &after, t, &s);
        let insertion = orbit::catalogued(s.r, s.v, self.env.epoch.plus(t));
        let seco = self.snapshot(&up.cfg, t, &s);
        out.event(
            t,
            upper,
            "seco1",
            stage_label(k, "cutoff"),
            format!(
                "{:.0} × {:.0} km, {:.2}°",
                insertion.perigee_km, insertion.apogee_km, insertion.inclination
            ),
        );
        if !reached {
            out.summary.warnings.push(format!(
                "The upper stage ran out of propellant {:.0} m/s short of the target orbit",
                (2.0 * (target.energy - guidance::energy(&s, MU_EARTH))).max(0.0).sqrt()
            ));
        }
        out.summary.seco = Some(seco);
        out.summary.upper_prop_at_seco = Some(s.prop);
        out.summary.insertion = Some(insertion);
        if insertion.perigee_km < 100.0 && m.orbit.perigee_km >= MIN_PERIGEE_KM {
            out.summary.outcome = "failure".into();
        }
        if let Some(f) = up.fairing.take() {
            // Heating never fell far enough (a very low orbit): drop it at cutoff.
            up.cfg.fixed_mass -= f.mass;
            out.event(t, upper, "fairingSep", "Fairing separation", "");
            out.reshape(upper, t, self.upper_parts(k, false, self.m.payload.count));
            let axis = dynamics::steering_direction(&after.steering, t, s.r, s.v);
            spawns.push(Spawn::Fairings {
                t,
                s: up_the_stack(s, axis, self.fairing_base(k)),
            });
        }
        if k + 1 < v.stages.len() {
            // In orbit with stages to spare: the next one parts from the spent one and flies the
            // rest of the mission, as Electron's kick stage and Soyuz's Fregat do.
            let t_sep = t + v.staging(k + 1).separation_delay;
            while t < t_sep - 1e-9 {
                let h = H_FINE.min(t_sep - t);
                record_if_due(&self.env, Some(&mut out.tracks[upper]), &up.cfg, &after, t, &s);
                s = rk4(&self.env, &up.cfg, &after, t, &s, h);
                t += h;
            }
            record(&self.env, &mut out.tracks[upper], &up.cfg, &after, t, &s);
            let next = self.without_fairing(self.upper_stage(k + 1), false);
            let axis = dynamics::steering_direction(&after.steering, t, s.r, s.v);
            let dry = self.spent_dry_mass(k, &up);
            let (spent, rest) = self.separate(&s, dry, &next, k + 1, axis);
            spawns.push(Spawn::Stage { k, t, s: spent, dry });
            s = rest;
            up = next;
            k += 1;
            self.staged(&mut out, upper, (t, &s), (&up, k), false, after.steering);
        }

        // Coast, restart burns, deployment, disposal.
        let mut leg = Leg {
            id: upper,
            cfg: up.cfg.clone(),
            t,
            s,
        };
        for plan in &m.burns {
            if !self.coast_to_trigger(&mut out, &mut leg, &plan.trigger, m.duration) {
                break;
            }
            self.burn(&mut out, &mut leg, k, plan, true);
        }
        let deploy_at = m.deploy_time.unwrap_or(leg.t + 60.0).max(leg.t);
        if deploy_at < m.duration
            && self.coast_to_trigger(&mut out, &mut leg, &BurnTrigger::At { t: deploy_at }, m.duration)
        {
            let Leg { t, s, .. } = leg;
            let el = orbit::catalogued(s.r, s.v, self.env.epoch.plus(t));
            let n = m.payload.count.max(1);
            let gap = if n > 1 {
                m.deploy_duration.max(0.0) / (n - 1) as f64
            } else {
                0.0
            };
            let c3 = c3(&self.env.gravity, s.r, s.v);
            let orbit = if el.apogee_km > DEPARTURE_APOGEE_KM || el.eccentricity >= 1.0 {
                format!("{:.0} km perigee, C3 {:.2} km²/s²", el.perigee_km, c3)
            } else {
                format!("{:.0} × {:.0} km", el.perigee_km, el.apogee_km)
            };
            out.event(
                t,
                upper,
                "deploy",
                "Payload deployment",
                format!(
                    "{} × {} · {orbit}, {:.2}°",
                    m.payload.count, m.payload.name, el.inclination
                ),
            );
            record(&self.env, &mut out.tracks[upper], &leg.cfg, &after, t, &s);
            out.summary.deploy = Some(el);
            out.summary.deploy_c3 = Some(c3);
            out.summary.deploy_time = Some(t);
            // One at a time over the release window, the stage coasting and lightening between.
            let mut releases = Vec::new();
            for i in 0..n {
                if gap > 0.0
                    && i > 0
                    && !self.coast_to_trigger(
                        &mut out,
                        &mut leg,
                        &BurnTrigger::At {
                            t: deploy_at + gap * i as f64,
                        },
                        m.duration,
                    )
                {
                    break;
                }
                // Released one at a time, each goes from the top of what's left; together, each
                // from its own place in the stack.
                let slot = if gap > 0.0 { n - 1 - i } else { i };
                let axis = dynamics::steering_direction(&after.steering, leg.t, leg.s.r, leg.s.v);
                releases.push((leg.t, up_the_stack(leg.s, axis, self.payload_base(k, slot))));
                leg.cfg.fixed_mass -= m.payload.mass;
                if gap > 0.0 || i == n - 1 {
                    let left = n - 1 - i;
                    out.reshape(upper, leg.t, self.upper_parts(k, false, left));
                }
            }
            if gap > 0.0
                && let Some(&(t_last, _)) = releases.last()
            {
                out.event(
                    t_last,
                    upper,
                    "deployEnd",
                    "Deployment complete",
                    format!("{} × {} released", releases.len(), m.payload.name),
                );
            }
            spawns.push(Spawn::Payloads(releases));
            if let Some(plan) = &m.disposal
                && self.coast_to_trigger(&mut out, &mut leg, &plan.trigger, m.duration)
            {
                self.burn(&mut out, &mut leg, k, plan, false);
            }
        }
        let end = match &m.upper_recovery {
            Some(rec) => self.fly_upper_home(&mut out, &mut leg, rec),
            None => self.coast_to_end(&mut out, &mut leg, m.duration, true),
        };
        out.end(upper, leg.t, end);

        if out.summary.outcome.is_empty() {
            out.summary.outcome = self.grade(&out.summary);
        }
        Ok(self.fly_spawns(out, spawns, upper))
    }

    fn grade(&self, summary: &Summary) -> String {
        let Some(ins) = &summary.insertion else {
            return "failure".into();
        };
        let o = &self.m.orbit;
        let ok = (ins.perigee_km - o.perigee_km).abs() < 5.0
            && (ins.apogee_km - o.apogee_km).abs() < 5.0
            && (ins.inclination - o.inclination_deg).abs() < 0.2;
        if ok {
            "success".into()
        } else if ins.perigee_km > 100.0 {
            "partial".into()
        } else {
            "failure".into()
        }
    }

    /// Coasts until a burn trigger; false if the mission ends first.
    fn coast_to_trigger(&self, out: &mut Output, leg: &mut Leg, trigger: &BurnTrigger, until: f64) -> bool {
        let Leg { id, cfg, t, s } = leg;
        let (id, cfg): (usize, &BodyConfig) = (*id, cfg);
        let cmd = Command::coast(Steering::InertialPrograde);
        out.tracks[id].interval = SAMPLE_COAST;
        let radial = |s: &State| s.r.dot(s.v);
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 200_000 {
                return false;
            }
            let alt = altitude(s.r);
            if alt < REENTRY_ALT {
                return false;
            }
            let mut h: f64 = if alt < 150_000.0 { 1.0 } else { 5.0 };
            if let BurnTrigger::At { t: at } = trigger {
                if *t >= *at - 1e-9 {
                    return true;
                }
                h = h.min(*at - *t);
            }
            if *t + h > until {
                return false;
            }
            record_if_due(&self.env, Some(&mut out.tracks[id]), cfg, &cmd, *t, s);
            let next = rk4(&self.env, cfg, &cmd, *t, s, h);
            if matches!(trigger, BurnTrigger::At { t: at } if *t + h >= *at - 1e-9) {
                self.record_before_trigger(out, id, cfg, *t, s, h);
            }
            let crossed = match trigger {
                BurnTrigger::Apogee => radial(s) > 0.0 && radial(&next) <= 0.0,
                BurnTrigger::Perigee => radial(s) < 0.0 && radial(&next) >= 0.0,
                BurnTrigger::At { .. } => false,
            };
            if crossed {
                // Bisect the step for the apsis.
                let (mut lo, mut hi) = (0.0, h);
                let sign0 = radial(s).signum();
                for _ in 0..30 {
                    let mid = 0.5 * (lo + hi);
                    let st = rk4(&self.env, cfg, &cmd, *t, s, mid);
                    if radial(&st).signum() == sign0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                self.record_before_trigger(out, id, cfg, *t, s, hi);
                *s = rk4(&self.env, cfg, &cmd, *t, s, hi);
                *t += hi;
                return true;
            }
            *s = next;
            *t += h;
        }
    }

    /// Records the coast just short of a trigger `h` after (t, s): the coast's samples are far
    /// apart, and whatever follows the trigger would otherwise seem to ramp in across the gap.
    fn record_before_trigger(&self, out: &mut Output, id: usize, cfg: &BodyConfig, t: f64, s: &State, h: f64) {
        let lead = (h - 0.01).max(0.0);
        let cmd = Command::coast(Steering::InertialPrograde);
        let pre = rk4(&self.env, cfg, &cmd, t, s, lead);
        record(&self.env, &mut out.tracks[id], cfg, &cmd, t + lead, &pre);
    }

    /// Flies a restart burn. With the payload aboard it's throttled back, as in the ascent, to hold
    /// the acceleration limit once the stage is light: a geostationary satellite's transfer burn
    /// would end near 8 g on Falcon 9 otherwise.
    /// Flies `plan` on stage `k`'s engines.
    fn burn(&self, out: &mut Output, leg: &mut Leg, k: usize, plan: &BurnPlan, payload_aboard: bool) {
        let Leg { id, cfg, t, s } = leg;
        let (id, cfg): (usize, &BodyConfig) = (*id, cfg);
        let engine = cfg.engine.as_ref().expect("upper stage has an engine");
        let fixed = |steering: Steering, metric: Box<dyn Fn(&State) -> f64>| -> (Steer, Metric) {
            (
                Box::new(move |_: &State| steering),
                Box::new(move |s: &State, _: &Steering| metric(s)),
            )
        };
        // Heights that leave the stage in orbit are mean ones, like the target orbit's; one that
        // brings it down is osculating, as SGP4 has nothing to say about it. A burn is short
        // next to how fast the lunisolar terms change, so its start stands in for the epoch.
        let at = self.env.epoch.plus(*t);
        let orbit_for = move |km: f64| {
            move |s: &State| {
                if km >= MIN_PERIGEE_KM {
                    orbit::catalogued(s.r, s.v, at)
                } else {
                    Elements::from_state(s.r, s.v)
                }
            }
        };
        let (steer, metric): (Steer, Metric) = match plan.goal {
            BurnGoal::RaisePerigee { km } => fixed(
                Steering::InertialPrograde,
                Box::new(move |s| orbit_for(km)(s).perigee_km - km),
            ),
            BurnGoal::RaiseApogee { km } => fixed(
                Steering::InertialPrograde,
                Box::new(move |s| orbit_for(km)(s).apogee_km - km),
            ),
            BurnGoal::LowerPerigee { km } => fixed(
                Steering::InertialRetrograde,
                Box::new(move |s| km - orbit_for(km)(s).perigee_km),
            ),
            BurnGoal::RaiseEnergy { c3: target } => {
                let g = self.env.gravity;
                fixed(Steering::InertialPrograde, Box::new(move |s| c3(&g, s.r, s.v) - target))
            }
            BurnGoal::Orbit {
                perigee_km,
                apogee_km,
                inclination_deg,
            } => {
                // Velocity-to-be-gained steering: thrust along what's still missing from the
                // velocity the target orbit has here, and cut off once a step has gained all of
                // it along the way it pointed.
                let to_gain = move |s: &State| {
                    let d = if perigee_km >= MIN_PERIGEE_KM {
                        mean_offset(s, at)
                    } else {
                        [0.0; 3]
                    };
                    let (rp, ra) = (R_EQ + (perigee_km + d[0]) * 1000.0, R_EQ + (apogee_km + d[1]) * 1000.0);
                    let inc = (inclination_deg + d[2]).to_radians();
                    orbit::required_velocity(s.r, s.v, rp, ra, inc, MU_EARTH) - s.v
                };
                (
                    Box::new(move |s: &State| Steering::Inertial(to_gain(s).normalize_or(s.v.normalize()))),
                    Box::new(move |s: &State, steering: &Steering| match steering {
                        Steering::Inertial(dir) => -to_gain(s).dot(*dir),
                        _ => 0.0,
                    }),
                )
            }
        };
        if metric(s, &steer(s)) >= 0.0 {
            return;
        }
        if s.prop <= 0.0 {
            out.summary.warnings.push(format!("{}: no propellant left", plan.name));
            return;
        }
        let stage = &self.m.vehicle.stages[k];
        let engines = plan
            .engines
            .map_or(stage.engine_count, |n| n.clamp(1, stage.engine_count));
        let command = |throttle: f64, steering: Steering| {
            let cmd = Command::burn(engines, throttle, steering);
            if plan.engines.is_some() {
                cmd.without_vacuum()
            } else {
                cmd
            }
        };
        let limit = if payload_aboard {
            self.m.vehicle.flight_profile.upper_max_accel_g * G0
        } else {
            f64::INFINITY
        };
        // Vacuum thrust and mass flow of whatever burns, at full throttle.
        let flow = dynamics::mass_flow(cfg, &command(1.0, Steering::Prograde));
        let thrust = engine.thrust_vac * engines as f64
            + match (&cfg.vacuum_engines, plan.engines) {
                (Some(g), None) => g.engine.thrust_vac * g.count as f64,
                _ => 0.0,
            };
        let throttle = |s: &State| {
            plan.throttle
                .min(limit * cfg.mass(s) / thrust)
                .clamp(engine.throttle_min, engine.throttle_max)
        };
        out.tracks[id].interval = SAMPLE_FINE;
        let start = *t;
        let prop0 = s.prop;
        record(
            &self.env,
            &mut out.tracks[id],
            cfg,
            &command(throttle(s), steer(s)),
            *t,
            s,
        );
        loop {
            let steering = steer(s);
            let cmd = command(throttle(s), steering);
            record_if_due(&self.env, Some(&mut out.tracks[id]), cfg, &cmd, *t, s);
            let (h, depleted) = dynamics::step_to_depletion(cfg, &cmd, s, 0.1, 0.0);
            if h <= 1e-9 {
                out.summary
                    .warnings
                    .push(format!("{}: propellant ran out before the goal", plan.name));
                break;
            }
            let next = rk4(&self.env, cfg, &cmd, *t, s, h);
            let (m0, m1) = (metric(s, &steering), metric(&next, &steering));
            if m1 >= 0.0 {
                let mut step = h * (-m0 / (m1 - m0)).clamp(0.0, 1.0);
                let mut st = rk4(&self.env, cfg, &cmd, *t, s, step);
                // One more secant refinement: element changes are close to linear here.
                let ms = metric(&st, &steering);
                if ms.abs() > 1e-3 && ms < 0.0 && m1 > ms {
                    step += (h - step) * (-ms / (m1 - ms)).clamp(0.0, 1.0);
                    st = rk4(&self.env, cfg, &cmd, *t, s, step);
                }
                *s = st;
                *t += step;
                break;
            }
            *s = next;
            *t += h;
            if depleted {
                out.summary
                    .warnings
                    .push(format!("{}: propellant ran out before the goal", plan.name));
                break;
            }
        }
        let el = orbit::catalogued(s.r, s.v, self.env.epoch.plus(*t));
        let dv = thrust / flow * ((cfg.fixed_mass + prop0) / (cfg.fixed_mass + s.prop)).ln();
        out.event(
            start,
            id,
            "burn",
            plan.name.clone(),
            format!("{:.1} s, {:.0} m/s", *t - start, dv),
        );
        record(&self.env, &mut out.tracks[id], cfg, &Command::coast(steer(s)), *t, s);
        out.event(
            *t,
            id,
            "burnEnd",
            format!("{} cutoff", plan.name),
            match plan.goal {
                BurnGoal::RaiseEnergy { .. } => {
                    format!(
                        "{:.0} km perigee, C3 {:.2} km²/s²",
                        el.perigee_km,
                        c3(&self.env.gravity, s.r, s.v)
                    )
                }
                BurnGoal::Orbit { .. } => {
                    format!("{:.0} × {:.0} km, {:.2}°", el.perigee_km, el.apogee_km, el.inclination)
                }
                _ => format!("{:.0} × {:.0} km", el.perigee_km, el.apogee_km),
            },
        );
    }

    /// Coasts to the end of the mission or re-entry; returns why it stopped.
    fn coast_to_end(&self, out: &mut Output, leg: &mut Leg, until: f64, can_reenter: bool) -> String {
        let Leg { id, cfg, t, s } = leg;
        let (id, cfg): (usize, &BodyConfig) = (*id, cfg);
        let cmd = Command::coast(Steering::InertialPrograde);
        let base = out.tracks[id].interval.max(SAMPLE_COAST);
        loop {
            let alt = altitude(s.r);
            if can_reenter && alt < REENTRY_ALT {
                out.event(*t, id, "reentry", format!("{} re-entry", out.bodies[id].name), "");
                record(&self.env, &mut out.tracks[id], cfg, &cmd, *t, s);
                return "Re-entry".into();
            }
            if *t >= until - 1e-9 {
                record(&self.env, &mut out.tracks[id], cfg, &cmd, *t, s);
                return "End of simulation".into();
            }
            let (h, interval): (f64, f64) = if alt < 150_000.0 {
                (0.5, SAMPLE_FINE)
            } else if alt < 250_000.0 {
                (2.0, base)
            } else {
                (10.0, base)
            };
            out.tracks[id].interval = interval;
            let h = h.min(until - *t);
            record_if_due(&self.env, Some(&mut out.tracks[id]), cfg, &cmd, *t, s);
            *s = rk4(&self.env, cfg, &cmd, *t, s, h);
            *t += h;
        }
    }

    fn fly_spawns(&self, mut out: Output, spawns: Vec<Spawn>, upper: usize) -> SimResult {
        for spawn in spawns {
            match spawn {
                Spawn::Booster { t, s } => self.fly_booster_recorded(&mut out, upper, t, s),
                Spawn::Stage { k, t, s, dry } => self.fly_spent_stage(&mut out, upper, k, (t, s), dry),
                Spawn::SideBoosters { t, s } => self.fly_side_boosters(&mut out, upper, t, s),
                Spawn::Fairings { t, s } => self.fly_fairings(&mut out, upper, t, s),
                Spawn::Payloads(releases) => self.fly_payloads(&mut out, upper, &releases),
            }
        }
        self.finish(out, self.m.vehicle.flight_profile.hold_down)
    }

    /// What the first stage and strap-ons burn while their jet is followed: `hold_down` s held on
    /// the pad, then the stack's track until it's out of the air that mixes into the jet, or the
    /// first stage is spent at `until` s.
    fn firings(&self, track: &Track, hold_down: f64, until: f64) -> Vec<cloud::Firing> {
        let v = &self.m.vehicle;
        let s1 = &v.stages[0];
        let sb = v.side_boosters.as_ref();
        let site = self.m.site.clone();
        let ground = self.env.atmosphere.at(site.alt).pressure;
        let core_exit = s1.engine.exit_diameter() * (s1.engine.nozzle.chambers.max(1) as f64).sqrt();
        let side_exit = sb.map_or(0.0, |b| {
            b.engine.exit_diameter() * (b.engine.nozzle.chambers.max(1) as f64).sqrt()
        });
        let firing = |t: f64, at: [DVec3; 3], engines: f64, throttle: f64, strap: f64, thrust: f64| {
            let mut flows = Vec::new();
            let mut heat = 0.0;
            if engines > 0.0 && throttle > 0.0 {
                let flow = engines * throttle * s1.engine.mass_flow();
                flows.push((s1.engine.propellant, flow));
                heat += flow * s1.engine.nozzle.chamber_temperature;
            }
            let lit = sb.filter(|_| strap > 0.0);
            if let Some(b) = lit {
                let flow = (b.count * b.engine_count) as f64 * strap * b.engine.mass_flow();
                flows.push((b.engine.propellant, flow));
                heat += flow * b.engine.nozzle.chamber_temperature;
            }
            let side = lit.map_or(0.0, |b| (b.count * b.engine_count) as f64 * side_exit * side_exit);
            let total: f64 = flows.iter().map(|f| f.1).sum();
            let [position, axis, velocity] = at;
            cloud::Firing {
                t,
                position,
                axis,
                velocity,
                flows,
                thrust,
                exit_diameter: (engines * core_exit * core_exit + side).sqrt(),
                chamber_temperature: if total > 0.0 {
                    heat / total
                } else {
                    s1.engine.nozzle.chamber_temperature
                },
            }
        };
        let mut out = Vec::new();
        let steps = (hold_down / cloud::RELEASE).round() as usize;
        for i in 0..steps {
            let t = -hold_down + i as f64 * cloud::RELEASE;
            let n = s1.engine_count as f64;
            let mut thrust = n * s1.engine.thrust(s1.engine.throttle_max, ground);
            // Liquid strap-ons run on the hold-downs with the core; solids light when they're due.
            let strap = sb.map_or(0.0, |b| {
                let (lit, level) = if b.liquid() {
                    (true, b.engine.throttle_max)
                } else {
                    (t >= -b.lit_before_liftoff, b.burn_curve().level(0.0))
                };
                if lit {
                    thrust += (b.count * b.engine_count) as f64 * b.engine.thrust(level, ground);
                    level
                } else {
                    0.0
                }
            });
            let standing = [DVec3::ZERO, DVec3::Z, DVec3::ZERO];
            out.push(firing(t, standing, n, s1.engine.throttle_max, strap, thrust));
        }
        let f = |name| field(name);
        let (ft, flat, flon, falt) = (f("t"), f("lat"), f("lon"), f("alt"));
        let (fe, fth, fs, fthrust) = (f("engines"), f("throttle"), f("strapOn"), f("thrust"));
        let columns = |names: [&'static str; 3]| names.map(field);
        let (fr, fv, fa) = (
            columns(["x", "y", "z"]),
            columns(["vx", "vy", "vz"]),
            columns(["ax", "ay", "az"]),
        );
        let vec = |i: usize, c: [usize; 3]| DVec3::new(track.get(i, c[0]), track.get(i, c[1]), track.get(i, c[2]));
        let metres = R_EQ * PI / 180.0;
        for i in 0..track.len() {
            let up = track.get(i, falt) - site.alt;
            let t = track.get(i, ft);
            if up > cloud::JET_TOP || t > until.min(CLOUD_SOURCE_END) {
                break;
            }
            let (lat, lon) = (track.get(i, flat), track.get(i, flon));
            let position = DVec3::new(
                (lon - site.lon) * metres * site.lat.to_radians().cos(),
                (lat - site.lat) * metres,
                up,
            );
            // The axis and the velocity over the ground in the local east, north and up.
            let theta = self.env.theta(t);
            let (east, north, zenith) = enu_basis(lat.to_radians(), lon.to_radians());
            let local = |v: DVec3| {
                let e = eci_to_ecef(v, theta);
                DVec3::new(e.dot(east), e.dot(north), e.dot(zenith))
            };
            let axis = local(vec(i, fa)).normalize_or(DVec3::Z);
            let velocity = local(relative_velocity(vec(i, fr), vec(i, fv)));
            out.push(firing(
                t,
                [position, axis, velocity],
                track.get(i, fe),
                track.get(i, fth),
                track.get(i, fs),
                track.get(i, fthrust),
            ));
        }
        out
    }

    fn finish(&self, mut out: Output, hold_down: f64) -> SimResult {
        // Max-Q and peak acceleration over the ascent, from the upper stage's track.
        let tr = &out.tracks[0];
        let (qf, af, tf, hf, mf) = (field("q"), field("accel"), field("t"), field("alt"), field("mach"));
        let seco_t = out.summary.seco.as_ref().map_or(f64::INFINITY, |s| s.t);
        let mut max_q: Option<Peak> = None;
        let mut max_a: Option<Peak> = None;
        let mut mach1: Option<(f64, f64)> = None;
        for i in 0..tr.len() {
            let t = tr.get(i, tf);
            if t > seco_t + 1e-6 {
                break;
            }
            if mach1.is_none() && i > 0 && tr.get(i, mf) >= 1.0 {
                // Between samples, where the Mach number crosses one.
                let (m0, m1) = (tr.get(i - 1, mf), tr.get(i, mf));
                let f = ((1.0 - m0) / (m1 - m0)).clamp(0.0, 1.0);
                let lerp = |k| tr.get(i - 1, k) + f * (tr.get(i, k) - tr.get(i - 1, k));
                mach1 = Some((lerp(tf), lerp(hf)));
            }
            let q = tr.get(i, qf);
            if max_q.as_ref().is_none_or(|p| q > p.value) {
                max_q = Some(Peak {
                    t,
                    value: q,
                    alt_km: tr.get(i, hf) / 1000.0,
                });
            }
            let a = tr.get(i, af) / G0;
            if max_a.as_ref().is_none_or(|p| a > p.value) {
                max_a = Some(Peak {
                    t,
                    value: a,
                    alt_km: tr.get(i, hf) / 1000.0,
                });
            }
        }
        if let Some(p) = &max_q
            && p.value > 1000.0
        {
            out.event(
                p.t,
                0,
                "maxq",
                "Max-Q",
                format!("{:.1} kPa at {:.1} km", p.value / 1000.0, p.alt_km),
            );
        }
        if let Some((t, alt)) = mach1 {
            out.event(t, 0, "mach1", "Mach 1", format!("{:.1} km", alt / 1000.0));
        }
        out.summary.weather = self.env.atmosphere.sounding().map(|snd| Weather {
            station: snd.station.clone(),
            released: snd.released.clone(),
            max_q_wind: max_q.as_ref().map(|p| {
                let (east, north) = self.env.atmosphere.wind(p.alt_km * 1000.0);
                [east.hypot(north), (-east).atan2(-north).to_degrees().rem_euclid(360.0)]
            }),
        });
        out.summary.landing_weather = self.m.landing_weather.as_ref().map(|snd| Weather {
            station: snd.station.clone(),
            released: snd.released.clone(),
            max_q_wind: None,
        });
        out.summary.max_q = max_q;
        out.summary.max_accel_g = max_a;
        out.events.sort_by(|a, b| a.t.total_cmp(&b.t));
        out.summary.published = self.m.published.as_ref().map(|p| Comparison {
            source: p.source.clone(),
            events: p
                .events
                .iter()
                .map(|e| {
                    let sim = out.events.iter().filter(|x| x.kind == e.kind).nth(e.nth);
                    Compared {
                        kind: e.kind.clone(),
                        nth: e.nth,
                        label: sim.map_or_else(|| missing_label(&e.kind), |x| x.label.clone()),
                        published: e.t,
                        simulated: sim.map(|x| x.t),
                        difference: sim.map(|x| x.t - (e.t - p.liftoff)),
                    }
                })
                .collect(),
        });
        let sun = self.env.epoch.sun_direction();
        let duration = out.bodies.iter().map(|b| b.end).fold(0.0, f64::max);
        let v = &self.m.vehicle;
        let engines = v
            .stages
            .iter()
            .map(|s| &s.engine)
            .chain(v.side_boosters.iter().map(|b| &b.engine));
        let skirts: Vec<_> = engines.map(Wall::new).collect();
        let meco = out.summary.meco.as_ref().map_or(f64::INFINITY, |m| m.t);
        let firings = self.firings(&out.tracks[0], hold_down, meco);
        let ground_cloud = cloud::simulate(&self.env.atmosphere, &self.m.site.pad, self.m.site.alt, &firings);
        let walls = out
            .bodies
            .iter()
            .zip(&out.tracks)
            .map(|(b, t)| skirt::record(&skirts, b, &t.data))
            .collect();
        SimResult {
            info: RunInfo {
                mission_id: self.m.id.clone(),
                mission_name: self.m.name.clone(),
                epoch: self.env.epoch.to_iso(),
                theta0: self.env.theta0,
                omega: OMEGA_EARTH,
                sun: [sun.x, sun.y, sun.z],
                sun_distance: self.env.epoch.sun_distance_au(),
                ephemeris: ephemeris(self.env.epoch, duration),
                site: [self.m.site.lat, self.m.site.lon, self.m.site.alt],
                exhausts: self
                    .m
                    .vehicle
                    .stages
                    .iter()
                    .map(|s| s.engine.exhaust())
                    .chain(self.m.vehicle.side_boosters.iter().map(|b| b.engine.exhaust()))
                    .chain(
                        self.m
                            .vehicle
                            .stages
                            .iter()
                            .filter_map(|s| s.vacuum_engines.as_ref().map(|g| g.engine.exhaust())),
                    )
                    .collect(),
                fields: FIELDS.to_vec(),
                duration,
                cloud: ground_cloud.info,
            },
            bodies: out.bodies,
            tracks: out.tracks.into_iter().map(|t| t.data).collect(),
            walls,
            cloud: ground_cloud.data,
            jet: ground_cloud.jet,
            events: out.events,
            summary: out.summary,
        }
    }

    // ---------------------------------------------------------------- booster recovery

    fn booster_config(&self) -> BodyConfig {
        let v = &self.m.vehicle;
        let s1 = &v.stages[0];
        BodyConfig {
            fixed_mass: s1.dry_mass,
            engine: Some(s1.engine.clone()),
            vacuum_engines: None,
            strap_ons: None,
            drag: v
                .booster_descent_drag
                .clone()
                .unwrap_or_else(|| DragCurve::constant(1.0)),
            ref_area: PI * s1.diameter * s1.diameter / 4.0,
        }
    }

    /// The first stage flying back.
    fn core_returner(&self) -> Returner {
        let v = &self.m.vehicle;
        Returner {
            cfg: self.booster_config(),
            engines: v.stages[0].engine_count,
            lift_to_drag: v.booster_lift_to_drag,
            hot_staging_engines: v.flight_profile.hot_staging_engines,
        }
    }

    /// The first-stage engines still burning while hot staging, at their lowest throttle, or a
    /// coast after cold staging's cutoff.
    fn hot_staging_command(&self, t: f64, s: &State, steering: Steering) -> Command {
        let v = &self.m.vehicle;
        let n = v.flight_profile.hot_staging_engines.min(v.stages[0].engine_count);
        if n == 0 || s.prop <= 0.0 {
            return Command::coast(steering);
        }
        let ambient = self.env.air(t).at(altitude(s.r).max(0.0)).pressure;
        Command::burn(n, v.stages[0].engine.throttle_floor(ambient), steering).without_vacuum()
    }

    /// One liquid strap-on flying back, or falling, on its own.
    fn side_returner(b: &SideBoosterSpec) -> Returner {
        Returner {
            cfg: BodyConfig {
                fixed_mass: b.dry_mass,
                engine: Some(b.engine.clone()),
                vacuum_engines: None,
                strap_ons: None,
                drag: b.descent_drag.clone().unwrap_or_else(|| DragCurve::constant(1.0)),
                ref_area: PI * b.diameter * b.diameter / 4.0,
            },
            engines: b.engine_count,
            lift_to_drag: b.lift_to_drag,
            hot_staging_engines: 0,
        }
    }

    /// The landing target and the height the landing burn lights at, from an unsteered flight
    /// of the same recovery.
    fn landing_target(&self, who: &Returner, rec: &BoosterRecovery, t_sep: f64, s_sep: State) -> (Target, f64, String) {
        let free = self.fly_booster(who, rec, None, t_sep, s_sep, None);
        let ignite = free.ignition_agl.unwrap_or(3_000.0);
        match &rec.target {
            LandingTarget::Tower { name, lat, lon, height } => {
                let geo = Geodetic::from_degrees(*lat, *lon, self.m.site.alt + height);
                (
                    Target {
                        geo,
                        ecef: geodetic_to_ecef(geo),
                    },
                    ignite,
                    name.clone(),
                )
            }
            LandingTarget::Splashdown { name, lat, lon } => {
                let geo = Geodetic::from_degrees(*lat, *lon, 0.0);
                (
                    Target {
                        geo,
                        ecef: geodetic_to_ecef(geo),
                    },
                    ignite,
                    name.clone(),
                )
            }
            LandingTarget::LandingZone { name, lat, lon } => {
                let geo = Geodetic::from_degrees(*lat, *lon, self.m.site.alt);
                (
                    Target {
                        geo,
                        ecef: geodetic_to_ecef(geo),
                    },
                    ignite,
                    name.clone(),
                )
            }
            LandingTarget::DroneShip { name, downrange_km } => {
                // Where the booster comes down with no steering at all: that's where the ship is
                // stationed, unless the mission puts it somewhere else.
                let natural = Geodetic {
                    alt: 0.0,
                    ..free.landed_at
                };
                let geo = match downrange_km {
                    None => natural,
                    Some(km) => {
                        let bearing = crate::frames::bearing(self.site, natural);
                        Geodetic {
                            alt: 0.0,
                            ..crate::frames::destination(self.site, bearing, km * 1000.0)
                        }
                    }
                };
                (
                    Target {
                        geo,
                        ecef: geodetic_to_ecef(geo),
                    },
                    ignite,
                    name.clone(),
                )
            }
        }
    }

    /// A spent middle stage from its separation at (t, s): it falls back, or stays up until the
    /// air brings it down, tumbling with whatever propellant it has left.
    fn fly_spent_stage(&self, out: &mut Output, upper: usize, k: usize, (t, s): (f64, State), dry: f64) {
        let stage = &self.m.vehicle.stages[k];
        let id = out.add_body(
            stage.name.clone(),
            BodyKind::Stage,
            Some(upper),
            t,
            Track::new(self.site, SAMPLE_FINE),
            vec![self.stage_part(k)],
        );
        // Broadside, like a tumbling cylinder averaged over its turns.
        let cfg = BodyConfig::coasting(
            dry + s.prop,
            DragCurve::constant(1.0),
            stage.diameter * stage.length * 0.5,
        );
        self.fly_debris(out, id, t, State { prop: 0.0, ..s }, cfg, true);
    }

    fn fly_booster_recorded(&self, out: &mut Output, upper: usize, t: f64, s: State) {
        let v = &self.m.vehicle;
        let id = out.add_body(
            v.stages[0].name.clone(),
            BodyKind::Booster,
            Some(upper),
            t,
            Track::new(self.site, SAMPLE_FINE),
            vec![self.stage_part(0)],
        );
        let Some(rec) = &self.m.recovery else {
            self.fly_debris(out, id, t, s, self.booster_config(), false);
            return;
        };
        out.summary.landing = Some(self.fly_home(out, id, &self.core_returner(), rec, (t, s)));
    }

    /// Flies body `id` back from separation at (t, s) and lands it, or loses it.
    fn fly_home(
        &self,
        out: &mut Output,
        id: usize,
        who: &Returner,
        rec: &BoosterRecovery,
        (t, s): (f64, State),
    ) -> Landing {
        let (target, ignite, name) = self.landing_target(who, rec, t, s);
        let run = self.fly_booster(who, rec, Some((target, ignite)), t, s, Some(&mut out.tracks[id]));
        for (et, kind, label, detail) in &run.events {
            out.event(*et, id, kind, label.clone(), detail.clone());
        }
        let miss = surface_distance(run.landed_at, target.geo);
        let success = run.reason == "Landed"
            && run.vertical_speed < SOFT_LANDING_SPEED
            && run.horizontal_speed < 2.5
            && miss < 25.0;
        if !success {
            let who = match out.bodies[id].kind {
                BodyKind::Booster => "Booster".to_string(),
                _ => out.bodies[id].name.clone(),
            };
            out.summary.warnings.push(format!(
                "{who} landing failed: {}",
                if run.reason == "Landed" {
                    format!(
                        "touched down {miss:.0} m from the target at {:.1} m/s",
                        run.vertical_speed
                    )
                } else {
                    run.reason.clone()
                }
            ));
        }
        out.end(
            id,
            run.t,
            if success {
                end_of_landing(&rec.target).to_string()
            } else {
                run.reason.clone()
            },
        );
        Landing {
            booster: out.bodies[id].name.clone(),
            target: name,
            ship: matches!(rec.target, LandingTarget::DroneShip { .. }),
            caught: rec.target.is_catch(),
            splashdown: matches!(rec.target, LandingTarget::Splashdown { .. }),
            lat: target.geo.lat.to_degrees(),
            lon: target.geo.lon.to_degrees(),
            downrange_km: surface_distance(self.site, target.geo) / 1000.0,
            success,
            t: run.t,
            miss_m: miss,
            vertical_speed: run.vertical_speed,
            horizontal_speed: run.horizontal_speed,
            prop_left: run.s.prop,
        }
    }

    /// Height at which a landing burn lit now, on its planned engines and throttles and pointing
    /// retrograde, would bring the descent to a stop (below `ground`, by the height it would still
    /// need, when it can't stop in time). With `turn`, the thrust starts along that axis and swings round to
    /// retrograde no faster than that rate (rad/s), as a stage lit lying on its side does.
    fn predict_stop_altitude(
        &self,
        cfg: &BodyConfig,
        rec: &BoosterRecovery,
        (t0, s0): (f64, State),
        ground: f64,
        turn: Option<(DVec3, f64)>,
    ) -> f64 {
        let (mut lit, mut throttle) = rec.landing_start();
        let mut t = t0;
        let mut s = s0;
        let mut axis = turn.map(|(a, _)| a);
        for _ in 0..20_000 {
            let (_, _, alt, _, _, up) = local_frame(s.r);
            let v_rel = relative_velocity(s.r, s.v);
            if let Some(next) = rec.step_down(lit, v_rel.length()) {
                (lit, throttle) = (next, rec.landing_throttle);
                // A last step, already down to touchdown speed, onto engines that can't hold the
                // stage up only settles it onto the target, as Starship's last second on one
                // engine does: the burn has stopped it. Taken faster, as by a heavy booster the
                // boostback is still planning for, it can't stop.
                if lit == rec.landing_engines && v_rel.length() < SOFT_LANDING_SPEED {
                    let (_, d) = evaluate(
                        &self.env,
                        cfg,
                        &Command::burn(lit, throttle, Steering::Retrograde),
                        t,
                        &s,
                    );
                    if d.thrust < d.mass * d.gravity.length() {
                        return alt;
                    }
                }
            }
            let h = if v_rel.dot(up) < -100.0 { 0.1 } else { 0.05 };
            let steering = match (axis.as_mut(), turn) {
                (Some(a), Some((_, rate))) => {
                    *a = turn_toward(*a, -v_rel.normalize_or(up), rate * h);
                    Steering::Inertial(*a)
                }
                _ => Steering::Retrograde,
            };
            let cmd = Command::burn(lit, throttle, steering);
            let v_down = -v_rel.dot(up);
            if v_down <= 0.0 {
                return alt;
            }
            if alt <= ground || s.prop <= 0.0 {
                let (_, d) = evaluate(&self.env, cfg, &cmd, t, &s);
                let decel = (d.sensed.dot(up) - d.gravity.length()).max(0.1);
                return alt - v_down * v_down / (2.0 * decel);
            }
            s = rk4(&self.env, cfg, &cmd, t, &s, h);
            t += h;
        }
        ground
    }

    /// The landing-burn command on `lit` engines: a constant-deceleration (hoverslam) profile down
    /// to the ground, with zero-effort-miss/velocity steering onto the target (or just killing
    /// drift without one). Extra engines lit at ignition hold their throttle until the handover.
    fn landing_command(
        &self,
        rec: &BoosterRecovery,
        cfg: &BodyConfig,
        target: Option<&Target>,
        (t, s): (f64, &State),
        ground: f64,
        lit: u32,
    ) -> Command {
        let engine = cfg.engine.as_ref().expect("booster has engines");
        let (_, _, alt, _, _, up) = local_frame(s.r);
        let v_rel = relative_velocity(s.r, s.v);
        let v_down = -v_rel.dot(up);
        let h_agl = (alt - ground).max(0.1);
        // Drag does much of the braking low down (about 2 g at 3 km and 360 m/s); the engine
        // supplies only the rest.
        let (deriv, diag) = evaluate(&self.env, cfg, &Command::coast(Steering::Retrograde), t, s);
        let a_aero = deriv.dv - diag.gravity;
        let g_loc = diag.gravity.length();
        let a_vert = v_down * v_down / (2.0 * h_agl) + g_loc - a_aero.dot(up);
        let atm = self.env.air(t).at(alt.max(0.0));
        // Extra engines lit at ignition brake at a fixed throttle until the handover, with more
        // thrust than the profile asks for.
        let braking = rec.braking(lit).map(|li| {
            let throttle = li
                .throttle
                .clamp(engine.throttle_floor(atm.pressure), engine.throttle_max);
            (
                throttle,
                engine.thrust(throttle, atm.pressure) * lit as f64 / cfg.mass(s),
            )
        });
        let t_go = (2.0 * h_agl / v_down.max(0.5)).max(0.5);
        let v_h = v_rel + up * v_down;
        let mut a_h = -v_h * (2.0 / t_go);
        if let Some(tg) = target {
            let here = eci_to_ecef(s.r, self.env.theta(t));
            let (_, _, up_t) = enu_basis(tg.geo.lat, tg.geo.lon);
            let d = here - tg.ecef;
            let e = ecef_to_eci(d - up_t * d.dot(up_t), self.env.theta(t));
            // Farther off than a landing burn can divert, it comes down where it is.
            if e.length() < MAX_DIVERT {
                a_h = -e * (6.0 / (t_go * t_go)) - v_h * (4.0 / t_go);
            }
        }
        a_h -= a_aero - up * a_aero.dot(up);
        let a_vert = a_vert.max(0.0);
        // The burn starts close to retrograde (the booster comes in at 50-60° below the horizon)
        // and stands up as the drift dies: allow up to 35° off vertical.
        let (tilt_sin, tilt_tan) = (35f64.to_radians().sin(), 35f64.to_radians().tan());
        let (a, throttle) = if let Some((throttle, thrust)) = braking {
            // Lean only as far as puts the sideways acceleration targeting wants into the
            // thrust, and let the rest brake.
            if a_h.length() > thrust * tilt_sin {
                a_h = a_h.normalize() * thrust * tilt_sin;
            }
            (a_h + up * (thrust * thrust - a_h.length_squared()).sqrt(), throttle)
        } else {
            if a_h.length() > a_vert * tilt_tan {
                a_h = a_h.normalize() * a_vert * tilt_tan;
            }
            let a = a_h + up * a_vert;
            let throttle =
                (a.length() * cfg.mass(s) / lit as f64 + atm.pressure * engine.exit_area()) / engine.thrust_vac;
            (a, throttle)
        };
        Command::burn(
            lit,
            throttle.clamp(engine.throttle_floor(atm.pressure), engine.throttle_max),
            Steering::Inertial(a.normalize_or(up)),
        )
    }

    /// Where the booster lands if it flies the rest of its recovery unsteered from `stage` on:
    /// the entry burn (if still ahead), the glide, and a landing burn lit at `ignite_agl`. Coarser
    /// steps than the flight itself; returns (time, inertial position).
    fn predict_landing(
        &self,
        rec: &BoosterRecovery,
        cfg: &BodyConfig,
        (mut t, mut s): (f64, State),
        mut stage: Stage,
        ignite_agl: f64,
        ground: f64,
    ) -> (f64, DVec3) {
        for _ in 0..20_000 {
            let (_, _, alt, _, _, up) = local_frame(s.r);
            let v_rel = relative_velocity(s.r, s.v);
            let v_down = -v_rel.dot(up);
            if alt <= ground {
                return (t, s.r);
            }
            let cmd = match stage {
                Stage::BeforeEntry => {
                    match &rec.entry_burn {
                        Some(eb) if v_down > 0.0 && alt <= eb.start_km * 1000.0 && v_rel.length() > eb.end_speed => {
                            stage = Stage::Entry(DVec3::ZERO)
                        }
                        None if v_down > 0.0 && alt < 70_000.0 => stage = Stage::Glide,
                        _ => {}
                    }
                    Command::coast(Steering::Retrograde)
                }
                Stage::Entry(tilt) => {
                    let eb = rec.entry_burn.as_ref().expect("entry stage has a burn");
                    if v_rel.length() <= eb.end_speed || s.prop <= 0.0 {
                        stage = Stage::Glide;
                        Command::coast(Steering::Retrograde)
                    } else {
                        Command::burn(eb.engines, eb.throttle, Steering::RetrogradeWithTilt(tilt))
                    }
                }
                Stage::Glide => {
                    if v_down > 0.0 && alt - ground <= ignite_agl {
                        stage = Stage::Landing(rec.landing_start().0);
                    }
                    Command::coast(Steering::Retrograde)
                }
                Stage::Landing(lit) => {
                    if v_down < 0.3 {
                        return (t, s.r);
                    }
                    let lit = rec.step_down(lit, v_rel.length()).unwrap_or(lit);
                    stage = Stage::Landing(lit);
                    self.landing_command(rec, cfg, None, (t, &s), ground, lit)
                }
            };
            let h = match stage {
                Stage::BeforeEntry if alt > 40_000.0 => 1.0,
                Stage::BeforeEntry | Stage::Glide => 0.25,
                Stage::Entry(_) | Stage::Landing(_) => 0.1,
            };
            let (step, _) = dynamics::step_to_depletion(cfg, &cmd, &s, h, 0.0);
            let step = if step <= 1e-9 { h } else { step };
            let next = rk4(&self.env, cfg, &cmd, t, &s, step);
            let next_alt = altitude(next.r);
            if next_alt <= ground {
                let f = ((alt - ground) / (alt - next_alt)).clamp(0.0, 1.0);
                return (t + step * f, rk4(&self.env, cfg, &cmd, t, &s, step * f).r);
            }
            s = next;
            t += step;
        }
        (t, s.r)
    }

    /// The tilt off retrograde to hold for the rest of the entry burn so the booster comes down on
    /// the target, given the `miss` with none. The burn is the last big lever on where it lands:
    /// thin air lets the booster point well off its velocity, and the glide that follows has only
    /// a few kilometres of authority. Drag below takes back much of the sideways velocity, so the
    /// gain comes from flying the rest of the descent with a trial tilt rather than a formula.
    fn entry_tilt(
        &self,
        rec: &BoosterRecovery,
        cfg: &BodyConfig,
        target: &Target,
        now: (f64, State),
        miss: DVec3,
        (ignite_agl, ground): (f64, f64),
    ) -> DVec3 {
        const TRIAL: f64 = 0.05;
        const MAX_TILT: f64 = 0.35;
        let dir = -miss.normalize();
        let (tl, rl) = self.predict_landing(rec, cfg, now, Stage::Entry(dir * TRIAL), ignite_agl, ground);
        let moved = (miss - self.miss_vector(target, tl, rl, now.0)).dot(-dir);
        if moved <= 1.0 {
            return DVec3::ZERO;
        }
        dir * (miss.length() / moved * TRIAL).min(MAX_TILT)
    }

    /// Horizontal miss of an inertial impact point at `t_impact` from the target, expressed as an
    /// inertial vector at time `t_now`.
    fn miss_vector(&self, target: &Target, t_impact: f64, r_impact: DVec3, t_now: f64) -> DVec3 {
        let ecef = eci_to_ecef(r_impact, self.env.theta(t_impact));
        let (_, _, up) = enu_basis(target.geo.lat, target.geo.lon);
        let d = ecef - target.ecef;
        let horizontal = d - up * d.dot(up);
        ecef_to_eci(horizontal, self.env.theta(t_now))
    }

    /// Flies a recovered booster from separation to touchdown (or impact). Unguided (`None`) it
    /// flies the same burns without steering, which gives the natural landing point and the
    /// height its landing burn lights at; guided, it steers onto the target with those as the
    /// reference.
    fn fly_booster(
        &self,
        who: &Returner,
        rec: &BoosterRecovery,
        guided: Option<(Target, f64)>,
        t0: f64,
        s0: State,
        mut track: Option<&mut Track>,
    ) -> BoosterRun {
        let cfg = who.cfg.clone();
        let ld = who.lift_to_drag;
        let target = guided.map(|g| g.0);
        let ignite_ref = guided.map_or(3_000.0, |g| g.1);
        let ground = target.map_or(0.0, |tg| tg.geo.alt);
        let mut events: Vec<(f64, &'static str, String, String)> = Vec::new();
        let mut t = t0;
        let mut s = s0;
        let axis0 = relative_velocity(s.r, s.v).normalize_or(s.r.normalize());

        #[derive(PartialEq, Clone, Copy)]
        enum Phase {
            Flip,
            Boostback,
            Descent,
            Entry,
            Glide,
            Landing,
        }
        let mut phase = Phase::Flip;
        let flip_time = rec.flip_time.max(1.0);
        let mut boostback_dir: Option<DVec3> = None;
        let mut last_predict = f64::NEG_INFINITY;
        let mut miss = DVec3::ZERO;
        let mut t_land = t0;
        let mut prop_out = false;
        let mut engines_cut = false;
        let mut next_stop_check = f64::NEG_INFINITY;
        let mut landing_armed = false;
        let mut landing_lit = rec.landing_start().0;
        let mut ignition_agl = None;
        let mut entry_tilt = DVec3::ZERO;

        for _ in 0..400_000 {
            let (_, _, alt, _, _, up) = local_frame(s.r);
            let v_rel = relative_velocity(s.r, s.v);
            let v_down = -v_rel.dot(up);
            let mass = cfg.mass(&s);
            let atm = self.env.air(t).at(alt.max(0.0));

            if alt <= ground {
                let v_h = (v_rel + up * v_down).length();
                let landed_at = Geodetic {
                    alt: ground,
                    ..ecef_to_geodetic(eci_to_ecef(s.r, self.env.theta(t)))
                };
                let reason = if phase == Phase::Landing && !prop_out {
                    "Landed"
                } else {
                    "Impact"
                };
                if let Some(tr) = track.as_deref_mut() {
                    record(&self.env, tr, &cfg, &Command::coast(Steering::Inertial(up)), t, &s);
                }
                let label = match reason {
                    "Landed" if rec.target.is_catch() => "Tower catch",
                    "Landed" if matches!(rec.target, LandingTarget::Splashdown { .. }) => "Booster splashdown",
                    "Landed" => "Booster landing",
                    _ => "Booster impact",
                };
                events.push((
                    t,
                    if reason == "Landed" { "landing" } else { "impact" },
                    label.into(),
                    format!("{:.1} m/s", v_down),
                ));
                return BoosterRun {
                    t,
                    s,
                    landed_at,
                    vertical_speed: v_down,
                    horizontal_speed: v_h,
                    ignition_agl,
                    events,
                    reason: reason.into(),
                };
            }

            // Re-aim from a fresh prediction of where the rest of the recovery comes down.
            if let Some(tg) = &target {
                let every = if alt > 40_000.0 && phase != Phase::Entry {
                    2.0
                } else {
                    1.0
                };
                if t - last_predict >= every && phase != Phase::Landing {
                    last_predict = t;
                    let stage = match phase {
                        Phase::Flip | Phase::Boostback | Phase::Descent => Stage::BeforeEntry,
                        Phase::Entry => Stage::Entry(DVec3::ZERO),
                        Phase::Glide | Phase::Landing => Stage::Glide,
                    };
                    let (tl, rl) = self.predict_landing(rec, &cfg, (t, s), stage, ignite_ref, ground);
                    t_land = tl;
                    miss = self.miss_vector(tg, tl, rl, t);
                    if phase == Phase::Entry && miss.length() > 1.0 {
                        entry_tilt = self.entry_tilt(rec, &cfg, tg, (t, s), miss, (ignite_ref, ground));
                    }
                }
            }
            let t_go = (t_land - t).max(1.0);

            let mut cmd = Command::coast(Steering::Retrograde);
            let mut h = if alt > 100_000.0 && matches!(phase, Phase::Flip | Phase::Descent) {
                0.5
            } else {
                H_FINE
            };
            match phase {
                Phase::Flip => {
                    // Turn engines-first while coasting up.
                    let f = ((t - t0) / flip_time).clamp(0.0, 1.0);
                    let retro = -v_rel.normalize_or(up);
                    let dir = (axis0 * (1.0 - f) + retro * f).normalize_or(retro);
                    cmd = Command::coast(Steering::Inertial(dir));
                    if who.hot_staging_engines > 0 && s.prop > 0.0 {
                        let engine = cfg.engine.as_ref().expect("booster has engines");
                        cmd = Command::burn(
                            who.hot_staging_engines.min(who.engines),
                            engine.throttle_floor(atm.pressure),
                            Steering::Inertial(dir),
                        );
                    }
                    h = H_FINE;
                    if f >= 1.0 {
                        // Boost back only to pull an overshooting landing point back uprange.
                        let horiz = v_rel - up * v_rel.dot(up);
                        if target.is_some() && miss.length() > 2_000.0 && miss.dot(horiz) > 0.0 {
                            phase = Phase::Boostback;
                            boostback_dir = Some(-miss.normalize());
                            events.push((
                                t,
                                "boostback",
                                "Boostback burn".into(),
                                format!("{} engines", rec.boostback_engines),
                            ));
                        } else {
                            phase = Phase::Descent;
                        }
                    }
                }
                Phase::Boostback => {
                    let dir0 = boostback_dir.expect("set on entering boostback");
                    if miss.dot(dir0) >= 0.0 || miss.length() < 150.0 || s.prop <= 0.0 {
                        events.push((t, "boostbackEnd", "Boostback shutdown".into(), String::new()));
                        phase = Phase::Descent;
                    } else {
                        let horiz = -miss.normalize_or(dir0);
                        let dir = (horiz + up * rec.boostback_pitch_deg.to_radians().tan()).normalize();
                        cmd = Command::burn(
                            rec.boostback_engines.min(who.engines),
                            rec.boostback_throttle,
                            Steering::Inertial(dir),
                        );
                        // Predict often: the landing point moves fast under a boostback.
                        last_predict = f64::NEG_INFINITY;
                    }
                }
                Phase::Descent => match &rec.entry_burn {
                    Some(eb) if v_down > 0.0 && alt <= eb.start_km * 1000.0 && v_rel.length() > eb.end_speed => {
                        phase = Phase::Entry;
                        events.push((
                            t,
                            "entryBurn",
                            "Entry burn".into(),
                            format!("{} engines at {:.0} km", eb.engines, alt / 1000.0),
                        ));
                    }
                    None if v_down > 0.0 && alt < 70_000.0 => phase = Phase::Glide,
                    _ => {}
                },
                Phase::Entry => {
                    let eb = rec.entry_burn.as_ref().expect("entry phase needs an entry burn");
                    if v_rel.length() <= eb.end_speed || s.prop <= 0.0 {
                        events.push((
                            t,
                            "entryBurnEnd",
                            "Entry burn shutdown".into(),
                            format!("{:.0} km/h", v_rel.length() * 3.6),
                        ));
                        phase = Phase::Glide;
                    } else {
                        cmd = Command::burn(eb.engines, eb.throttle, Steering::RetrogradeWithTilt(entry_tilt));
                    }
                }
                Phase::Glide => {
                    // Fly the landing burn ahead from here: high up and fast it couldn't stop in
                    // time (drag hasn't slowed the booster yet); once it could, light it at the
                    // last moment it still can. That's the hoverslam: the least propellant.
                    let mut ignite = false;
                    if v_down > 0.0 && alt - ground < 40_000.0 && t >= next_stop_check {
                        let margin = self.predict_stop_altitude(&cfg, rec, (t, s), ground, None) - ground;
                        if margin > 50.0 {
                            landing_armed = true;
                        }
                        ignite = margin <= 0.0 && (landing_armed || alt - ground < 4_000.0);
                        next_stop_check = t + if margin > 1_500.0 || !landing_armed { 0.5 } else { 0.0 };
                    }
                    if ignite {
                        phase = Phase::Landing;
                        ignition_agl = Some(alt - ground);
                        landing_lit = rec.landing_start().0;
                        events.push((
                            t,
                            "landingBurn",
                            "Landing burn".into(),
                            format!("{} at {:.1} km", engines(landing_lit), (alt - ground) / 1000.0),
                        ));
                    } else if target.is_some() && ld > 0.0 {
                        // Grid fins: trim for lift toward the target, up to the vehicle's L/D.
                        let air = self.env.air_velocity(t, s.r, s.v);
                        let speed = air.length().max(1e-6);
                        let q = 0.5 * atm.density * speed * speed;
                        let drag = q * cfg.drag.cd(speed / atm.speed_of_sound) * cfg.drag_area() / mass;
                        let along = air / speed;
                        let mut want = -miss * 3.0 / (t_go * t_go);
                        want -= along * want.dot(along);
                        let cap = ld * drag;
                        if want.length() > cap {
                            want = want.normalize_or_zero() * cap;
                        }
                        cmd.aero_accel = want;
                    }
                }
                Phase::Landing => {
                    if s.prop <= 0.0 {
                        prop_out = true;
                    }
                    let h_agl = (alt - ground).max(0.1);
                    if !prop_out && !engines_cut && v_down < 0.3 && h_agl < 2.0 {
                        // Stopped just above the deck (or in the tower's arms): the engines shut
                        // down and the legs or arms take it.
                        engines_cut = true;
                    }
                    if let Some(next) = rec.step_down(landing_lit, v_rel.length()) {
                        landing_lit = next;
                        events.push((
                            t,
                            "landingHandover",
                            format!("Landing burn on {}", engines(landing_lit)),
                            format!("at {:.1} km", h_agl / 1000.0),
                        ));
                    }
                    cmd = if engines_cut || prop_out {
                        Command::coast(Steering::Inertial(up))
                    } else {
                        self.landing_command(rec, &cfg, target.as_ref(), (t, &s), ground, landing_lit)
                    };
                    h = if h_agl < 50.0 { 0.01 } else { 0.02 };
                }
            }
            if cmd.throttle > 0.0 && s.prop <= 0.0 {
                cmd = Command {
                    throttle: 0.0,
                    engines: 0,
                    ..cmd
                };
            }
            record_if_due(&self.env, track.as_deref_mut(), &cfg, &cmd, t, &s);
            let (step, _) = dynamics::step_to_depletion(&cfg, &cmd, &s, h, 0.0);
            let step = if step <= 1e-9 { h } else { step };
            let next = rk4(&self.env, &cfg, &cmd, t, &s, step);
            // Touch down exactly on the deck rather than below it.
            let next_alt = altitude(next.r);
            if next_alt < ground && alt > ground {
                let f = ((alt - ground) / (alt - next_alt)).clamp(0.0, 1.0);
                s = rk4(&self.env, &cfg, &cmd, t, &s, step * f);
                t += step * f;
                let (_, _, _, _, _, up2) = local_frame(s.r);
                s.r -= up2 * 1e-6;
            } else {
                s = next;
                t += step;
            }
        }
        BoosterRun {
            t,
            s,
            landed_at: ecef_to_geodetic(eci_to_ecef(s.r, self.env.theta(t))),
            vertical_speed: 0.0,
            horizontal_speed: 0.0,
            ignition_agl,
            events,
            reason: "Simulation limit".into(),
        }
    }

    /// Unguided debris (an expended booster, strap-ons): falls to the ground or burns up.
    fn fly_debris(&self, out: &mut Output, id: usize, t0: f64, s0: State, cfg: BodyConfig, burns_up: bool) -> f64 {
        let cmd = Command::coast(Steering::Retrograde);
        let mut t = t0;
        let mut s = s0;
        for _ in 0..1_000_000 {
            let alt = altitude(s.r);
            if alt <= 0.0 {
                record(&self.env, &mut out.tracks[id], &cfg, &cmd, t, &s);
                out.event(t, id, "impact", format!("{} impact", out.bodies[id].name), "");
                out.end(id, t, "Impact");
                return t;
            }
            // Still up when the run ends: a stage left in orbit.
            if t >= self.m.duration {
                record(&self.env, &mut out.tracks[id], &cfg, &cmd, t, &s);
                out.end(id, t, "End of simulation");
                return t;
            }
            if burns_up && alt < REENTRY_ALT && s.v.dot(s.r) < 0.0 {
                record(&self.env, &mut out.tracks[id], &cfg, &cmd, t, &s);
                out.end(id, t, "Re-entry");
                return t;
            }
            let h = if alt > 120_000.0 { 1.0 } else { 0.1 };
            out.tracks[id].interval = if alt > 120_000.0 { SAMPLE_COAST } else { SAMPLE_FINE };
            record_if_due(&self.env, Some(&mut out.tracks[id]), &cfg, &cmd, t, &s);
            s = rk4(&self.env, &cfg, &cmd, t, &s, h);
            t += h;
        }
        t
    }

    /// The strap-ons from their separation at (t, s): each flies back where the mission brings
    /// it back, and otherwise falls with whatever propellant it has left.
    fn fly_side_boosters(&self, out: &mut Output, upper: usize, t: f64, s: State) {
        let Some(b) = &self.m.vehicle.side_boosters else { return };
        let r_hat = s.r.normalize();
        let along = s.v.normalize();
        let side = along.cross(r_hat).normalize_or(DVec3::X);
        let returner = Self::side_returner(b);
        for i in 0..b.count {
            let ang = std::f64::consts::TAU * i as f64 / b.count as f64;
            let push = (side * ang.cos() + r_hat.cross(side) * ang.sin()) * 2.0;
            let id = out.add_body(
                format!("{} {}", b.name, i + 1),
                BodyKind::SideBooster,
                Some(upper),
                t,
                Track::new(self.site, SAMPLE_FINE),
                vec![Part {
                    kind: "sideBoosters",
                    label: b.name.clone(),
                    diameter: b.diameter,
                    length: b.length,
                    count: 1,
                    engines: b.engine_count,
                    propellant: Some(b.engine.propellant),
                    exhaust: Some(self.m.vehicle.stages.len()),
                    vacuum_engines: 0,
                    vacuum_exhaust: None,
                    look: StageLook::default(),
                }],
            );
            // They burnt alike, so each takes an even share of what they kept.
            let state = State {
                r: s.r,
                v: s.v + push,
                prop: s.aux / b.count as f64,
                aux: 0.0,
            };
            match self
                .m
                .side_recovery
                .get(i as usize)
                .filter(|_| b.descent_drag.is_some())
            {
                Some(rec) => {
                    let landing = self.fly_home(out, id, &returner, rec, (t, state));
                    out.summary.side_landings.push(landing);
                }
                None => {
                    let cfg = BodyConfig::coasting(
                        b.dry_mass + state.prop,
                        DragCurve::constant(1.0),
                        b.diameter * b.length * 0.5,
                    );
                    self.fly_debris(out, id, t, State { prop: 0.0, ..state }, cfg, false);
                }
            }
        }
    }

    fn fly_fairings(&self, out: &mut Output, upper: usize, t0: f64, s0: State) {
        let Some(f) = &self.m.vehicle.fairing else {
            return;
        };
        let r_hat = s0.r.normalize();
        let side = s0.v.normalize().cross(r_hat).normalize_or(DVec3::X);
        for (i, sign) in [1.0, -1.0].into_iter().enumerate() {
            let id = out.add_body(
                format!("Fairing half {}", i + 1),
                BodyKind::Fairing,
                Some(upper),
                t0,
                Track::new(self.site, SAMPLE_FINE),
                vec![Part {
                    kind: "fairingHalf",
                    label: "Fairing half".into(),
                    diameter: f.diameter,
                    length: f.length,
                    count: 1,
                    engines: 0,
                    propellant: None,
                    exhaust: None,
                    vacuum_engines: 0,
                    vacuum_exhaust: None,
                    look: StageLook {
                        finish: f.finish,
                        ..StageLook::default()
                    },
                }],
            );
            // Pneumatic pushers open the clamshell sideways at a couple of m/s.
            let mut s = State {
                r: s0.r,
                v: s0.v + side * (2.0 * sign),
                prop: 0.0,
                aux: 0.0,
            };
            let mut t = t0;
            let tumbling = BodyConfig::coasting(f.mass / 2.0, DragCurve::constant(1.2), 0.5 * f.diameter * f.length);
            // A parafoil brings a half down at a few m/s.
            let canopy = BodyConfig::coasting(
                f.mass / 2.0,
                DragCurve::constant(1.2),
                0.5 * f.diameter * f.length + 250.0,
            );
            let mut chute = false;
            let mut cmd = Command::coast(Steering::Retrograde);
            let label = if f.recovered { "splashdown" } else { "impact" };
            for _ in 0..2_000_000 {
                let (_, _, alt, _, _, up) = local_frame(s.r);
                let cfg = if chute { &canopy } else { &tumbling };
                if alt <= 0.0 || t >= self.m.duration {
                    record(&self.env, &mut out.tracks[id], cfg, &cmd, t, &s);
                    out.event(t, id, label, format!("Fairing half {} {label}", i + 1), "");
                    out.end(id, t, if f.recovered { "Splashdown" } else { "Impact" });
                    break;
                }
                let v_rel = relative_velocity(s.r, s.v);
                if f.recovered && !chute && alt < 10_000.0 && v_rel.dot(up) < 0.0 && v_rel.length() < 250.0 {
                    chute = true;
                    cmd = Command::coast(Steering::Inertial(up));
                    out.event(
                        t,
                        id,
                        "parachute",
                        format!("Fairing half {} parafoil", i + 1),
                        format!("{:.1} km", alt / 1000.0),
                    );
                }
                let (h, interval) = if alt > 120_000.0 {
                    (1.0, SAMPLE_COAST)
                } else if chute {
                    (0.5, 5.0)
                } else {
                    (0.1, SAMPLE_FINE)
                };
                out.tracks[id].interval = interval;
                if chute {
                    cmd = Command::coast(Steering::Inertial(up));
                }
                record_if_due(&self.env, Some(&mut out.tracks[id]), cfg, &cmd, t, &s);
                s = rk4(&self.env, cfg, &cmd, t, &s, h);
                t += h;
            }
        }
    }

    fn fly_payloads(&self, out: &mut Output, upper: usize, releases: &[(f64, State)]) {
        let p = &self.m.payload;
        let n = p.count.max(1);
        let golden = 2.399_963_229_728_653;
        for (i, &(t0, s0)) in releases.iter().enumerate() {
            let r_hat = s0.r.normalize();
            let along = s0.v.normalize();
            let normal = r_hat.cross(along).normalize();
            // Released together, the satellites drift apart at a few cm/s to tenths of a m/s
            // and string out along the orbit over the following hours.
            let f = if n > 1 { i as f64 / (n - 1) as f64 - 0.5 } else { 0.0 };
            let k = i as f64 * golden;
            let dv = (along * f + r_hat * 0.15 * k.sin() + normal * 0.15 * k.cos()) * p.separation_speed;
            let name = if n > 1 {
                format!("{} {}", p.name, i + 1)
            } else {
                p.name.clone()
            };
            let id = out.add_body(
                name,
                BodyKind::Payload,
                Some(upper),
                t0,
                Track::new(self.site, SAMPLE_PAYLOAD),
                vec![Self::payload_part(p)],
            );
            let cfg = BodyConfig::coasting(p.mass, DragCurve::constant(p.drag_cd), p.drag_area);
            let t = t0;
            let s = State {
                r: s0.r,
                v: s0.v + dv,
                prop: 0.0,
                aux: 0.0,
            };
            record(
                &self.env,
                &mut out.tracks[id],
                &cfg,
                &Command::coast(Steering::InertialPrograde),
                t,
                &s,
            );
            let mut leg = Leg { id, cfg, t, s };
            let end = self.coast_to_end(out, &mut leg, self.m.duration, true);
            out.end(id, leg.t, end);
        }
    }
}

/// What to call a published event the flight never reached; reached ones take their own label,
/// which for burns carries the burn's name.
fn missing_label(kind: &str) -> String {
    match kind {
        "mach1" => "Mach 1",
        "maxq" => "Max-Q",
        "sideBoosterSep" => "Strap-on separation",
        "meco" => "Main engine cutoff",
        "stageSep" => "Stage separation",
        "ses1" => "Second-stage ignition",
        "fairingSep" => "Fairing separation",
        "seco1" => "Second-stage cutoff",
        "stageCutoff" => "Stage cutoff",
        "stageIgnition" => "Stage ignition",
        "jettison" => "Jettison",
        "burn" => "Upper-stage burn",
        "burnEnd" => "Upper-stage cutoff",
        "boostback" => "Boostback burn",
        "boostbackEnd" => "Boostback shutdown",
        "entryBurn" => "Entry burn",
        "entryBurnEnd" => "Entry burn shutdown",
        "landingBurn" | "landingHandover" => "Landing burn",
        "landingFlip" => "Landing flip",
        "entry" => "Entry",
        "transonic" => "Transonic",
        "subsonic" => "Subsonic",
        "landing" => "Landing",
        other => other,
    }
    .into()
}

/// Seconds between ephemeris samples: the Moon moves 0.09° in that time, which linear
/// interpolation follows to a tenth of a kilometre.
const EPHEMERIS_STEP: f64 = 600.0;

/// The Sun's direction and the Moon's position over a flight (see `RunInfo::ephemeris`).
fn ephemeris(epoch: Epoch, duration: f64) -> Vec<[f64; 7]> {
    (0..=(duration / EPHEMERIS_STEP).ceil() as usize + 1)
        .map(|i| {
            let t = i as f64 * EPHEMERIS_STEP;
            let at = epoch.plus(t);
            let (s, m) = (at.sun_direction(), crate::ephemeris::moon_position(at));
            [t, s.x, s.y, s.z, m.x, m.y, m.z]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::mission::TargetOrbit;

    fn run(id: &str) -> SimResult {
        let m = catalog::mission(id).expect("preset exists");
        simulate(&m).expect("simulates")
    }

    /// A cloud that's all there, stays over the range, and is white with the deluge's spray and
    /// steam at liftoff: some lump low down that light gets less than two-thirds through.
    fn leaves_a_ground_cloud(m: &MissionSpec, r: &SimResult) {
        let c = &r.info.cloud;
        let n = cloud::CLOUD_FIELDS.len();
        assert!(c.lumps > 0, "{} has a cloud", m.id);
        assert_eq!(r.cloud.len(), c.lumps * c.times.len() * n, "{}", m.id);
        assert!(r.cloud.iter().all(|v| v.is_finite()), "{} cloud is finite", m.id);
        let mut white = false;
        for (k, &t) in c.times.iter().enumerate() {
            for l in r.cloud[k * c.lumps * n..(k + 1) * c.lumps * n].chunks(n) {
                if l[6] <= 0.0 {
                    continue;
                }
                assert!(l[2].max(l[5]) < 30_000.0, "{} lump at {} m", m.id, l[2]);
                assert!(l[0].hypot(l[1]) < 100_000.0, "{} lump {} m out", m.id, l[0].hypot(l[1]));
                // Optical depth through the lump: its extinction cross-section over its silhouette.
                let depth = (l[7] + l[8]) / (std::f32::consts::PI * l[6] * l[6]);
                white |= t < 30.0 && depth > 0.5 && l[2] < 1_000.0;
            }
        }
        assert!(white, "{} is white at liftoff", m.id);
    }

    #[test]
    fn every_preset_reaches_its_orbit_and_recovers_what_it_should() {
        for m in catalog::missions() {
            let r = simulate(&m).expect("simulates");
            leaves_a_ground_cloud(&m, &r);
            let s = &r.summary;
            let ins = s.insertion.as_ref().expect("reaches orbit");
            let o = &m.orbit;
            assert!(
                (ins.perigee_km - o.perigee_km).abs() < 2.0,
                "{} perigee {}",
                m.id,
                ins.perigee_km
            );
            assert!(
                (ins.apogee_km - o.apogee_km).abs() < 2.0,
                "{} apogee {}",
                m.id,
                ins.apogee_km
            );
            assert!(
                (ins.inclination - o.inclination_deg).abs() < 0.05,
                "{} inclination {}",
                m.id,
                ins.inclination
            );
            assert_eq!(
                s.side_landings.len(),
                m.side_recovery.len(),
                "{} side boosters back",
                m.id
            );
            for l in &s.side_landings {
                assert!(l.success && l.miss_m < 10.0, "{} side booster {l:?}", m.id);
            }
            if m.recovery.is_none() {
                assert!(s.landing.is_none(), "{} expends its booster", m.id);
                assert_eq!(s.outcome, "success", "{} warnings {:?}", m.id, s.warnings);
                continue;
            }
            let landing = s.landing.as_ref().expect("recovers the booster");
            assert!(landing.success, "{} landing {landing:?}", m.id);
            if let Some(BoosterRecovery {
                target: LandingTarget::DroneShip {
                    downrange_km: Some(km), ..
                },
                ..
            }) = &m.recovery
            {
                assert!((landing.downrange_km - km).abs() < 1.0, "{} landed {landing:?}", m.id);
            }
            if let Some(BoosterRecovery {
                target: LandingTarget::LandingZone { .. },
                ..
            }) = &m.recovery
            {
                assert!(landing.miss_m < 10.0, "{} landed {landing:?}", m.id);
            }
            assert_eq!(s.outcome, "success", "{} warnings {:?}", m.id, s.warnings);
        }
    }

    /// SpaceX's timelines for the four Starlink presets. Ascent events are set by the vehicle and
    /// hold to a few seconds; the booster's descent also depends on each flight's trajectory and
    /// drone-ship position.
    #[test]
    fn starlink_presets_follow_the_published_timelines() {
        for id in ["starlink-10-50", "starlink-6-100", "starlink-17-52", "starlink-15-18"] {
            let r = run(id);
            check(
                id,
                &r,
                &[
                    ("meco", 0, 3.0),
                    ("stageSep", 0, 3.0),
                    ("ses1", 0, 3.0),
                    ("fairingSep", 0, 6.0),
                    ("entryBurn", 0, 20.0),
                    ("landingBurn", 0, 15.0),
                    ("landing", 0, 15.0),
                    ("seco1", 0, 5.0),
                ],
            );
        }
    }

    /// ULA's plan for the Atlas V Amazon Leo flights, on Amazon Leo 7. Max-Q is a broad plateau
    /// on Atlas V: in the day's air dynamic pressure stays within 3.5% of its peak from 51.5 to
    /// 63.5 s after liftoff, T+52.5 to T+64.5 on ULA's clock, and peaks at 57.5 s. Mach 1 comes
    /// 10 s late (see the vehicle), and the climb to max-Q with it.
    #[test]
    fn atlas_v_follows_the_published_amazon_leo_timeline() {
        let r = run("amazon-leo-la-07");
        check(
            "amazon-leo-la-07",
            &r,
            &[
                ("sideBoosterSep", 0, 1.0),
                ("fairingSep", 0, 4.0),
                ("meco", 0, 4.0),
                ("stageSep", 0, 4.0),
                ("ses1", 0, 4.0),
                ("seco1", 0, 5.0),
                ("burnEnd", 0, 1.0),
            ],
        );
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (tf, q) = (field("t"), field("q"));
        let at_ula = r.tracks[0]
            .chunks(FIELDS.len())
            .min_by(|a, b| (a[tf] - 51.8).abs().total_cmp(&(b[tf] - 51.8).abs()))
            .expect("track")[q];
        let peak = r.summary.max_q.as_ref().expect("max-Q").value;
        assert!(at_ula >= 0.965 * peak, "{at_ula:.0} Pa at ULA's max-Q, peak {peak:.0}");
    }

    #[test]
    fn strap_ons_report_their_thrust_level() {
        // Vulcan's GEM 63XLs, for the plumes: near rated thrust off the pad, nothing once dropped,
        // and the core's throttle and engines alongside.
        let r = run("amazon-leo-lv-01");
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let at = |t: f64, name: &str| {
            r.tracks[0]
                .chunks(FIELDS.len())
                .min_by(|a, b| (a[field("t")] - t).abs().total_cmp(&(b[field("t")] - t).abs()))
                .expect("track")[field(name)]
        };
        let lift = at(5.0, "strapOn");
        assert!((0.8..=1.1).contains(&lift), "{lift}");
        assert_eq!(at(150.0, "strapOn"), 0.0);
        assert_eq!(at(5.0, "engines"), 2.0);
        assert!(at(5.0, "throttle") > 0.9);
    }

    #[test]
    fn amazon_leo_satellites_leave_one_by_one() {
        let r = run("amazon-leo-la-07");
        let starts: Vec<f64> = r
            .bodies
            .iter()
            .filter(|b| b.kind == BodyKind::Payload)
            .map(|b| b.start)
            .collect();
        assert_eq!(starts.len(), 29);
        // Evenly over the published window, T+21:10 to T+37:41 on ULA's clock, which reads T+1.0
        // at liftoff.
        for (i, t) in starts.iter().enumerate() {
            let want = 1_269.0 + (2_261.0 - 1_270.0) * i as f64 / 28.0;
            assert!((t - want).abs() < 1e-6, "satellite {i} at T+{t:.1}");
        }
        // Starlink's stack goes at once.
        let starlink = run("starlink-10-50");
        let mut payloads = starlink.bodies.iter().filter(|b| b.kind == BodyKind::Payload);
        let first = payloads.next().expect("satellites").start;
        assert!(payloads.all(|b| b.start == first));
    }

    /// Every event of `kind`, in order.
    fn times(r: &SimResult, kind: &str) -> Vec<f64> {
        r.events.iter().filter(|e| e.kind == kind).map(|e| e.t).collect()
    }

    /// Each (kind, nth, tolerance) against the mission's published time for it.
    fn check(id: &str, r: &SimResult, tolerances: &[(&str, usize, f64)]) {
        let published = &r
            .summary
            .published
            .as_ref()
            .unwrap_or_else(|| panic!("{id}: no published timeline"))
            .events;
        for &(kind, nth, tol) in tolerances {
            let e = published
                .iter()
                .find(|e| e.kind == kind && e.nth == nth)
                .unwrap_or_else(|| panic!("{id}: nothing published for {kind} {nth}"));
            let off = e.difference.unwrap_or_else(|| panic!("{id}: no {kind} event {nth}"));
            assert!(
                off.abs() <= tol,
                "{id}: {kind} {off:+.1} s from the published T+{}",
                e.published
            );
        }
    }

    /// SpaceX's timelines for its two Amazon Leo flights, both on B1091. The booster flew 26 s
    /// entry burns, as all of 2025's Falcon 9s did against 2026's 21-22 s that the recovery here
    /// is set by, and 30 s landing burns, against 24-25 s on that year's Starlink flights. The
    /// fairing went 5 s apart on the two with the same payload. SES-2 takes 2.2 s at full thrust
    /// against 3 s from ignition to cutoff in the timelines. KF-03's dynamic pressure is flat on
    /// top, within 2% of its peak from T+72 to T+77 in that evening's air, so the winds pick which
    /// second is highest: T+75.5.
    #[test]
    fn falcon_9_follows_the_published_amazon_leo_timelines() {
        for id in ["amazon-leo-kf-02", "amazon-leo-kf-03"] {
            let r = run(id);
            check(
                id,
                &r,
                &[
                    ("maxq", 0, 4.0),
                    ("meco", 0, 1.5),
                    ("stageSep", 0, 1.5),
                    ("ses1", 0, 2.0),
                    ("fairingSep", 0, 8.0),
                    ("entryBurn", 0, 6.0),
                    ("entryBurnEnd", 0, 11.0),
                    ("landingBurn", 0, 12.5),
                    ("landing", 0, 5.0),
                    ("seco1", 0, 1.5),
                    ("burnEnd", 0, 2.0),
                ],
            );
            let sats = r.bodies.iter().filter(|b| b.kind == BodyKind::Payload).count();
            assert_eq!(sats, 24, "{id}");
            // McDowell's catalog has the stage in 456 × 465 km and 460 × 468 km after SES-2.
            let el = r.summary.deploy.as_ref().expect("deploys");
            let (perigee, apogee) = if id.ends_with("02") {
                (456.0, 465.0)
            } else {
                (460.0, 468.0)
            };
            assert!((el.perigee_km - perigee).abs() < 6.0, "{id}: deployed {el:?}");
            assert!((el.apogee_km - apogee).abs() < 3.0, "{id}: deployed {el:?}");
            assert!((el.inclination - 51.88).abs() < 0.05, "{id}: deployed {el:?}");
        }
    }

    /// The orbit a burn left the stage in, from its cutoff event: perigee and apogee, km.
    fn burn_orbit(r: &SimResult, nth: usize) -> (f64, f64) {
        let detail = &r
            .events
            .iter()
            .filter(|e| e.kind == "burnEnd")
            .nth(nth)
            .expect("burn cutoff")
            .detail;
        let mut heights = detail.split([' ', ',']).filter_map(|w| w.parse::<f64>().ok());
        (heights.next().expect("perigee"), heights.next().expect("apogee"))
    }

    /// SpaceX's SXM-11 timeline and McDowell's catalog: the stage in 244 × 24,639 km at 26.88°
    /// after SES-2, which ends throttled back to 5 g (see the vehicle). The booster flies a
    /// different profile from the Starlink and Kuiper ones it's fitted to, cutting off 2 s later
    /// with a 27 s entry burn against 22 s here, and comes down about 11 s later than it does here.
    /// EchoStar XXV's timeline doesn't hold together this way (SECO-1 earlier but SES-2 longer,
    /// with less to lift to a lower apogee) and Spaceflight Now has its deployment two minutes
    /// before the timeline's, so only its orbit and the stage's re-entry, about T+7:08 in the
    /// catalog, are checked.
    #[test]
    fn falcon_9_follows_the_published_geostationary_transfer_flights() {
        let r = run("sxm-11");
        check(
            "sxm-11",
            &r,
            &[
                ("maxq", 0, 5.0),
                ("meco", 0, 2.5),
                ("stageSep", 0, 3.5),
                ("ses1", 0, 4.5),
                ("fairingSep", 0, 6.5),
                ("entryBurn", 0, 4.0),
                ("entryBurnEnd", 0, 9.0),
                ("landingBurn", 0, 9.0),
                ("landing", 0, 11.5),
                ("seco1", 0, 2.0),
                ("burnEnd", 0, 1.5),
            ],
        );
        let (perigee, apogee) = burn_orbit(&r, 0);
        assert!((perigee - 244.0).abs() < 4.0, "sxm-11 perigee {perigee}");
        assert!((apogee - 24_639.0).abs() < 25.0, "sxm-11 apogee {apogee}");
        let el = r.summary.deploy.as_ref().expect("deploys SXM-11");
        assert!((el.inclination - 26.88).abs() < 0.02, "sxm-11 {el:?}");

        let r = run("echostar-xxv");
        let (perigee, apogee) = burn_orbit(&r, 0);
        assert!((perigee - 264.0).abs() < 12.0, "echostar-xxv perigee {perigee}");
        assert!((apogee - 22_015.0).abs() < 25.0, "echostar-xxv apogee {apogee}");
        let down = r
            .events
            .iter()
            .find(|e| e.kind == "reentry" && e.body == 0)
            .expect("the stage comes down")
            .t;
        assert!(
            (down - 25_680.0).abs() < 1_800.0,
            "echostar-xxv stage down at T+{down:.0}"
        );
    }

    /// SpaceX's NG-24 timeline, the booster back on LZ-40, and McDowell's catalog: Cygnus in
    /// 242 × 251 km at 51.66° and the stage down about T+1:12:39. SECO-1 comes 9 s before the
    /// timeline's T+8:33: it would take some 2.7 t more on the stack than NG-23's published
    /// launch mass suggests Cygnus XL weighs. The landing burn lights 7 s early, faster at 5 km
    /// (370 m/s) than the 300-320 m/s webcast telemetry of earlier returns shows, and the booster
    /// is down 5 s early.
    #[test]
    fn falcon_9_follows_the_published_return_to_launch_site_flight() {
        let r = run("cygnus-ng-24");
        check(
            "cygnus-ng-24",
            &r,
            &[
                ("maxq", 0, 3.5),
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.5),
                ("boostback", 0, 1.0),
                ("fairingSep", 0, 5.5),
                ("boostbackEnd", 0, 1.5),
                ("entryBurn", 0, 1.5),
                ("entryBurnEnd", 0, 1.5),
                ("landingBurn", 0, 8.0),
                ("landing", 0, 5.5),
                ("seco1", 0, 10.0),
            ],
        );
        let landing = r.summary.landing.as_ref().expect("recovers the booster");
        assert!(landing.success && landing.miss_m < 10.0, "{landing:?}");
        let el = r.summary.deploy.as_ref().expect("deploys Cygnus");
        assert!((el.perigee_km - 242.0).abs() < 1.0, "{el:?}");
        assert!((el.apogee_km - 251.0).abs() < 1.0, "{el:?}");
        assert!((el.inclination - 51.66).abs() < 0.02, "{el:?}");
        let down = stage_down(&r);
        assert!((down - 4_359.0).abs() < 60.0, "stage down at T+{down:.0}");
    }

    /// Payload release and burns set by the clock happen when the mission says, and every
    /// published event has a simulated one to compare with.
    #[test]
    fn scheduled_events_happen_on_time_and_published_ones_happen_at_all() {
        for m in catalog::missions() {
            let r = simulate(&m).expect("simulates");
            if let Some(t) = m.deploy_time {
                let got = times(&r, "deploy")[0];
                assert!((got - t).abs() < 0.5, "{}: deploys at T+{got:.1}, not T+{t}", m.id);
            }
            let burns = times(&r, "burn");
            if let Some(t) = m.orbit.apogee_at {
                if let Some(i) = m.burns.iter().position(|b| matches!(b.trigger, BurnTrigger::Apogee)) {
                    let got = burns[i];
                    // Cutoff can't be steered finely enough to put apogee closer: a second off is
                    // a ten-thousandth of a degree of flight-path angle.
                    assert!((got - t).abs() < 2.0, "{}: apogee at T+{got:.1}, not T+{t}", m.id);
                } else {
                    // A long burn set by the clock to straddle apogee, as Electron's kick stage
                    // flies them.
                    let ends = times(&r, "burnEnd");
                    assert!(
                        burns.iter().zip(&ends).any(|(&a, &b)| a < t && t < b),
                        "{}: no burn at or around apogee",
                        m.id
                    );
                }
            }
            for (i, plan) in m.burns.iter().chain(&m.disposal).enumerate() {
                if let BurnTrigger::At { t } = plan.trigger {
                    let got = burns.get(i).unwrap_or_else(|| panic!("{}: no {}", m.id, plan.name));
                    assert!(
                        (got - t).abs() < 0.5,
                        "{}: {} at T+{got:.1}, not T+{t}",
                        m.id,
                        plan.name
                    );
                }
            }
            for e in r.summary.published.iter().flat_map(|p| &p.events) {
                assert!(e.simulated.is_some(), "{}: no {} event {}", m.id, e.kind, e.nth);
            }
        }
    }

    /// Where the second stage re-enters, T+ s.
    fn stage_down(r: &SimResult) -> f64 {
        r.events
            .iter()
            .find(|e| e.kind == "reentry" && e.body == 0)
            .expect("the stage comes down")
            .t
    }

    /// SpaceX's Crew-12 timeline, flown to Demo-1's loads: the engines throttle back through
    /// max-Q (so the published T+1:12 falls inside a plateau rather than at a peak), cut off at
    /// 4 g, and the second stage holds 3.6 g. SECO-1 comes 2 s early, as it does on most of the
    /// Falcon 9 flights here with the second stage's published figures.
    #[test]
    fn falcon_9_flies_crew_12_as_published() {
        let r = run("crew-12");
        check(
            "crew-12",
            &r,
            &[
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.0),
                ("boostback", 0, 1.0),
                ("boostbackEnd", 0, 1.0),
                ("entryBurn", 0, 1.0),
                ("entryBurnEnd", 0, 1.5),
                ("landingBurn", 0, 7.5),
                ("landing", 0, 5.0),
                ("seco1", 0, 2.5),
            ],
        );
        // Demo-1 held 20.3-20.7 kPa from T+48 to T+78.
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (tf, qf) = (field("t"), field("q"));
        for x in r.tracks[0].chunks(FIELDS.len()) {
            if (48.0..=78.0).contains(&x[tf]) {
                assert!((x[qf] - 20_500.0).abs() < 400.0, "q {:.0} Pa at T+{:.0}", x[qf], x[tf]);
            }
        }
        let max_g = r.summary.max_accel_g.as_ref().expect("max acceleration").value;
        assert!(max_g < 4.01, "{max_g:.2} g");
        let landing = r.summary.landing.as_ref().expect("recovers the booster");
        assert!(landing.success && landing.miss_m < 10.0, "{landing:?}");
        let el = r.summary.deploy.as_ref().expect("deploys Dragon");
        assert!((el.perigee_km - 208.0).abs() < 1.0, "{el:?}");
        assert!((el.apogee_km - 241.0).abs() < 1.0, "{el:?}");
        assert!((el.inclination - 51.63).abs() < 0.02, "{el:?}");
        let down = stage_down(&r);
        assert!((down - 4_445.0).abs() < 60.0, "stage down at T+{down:.0}");
    }

    /// Dynamic pressure at `t` as a share of its peak, along the launch vehicle's track.
    fn share_of_max_q(r: &SimResult, t: f64) -> f64 {
        let (tf, q) = (
            FIELDS.iter().position(|f| *f == "t").expect("t"),
            FIELDS.iter().position(|f| *f == "q").expect("q"),
        );
        let rows: Vec<&[f64]> = r.tracks[0].chunks(FIELDS.len()).collect();
        let at = rows
            .iter()
            .min_by(|a, b| (a[tf] - t).abs().total_cmp(&(b[tf] - t).abs()))
            .expect("track")[q];
        at / r.summary.max_q.as_ref().expect("max-Q").value
    }

    /// Both side boosters on their pads, as both flights' were.
    fn lands_both_side_boosters(id: &str, r: &SimResult) {
        let pads: Vec<&str> = r.summary.side_landings.iter().map(|l| l.target.as_str()).collect();
        assert_eq!(pads, ["LZ-2", "LZ-40"], "{id}");
        for l in &r.summary.side_landings {
            assert!(l.success && l.miss_m < 10.0, "{id}: {l:?}");
            assert!(!l.ship, "{id}: {l:?}");
        }
    }

    /// SpaceX's timeline for Roman, McDowell's catalog and GSFC's post-launch trajectory in JPL
    /// Horizons. Dynamic pressure peaks as the side boosters throttle back at T+38 and holds within
    /// 7% of that until T+80, so SpaceX's T+1:08 is only checked to fall on that plateau (the
    /// 2018 demo flight's telemetry put its max-Q at T+76, 10 s after the plan). SECO-1 comes 8 s
    /// before the timeline's T+8:28: the stage reaches the parking orbit with that much less to do
    /// than on the day. McDowell has the centre core in the Atlantic about 9 minutes after launch
    /// near 33° N, 65° W, where guidance aims it. Horizons gives the departure as C3
    /// -0.663 km²/s² at 33.64°, the line of apsides pointing to RA 345.0°, Dec -17.5°.
    #[test]
    fn falcon_heavy_flies_roman_as_published() {
        let r = run("roman");
        check(
            "roman",
            &r,
            &[
                ("beco", 0, 2.5),
                ("sideBoosterSep", 0, 2.0),
                ("boostback", 0, 2.0),
                ("boostback", 1, 2.0),
                ("boostbackEnd", 0, 1.5),
                ("boostbackEnd", 1, 1.5),
                ("meco", 0, 2.0),
                ("stageSep", 0, 2.0),
                ("ses1", 0, 1.0),
                ("fairingSep", 0, 1.0),
                ("entryBurn", 0, 5.5),
                ("entryBurn", 1, 5.5),
                ("entryBurnEnd", 0, 4.5),
                ("landingBurn", 0, 5.0),
                ("landing", 0, 1.5),
                ("landing", 1, 1.5),
                ("seco1", 0, 9.0),
                ("burn", 0, 0.5),
                ("burnEnd", 0, 1.0),
            ],
        );
        let at_max_q = share_of_max_q(&r, 68.0);
        assert!(at_max_q > 0.9, "T+68 at {at_max_q:.3} of max-Q");
        lands_both_side_boosters("roman", &r);

        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (tf, lat, lon) = (field("t"), field("lat"), field("lon"));
        let (core, _) = r
            .bodies
            .iter()
            .enumerate()
            .find(|(_, b)| b.kind == BodyKind::Booster)
            .expect("centre core");
        let end = &r.tracks[core][r.tracks[core].len() - FIELDS.len()..];
        let off_km = surface_distance(
            Geodetic::from_degrees(end[lat], end[lon], 0.0),
            Geodetic::from_degrees(33.0, -65.0, 0.0),
        ) / 1e3;
        assert!(off_km < 50.0, "centre core down {off_km:.0} km away");
        assert!(
            (500.0..620.0).contains(&end[tf]),
            "centre core down at T+{:.0}",
            end[tf]
        );

        let c3 = r.summary.deploy_c3.expect("departure energy");
        assert!((c3 + 0.663).abs() < 0.005, "C3 {c3}");
        let el = r.summary.deploy.as_ref().expect("deploys Roman");
        assert!((el.inclination - 33.64).abs() < 0.1, "{el:?}");
        let (o, w, i) = (
            el.raan.to_radians(),
            el.arg_perigee.to_radians(),
            el.inclination.to_radians(),
        );
        // Toward apogee: opposite the perigee.
        let apo = -DVec3::new(
            o.cos() * w.cos() - o.sin() * w.sin() * i.cos(),
            o.sin() * w.cos() + o.cos() * w.sin() * i.cos(),
            w.sin() * i.sin(),
        );
        let ra = apo.y.atan2(apo.x).to_degrees().rem_euclid(360.0);
        let dec = apo.z.asin().to_degrees();
        assert!(
            (ra - 345.0).abs() < 3.0 && (dec + 17.5).abs() < 1.0,
            "apoapsis toward {ra:.1}°, {dec:.1}°"
        );
    }

    /// A stage set free starts where it sat on the stack: the upper stage's track holds the
    /// stack's base up to separation and its own base, the first stage's length higher, from that
    /// instant; the booster's starts at the stack's base.
    #[test]
    fn a_separated_stage_starts_where_it_sat_on_the_stack() {
        let m = catalog::mission("starlink-10-50").expect("preset");
        let r = simulate(&m).expect("simulates");
        let t_sep = times(&r, "stageSep")[0];
        let rows = |track: &[f64]| -> Vec<(f64, DVec3)> {
            track
                .chunks(FIELDS.len())
                .map(|row| (row[0], DVec3::new(row[1], row[2], row[3])))
                .collect()
        };
        let upper = rows(&r.tracks[0]);
        let at_sep: Vec<DVec3> = upper.iter().filter(|(t, _)| *t == t_sep).map(|&(_, p)| p).collect();
        assert_eq!(at_sep.len(), 2, "the stack and then the upper stage, both at T+{t_sep}");
        let rise = at_sep[1].distance(at_sep[0]);
        assert!((rise - m.vehicle.stages[0].length).abs() < 1e-6, "{rise} m");
        let booster = r
            .bodies
            .iter()
            .position(|b| b.kind == BodyKind::Booster)
            .expect("booster");
        let (t0, base) = rows(&r.tracks[booster])[0];
        assert_eq!(t0, t_sep);
        assert!(base.distance(at_sep[0]) < 1e-6);
    }

    /// Falcon 9 with its second stage split in two: the middle one drops some of its weight half
    /// a minute in, burns out, drops away by its own staging's delays and falls back, and the
    /// third makes the orbit, carrying on with the same steering law. The stack's track jumps up
    /// the stack at each separation.
    #[test]
    fn a_spent_middle_stage_drops_away_and_the_next_one_makes_orbit() {
        use crate::vehicle::{Jettison, StageSpec, Staging};
        let mut m = catalog::mission("starlink-10-50").expect("preset");
        let s2 = m.vehicle.stages[1].clone();
        let middle = StageSpec {
            name: "Middle stage".into(),
            dry_mass: 2_500.0,
            propellant: 60_000.0,
            length: 8.0,
            jettisons: vec![Jettison {
                name: "Ballast".into(),
                mass: 300.0,
                after_ignition: 30.0,
            }],
            ..s2.clone()
        };
        let staging = Staging {
            separation_delay: 2.0,
            ignition_delay: 4.0,
            separation_dv: 1.0,
        };
        let top = StageSpec {
            name: "Top stage".into(),
            dry_mass: 2_000.0,
            propellant: 47_500.0,
            length: 6.0,
            staging: Some(staging),
            ..s2
        };
        m.vehicle.stages = vec![m.vehicle.stages[0].clone(), middle, top];
        let r = simulate(&m).expect("simulates");
        assert_eq!(r.summary.outcome, "success", "{:?}", r.summary.warnings);

        let staging_kinds = ["meco", "stageSep", "ses1", "stageCutoff", "stageIgnition", "seco1"];
        let kinds: Vec<&str> = r
            .events
            .iter()
            .filter(|e| e.body == 0 && staging_kinds.contains(&e.kind.as_str()))
            .map(|e| e.kind.as_str())
            .collect();
        assert_eq!(
            kinds,
            [
                "meco",
                "stageSep",
                "ses1",
                "stageCutoff",
                "stageSep",
                "stageIgnition",
                "seco1"
            ]
        );
        let dropped = times(&r, "jettison");
        assert_eq!(dropped.len(), 1);
        assert!((dropped[0] - times(&r, "ses1")[0] - 30.0).abs() < 0.11, "{dropped:?}");
        let cutoff = times(&r, "stageCutoff")[0];
        let sep = times(&r, "stageSep")[1];
        assert!((sep - cutoff - staging.separation_delay).abs() < 1e-6);
        assert!((times(&r, "stageIgnition")[0] - sep - staging.ignition_delay).abs() < 1e-6);

        let at_sep: Vec<DVec3> = r.tracks[0]
            .chunks(FIELDS.len())
            .filter(|row| row[0] == sep)
            .map(|row| DVec3::new(row[1], row[2], row[3]))
            .collect();
        assert_eq!(at_sep.len(), 2, "the middle and top stages, then the top alone");
        assert!((at_sep[1].distance(at_sep[0]) - 8.0).abs() < 1e-6);

        let spent = r
            .bodies
            .iter()
            .position(|b| b.kind == BodyKind::Stage)
            .expect("the middle stage on its own");
        assert_eq!(r.bodies[spent].name, "Middle stage");
        assert_eq!(r.bodies[spent].start, sep);
        let mass = r.tracks[spent][field("mass")];
        assert!(
            (mass - 2_200.0).abs() < 1.0,
            "spent, without what it dropped: {mass} kg"
        );
        assert!(r.bodies[spent].end < m.duration, "it comes back down");
    }

    /// SpaceX's timeline for Starship's fifteenth flight. Super Heavy, cut off at T+2:19 with what
    /// its boostback and landing burn need, comes down at the divert point on time, its boostback
    /// 11 s shorter than flown at the engines' lowest throttle; the ship's cutoff and burns in
    /// orbit hold to seconds, and it comes home to the tower's arms. Its entry runs 70-90 s
    /// behind: nothing about its aerodynamics is published, and SpaceX doesn't say what height
    /// its entry event marks (here 400,000 ft, which it passes 313 s early).
    #[test]
    fn starship_flies_flight_15_as_published() {
        let id = "starship-flight-15";
        let r = run(id);
        check(
            id,
            &r,
            &[
                ("meco", 0, 1.5),
                ("stageSep", 0, 1.5),
                ("ses1", 0, 1.5),
                ("boostback", 0, 1.5),
                ("boostbackEnd", 0, 12.5),
                ("landingBurn", 0, 5.0),
                ("landing", 0, 3.0),
                ("seco1", 0, 2.0),
                ("burn", 0, 3.0),
                ("burnEnd", 0, 4.0),
                ("burn", 1, 0.5),
                ("burnEnd", 1, 1.0),
                ("transonic", 0, 100.0),
                ("subsonic", 0, 85.0),
                ("landing", 1, 80.0),
            ],
        );
        // The landing burn's steps from its start, as SpaceX gives them: upright at 2 s, two
        // engines at 5 s, one at 11 s, caught at 12 s.
        let lit = times(&r, "landingBurn")[1];
        let after = |kind: &str, nth: usize| times(&r, kind)[nth] - lit;
        for (kind, nth, published, tol) in [
            ("landingFlip", 0, 2.0, 1.0),
            ("landingHandover", 2, 5.0, 1.5),
            ("landingHandover", 3, 11.0, 1.5),
            ("landing", 1, 12.0, 1.0),
        ] {
            let got = after(kind, nth);
            assert!((got - published).abs() <= tol, "{kind} {nth} {got:.1} s into the burn");
        }

        let s = &r.summary;
        let ship = s.upper_landing.as_ref().expect("the ship comes home");
        assert!(ship.success && ship.caught && ship.miss_m < 5.0, "{ship:?}");
        assert!(ship.vertical_speed < 3.0 && ship.horizontal_speed < 2.5, "{ship:?}");
        let booster = s.landing.as_ref().expect("Super Heavy comes down");
        assert!(
            booster.success && !booster.caught && booster.target == "Offshore divert",
            "{booster:?}"
        );
        // The catch comes the next day, through that evening's air.
        let air = s.landing_weather.as_ref().expect("the landing's sounding");
        assert_eq!(air.released, "2026-11-14T23:01Z");

        // A landing sounding from before the launch's is no later air.
        let mut m = catalog::mission("starship-flight-15").expect("mission");
        m.landing_weather = m.weather.clone();
        assert!(simulate(&m).is_err(), "landing sounding released with the launch's");
        let orbit = s.deploy.as_ref().expect("deploys");
        assert!(
            (orbit.perigee_km - 276.0).abs() < 4.0 && (orbit.apogee_km - 278.0).abs() < 4.0,
            "{orbit:?}"
        );

        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let at = |body: usize, t: f64, name: &str| {
            let track = &r.tracks[body];
            let rows = track.len() / FIELDS.len();
            let row = (0..rows)
                .min_by(|&a, &b| {
                    (track[a * FIELDS.len()] - t)
                        .abs()
                        .total_cmp(&(track[b * FIELDS.len()] - t).abs())
                })
                .expect("samples");
            track[row * FIELDS.len() + field(name)]
        };
        // Hot staging: the booster's inner five burn on through separation.
        let (booster_id, _) = r
            .bodies
            .iter()
            .enumerate()
            .find(|(_, b)| b.kind == BodyKind::Booster)
            .expect("Super Heavy");
        assert_eq!(at(booster_id, times(&r, "meco")[0] + 1.0, "engines"), 5.0);
        // The Raptor Vacuums burn to orbit and nowhere else; the burns in orbit and the landing
        // are on the sea-level engines.
        assert_eq!(at(0, 300.0, "vacuumEngines"), 3.0);
        assert_eq!(at(0, 300.0, "engines"), 3.0);
        let insertion = times(&r, "burn")[0] + 5.0;
        assert_eq!(at(0, insertion, "vacuumEngines"), 0.0);
        assert_eq!(at(0, insertion, "engines"), 1.0);
        assert_eq!(at(0, lit + 1.0, "vacuumEngines"), 0.0);
        assert_eq!(at(0, lit + 1.0, "engines"), 3.0);
    }

    /// SpaceX's timeline for ViaSat-3 F3 and the orbit McDowell catalogues for the satellite.
    /// Lighter than Roman, the stack holds dynamic pressure within 13% of its T+38 peak until T+85
    /// (see Roman's). SES-2 and SES-3 come out 7 s shorter than the timeline's 88 s and 43 s: the
    /// stage carried a mission extension kit for its four-hour coast, and SpaceX doesn't say what
    /// it weighs.
    #[test]
    fn falcon_heavy_flies_viasat_3_f3_as_published() {
        let r = run("viasat-3-f3");
        check(
            "viasat-3-f3",
            &r,
            &[
                ("beco", 0, 1.0),
                ("sideBoosterSep", 0, 1.5),
                ("boostback", 0, 1.5),
                ("boostbackEnd", 0, 1.5),
                ("boostbackEnd", 1, 1.5),
                ("meco", 0, 2.0),
                ("stageSep", 0, 3.0),
                ("ses1", 0, 3.0),
                ("fairingSep", 0, 3.5),
                ("entryBurn", 0, 3.0),
                ("entryBurnEnd", 0, 2.0),
                ("landingBurn", 0, 3.0),
                ("landing", 0, 1.5),
                ("landing", 1, 1.5),
                ("seco1", 0, 5.0),
                ("burn", 0, 0.5),
                ("burnEnd", 0, 8.0),
                ("burn", 1, 0.5),
                ("burnEnd", 1, 7.5),
            ],
        );
        let at_max_q = share_of_max_q(&r, 69.0);
        assert!(at_max_q > 0.85, "T+69 at {at_max_q:.3} of max-Q");
        lands_both_side_boosters("viasat-3-f3", &r);
        let el = r.summary.deploy.as_ref().expect("deploys ViaSat-3");
        assert!((el.perigee_km - 22_983.0).abs() < 2.0, "{el:?}");
        assert!((el.apogee_km - 33_152.0).abs() < 2.0, "{el:?}");
        assert!((el.inclination - 2.7).abs() < 0.02, "{el:?}");
    }

    /// SpaceX's CRS-34 timeline, on Falcon 9's usual profile. Its landing burn is given as 10 s,
    /// where Crew-12's and NG-24's took 25-27 s: one engine at full thrust needs some 14 s to stop
    /// a booster falling at the 300 m/s webcast telemetry shows when it lights, so that time is
    /// left out. Second-stage cutoff comes late by about as much as NG-24's comes early.
    #[test]
    fn falcon_9_flies_crs_34_as_published() {
        let r = run("crs-34");
        check(
            "crs-34",
            &r,
            &[
                ("maxq", 0, 2.5),
                ("meco", 0, 2.5),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.5),
                ("boostback", 0, 1.0),
                ("entryBurn", 0, 3.5),
                ("entryBurnEnd", 0, 2.0),
                ("landing", 0, 1.5),
                ("seco1", 0, 9.0),
            ],
        );
        let landing = r.summary.landing.as_ref().expect("recovers the booster");
        assert!(landing.success && landing.miss_m < 10.0, "{landing:?}");
        let el = r.summary.deploy.as_ref().expect("deploys Dragon");
        assert!((el.perigee_km - 207.0).abs() < 1.0, "{el:?}");
        assert!((el.apogee_km - 305.0).abs() < 1.0, "{el:?}");
        assert!((el.inclination - 51.65).abs() < 0.02, "{el:?}");
        let down = stage_down(&r);
        assert!((down - 4_339.0).abs() < 75.0, "stage down at T+{down:.0}");
    }

    #[test]
    fn capsules_fly_uncovered_and_satellites_in_a_fairing() {
        let mut m = catalog::mission("crs-34").expect("preset exists");
        m.vehicle = catalog::falcon9();
        assert!(simulate(&m).is_err(), "Dragon inside a fairing");
        let mut m = catalog::mission("crs-34").expect("preset exists");
        m.payload = catalog::starlink_v2_mini();
        assert!(simulate(&m).is_err(), "Starlink without a fairing");
        let mut m = catalog::mission("crs-34").expect("preset exists");
        m.payload.count = 2;
        assert!(simulate(&m).is_err(), "two Dragons");
    }

    /// Arianespace's launch kits for the first two Ariane 64s, which give the second burn only to
    /// the minute. The core stage separates 4 s later than LE-01's did and 1 s later than LE-02's.
    #[test]
    fn ariane_64_follows_the_published_amazon_leo_timelines() {
        struct Flight {
            id: &'static str,
            /// McDowell's 150 km perigee before the second burn and the stage's catalogued
            /// apogee.
            transfer: (f64, f64),
            /// McDowell's re-entry time.
            down: f64,
        }
        let flights = [
            Flight {
                id: "amazon-leo-le-01",
                transfer: (150.0, 461.0),
                down: 11_310.0,
            },
            Flight {
                id: "amazon-leo-le-02",
                transfer: (150.0, 470.0),
                down: 11_265.0,
            },
        ];
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (lat, lon) = (field("lat"), field("lon"));
        for Flight {
            id,
            transfer: (perigee, apogee),
            down,
        } in flights
        {
            let r = run(id);
            check(
                id,
                &r,
                &[
                    // The two flights dropped their P120Cs 2 s apart, at T+145 and T+143.
                    ("sideBoosterSep", 0, 2.0),
                    ("fairingSep", 0, 2.5),
                    ("stageSep", 0, 4.5),
                    ("ses1", 0, 4.0),
                    ("burn", 0, 30.0),
                ],
            );
            let sats = r.bodies.iter().filter(|b| b.kind == BodyKind::Payload).count();
            assert_eq!(sats, 32, "{id}");
            let el = r.summary.insertion.as_ref().expect("reaches orbit");
            assert!((el.perigee_km - perigee).abs() < 1.0, "{id}: transfer {el:?}");
            assert!((el.apogee_km - apogee).abs() < 1.0, "{id}: transfer {el:?}");
            assert!((el.inclination - 51.88).abs() < 0.05, "{id}: transfer {el:?}");
            // McDowell has the stage coming down near 6°S 107°W: it passes 80 km a few minutes
            // before and some way uprange of where its debris falls.
            let reentry = r
                .events
                .iter()
                .find(|e| e.kind == "reentry" && e.body == 0)
                .expect("the stage re-enters");
            assert!(
                (down - 300.0..down).contains(&reentry.t),
                "{id}: re-entry at T+{:.0}",
                reentry.t
            );
            let track = &r.tracks[0];
            let end = &track[track.len() - FIELDS.len()..];
            let unit = |lat: f64, lon: f64| {
                let (lat, lon) = (lat.to_radians(), lon.to_radians());
                DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
            };
            let km = unit(end[lat], end[lon]).angle_between(unit(-6.0, -107.0)) * 6_371.0;
            assert!(
                (500.0..1_500.0).contains(&km),
                "{id}: re-entry {km:.0} km from McDowell's"
            );
        }
    }

    /// ULA's timeline for Vulcan's first flight and the orbit it left Peregrine in. Its two
    /// solids were held to T+110.3, well past burnout; here they go at burnout. Mach 1 comes
    /// 2.5 s late, whatever the pitch-over.
    #[test]
    fn vulcan_follows_the_published_cert_1_timeline() {
        let r = run("vulcan-cert-1");
        check(
            "vulcan-cert-1",
            &r,
            &[
                ("mach1", 0, 3.0),
                ("maxq", 0, 3.0),
                ("meco", 0, 2.0),
                ("stageSep", 0, 2.0),
                ("ses1", 0, 2.0),
                ("fairingSep", 0, 2.0),
                ("seco1", 0, 5.0),
                ("burnEnd", 0, 2.0),
                ("burnEnd", 1, 1.0),
            ],
        );
        let el = r.summary.deploy.as_ref().expect("deploys Peregrine");
        let c3 = r.summary.deploy_c3.expect("deploys");
        assert!((el.perigee_km - 490.09).abs() < 1.0, "perigee {}", el.perigee_km);
        assert!((c3 + 2.01).abs() < 0.02, "C3 {c3}");
        assert!((el.inclination - 30.03).abs() < 0.05, "inclination {}", el.inclination);
    }

    /// ULA's timeline for LV-01 as planned, but for max-Q (see the pitch-over in the catalog).
    #[test]
    fn vulcan_follows_the_published_lv_01_timeline() {
        let r = run("amazon-leo-lv-01");
        check(
            "amazon-leo-lv-01",
            &r,
            &[
                ("mach1", 0, 3.0),
                ("sideBoosterSep", 0, 3.0),
                ("meco", 0, 2.0),
                ("stageSep", 0, 2.0),
                ("ses1", 0, 2.0),
                ("fairingSep", 0, 2.0),
                ("seco1", 0, 2.0),
                // MES-2 lasts 11.4 s against ULA's 13.0 (see the transfer orbit).
                ("burnEnd", 0, 2.5),
                ("burnEnd", 1, 1.0),
            ],
        );
        let lengths: Vec<f64> = times(&r, "burnEnd")
            .iter()
            .zip(times(&r, "burn"))
            .map(|(end, start)| end - start)
            .collect();
        assert!((lengths[0] - 13.0).abs() < 2.0, "MES-2 lasts {:.1} s", lengths[0]);
        assert!((lengths[1] - 8.5).abs() < 0.5, "MES-3 lasts {:.1} s", lengths[1]);
    }

    /// Blue Origin's NG-2 timeline and GCAT's elements for the probes and for GS2 after its
    /// disposal burn. Max-Q comes 8 s early (see the vehicle) and the booster's entry burn is
    /// short of the flown 30 s after a boostback NG-2's booster didn't need (see the mission).
    #[test]
    fn new_glenn_follows_the_published_ng_2_timeline() {
        let r = run("ng-2");
        check(
            "ng-2",
            &r,
            &[
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.0),
                ("fairingSep", 0, 3.0),
                ("entryBurn", 0, 5.0),
                ("landingBurn", 0, 10.0),
                ("landing", 0, 5.0),
                ("seco1", 0, 2.0),
                ("burnEnd", 0, 4.0),
            ],
        );
        let landing = r.summary.landing.as_ref().expect("recovers the booster");
        assert!(landing.success, "booster missed Jacklyn by {:.0} m", landing.miss_m);
        let el = r.summary.deploy.as_ref().expect("deploys ESCAPADE");
        let c3 = r.summary.deploy_c3.expect("deploys");
        assert!((el.perigee_km - 199.0).abs() < 1.5, "perigee {}", el.perigee_km);
        assert!((c3 + 0.20).abs() < 0.02, "C3 {c3}");
        assert!((el.inclination - 29.53).abs() < 0.05, "inclination {}", el.inclination);
        let disposal = r.events.iter().rfind(|e| e.kind == "burnEnd").expect("disposal burn");
        let perigee: f64 = disposal
            .detail
            .split(' ')
            .next()
            .and_then(|p| p.parse().ok())
            .expect("perigee");
        assert!((perigee - 263.0).abs() < 5.0, "GS2 perigee {perigee} km");
    }

    /// Blue Origin's NG-3 timeline, flown as planned: the second burn turns the plane from 36.1° to
    /// BlueBird 7's 49.4°. The booster's landing burn lights 13 s late (see the catalog); the last
    /// engine flies about its 20 s.
    #[test]
    fn new_glenn_follows_the_published_ng_3_timeline() {
        let r = run("ng-3");
        check(
            "ng-3",
            &r,
            &[
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.5),
                ("fairingSep", 0, 6.0),
                ("entryBurn", 0, 2.0),
                ("entryBurnEnd", 0, 2.0),
                ("landingBurn", 0, 14.0),
                ("landingHandover", 0, 8.5),
                ("landing", 0, 8.0),
                ("seco1", 0, 2.0),
                ("burnEnd", 0, 2.0),
                ("burnEnd", 1, 1.0),
            ],
        );
        let last_engine = times(&r, "landing")[0] - times(&r, "landingHandover")[0];
        assert!((last_engine - 20.0).abs() < 1.5, "one engine for {last_engine:.1} s");
        let landing = r.summary.landing.as_ref().expect("recovers the booster");
        assert!(landing.success, "booster missed Jacklyn by {:.0} m", landing.miss_m);
        let el = r.summary.deploy.as_ref().expect("deploys BlueBird 7");
        assert!((el.inclination - 49.4).abs() < 0.05, "inclination {}", el.inclination);
        assert!(el.perigee_km > 400.0, "perigee {}", el.perigee_km);
    }

    /// Rocket Lab's press kit for 'Fasten Your Space Belts', the flight the Electron here is
    /// fitted to: its loads to when it went supersonic and reached max-Q, its acceleration limits
    /// to when each stage cut off. What it isn't fitted to: the first stage comes down in the
    /// launch-safety notice's first hazard area, the second stage leaves the kick stage on its
    /// catalogued orbit and stays up, and the Curie burn rounds off BlackSky's orbit in the time
    /// it took.
    #[test]
    fn electron_flies_fasten_your_space_belts_as_published() {
        let r = run("electron-f60");
        check(
            "electron-f60",
            &r,
            &[
                ("mach1", 0, 1.5),
                ("maxq", 0, 1.0),
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.0),
                ("fairingSep", 0, 3.0),
                ("jettison", 0, 0.5),
                ("seco1", 0, 1.0),
                ("stageSep", 1, 1.0),
                ("burnEnd", 0, 1.0),
            ],
        );
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (alt, lat, lon) = (field("alt"), field("lat"), field("lon"));
        let last = |kind: BodyKind| {
            let i = r.bodies.iter().position(|b| b.kind == kind).expect("body");
            &r.tracks[i][r.tracks[i].len() - FIELDS.len()..]
        };
        let hazard = [(-43.0, -179.97), (-42.45, -178.73), (-45.9, -175.2), (-46.6, -176.5)];
        let down = last(BodyKind::Booster);
        assert_eq!(
            outside_km(&hazard, (down[lat], down[lon])),
            0.0,
            "first stage down at {:.2}°, {:.2}°",
            down[lat],
            down[lon]
        );
        let stage = last(BodyKind::Stage);
        assert!(stage[alt] > 150e3, "second stage at {:.0} km", stage[alt] / 1e3);
        let el = r.summary.deploy.as_ref().expect("deploys BlackSky");
        assert!(
            (el.perigee_km - 466.0).abs() < 2.0 && (el.apogee_km - 476.0).abs() < 5.0,
            "{el:?}"
        );
        assert!((el.inclination - 59.0).abs() < 0.02, "inclination {}", el.inclination);
    }

    /// 'RAISE and Shine' to a sun-synchronous orbit, on its own acceleration limits. Everything
    /// but going supersonic happens within seconds of Rocket Lab's timeline; that comes 6.6 s
    /// early, where the flight went 6 s later than 'Fasten Your Space Belts'.
    #[test]
    fn electron_flies_raise_and_shine_as_published() {
        let r = run("electron-f77");
        check(
            "electron-f77",
            &r,
            &[
                ("mach1", 0, 7.0),
                ("maxq", 0, 1.5),
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.0),
                ("fairingSep", 0, 4.0),
                ("jettison", 0, 1.5),
                ("seco1", 0, 1.0),
                ("stageSep", 1, 1.0),
                ("burnEnd", 0, 1.0),
            ],
        );
        let el = r.summary.deploy.as_ref().expect("deploys RAISE-4");
        assert!(
            (el.perigee_km - 527.0).abs() < 2.0 && (el.apogee_km - 545.0).abs() < 10.0,
            "{el:?}"
        );
        assert!((el.inclination - 97.48).abs() < 0.02, "inclination {}", el.inclination);
    }

    /// How far a point lies outside a lat-lon polygon, km (0 inside), on a flat map around it.
    fn outside_km(zone: &[(f64, f64)], (lat, lon): (f64, f64)) -> f64 {
        let k = lat.to_radians().cos();
        let corners: Vec<(f64, f64)> = zone.iter().map(|&(a, o)| ((o - lon) * k, a - lat)).collect();
        let (mut inside, mut nearest) = (false, f64::INFINITY);
        for (i, &(x1, y1)) in corners.iter().enumerate() {
            let (x2, y2) = corners[(i + 1) % corners.len()];
            if (y1 > 0.0) != (y2 > 0.0) && x1 - y1 * (x2 - x1) / (y2 - y1) > 0.0 {
                inside = !inside;
            }
            let (dx, dy) = (x2 - x1, y2 - y1);
            let s = (-(x1 * dx + y1 * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            nearest = nearest.min((x1 + s * dx).hypot(y1 + s * dy));
        }
        if inside { 0.0 } else { nearest * 111.2 }
    }

    /// JAXA's timeline for H3's seventh flight and its plan's states: 127 km and 2.7 km/s at
    /// fairing separation, 216 km and 5.7 km/s at MECO, 228 km and 5.7 km/s at second-stage
    /// ignition, 289 km and 7.7 km/s at SECO-1, the speeds to the nearest 0.1 km/s. With the
    /// solids' measured sea-level thrust and an assumed thrust curve, the vehicle is 90 m/s fast
    /// when they separate, which the first stage's mass takes back by MECO. What falls
    /// back lands in the plan's drop zones and windows, but for the solids, which come down a
    /// little north of theirs.
    #[test]
    fn h3_follows_the_published_htv_x1_plan() {
        let r = run("htv-x1");
        check(
            "htv-x1",
            &r,
            &[
                ("sideBoosterSep", 0, 1.5),
                ("fairingSep", 0, 1.5),
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.0),
                ("ses1", 0, 1.0),
                ("seco1", 0, 4.0),
            ],
        );
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (tf, alt, speed) = (field("t"), field("alt"), field("inertialSpeed"));
        let (lat, lon) = (field("lat"), field("lon"));
        for (kind, km, kms, tol) in [
            ("fairingSep", 127.0, 2.7, 0.1),
            ("meco", 216.0, 5.7, 0.05),
            ("ses1", 228.0, 5.7, 0.05),
            ("seco1", 289.0, 7.7, 0.05),
        ] {
            let t = times(&r, kind)[0];
            let x = r.tracks[0]
                .chunks(FIELDS.len())
                .min_by(|a, b| (a[tf] - t).abs().total_cmp(&(b[tf] - t).abs()))
                .expect("track");
            assert!((x[alt] / 1e3 - km).abs() < 3.0, "{kind} at {:.1} km", x[alt] / 1e3);
            assert!(
                (x[speed] / 1e3 - kms).abs() <= tol,
                "{kind} at {:.3} km/s",
                x[speed] / 1e3
            );
        }
        let el = r.summary.deploy.as_ref().expect("deploys HTV-X1");
        assert!((el.raan - 19.21).abs() < 0.02, "node {}", el.raan);

        // The plan's zones, corners as (lat, lon), and when each part reaches the sea, s.
        let solids = [
            (28.6500, 134.0333),
            (29.2386, 134.2050),
            (29.2975, 134.7300),
            (29.0000, 135.6333),
            (28.4094, 135.4406),
            (28.3578, 134.9800),
        ];
        let fairing = [
            (26.8461, 136.6428),
            (26.9925, 136.6500),
            (27.8978, 137.2025),
            (27.8667, 137.8500),
            (26.9294, 139.3586),
            (26.7497, 139.3500),
            (25.8597, 138.7953),
            (25.8900, 138.1700),
        ];
        let first = [
            (16.15, 147.9667),
            (17.6667, 149.5833),
            (10.75, 156.0167),
            (9.2333, 154.4167),
        ];
        // The solids come down 14-15 km past the zone's northern edge: the model's solid-motor
        // phase runs fast on an assumed thrust curve (`srb3`), and the casings fly long.
        let zones = [
            (BodyKind::SideBooster, &solids[..], 16.0, (360.0, 660.0)),
            (BodyKind::Fairing, &fairing[..], 0.0, (600.0, 1_560.0)),
            (BodyKind::Booster, &first[..], 0.0, (780.0, 1_740.0)),
        ];
        for (kind, zone, slack_km, (from, to)) in zones {
            for (i, _) in r.bodies.iter().enumerate().filter(|(_, b)| b.kind == kind) {
                let end = &r.tracks[i][r.tracks[i].len() - FIELDS.len()..];
                let off = outside_km(zone, (end[lat], end[lon]));
                assert!(off <= slack_km, "{kind:?} down {off:.1} km outside its zone");
                assert!((from..to).contains(&end[tf]), "{kind:?} down at T+{:.0}", end[tf]);
            }
        }
        // The stage passes 80 km a few minutes before its debris reaches the sea, from T+132 min.
        let second = [
            (-45.0, -165.0),
            (-49.0, -165.0),
            (-53.0, -155.0),
            (-53.0, -105.0),
            (-45.0, -105.0),
        ];
        let end = &r.tracks[0][r.tracks[0].len() - FIELDS.len()..];
        assert_eq!(
            outside_km(&second, (end[lat], end[lon])),
            0.0,
            "stage enters at {end:?}"
        );
        let down = stage_down(&r);
        assert!((7_020.0..7_920.0).contains(&down), "stage down at T+{down:.0}");
    }

    /// H3's third flight (H3-22S, ALOS-4): the times as flown, from JAXA's report to MEXT, and
    /// the states its launch plan gives: 120 km and 2.1 km/s at T+3:30, 278 km and 3.6 km/s at
    /// MECO (T+5:03), 324 km and 3.5 km/s at second-stage ignition (T+5:24), the speeds to the
    /// nearest 0.1 km/s. Only the pitch-over is fitted to them; the rest follows from the orbit
    /// and the first stage's drop point. The vehicle leaves MECO climbing at 27°, where the
    /// plan's heights have it near 39° at the same speed, so it's 18 km low by ignition and the
    /// spent stage comes down at T+15:24, before the plan's window opens. It releases ALOS-4
    /// 1.5° farther along the orbit than JAXA's elements put it. The solids come down 2 km north
    /// of their zone, as on F7, and the fairing halves 23 km east of theirs.
    #[test]
    fn h3_follows_the_published_alos_4_flight() {
        let r = run("alos-4");
        check(
            "alos-4",
            &r,
            &[
                ("sideBoosterSep", 0, 1.5),
                ("fairingSep", 0, 1.5),
                ("meco", 0, 1.0),
                ("stageSep", 0, 1.5),
                ("ses1", 0, 1.5),
                ("seco1", 0, 4.0),
                ("burnEnd", 0, 1.0),
            ],
        );
        let field = |name: &str| FIELDS.iter().position(|f| *f == name).expect("field");
        let (tf, alt, speed) = (field("t"), field("alt"), field("inertialSpeed"));
        let (lat, lon) = (field("lat"), field("lon"));
        for (t, km, kms, km_tol) in [
            (210.0, 120.0, 2.1, 3.0),
            (303.0, 278.0, 3.6, 6.0),
            (324.0, 324.0, 3.5, 20.0),
        ] {
            let x = r.tracks[0]
                .chunks(FIELDS.len())
                .min_by(|a, b| (a[tf] - t).abs().total_cmp(&(b[tf] - t).abs()))
                .expect("track");
            assert!((x[alt] / 1e3 - km).abs() < km_tol, "T+{t} at {:.1} km", x[alt] / 1e3);
            // The plan rounds speeds to 0.1 km/s, and the model's solid-motor phase runs fast
            // (1.72 km/s at T+116 against the plan's 1.5), which leaves T+210 at the top of that.
            assert!(
                (x[speed] / 1e3 - kms).abs() <= 0.06,
                "T+{t} at {:.3} km/s",
                x[speed] / 1e3
            );
        }
        let el = r.summary.deploy.as_ref().expect("deploys ALOS-4");
        assert!(
            (el.perigee_km - 607.0).abs() < 1.0 && (el.apogee_km - 609.0).abs() < 1.0,
            "{el:?}"
        );
        assert!((el.inclination - 97.885).abs() < 0.01, "inclination {}", el.inclination);
        assert!((el.raan - 283.74).abs() < 0.02, "node {}", el.raan);

        // The plan's zones, corners as (lat, lon), and when each part reaches the sea, s.
        let solids = [
            (30.0167, 132.35),
            (30.4833, 132.4167),
            (30.3, 133.55),
            (30.0056, 133.4992),
            (29.8494, 133.2828),
        ];
        let fairing = [
            (27.2667, 134.4333),
            (28.1333, 135.3),
            (26.8167, 136.6),
            (25.95, 135.7333),
        ];
        let first = [
            (14.7167, 132.6667),
            (13.2, 134.1667),
            (10.8, 131.7333),
            (12.3167, 130.2333),
        ];
        let zones = [
            (BodyKind::SideBooster, &solids[..], 3.0, (300.0, 540.0)),
            (BodyKind::Fairing, &fairing[..], 25.0, (660.0, 1_440.0)),
            // The window opens at T+17 min.
            (BodyKind::Booster, &first[..], 0.0, (900.0, 1_980.0)),
        ];
        for (kind, zone, slack_km, (from, to)) in zones {
            for (i, _) in r.bodies.iter().enumerate().filter(|(_, b)| b.kind == kind) {
                let end = &r.tracks[i][r.tracks[i].len() - FIELDS.len()..];
                let off = outside_km(zone, (end[lat], end[lon]));
                assert!(off <= slack_km, "{kind:?} down {off:.1} km outside its zone");
                assert!((from..to).contains(&end[tf]), "{kind:?} down at T+{:.0}", end[tf]);
            }
        }
        // The stage passes 80 km a few minutes before its debris reaches the sea, from T+129 min.
        let second = [(-37.0, 93.0), (-39.0, 99.0), (-51.0, 96.0), (-49.0, 90.0)];
        let end = &r.tracks[0][r.tracks[0].len() - FIELDS.len()..];
        assert_eq!(
            outside_km(&second, (end[lat], end[lon])),
            0.0,
            "stage enters at {end:?}"
        );
        let down = stage_down(&r);
        assert!((7_440.0..11_220.0).contains(&down), "stage down at T+{down:.0}");
    }

    /// The user's guide's ISS figures (407 km circular at 51.6°, one Centaur burn): 16.3 t on a
    /// VC2S and 21.4 t on a VC4L. They assume the Centaur loaded for the payload, which for this
    /// orbit is about 36 t of its 54.4: each tonne more costs the booster more velocity than it
    /// gives back, which is why a shorter Centaur flies Amazon Leo. The guide holds a 2.33-sigma
    /// reserve, a few hundred kilograms.
    #[test]
    fn vulcan_lifts_its_published_iss_capacity() {
        for (solids, long_fairing, payload) in [(2, false, 16_300.0), (4, true, 21_400.0)] {
            let mut m = catalog::mission("amazon-leo-lv-01").expect("preset exists");
            m.vehicle = catalog::vulcan(solids, catalog::CentaurV::HighEnergy, long_fairing);
            m.vehicle.stages[1].propellant = 36_000.0;
            m.payload.mass = payload;
            m.payload.count = 1;
            m.payload.adapter_mass = 0.0;
            m.orbit = TargetOrbit {
                perigee_km: 407.0,
                apogee_km: 407.0,
                inclination_deg: 51.6,
                insertion_km: None,
                insertion_before_perigee: false,
                apogee_at: None,
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: true,
            };
            m.burns.clear();
            m.deploy_time = None;
            m.deploy_duration = 0.0;
            m.disposal = None;
            m.duration = 2_000.0;
            let r = simulate(&m).expect("simulates");
            let left = r.summary.upper_prop_at_seco.expect("reaches orbit");
            assert!(left > 300.0, "VC{solids}: {left:.0} kg left");
        }
    }

    /// The fact sheet's figure for the 551: 18,510 kg to a 400 km circular orbit at 28.5° with
    /// the short fairing, at a 2.33-sigma guidance-commanded shutdown. The Centaur should get
    /// there holding about the reserve that confidence level takes (~60 m/s, ~300 kg).
    #[test]
    fn atlas_v_551_lifts_its_published_capacity() {
        let mut m = catalog::mission("amazon-leo-la-07").expect("preset exists");
        m.payload.mass = 18_510.0;
        m.payload.count = 1;
        m.payload.adapter_mass = 0.0;
        // The 5-m short fairing (3,524 kg) with the Centaur forward load reactor.
        let fairing = m.vehicle.fairing.as_mut().expect("Vulcan has a fairing");
        fairing.mass = 3_799.0;
        fairing.length = 20.7;
        m.orbit = TargetOrbit {
            perigee_km: 400.0,
            apogee_km: 400.0,
            inclination_deg: 28.5,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        };
        m.disposal = None;
        m.duration = 2_000.0;
        let r = simulate(&m).expect("simulates");
        let left = r.summary.upper_prop_at_seco.expect("reaches orbit");
        assert!((100.0..700.0).contains(&left), "{left:.0} kg left");
    }
}
