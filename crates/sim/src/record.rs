//! What a run produces: a sampled track per body, the events, and a summary.

use crate::cloud::CloudInfo;
use crate::dynamics::{Diagnostics, Environment, State};
use crate::frames::{Geodetic, surface_distance, wrap_pi};
use crate::nozzle::Exhaust;
use crate::orbit::Elements;
use crate::vehicle::{Propellant, StageLook};
use serde::Serialize;

/// Columns of a track sample, in order. Positions and velocities are inertial (m, m/s);
/// latitude and longitude are geodetic (deg); `speed` is relative to the ground, as launch
/// webcasts show it; `accel` is what an accelerometer reads (m/s^2); `ax`..`az` is the direction
/// the long axis points, nose first; `throttle` and `engines` are the core's, `vacuumEngines` how
/// many of its vacuum engines burn beside them, and `strapOn` is each strap-on's thrust level (a
/// fraction of rated, 0 once out).
pub const FIELDS: [&str; 27] = [
    "t",
    "x",
    "y",
    "z",
    "vx",
    "vy",
    "vz",
    "lat",
    "lon",
    "alt",
    "speed",
    "inertialSpeed",
    "mass",
    "prop",
    "thrust",
    "throttle",
    "q",
    "mach",
    "accel",
    "ax",
    "ay",
    "az",
    "fpa",
    "downrange",
    "engines",
    "strapOn",
    "vacuumEngines",
];

pub const STRIDE: usize = FIELDS.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyKind {
    /// The upper stage, which is the whole vehicle until staging.
    Upper,
    Booster,
    /// A spent stage between the first and the one that goes on.
    Stage,
    SideBooster,
    Fairing,
    Payload,
}

/// A piece of the vehicle for drawing: stacked bottom to top along the long axis.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub kind: &'static str,
    pub label: String,
    pub diameter: f64,
    pub length: f64,
    /// Identical copies arranged around the core (strap-on boosters).
    pub count: u32,
    /// Engines at the base of each copy.
    pub engines: u32,
    /// What those engines burn.
    pub propellant: Option<Propellant>,
    /// Which of the run's exhausts those engines make (an index into `RunInfo::exhausts`).
    pub exhaust: Option<usize>,
    /// Vacuum engines among them, and their exhaust.
    pub vacuum_engines: u32,
    pub vacuum_exhaust: Option<usize>,
    pub look: StageLook,
}

/// The parts a body is made of from time `from` on.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub from: f64,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BodyInfo {
    pub id: usize,
    pub name: String,
    pub kind: BodyKind,
    /// The body this one separated from.
    pub parent: Option<usize>,
    pub start: f64,
    pub end: f64,
    pub end_reason: String,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub t: f64,
    pub body: usize,
    pub kind: String,
    pub label: String,
    pub detail: String,
}

/// Samples a body's flight at a cadence plus at every event.
#[derive(Clone, Debug)]
pub struct Track {
    pub data: Vec<f64>,
    pub interval: f64,
    next: f64,
    site: Geodetic,
    /// The next sample at the last one's instant follows it rather than replacing it.
    jump: bool,
}

impl Track {
    pub fn new(site: Geodetic, interval: f64) -> Self {
        Self {
            data: Vec::new(),
            interval,
            next: f64::NEG_INFINITY,
            site,
            jump: false,
        }
    }

    /// The body jumps at the last sample's instant: the next sample, taken then, keeps that one
    /// beside it, so playback holds the old state up to the instant and the new one after it.
    /// As a stage separates, the body that flew the whole stack goes on as the upper stage alone,
    /// its track's point moving from the stack's base to its own.
    pub fn jump(&mut self) {
        self.jump = true;
    }

    pub fn due(&self, t: f64) -> bool {
        t >= self.next - 1e-9
    }

    pub fn last_t(&self) -> Option<f64> {
        self.data.len().checked_sub(STRIDE).map(|i| self.data[i])
    }

    pub fn push(&mut self, env: &Environment, t: f64, s: &State, d: &Diagnostics) {
        if let Some(last) = self.last_t() {
            if (t - last).abs() < 1e-6 && !self.jump {
                // Same instant (an event right on a cadence sample): keep the later state.
                self.data.truncate(self.data.len() - STRIDE);
            } else if t < last {
                return;
            }
        }
        let lon = wrap_pi(d.lon_inertial - env.theta(t));
        let here = Geodetic {
            lat: d.lat,
            lon,
            alt: 0.0,
        };
        let speed = d.v_rel.length();
        let (_, _, up) = crate::frames::enu_basis(d.lat, d.lon_inertial);
        let fpa = if speed > 1e-6 {
            (d.v_rel.dot(up) / speed).clamp(-1.0, 1.0).asin().to_degrees()
        } else {
            90.0
        };
        let row = [
            t,
            s.r.x,
            s.r.y,
            s.r.z,
            s.v.x,
            s.v.y,
            s.v.z,
            d.lat.to_degrees(),
            lon.to_degrees(),
            d.alt,
            speed,
            s.v.length(),
            d.mass,
            s.prop + s.aux,
            d.thrust,
            d.throttle,
            d.q,
            d.mach,
            d.sensed.length(),
            d.attitude.x,
            d.attitude.y,
            d.attitude.z,
            fpa,
            surface_distance(self.site, here),
            d.engines as f64,
            d.strap_on,
            d.vacuum_engines as f64,
        ];
        self.data.extend_from_slice(&row);
        self.next = t + self.interval;
        self.jump = false;
    }

