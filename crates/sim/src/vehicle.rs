//! Vehicles and payloads as data. Everything here is (de)serializable so the web app can edit
//! a preset or define a custom rocket without code changes.

use crate::constants::{G0, P_SL};
use crate::nozzle::{Exhaust, Nozzle};
use crate::skirt::{Skirt, SkirtView, Wall};
use serde::{Deserialize, Serialize};

/// What an engine burns, which sets how its exhaust looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Propellant {
    /// Kerosene and liquid oxygen.
    Kerolox,
    /// Methane and liquid oxygen.
    Methalox,
    /// Hydrogen and liquid oxygen.
    Hydrolox,
    /// Aluminized ammonium perchlorate composite.
    Solid,
    /// Nitrogen tetroxide and a hydrazine (UDMH or MMH): hypergolic, and kept at room temperature.
    Storable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSpec {
    pub name: String,
    pub propellant: Propellant,
    pub nozzle: Nozzle,
    /// Vacuum thrust of one engine, N.
    pub thrust_vac: f64,
    /// Vacuum specific impulse, s.
    pub isp_vac: f64,
    /// Sea-level thrust of one engine, N. Sets the nozzle exit area, which is what makes thrust
    /// fall in thicker air. Omit for vacuum-only engines.
    #[serde(default)]
    pub thrust_sl: Option<f64>,
    /// Lowest and highest throttle settings, as fractions of rated thrust.
    #[serde(default = "one")]
    pub throttle_min: f64,
    #[serde(default = "one")]
    pub throttle_max: f64,
    /// Lowest throttle at sea level, where it's higher than `throttle_min`. Throttling back lowers
    /// the chamber pressure and the pressure at the nozzle's exit with it; too far below the air
    /// outside, the flow tears away from the nozzle wall and shakes it. So the floor is
    /// proportional to the ambient pressure, this much at sea level, down to `throttle_min`.
    #[serde(default)]
    pub throttle_min_sl: Option<f64>,
    /// The radiatively cooled section at the bottom of its nozzle, if it has one.
    #[serde(default)]
    pub skirt: Option<Skirt>,
}

fn one() -> f64 {
    1.0
}

impl EngineSpec {
    /// Propellant mass flow of one engine at full rated thrust, kg/s.
    pub fn mass_flow(&self) -> f64 {
        self.thrust_vac / (self.isp_vac * G0)
    }

    /// Nozzle exit area, m^2.
    pub fn exit_area(&self) -> f64 {
        self.thrust_sl
            .map_or(0.0, |sl| ((self.thrust_vac - sl) / P_SL).max(0.0))
    }

    /// Lowest throttle the engine can run at in air at `ambient` pressure, Pa.
    pub fn throttle_floor(&self, ambient: f64) -> f64 {
        self.throttle_min_sl
            .map_or(self.throttle_min, |sl| self.throttle_min.max(sl * ambient / P_SL))
    }

    /// Thrust of one engine at a throttle setting and ambient pressure, N.
    pub fn thrust(&self, throttle: f64, ambient: f64) -> f64 {
        (self.thrust_vac * throttle - ambient * self.exit_area()).max(0.0)
    }

    /// Throat area, m², from the rated vacuum thrust and an ideal nozzle's thrust coefficient.
    pub fn throat_area(&self) -> f64 {
        self.thrust_vac / (self.nozzle.vacuum_thrust_coefficient() * self.nozzle.chamber_pressure)
    }

    /// Exit diameter of each of the engine's nozzles, m.
    pub fn exit_diameter(&self) -> f64 {
        let throat = self.throat_area() / self.nozzle.chambers.max(1) as f64;
        (4.0 * self.nozzle.expansion * throat / std::f64::consts::PI).sqrt()
    }

    /// What a renderer needs to draw this engine's exhaust.
    pub fn exhaust(&self) -> Exhaust {
        Exhaust {
            skirt: Wall::new(self).map(|w| SkirtView::new(&w)),
            ..Exhaust::new(&self.nozzle, self.exit_diameter(), self.thrust_vac)
        }
    }

