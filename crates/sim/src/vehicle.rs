//! Vehicles and payloads as data. Everything here is (de)serializable so the web app can edit
//! a preset or define a custom rocket without code changes.

use crate::constants::{G0, P_SL};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSpec {
    pub name: String,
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

    /// Thrust of one engine at a throttle setting and ambient pressure, N.
    pub fn thrust(&self, throttle: f64, ambient: f64) -> f64 {
        (self.thrust_vac * throttle - ambient * self.exit_area()).max(0.0)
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
}

impl StageSpec {
    pub fn wet_mass(&self) -> f64 {
        self.dry_mass + self.propellant
    }

    pub fn thrust_vac(&self) -> f64 {
        self.engine.thrust_vac * self.engine_count as f64
    }

    pub fn thrust_sl(&self) -> f64 {
        self.engine.thrust(1.0, P_SL) * self.engine_count as f64
    }

    /// Burn time at full thrust, s.
    pub fn burn_time(&self) -> f64 {
        self.propellant / (self.engine.mass_flow() * self.engine_count as f64)
    }
}

/// Strap-on boosters that burn alongside the first stage and are dropped at burnout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideBoosterSpec {
    pub name: String,
    pub count: u32,
    /// Per booster.
    pub dry_mass: f64,
    pub propellant: f64,
    pub engine: EngineSpec,
    pub diameter: f64,
    pub length: f64,
    /// Thrust over the burn as (fraction of burn time, fraction of rated thrust) pairs. Solid
    /// motors can't throttle, so this is their grain's thrust curve. Mass flow follows thrust.
    #[serde(default)]
    pub thrust_curve: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FairingSpec {
    /// Both halves together, kg.
    pub mass: f64,
    pub diameter: f64,
    pub length: f64,
}

/// Drag coefficient against Mach number, on the vehicle's largest cross-section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DragCurve {
    /// (Mach, Cd) pairs in increasing Mach.
    pub points: Vec<[f64; 2]>,
}

impl DragCurve {
    pub fn cd(&self, mach: f64) -> f64 {
        let p = &self.points;
        if p.is_empty() {
            return 0.0;
        }
        if mach <= p[0][0] {
            return p[0][1];
        }
        for w in p.windows(2) {
            let ([m0, c0], [m1, c1]) = (w[0], w[1]);
            if mach <= m1 {
                return c0 + (c1 - c0) * (mach - m0) / (m1 - m0);
            }
        }
        p[p.len() - 1][1]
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
    pub fairing: FairingSpec,
    /// Drag of the whole vehicle flying nose first.
    pub ascent_drag: DragCurve,
    /// Drag of a recovered first stage falling engines first (grid fins out).
    #[serde(default)]
    pub booster_descent_drag: Option<DragCurve>,
    /// Lift-to-drag ratio the recovered booster can trim to with its grid fins.
    #[serde(default)]
    pub booster_lift_to_drag: f64,
    /// Upper stage tumbling or flying in the open after fairing separation.
    #[serde(default)]
    pub flight_profile: FlightProfile,
}

impl VehicleSpec {
    pub fn liftoff_mass(&self, payload: f64) -> f64 {
        self.stages.iter().map(StageSpec::wet_mass).sum::<f64>()
            + self
                .side_boosters
                .as_ref()
                .map_or(0.0, |b| (b.dry_mass + b.propellant) * b.count as f64)
            + self.fairing.mass
            + payload
    }

    pub fn reference_area(&self) -> f64 {
        let d = self
            .stages
            .iter()
            .map(|s| s.diameter)
            .fold(0.0, f64::max)
            .max(self.fairing.diameter);
        std::f64::consts::PI * d * d / 4.0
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
    /// First-stage throttle schedule as (time after liftoff, throttle) steps, e.g. a bucket
    /// through max-Q. Empty means full throttle.
    pub throttle_schedule: Vec<[f64; 2]>,
    /// First-stage acceleration limit, g (throttles down near burnout).
    pub max_accel_g: f64,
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
    /// Separation impulse between stages, m/s (pushers).
    pub separation_dv: f64,
}

impl Default for FlightProfile {
    fn default() -> Self {
        Self {
            pitch_kick_time: 10.0,
            pitch_kick_duration: 8.0,
            throttle_schedule: Vec::new(),
            max_accel_g: 6.0,
            upper_max_accel_g: 6.0,
            meco_altitude_km: 65.0,
            separation_delay: 3.0,
            ignition_delay: 7.0,
            fairing_heating_limit: 1_135.0,
            separation_dv: 1.0,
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
}

fn default_sat_cd() -> f64 {
    2.2
}

impl PayloadSpec {
    pub fn total_mass(&self) -> f64 {
        self.mass * self.count as f64 + self.adapter_mass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thrust_falls_with_pressure() {
        let e = EngineSpec {
            name: "test".into(),
            thrust_vac: 914_000.0,
            isp_vac: 311.0,
            thrust_sl: Some(845_000.0),
            throttle_min: 0.4,
            throttle_max: 1.0,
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
}
