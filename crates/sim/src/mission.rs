//! A mission: vehicle, payload, launch site and time, target orbit and what happens after cutoff.

use crate::atmosphere::Sounding;
use crate::vehicle::{PayloadSpec, VehicleSpec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSite {
    pub id: String,
    pub name: String,
    /// Geodetic latitude and longitude, deg; height above the ellipsoid, m.
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub alt: f64,
    /// How the pad handles the exhaust; a flat deck without deluge when not given.
    #[serde(default)]
    pub pad: Pad,
}

/// How a pad takes the exhaust: down through an opening under the engines into a flame trench
/// or a launch platform's duct, turned by a deflector out to the exits, with sound-suppression
/// water.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pad {
    /// Width of the opening under the engines, m; none on a flat deck.
    #[serde(default)]
    pub opening: Option<f64>,
    /// From the engines' exits down to the deflector, m.
    #[serde(default)]
    pub depth: f64,
    #[serde(default)]
    pub exits: Vec<TrenchExit>,
    /// Sound-suppression water.
    #[serde(default)]
    pub water: Vec<Water>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrenchExit {
    /// Direction the exhaust leaves along, deg from true north.
    pub azimuth_deg: f64,
    /// From the vehicle's axis to the exit, m.
    pub distance: f64,
    /// The exit's width and height, m.
    pub width: f64,
    pub height: f64,
    /// Share of the trench's exhaust that leaves this way.
    pub share: f64,
}

/// Where sound-suppression water goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaterInto {
    /// Onto the deflector and into the exhaust's path through the trench.
    Trench,
    /// Over the deck or the launch table, into the jet where it spreads.
    Deck,
}

/// A flow of sound-suppression water, kg/s, from `start` to `end` (s from liftoff, negative before).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Water {
    pub into: WaterInto,
    pub rate: f64,
    pub start: f64,
    pub end: f64,
}