    pub fn isp_sl(&self) -> f64 {
        self.thrust_sl
            .map_or(self.isp_vac, |sl| self.isp_vac * sl / self.thrust_vac)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSpec {
    pub name: String,
    /// Everything but propellant, kg (structure, engines, interstage, landing hardware).
    pub dry_mass: f64,
    /// Usable propellant loaded, kg.
    pub propellant: f64,
    pub engine: EngineSpec,
    pub engine_count: u32,
    pub diameter: f64,
    pub length: f64,
    /// Vacuum engines that burn alongside `engine` whenever the stage burns at full strength:
    /// Starship's three Raptor Vacuums, beside the three sea-level Raptors it steers with,
    /// relights and lands on. Their nozzles are too large to fire in thick air.
    #[serde(default)]
    pub vacuum_engines: Option<EngineGroup>,
    /// How it parts from the stage below and lights, where that differs from the flight
    /// profile's staging. Meaningless on the first stage.
    #[serde(default)]
    pub staging: Option<Staging>,
    /// What it drops partway through its burn, part of its dry mass until then. Not on the
    /// first stage.
    #[serde(default)]
    pub jettisons: Vec<Jettison>,
    #[serde(default)]
    pub look: StageLook,
}

/// How a stage parts from the one below it and lights.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Staging {
    /// Cutoff of the stage below to separation, s.
    pub separation_delay: f64,
    /// Separation to this stage's ignition, s.
    pub ignition_delay: f64,
    /// Separation impulse between the two, m/s (springs or pushers).
    pub separation_dv: f64,
}

/// Something a stage drops partway through its burn: Electron's second stage sheds two of its
/// three batteries once they've run down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Jettison {
    pub name: String,
    pub mass: f64,
    /// How long after the stage lights it goes, s.
    pub after_ignition: f64,
}

/// Engines of one kind and how many there are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineGroup {
    pub engine: EngineSpec,
    pub count: u32,
}

/// What a stage looks like from outside, for drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StageLook {
    pub finish: Finish,
    /// The stage ends in its own nose and carries its payload inside, behind a door it deploys
    /// through, as Starship does: no fairing or payload on top.
    pub nose: bool,
    /// Grid fins round the top of a booster that flies back; without a count it has the usual
    /// four.
    pub grid_fins: Option<u32>,
    /// Landing legs on a booster that flies back; without a count, the usual four. None on one
    /// the tower catches.
    pub legs: Option<u32>,
    /// Two forward and two aft flaps, with heat-shield tiles down the side that faces the flow
    /// on the way back from orbit.
    pub flaps: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Finish {
    /// Painted white.
    #[default]
    Paint,
    /// Bare stainless steel.
    Stainless,
    /// Carbon-fibre composite under a clear coat, black: Electron's.
    Carbon,
}

impl StageSpec {
    pub fn wet_mass(&self) -> f64 {
        self.dry_mass + self.propellant
    }

    /// Vacuum thrust of every engine together, N.
    pub fn thrust_vac(&self) -> f64 {
        self.engine.thrust_vac * self.engine_count as f64
            + self
                .vacuum_engines
                .as_ref()
                .map_or(0.0, |g| g.engine.thrust_vac * g.count as f64)
    }

    /// Sea-level thrust; vacuum engines don't fire there.
    pub fn thrust_sl(&self) -> f64 {
        self.engine.thrust(1.0, P_SL) * self.engine_count as f64
    }

    /// Mass flow of every engine together at full thrust, kg/s.
    pub fn mass_flow(&self) -> f64 {
        self.engine.mass_flow() * self.engine_count as f64
            + self
                .vacuum_engines
                .as_ref()
                .map_or(0.0, |g| g.engine.mass_flow() * g.count as f64)
    }

    /// Burn time at full thrust, s.
    pub fn burn_time(&self) -> f64 {
        self.propellant / self.mass_flow()
    }
}

/// Strap-on boosters that burn alongside the first stage and are dropped at burnout: solid motors,
/// or liquid boosters that throttle, cut off and may fly back to land.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideBoosterSpec {
    pub name: String,
    pub count: u32,
    /// Per booster.
    pub dry_mass: f64,
    pub propellant: f64,
    pub engine: EngineSpec,
    /// Engines on each booster.
    #[serde(default = "one_engine")]
    pub engine_count: u32,
    pub diameter: f64,
    pub length: f64,
    /// Thrust over the burn as (fraction of burn time, fraction of rated thrust) pairs. Solid
    /// motors can't throttle, so this is their grain's thrust curve. Mass flow follows thrust.
    #[serde(default)]
    pub thrust_curve: Vec<[f64; 2]>,
    /// Nozzles canted outward from the core's axis, deg (the thrust lost is the cosine).
    #[serde(default)]
    pub cant_deg: f64,
    /// How long solids burn on the pad before the vehicle rises, s. Liquid boosters light with the
    /// core and, as its propellant is, theirs is counted from liftoff.
    #[serde(default)]
    pub lit_before_liftoff: f64,
    /// Drag of each falling engines first, for liquid boosters built to fly back (grid fins and
    /// legs, as the first stage's `booster_descent_drag`). Only these can be recovered.
    #[serde(default)]
    pub descent_drag: Option<DragCurve>,
    /// Lift-to-drag ratio each can trim to with its grid fins on the way back.
    #[serde(default)]
    pub lift_to_drag: f64,
}