    pub fn len(&self) -> usize {
        self.data.len() / STRIDE
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn get(&self, i: usize, field: usize) -> f64 {
        self.data[i * STRIDE + field]
    }
}

pub fn field(name: &str) -> usize {
    FIELDS.iter().position(|f| *f == name).expect("known field")
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub t: f64,
    pub alt_km: f64,
    /// Ground-relative speed, m/s.
    pub speed: f64,
    pub inertial_speed: f64,
    /// Ground-relative flight-path angle, deg.
    pub fpa: f64,
    pub downrange_km: f64,
    pub mass: f64,
    pub prop: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Landing {
    /// The body that landed.
    pub booster: String,
    pub target: String,
    /// On a drone ship rather than a landing zone.
    pub ship: bool,
    /// Caught by the launch tower's arms.
    pub caught: bool,
    /// Brought down at sea, where nothing recovers it.
    pub splashdown: bool,
    pub lat: f64,
    pub lon: f64,
    pub downrange_km: f64,
    pub success: bool,
    pub t: f64,
    pub miss_m: f64,
    pub vertical_speed: f64,
    pub horizontal_speed: f64,
    pub prop_left: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peak {
    pub t: f64,
    pub value: f64,
    pub alt_km: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub outcome: String,
    pub liftoff_mass: f64,
    pub payload_mass: f64,
    pub launch_azimuth_deg: f64,
    /// None when nothing left the pad.
    pub pitch_kick_deg: Option<f64>,
    pub max_q: Option<Peak>,
    pub max_accel_g: Option<Peak>,
    pub meco: Option<Snapshot>,
    pub seco: Option<Snapshot>,
    pub insertion: Option<Elements>,
    pub deploy: Option<Elements>,
    /// The deployed payload's C3, km²/s²: what describes an orbit that leaves for the Moon or
    /// beyond, whose osculating apogee near Earth is far off the one it reaches.
    pub deploy_c3: Option<f64>,
    pub deploy_time: Option<f64>,
    pub landing: Option<Landing>,
    /// The strap-ons flown back, in order.
    pub side_landings: Vec<Landing>,
    /// The upper stage's, for one that comes home.
    pub upper_landing: Option<Landing>,
    pub upper_prop_at_seco: Option<f64>,
    /// The sounding flown through; none for the standard atmosphere.
    pub weather: Option<Weather>,
    /// The sounding a stage comes home through on a later day.
    pub landing_weather: Option<Weather>,
    /// The mission's published timeline against the simulated events.
    pub published: Option<Comparison>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub source: String,
    pub events: Vec<Compared>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    pub kind: String,
    pub nth: usize,
    /// The simulated event's label, or the kind when nothing in the run matches.
    pub label: String,
    /// On the provider's clock.
    pub published: f64,
    /// When the matching simulated event happened, if one did.
    pub simulated: Option<f64>,
    /// Simulated minus published, both counted from liftoff.
    pub difference: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub station: String,
    pub released: String,
    /// The wind at max-Q: its speed (m/s) and the bearing it blows from (deg).
    pub max_q_wind: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInfo {
    pub mission_id: String,
    pub mission_name: String,
    pub epoch: String,
    /// Earth rotation angle at liftoff, rad: the Earth-fixed frame is the inertial one turned by
    /// θ₀ + ωt about z.
    pub theta0: f64,
    pub omega: f64,
    /// Unit vector to the Sun at liftoff (inertial).
    pub sun: [f64; 3],
    /// Earth–Sun distance at liftoff, AU.
    pub sun_distance: f64,
    /// Every `EPHEMERIS_STEP` s from liftoff to past the end: time (s), unit vector to the Sun
    /// and the Moon's geocentric position (m), inertial.
    pub ephemeris: Vec<[f64; 7]>,
    pub site: [f64; 3],
    /// The exhaust of each stage's engines in order, then of the strap-ons'.
    pub exhausts: Vec<Exhaust>,
    pub fields: Vec<&'static str>,
    pub duration: f64,
    /// The ground cloud's layout (its samples are `SimResult::cloud`).
    pub cloud: CloudInfo,
}

pub struct SimResult {
    pub info: RunInfo,
    pub bodies: Vec<BodyInfo>,
    pub tracks: Vec<Vec<f64>>,
    /// Each body's skirt temperatures (see `skirt::record`), empty for those without one.
    pub walls: Vec<Vec<f32>>,
    /// The ground cloud, sample by sample, lump by lump (see `cloud::CLOUD_FIELDS`).
    pub cloud: Vec<f32>,
    /// The stack's jet, firing by firing and station by station (see `cloud::JET_FIELDS`).
    pub jet: Vec<f32>,
    pub events: Vec<Event>,
    pub summary: Summary,
}