impl Pad {
    /// Water flowing into the trench and over the deck at `t`, kg/s.
    pub fn water_at(&self, t: f64) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        for w in self.water.iter().filter(|w| (w.start..w.end).contains(&t)) {
            match w.into {
                WaterInto::Trench => out.0 += w.rate,
                WaterInto::Deck => out.1 += w.rate,
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetOrbit {
    /// Heights above the equatorial radius, km, and inclination: mean elements as catalogues and
    /// launch providers quote them wherever SGP4 applies (`orbit::catalogued`), osculating beyond.
    pub perigee_km: f64,
    pub apogee_km: f64,
    pub inclination_deg: f64,
    /// Height of upper-stage cutoff, km. Defaults to the perigee (insertion at perigee).
    #[serde(default)]
    pub insertion_km: Option<f64>,
    /// Cut off at that height on the way down to perigee rather than climbing away from it, as a
    /// low-thrust upper stage that lofted its ascent does.
    #[serde(default)]
    pub insertion_before_perigee: bool,
    /// When the coast after cutoff reaches apogee, s after liftoff, for a mission that plans its
    /// next burn there: the guidance places the perigee so the apogee comes on time, wherever
    /// that puts cutoff. Instead of an insertion height.
    #[serde(default)]
    pub apogee_at: Option<f64>,
    /// Right ascension of the ascending node, deg (mean, as a catalogue gives it), for a mission
    /// launched into a plane fixed beforehand, such as the space station's. Otherwise the plane
    /// is the one through the pad at liftoff.
    #[serde(default)]
    pub raan_deg: Option<f64>,
    /// Azimuth the vehicle pitches over along, deg from north, where the range rather than the
    /// plane sets it: guidance then yaws into the plane on the way up, a dogleg.
    #[serde(default)]
    pub launch_azimuth_deg: Option<f64>,
    /// Where the range has the spent first stage come down, deg: a point in the launch plan's
    /// drop zone. A first stage that flies closed-loop then shapes its burn to put its impact
    /// point there, at whatever cost to the climb; one landed or flown open-loop goes where it
    /// goes.
    #[serde(default)]
    pub first_stage_drop: Option<GroundPoint>,
    /// Fly the northbound (ascending node) side of the plane rather than the southbound one.
    #[serde(default = "yes")]
    pub northbound: bool,
}

fn yes() -> bool {
    true
}

/// A place on the ground, geodetic deg.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroundPoint {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LandingTarget {
    /// A ship downrange. Without `downrangeKm` it waits where the booster comes down without
    /// steering, which is how drone ship positions are planned.
    #[serde(rename_all = "camelCase")]
    DroneShip { name: String, downrange_km: Option<f64> },
    /// A pad on land, typically back at the launch site.
    #[serde(rename_all = "camelCase")]
    LandingZone { name: String, lat: f64, lon: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoosterRecovery {
    pub target: LandingTarget,
    /// First-stage propellant kept at cutoff for the recovery burns, kg.
    pub reserve_kg: f64,
    /// Separation to the end of the turn engines-first, when the boostback can light, s.
    #[serde(default = "flip_time")]
    pub flip_time: f64,
    #[serde(default = "three")]
    pub boostback_engines: u32,
    /// Boostback thrust direction above the local horizontal, deg.
    #[serde(default)]
    pub boostback_pitch_deg: f64,
    #[serde(default = "full")]
    pub boostback_throttle: f64,
    /// Entry burn: starts descending through this height, ends at this Earth-relative speed.
    pub entry_burn: Option<EntryBurn>,
    pub landing_engines: u32,
    /// Throttle the landing burn is planned at; the margin above it absorbs dispersions.
    pub landing_throttle: f64,
    /// A landing burn that lights more engines than it lands on.
    #[serde(default)]
    pub landing_ignition: Option<LandingIgnition>,
}

/// The first part of a landing burn on more engines: they brake at a fixed throttle down to
/// `handover_speed`, then the extra ones shut down and `landing_engines` fly the rest under
/// guidance. Lit at the last moment that plan still stops at the ground.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingIgnition {
    pub engines: u32,
    pub throttle: f64,
    /// Speed relative to the ground (m/s).
    pub handover_speed: f64,
}

impl BoosterRecovery {
    /// Engines and throttle the landing burn starts on.
    pub fn landing_start(&self) -> (u32, f64) {
        match &self.landing_ignition {
            Some(li) if li.engines > self.landing_engines => (li.engines, li.throttle),
            _ => (self.landing_engines, self.landing_throttle),
        }
    }

    /// Whether a landing burn on `lit` engines, slowed to `speed`, drops to `landing_engines`.
    pub fn hands_over(&self, lit: u32, speed: f64) -> bool {
        matches!(&self.landing_ignition, Some(li) if lit > self.landing_engines && speed <= li.handover_speed)
    }
}

fn three() -> u32 {
    3
}

/// SpaceX's 2026 Falcon 9 timelines light the boostback 13 s after stage separation.
fn flip_time() -> f64 {
    13.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryBurn {
    pub engines: u32,
    #[serde(default = "full")]
    pub throttle: f64,
    pub start_km: f64,
    pub end_speed: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BurnTrigger {
    /// At a mission time, s after liftoff.
    At {
        t: f64,
    },
    Apogee,
    Perigee,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BurnGoal {
    /// Burn prograde until the perigee reaches this height, km.
    RaisePerigee { km: f64 },
    /// Burn prograde until the apogee reaches this height, km.
    RaiseApogee { km: f64 },
    /// Burn retrograde until the perigee falls to this height, km.
    LowerPerigee { km: f64 },
    /// Burn prograde until the characteristic energy C3 (twice the orbital energy, so negative
    /// while bound and positive on an escape) reaches this, km²/s²: how departure orbits are
    /// specified.
    RaiseEnergy { c3: f64 },
    /// Steer onto an orbit with this perigee, apogee (km) and inclination (deg), plane change
    /// included: the plane turns about the burn's position, so the burn belongs at a node.
    Orbit {
        perigee_km: f64,
        apogee_km: f64,
        inclination_deg: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BurnPlan {
    pub name: String,
    pub trigger: BurnTrigger,
    pub goal: BurnGoal,
    #[serde(default = "full")]
    pub throttle: f64,
}

fn full() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub vehicle: VehicleSpec,
    pub payload: PayloadSpec,
    pub site: LaunchSite,
    /// Liftoff, ISO 8601 UTC.
    pub launch_time: String,
    pub orbit: TargetOrbit,
    #[serde(default)]
    pub recovery: Option<BoosterRecovery>,
    /// How each liquid strap-on comes back, in order; any without one is expended.
    #[serde(default)]
    pub side_recovery: Vec<BoosterRecovery>,
    /// Upper-stage burns after the first cutoff and before deployment, in order.
    #[serde(default)]
    pub burns: Vec<BurnPlan>,
    /// Payload release, s after liftoff. Defaults to a minute after the last burn.
    #[serde(default)]
    pub deploy_time: Option<f64>,
    /// Seconds from the first satellite's release to the last, the rest evenly between; 0 lets
    /// the whole stack go at once, as Starlink's does.
    #[serde(default)]
    pub deploy_duration: f64,
    /// Upper-stage disposal after deployment.
    #[serde(default)]
    pub disposal: Option<BurnPlan>,
    /// How long after liftoff the simulation runs, s.
    #[serde(default = "default_duration")]
    pub duration: f64,
    /// The air on the day: a sounding from near the launch, or the standard atmosphere without.
    #[serde(default)]
    pub weather: Option<Sounding>,
    /// The flight as its provider published it, to compare the simulation with.
    #[serde(default)]
    pub published: Option<PublishedTimeline>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedTimeline {
    /// Whose timeline it is: "SpaceX", "ULA".
    pub source: String,
    /// The provider's clock at liftoff, s: 0 where it counts from liftoff, as most do.
    #[serde(default)]
    pub liftoff: f64,
    pub events: Vec<PublishedEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedEvent {
    /// The simulator's kind for the event: "meco", "burn".
    pub kind: String,
    /// Which of the events of that kind, in time order from 0.
    #[serde(default)]
    pub nth: usize,
    /// On the provider's clock, s.
    pub t: f64,
}

impl PublishedTimeline {
    /// A timeline from (kind, time) pairs in any order; a kind given more than once counts its
    /// occurrences in the order they're given.
    pub fn new(source: &str, liftoff: f64, events: &[(&str, f64)]) -> Self {
        let events = events
            .iter()
            .enumerate()
            .map(|(i, &(kind, t))| PublishedEvent {
                kind: kind.into(),
                nth: events[..i].iter().filter(|(k, _)| *k == kind).count(),
                t,
            })
            .collect();
        Self {
            source: source.into(),
            liftoff,
            events,
        }
    }
}

fn default_duration() -> f64 {
    3.0 * 3600.0
}