fn one_engine() -> u32 {
    1
}

impl SideBoosterSpec {
    pub fn burn_curve(&self) -> BurnCurve {
        BurnCurve::new(&self.thrust_curve)
    }

    /// Liquid boosters throttle and shut down when told to; solid motors burn out.
    pub fn liquid(&self) -> bool {
        self.engine.propellant != Propellant::Solid
    }

    /// Propellant each has burnt by liftoff, kg.
    pub fn burnt_by_liftoff(&self) -> f64 {
        if self.liquid() {
            return 0.0;
        }
        let curve = self.burn_curve();
        let rate =
            |burnt: f64| self.engine.mass_flow() * self.engine_count as f64 * curve.level(burnt / self.propellant);
        let dt = 0.01;
        let mut burnt = 0.0;
        for _ in 0..(self.lit_before_liftoff / dt).round() as usize {
            burnt += rate(burnt + 0.5 * dt * rate(burnt)) * dt;
        }
        burnt
    }
}

/// A solid motor's thrust curve looked up by the share of its propellant burnt, which is what the
/// propellant left in flight gives. Mass flow follows thrust, so the share burnt at a time is the
/// area under the curve so far. Thrust is linear in time between the curve's points, so on each
/// segment it goes as the square root of the area burnt, F² = F₀² + 2kA for slope k: taken as
/// linear in the area instead, a tail-off to nothing becomes an exponential decay that only
/// fades, and burnout comes seconds late.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BurnCurve {
    /// (fraction of burn time, fraction of rated thrust).
    points: Vec<[f64; 2]>,
    /// The area under the curve up to each point, in the curve's units.
    area: Vec<f64>,
}

impl BurnCurve {
    pub fn new(points: &[[f64; 2]]) -> Self {
        let mut area = vec![0.0];
        for w in points.windows(2) {
            let last = area[area.len() - 1];
            area.push(last + 0.5 * (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]));
        }
        Self {
            points: points.to_vec(),
            area,
        }
    }

    /// Thrust as a fraction of rated with `burnt` of the propellant gone: full thrust without a
    /// curve.
    pub fn level(&self, burnt: f64) -> f64 {
        let p = &self.points;
        match p.len() {
            0 => return 1.0,
            1 => return p[0][1],
            _ => {}
        }
        let total = self.area[self.area.len() - 1];
        if burnt <= 0.0 || total <= 0.0 {
            return p[0][1];
        }
        let a = burnt.min(1.0) * total;
        // The segment the area falls in: the first point the area reaches no further than ends it.
        let end = self.area.partition_point(|&x| x < a).clamp(1, p.len() - 1);
        let ([t0, f0], [t1, f1]) = (p[end - 1], p[end]);
        if t1 <= t0 {
            return f1;
        }
        let k = (f1 - f0) / (t1 - t0);
        (f0 * f0 + 2.0 * k * (a - self.area[end - 1])).max(0.0).sqrt()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FairingSpec {
    /// Both halves together, kg.
    pub mass: f64,
    pub diameter: f64,
    pub length: f64,
    /// The fairing covers the top stage too and sits on the one below it, rather than on top of
    /// it: Atlas V's 5-m fairing covers Centaur, Electron's its kick stage.
    #[serde(default)]
    pub encloses_upper_stage: bool,
    /// The halves come down under parafoils to be caught or fished out, rather than falling.
    #[serde(default)]
    pub recovered: bool,
    #[serde(default)]
    pub finish: Finish,
}

/// Drag coefficient against Mach number, on the vehicle's largest cross-section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DragCurve {
    /// (Mach, Cd) pairs in increasing Mach.
    pub points: Vec<[f64; 2]>,
}

/// Linear interpolation through (x, y) points in increasing x, held flat past either end; 0 with
/// no points.
pub fn interpolate(points: &[[f64; 2]], x: f64) -> f64 {
    let Some(first) = points.first() else {
        return 0.0;
    };
    if x <= first[0] {
        return first[1];
    }
    for w in points.windows(2) {
        let ([x0, y0], [x1, y1]) = (w[0], w[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    points[points.len() - 1][1]
}

impl DragCurve {
    pub fn cd(&self, mach: f64) -> f64 {
        interpolate(&self.points, mach)
    }

    pub fn constant(cd: f64) -> Self {
        Self {
            points: vec![[0.0, cd]],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleSpec {
    pub id: String,
    pub name: String,
    pub provider: String,
    #[serde(default)]
    pub description: String,
    /// Bottom to top.
    pub stages: Vec<StageSpec>,
    #[serde(default)]
    pub side_boosters: Option<SideBoosterSpec>,
    /// None: the payload rides uncovered on top of the upper stage, as Dragon does.
    #[serde(default)]
    pub fairing: Option<FairingSpec>,
    /// Drag of the whole vehicle flying nose first.
    pub ascent_drag: DragCurve,
    /// Drag of a first stage built to fly back, falling engines first (grid fins out). Only
    /// these boosters can be recovered.
    #[serde(default)]
    pub booster_descent_drag: Option<DragCurve>,
    /// Lift-to-drag ratio the recovered booster can trim to with its grid fins.
    #[serde(default)]
    pub booster_lift_to_drag: f64,
    /// Drag of an upper stage built to come back from orbit, falling belly first, on its
    /// planform (length × diameter).
    #[serde(default)]
    pub upper_descent_drag: Option<DragCurve>,
    /// Lift-to-drag ratio its flaps trim it to coming back: through entry, hypersonic, and
    /// falling belly first once subsonic.
    #[serde(default)]
    pub upper_lift_to_drag: [f64; 2],
    /// Upper stage tumbling or flying in the open after fairing separation.
    #[serde(default)]
    pub flight_profile: FlightProfile,
}

impl VehicleSpec {
    pub fn liftoff_mass(&self, payload: f64) -> f64 {
        self.stages.iter().map(StageSpec::wet_mass).sum::<f64>()
            + self.side_boosters.as_ref().map_or(0.0, |b| {
                (b.dry_mass + b.propellant - b.burnt_by_liftoff()) * b.count as f64
            })
            + self.fairing_mass()
            + payload
    }

    pub fn fairing_mass(&self) -> f64 {
        self.fairing.as_ref().map_or(0.0, |f| f.mass)
    }

    /// Diameter of the nose: the fairing, or the payload itself when it flies uncovered.
    pub fn nose_diameter(&self, payload: &PayloadSpec) -> f64 {
        self.fairing.as_ref().map_or_else(|| payload.diameter(), |f| f.diameter)
    }

    pub fn reference_area(&self, payload: &PayloadSpec) -> f64 {
        self.reference_area_from(0, payload)
    }

    /// Cross-section of the stack from stage `base` up, m²: its widest stage or its nose.
    pub fn reference_area_from(&self, base: usize, payload: &PayloadSpec) -> f64 {
        let d = self.stages[base..]
            .iter()
            .map(|s| s.diameter)
            .fold(0.0, f64::max)
            .max(self.nose_diameter(payload));
        std::f64::consts::PI * d * d / 4.0
    }

    /// How stage `k` (from 1) parts from the one below and lights: its own staging, or the
    /// flight profile's.
    pub fn staging(&self, k: usize) -> Staging {
        let p = &self.flight_profile;
        self.stages[k].staging.unwrap_or(Staging {
            separation_delay: p.separation_delay,
            ignition_delay: p.ignition_delay,
            separation_dv: p.separation_dv,
        })
    }

    /// Mass of stages `from..` fuelled, kg.
    pub fn wet_mass_from(&self, from: usize) -> f64 {
        self.stages[from..].iter().map(StageSpec::wet_mass).sum()
    }
}

/// How the vehicle flies: the parts of the flight program that belong to the vehicle rather than
/// to one mission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FlightProfile {
    /// Time of the pitch-over (kick) start after liftoff, s.
    pub pitch_kick_time: f64,
    /// How long the kick takes, s.
    pub pitch_kick_duration: f64,
    /// Pitch-over angle, deg, when the vehicle's open-loop program is known; otherwise it's
    /// solved so the gravity turn reaches the cutoff altitude.
    #[serde(default)]
    pub pitch_kick_deg: Option<f64>,
    /// Closed-loop guidance takes over the first stage this long after strap-on separation (or
    /// liftoff, without strap-ons), s. Without it the first stage flies a gravity turn to cutoff.
    #[serde(default)]
    pub booster_guidance_after: Option<f64>,
    /// First-stage throttle schedule as (time after liftoff, throttle) steps, e.g. a bucket
    /// through max-Q. Empty means full throttle.
    pub throttle_schedule: Vec<[f64; 2]>,
    /// The first stage's schedule while liquid strap-ons burn alongside it, in its place: Falcon
    /// Heavy's centre core throttles back to save propellant for after the side boosters go.
    /// Empty means `throttle_schedule` throughout.
    #[serde(default)]
    pub core_throttle_with_strap_ons: Vec<[f64; 2]>,
    /// Liquid strap-ons' throttle schedule, the same way. Empty means full throttle.
    #[serde(default)]
    pub strap_on_throttle_schedule: Vec<[f64; 2]>,
    /// Liquid strap-on cutoff to their separation, s; solids go as they burn out.
    #[serde(default)]
    pub strap_on_separation_delay: f64,
    /// First-stage acceleration limit, g (throttles down near burnout).
    pub max_accel_g: f64,
    /// First-stage acceleration limit while the fairing is still on, g: Atlas V's 500 series
    /// holds 2.5 g until it drops the fairing during the booster phase.
    #[serde(default)]
    pub max_accel_g_with_fairing: Option<f64>,
    /// First-stage dynamic-pressure limit, kPa: the engines throttle back to hold it through
    /// max-Q, during the gravity turn.
    #[serde(default)]
    pub max_q_kpa: Option<f64>,
    /// Upper-stage acceleration limit, g.
    pub upper_max_accel_g: f64,
    /// Altitude the kick is tuned to reach at first-stage cutoff, km. The kick angle is solved
    /// so the gravity turn arrives there.
    pub meco_altitude_km: f64,
    /// Main engine cutoff to stage separation, s.
    pub separation_delay: f64,
    /// Separation to upper-stage ignition, s.
    pub ignition_delay: f64,
    /// The fairing is jettisoned once free-molecular heating (½ρv³) falls below this, W/m².
    pub fairing_heating_limit: f64,
    /// The fairing stays on through the first-stage burn and goes no sooner than this long after
    /// upper-stage ignition, s (Vulcan drops it 8 s into the Centaur's first burn). Without it the
    /// fairing goes as soon as heating allows, during either stage's burn.
    #[serde(default)]
    pub fairing_after_ignition: Option<f64>,
    /// Separation impulse between stages, m/s (pushers).
    pub separation_dv: f64,
    /// Hot staging: this many first-stage engines burn on at their lowest throttle from cutoff
    /// through separation, the upper stage lighting against them as it goes, and on through the
    /// booster's turn back: Super Heavy keeps its inner five. 0 for cold staging.
    #[serde(default)]
    pub hot_staging_engines: u32,
    /// How long the first stage's engines run held down on the pad before it's released, s.
    #[serde(default = "hold_down")]
    pub hold_down: f64,
}

/// Liquid first stages run a few seconds on the hold-downs while their engines come up to thrust
/// and are checked: Falcon 9's three.
fn hold_down() -> f64 {
    3.0
}

impl Default for FlightProfile {
    fn default() -> Self {
        Self {
            pitch_kick_time: 10.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: None,
            booster_guidance_after: None,
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            max_accel_g: 6.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            meco_altitude_km: 65.0,
            separation_delay: 3.0,
            ignition_delay: 7.0,
            fairing_heating_limit: 1_135.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            hold_down: hold_down(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElectricPropulsion {
    pub name: String,
    /// Thrust, N.
    pub thrust: f64,
    pub isp: f64,
    pub propellant: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayloadSpec {
    pub id: String,
    pub name: String,
    pub operator: String,
    /// Mass of one satellite, kg.
    pub mass: f64,
    pub count: u32,
    /// Dispenser or adapter that stays on the upper stage, kg.
    #[serde(default)]
    pub adapter_mass: f64,
    /// Body size (length, width, height), m, for drawing and drag.
    pub size: [f64; 3],
    /// Area facing the flow on orbit, m^2, and its drag coefficient.
    pub drag_area: f64,
    #[serde(default = "default_sat_cd")]
    pub drag_cd: f64,
    /// Relative speed the satellites drift apart at after release, m/s.
    #[serde(default)]
    pub separation_speed: f64,
    #[serde(default)]
    pub propulsion: Option<ElectricPropulsion>,
    /// Operational orbit the satellites raise themselves to, km.
    #[serde(default)]
    pub operational_altitude_km: Option<f64>,
    #[serde(default)]
    pub shape: PayloadShape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PayloadShape {
    /// Carried inside a fairing; `size` is the bus without its solar arrays.
    #[default]
    Satellite,
    /// A capsule on its service section, flying uncovered on top of the upper stage; `size` is
    /// (diameter, diameter, height).
    Capsule,
}

fn default_sat_cd() -> f64 {
    2.2
}

impl PayloadSpec {
    pub fn total_mass(&self) -> f64 {
        self.mass * self.count as f64 + self.adapter_mass
    }

    pub fn diameter(&self) -> f64 {
        self.size[0].max(self.size[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thrust_falls_with_pressure() {
        let e = EngineSpec {
            propellant: Propellant::Kerolox,
            nozzle: crate::catalog::merlin_1d().nozzle,
            name: "test".into(),
            thrust_vac: 914_000.0,
            isp_vac: 311.0,
            thrust_sl: Some(845_000.0),
            throttle_min: 0.4,
            throttle_max: 1.0,
            throttle_min_sl: None,
            skirt: None,
        };
        assert!((e.thrust(1.0, P_SL) - 845_000.0).abs() < 1e-6);
        assert!((e.thrust(1.0, 0.0) - 914_000.0).abs() < 1e-6);
        assert!((e.isp_sl() - 287.5).abs() < 0.1);
    }

    #[test]
    fn drag_curve_interpolates() {
        let c = DragCurve {
            points: vec![[0.0, 0.3], [1.0, 0.5], [2.0, 0.4]],
        };
        assert_eq!(c.cd(0.5), 0.4);
        assert_eq!(c.cd(5.0), 0.4);
        assert_eq!(c.cd(-1.0), 0.3);
    }

    #[test]
    fn burning_by_propellant_gives_back_the_curve_in_time() {
        let points = [[0.0, 0.9], [0.1, 1.0], [0.8, 0.6], [0.95, 0.3], [1.0, 0.0]];
        let curve = BurnCurve::new(&points);
        let total = curve.area[curve.area.len() - 1];
        // Mass flow follows thrust: d(burnt)/dt = F / (area under the whole curve).
        let rate = |b: f64| curve.level(b) / total;
        let (mut t, mut b, h) = (0.0, 0.0, 1e-4);
        while curve.level(b) > 0.005 {
            let k1 = rate(b);
            let k2 = rate(b + 0.5 * h * k1);
            let k3 = rate(b + 0.5 * h * k2);
            let k4 = rate(b + h * k3);
            b += h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
            t += h;
            assert!((curve.level(b) - interpolate(&points, t)).abs() < 1e-3, "at {t}");
        }
        // The tail falls from 0.3 to nothing over the last 5% of the burn and crosses 0.005 at
        // 0.99917.
        assert!((t - 0.99917).abs() < 2e-4, "burnt out at {t}");
        assert_eq!(BurnCurve::default().level(0.5), 1.0);
        assert_eq!(curve.level(1.5), 0.0);
    }

    #[test]
    fn solids_lit_on_the_pad_rise_lighter() {
        let mut b = SideBoosterSpec {
            name: "test".into(),
            count: 2,
            dry_mass: 5_000.0,
            propellant: 40_000.0,
            engine: EngineSpec {
                name: "test".into(),
                propellant: Propellant::Solid,
                nozzle: crate::catalog::gem63(1).engine.nozzle,
                thrust_vac: 1_000_000.0,
                isp_vac: 250.0,
                thrust_sl: None,
                throttle_min: 1.0,
                throttle_max: 1.0,
                throttle_min_sl: None,
                skirt: None,
            },
            engine_count: 1,
            diameter: 1.6,
            length: 20.0,
            thrust_curve: vec![[0.0, 0.5], [1.0, 0.5]],
            cant_deg: 0.0,
            lit_before_liftoff: 0.0,
            descent_drag: None,
            lift_to_drag: 0.0,
        };
        assert_eq!(b.burnt_by_liftoff(), 0.0);
        b.lit_before_liftoff = 1.2;
        let flow = 0.5 * b.engine.mass_flow();
        assert!((b.burnt_by_liftoff() - 1.2 * flow).abs() < 1e-6);
    }
}
