//! Equations of motion for one body: gravity, thrust (with back-pressure loss), aerodynamic drag
//! and lift, and propellant flow, integrated with classical RK4.

use crate::atmosphere::{Atmosphere, AtmosphereState};
use crate::constants::OMEGA_EARTH;
use crate::frames::{OMEGA_VEC, ecef_to_geodetic, enu_basis, relative_velocity};
use crate::gravity::GravityModel;
use crate::time::Epoch;
use crate::vehicle::{BurnCurve, DragCurve, EngineGroup, EngineSpec};
use glam::{DQuat, DVec3};

/// The physical world bodies move in.
#[derive(Clone, Debug)]
pub struct Environment {
    pub gravity: GravityModel,
    /// Liftoff epoch (t = 0).
    pub epoch: Epoch,
    /// Earth rotation angle at t = 0, rad.
    pub theta0: f64,
    /// The air at launch.
    pub atmosphere: Atmosphere,
    /// The air on a later day a stage comes back down through, and the mission time it takes over
    /// from the launch's.
    pub later: Option<(f64, Atmosphere)>,
}

impl Environment {
    pub fn new(epoch: Epoch) -> Self {
        Self {
            gravity: GravityModel::default(),
            epoch,
            theta0: epoch.gmst(),
            atmosphere: Atmosphere::default(),
            later: None,
        }
    }

    /// The air at mission time `t`.
    pub fn air(&self, t: f64) -> &Atmosphere {
        match &self.later {
            Some((from, air)) if t >= *from => air,
            _ => &self.atmosphere,
        }
    }

    /// Velocity relative to the air at mission time `t`: the Earth's rotation and the wind taken
    /// out.
    pub fn air_velocity(&self, t: f64, r: DVec3, v: DVec3) -> DVec3 {
        let (_, _, alt, east, north, _) = local_frame(r);
        self.air_velocity_in(t, r, v, alt, east, north)
    }

    fn air_velocity_in(&self, t: f64, r: DVec3, v: DVec3, alt: f64, east: DVec3, north: DVec3) -> DVec3 {
        let (we, wn) = self.air(t).wind(alt.max(0.0));
        relative_velocity(r, v) - east * we - north * wn
    }

    /// Earth rotation angle at mission time `t`.
    pub fn theta(&self, t: f64) -> f64 {
        self.theta0 + OMEGA_EARTH * t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Inertial position and velocity.
    pub r: DVec3,
    pub v: DVec3,
    /// Propellant left in the burning core stage, kg.
    pub prop: f64,
    /// Propellant left in strap-on boosters, kg (all of them together).
    pub aux: f64,
}

/// Where the thrust (and the vehicle's long axis) points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steering {
    /// A fixed inertial direction.
    Inertial(DVec3),
    /// Pitch from local vertical and azimuth from north, both rad, in the local horizon frame.
    PitchAzimuth { pitch: f64, azimuth: f64 },
    /// Along the velocity relative to the ground.
    Prograde,
    /// Along the velocity relative to the ground, held in the plane of a great circle that turns
    /// with the Earth (`normal` its pole at t = 0, inertial): a gravity turn kept on its launch
    /// azimuth, as a first stage's pitch program flies in the plane its roll program set.
    PlanePrograde { normal: DVec3 },
    /// Against the velocity relative to the ground.
    Retrograde,
    /// Along inertial velocity.
    InertialPrograde,
    /// Against inertial velocity.
    InertialRetrograde,
    /// u(t) ∝ λ + λ̇ (t − t_ref): the linear-tangent law of optimal powered flight.
    LinearTangent {
        lambda: DVec3,
        lambda_dot: DVec3,
        t_ref: f64,
    },
    /// An explicit inertial direction blended toward retrograde with a lateral tilt vector.
    RetrogradeWithTilt(DVec3),
}

/// Controls held over an integration step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Command {
    pub throttle: f64,
    pub engines: u32,
    pub steering: Steering,
    /// Aerodynamic control acceleration (grid fins, lift), inertial, m/s^2.
    pub aero_accel: DVec3,
    /// Throttle of liquid strap-ons, 0 once they've shut down; solids ignore it.
    pub strap_throttle: f64,
    /// The stage's vacuum engines burn alongside, at the same throttle, where it has them.
    pub vacuum: bool,
}

impl Command {
    pub fn coast(steering: Steering) -> Self {
        Self {
            throttle: 0.0,
            engines: 0,
            steering,
            aero_accel: DVec3::ZERO,
            strap_throttle: 1.0,
            vacuum: false,
        }
    }

    /// A burn on `engines` of the main engines and, where the stage has them, all its vacuum
    /// engines.
    pub fn burn(engines: u32, throttle: f64, steering: Steering) -> Self {
        Self {
            throttle,
            engines,
            steering,
            aero_accel: DVec3::ZERO,
            strap_throttle: 1.0,
            vacuum: true,
        }
    }

    /// The same burn on the main engines alone.
    pub fn without_vacuum(self) -> Self {
        Self { vacuum: false, ..self }
    }
}

/// Strap-on boosters burning alongside the core. Solids can't throttle and follow their thrust
/// curve, indexed by how much of their propellant is gone; liquids run at the command's
/// `strap_throttle`.
#[derive(Clone, Debug)]
pub struct StrapOns {
    pub engine: EngineSpec,
    /// Engines on all the boosters together.
    pub count: u32,
    pub liquid: bool,
    /// Propellant of all boosters at ignition, kg.
    pub propellant: f64,
    pub curve: BurnCurve,
    /// Share of the thrust along the core's axis (cosine of the nozzle cant).
    pub axial: f64,
    /// Frontal area of all the boosters, m²: it adds to the body's drag area while they're on.
    pub area: f64,
}

impl StrapOns {
    /// Thrust as a share of rated with `aux` kg left, at the strap-on throttle `throttle`.
    pub fn level(&self, aux: f64, throttle: f64) -> f64 {
        if aux <= 0.0 {
            return 0.0;
        }
        if self.liquid {
            return throttle;
        }
        self.curve.level(1.0 - aux / self.propellant)
    }

    /// Propellant they burn at `level`, kg/s.
    pub fn mass_flow(&self, level: f64) -> f64 {
        self.engine.mass_flow() * level * self.count as f64
    }
}

/// The parts of a body that set its mass, thrust and drag.
#[derive(Clone, Debug)]
pub struct BodyConfig {
    /// Mass besides the burning propellant, kg.
    pub fixed_mass: f64,
    pub engine: Option<EngineSpec>,
    /// Vacuum engines beside the main ones, lit by commands that ask for them.
    pub vacuum_engines: Option<EngineGroup>,
    pub strap_ons: Option<StrapOns>,
    pub drag: DragCurve,
    pub ref_area: f64,
}

impl BodyConfig {
    pub fn mass(&self, s: &State) -> f64 {
        self.fixed_mass + s.prop.max(0.0) + s.aux.max(0.0)
    }

    /// The area the drag coefficient applies to, m²: strap-on boosters add theirs.
    pub fn drag_area(&self) -> f64 {
        self.ref_area + self.strap_ons.as_ref().map_or(0.0, |so| so.area)
    }

    pub fn coasting(fixed_mass: f64, drag: DragCurve, ref_area: f64) -> Self {
        Self {
            fixed_mass,
            engine: None,
            vacuum_engines: None,
            strap_ons: None,
            drag,
            ref_area,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Derivative {
    pub dr: DVec3,
    pub dv: DVec3,
    pub dprop: f64,
    pub daux: f64,
}

/// Everything worth recording about a body at an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diagnostics {
    pub lat: f64,
    pub lon_inertial: f64,
    pub alt: f64,
    pub atm: AtmosphereState,
    /// Velocity relative to the ground (the air's is in `q` and `mach`).
    pub v_rel: DVec3,
    pub mach: f64,
    pub q: f64,
    pub thrust: f64,
    pub throttle: f64,
    pub engines: u32,
    pub vacuum_engines: u32,
    /// Strap-on thrust level, a fraction of rated.
    pub strap_on: f64,
    pub mass: f64,
    /// Non-gravitational acceleration (what an accelerometer reads), m/s^2.
    pub sensed: DVec3,
    pub attitude: DVec3,
    pub gravity: DVec3,
}

pub fn local_frame(r: DVec3) -> (f64, f64, f64, DVec3, DVec3, DVec3) {
    // Geodetic latitude and height don't depend on longitude, so the inertial vector can be used
    // directly; its "longitude" is then the inertial one, which is what the ENU basis needs here.
    let g = ecef_to_geodetic(r);
    let (e, n, u) = enu_basis(g.lat, g.lon);
    (g.lat, g.lon, g.alt, e, n, u)
}

/// `x` without its component along the pole `normal` (inertial at t = 0) of a great circle fixed
/// to the Earth, at mission time `t`.
pub fn in_plane(x: DVec3, normal: DVec3, t: f64) -> DVec3 {
    let n = DQuat::from_rotation_z(OMEGA_EARTH * t) * normal;
    x - n * x.dot(n)
}

pub fn steering_direction(steering: &Steering, t: f64, r: DVec3, v: DVec3) -> DVec3 {
    match *steering {
        Steering::Inertial(d) => d.normalize_or(DVec3::Z),
        Steering::PitchAzimuth { pitch, azimuth } => {
            let (_, _, _, e, n, u) = local_frame(r);
            let (sp, cp) = pitch.sin_cos();
            let (sa, ca) = azimuth.sin_cos();
            (u * cp + (n * ca + e * sa) * sp).normalize()
        }
        Steering::Prograde => relative_velocity(r, v).normalize_or(r.normalize()),
        Steering::PlanePrograde { normal } => in_plane(relative_velocity(r, v), normal, t).normalize_or(r.normalize()),
        Steering::Retrograde => -relative_velocity(r, v).normalize_or(r.normalize()),
        Steering::InertialPrograde => v.normalize_or(r.normalize()),
        Steering::InertialRetrograde => -v.normalize_or(r.normalize()),
        Steering::LinearTangent {
            lambda,
            lambda_dot,
            t_ref,
        } => (lambda + lambda_dot * (t - t_ref)).normalize_or(lambda),
        Steering::RetrogradeWithTilt(tilt) => {
            (-relative_velocity(r, v).normalize_or(r.normalize()) + tilt).normalize_or(r.normalize())
        }
    }
}

pub fn evaluate(env: &Environment, cfg: &BodyConfig, cmd: &Command, t: f64, s: &State) -> (Derivative, Diagnostics) {
    let mass = cfg.mass(s);
    let (lat, lon, alt, east, north, _) = local_frame(s.r);
    let atm = env.air(t).at(alt.max(0.0));
    let v_rel = s.v - OMEGA_VEC.cross(s.r);
    let v_air = env.air_velocity_in(t, s.r, s.v, alt, east, north);
    let speed = v_air.length();
    let mach = if atm.speed_of_sound > 0.0 {
        speed / atm.speed_of_sound
    } else {
        0.0
    };
    let q = 0.5 * atm.density * speed * speed;
    // Steering follows the path over the ground; the wind puts the air at an angle to it.
    let attitude = steering_direction(&cmd.steering, t, s.r, s.v);

    let (mut thrust, mut mdot) = match (&cfg.engine, cmd.engines > 0 && cmd.throttle > 0.0 && s.prop > 0.0) {
        (Some(engine), true) => {
            let n = cmd.engines as f64;
            (
                engine.thrust(cmd.throttle, atm.pressure) * n,
                engine.mass_flow() * cmd.throttle * n,
            )
        }
        _ => (0.0, 0.0),
    };
    let vacuum_lit = match &cfg.vacuum_engines {
        Some(g) if cmd.vacuum && mdot > 0.0 => {
            thrust += g.engine.thrust(cmd.throttle, atm.pressure) * g.count as f64;
            mdot += g.engine.mass_flow() * cmd.throttle * g.count as f64;
            g.count
        }
        _ => 0,
    };
    let mut aux_flow = 0.0;
    let mut strap_on = 0.0;
    if let Some(so) = &cfg.strap_ons {
        let level = so.level(s.aux, cmd.strap_throttle);
        if level > 0.0 {
            strap_on = level;
            thrust += so.engine.thrust(level, atm.pressure) * so.count as f64 * so.axial;
            aux_flow = so.mass_flow(level);
        }
    }

    let drag = if speed > 1e-9 {
        -v_air / speed * (q * cfg.drag.cd(mach) * cfg.drag_area())
    } else {
        DVec3::ZERO
    };
    let gravity = env.gravity.acceleration(s.r);
    let sensed = (attitude * thrust + drag) / mass + cmd.aero_accel;
    let deriv = Derivative {
        dr: s.v,
        dv: gravity + sensed,
        dprop: -mdot,
        daux: -aux_flow,
    };
    let diag = Diagnostics {
        lat,
        lon_inertial: lon,
        alt,
        atm,
        v_rel,
        mach,
        q,
        thrust,
        throttle: if mdot > 0.0 { cmd.throttle } else { 0.0 },
        engines: if mdot > 0.0 { cmd.engines } else { 0 },
        vacuum_engines: vacuum_lit,
        strap_on,
        mass,
        sensed,
        attitude,
        gravity,
    };
    (deriv, diag)
}

/// Mass flow (kg/s) a command draws.
pub fn mass_flow(cfg: &BodyConfig, cmd: &Command) -> f64 {
    match &cfg.engine {
        Some(e) if cmd.engines > 0 && cmd.throttle > 0.0 => {
            let vacuum = match &cfg.vacuum_engines {
                Some(g) if cmd.vacuum => g.engine.mass_flow() * g.count as f64,
                _ => 0.0,
            };
            (e.mass_flow() * cmd.engines as f64 + vacuum) * cmd.throttle
        }
        _ => 0.0,
    }
}

fn add(s: &State, d: &Derivative, h: f64) -> State {
    State {
        r: s.r + d.dr * h,
        v: s.v + d.dv * h,
        prop: s.prop + d.dprop * h,
        aux: s.aux + d.daux * h,
    }
}

/// One classical Runge–Kutta step.
pub fn rk4(env: &Environment, cfg: &BodyConfig, cmd: &Command, t: f64, s: &State, h: f64) -> State {
    let (k1, _) = evaluate(env, cfg, cmd, t, s);
    let (k2, _) = evaluate(env, cfg, cmd, t + h / 2.0, &add(s, &k1, h / 2.0));
    let (k3, _) = evaluate(env, cfg, cmd, t + h / 2.0, &add(s, &k2, h / 2.0));
    let (k4, _) = evaluate(env, cfg, cmd, t + h, &add(s, &k3, h));
    State {
        r: s.r + (k1.dr + 2.0 * k2.dr + 2.0 * k3.dr + k4.dr) * (h / 6.0),
        v: s.v + (k1.dv + 2.0 * k2.dv + 2.0 * k3.dv + k4.dv) * (h / 6.0),
        prop: (s.prop + (k1.dprop + 2.0 * k2.dprop + 2.0 * k3.dprop + k4.dprop) * (h / 6.0)).max(0.0),
        aux: (s.aux + (k1.daux + 2.0 * k2.daux + 2.0 * k3.daux + k4.daux) * (h / 6.0)).max(0.0),
    }
}

/// A step that ends exactly when the propellant runs out, if it would within `h`.
pub fn step_to_depletion(cfg: &BodyConfig, cmd: &Command, s: &State, h: f64, reserve: f64) -> (f64, bool) {
    let mdot = mass_flow(cfg, cmd);
    if mdot <= 0.0 {
        return (h, false);
    }
    let left = (s.prop - reserve).max(0.0) / mdot;
    if left <= h { (left, true) } else { (h, false) }
}

/// A step that ends exactly when liquid strap-ons are down to `reserve`, if they would be within
/// `h`; solids, which can't be shut down, burn on.
pub fn step_to_strap_cutoff(cfg: &BodyConfig, cmd: &Command, s: &State, h: f64, reserve: f64) -> (f64, bool) {
    let Some(so) = cfg.strap_ons.as_ref().filter(|so| so.liquid) else {
        return (h, false);
    };
    let mdot = so.mass_flow(so.level(s.aux, cmd.strap_throttle));
    if mdot <= 0.0 {
        return (h, false);
    }
    let left = (s.aux - reserve).max(0.0) / mdot;
    if left <= h { (left, true) } else { (h, false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{MU_EARTH, R_EQ};
    use crate::orbit::Elements;

    fn coast_cfg() -> BodyConfig {
        BodyConfig::coasting(1000.0, DragCurve::constant(0.0), 0.0)
    }

    #[test]
    fn two_body_orbit_conserves_energy() {
        let mut env = Environment::new(Epoch::from_j2000_seconds(0.0));
        env.gravity = GravityModel::point_mass();
        let r0 = R_EQ + 500_000.0;
        let v0 = (MU_EARTH / r0).sqrt();
        let mut s = State {
            r: DVec3::new(r0, 0.0, 0.0),
            v: DVec3::new(0.0, v0 * 0.6, v0 * 0.8),
            prop: 0.0,
            aux: 0.0,
        };
        let cfg = coast_cfg();
        let cmd = Command::coast(Steering::InertialPrograde);
        let e0 = 0.5 * s.v.length_squared() - MU_EARTH / s.r.length();
        let period = std::f64::consts::TAU * (r0.powi(3) / MU_EARTH).sqrt();
        let n = (period / 5.0).ceil() as usize;
        let h = period / n as f64;
        for i in 0..n {
            s = rk4(&env, &cfg, &cmd, i as f64 * h, &s, h);
        }
        let e1 = 0.5 * s.v.length_squared() - MU_EARTH / s.r.length();
        assert!(((e1 - e0) / e0).abs() < 1e-9, "energy drift {}", (e1 - e0) / e0);
        assert!((s.r - DVec3::new(r0, 0.0, 0.0)).length() < 1.0, "closure {:?}", s.r);
    }

    #[test]
    fn j2_regresses_the_node_at_the_analytic_rate() {
        // Circular 500 km, 53°: dΩ/dt = -1.5 n J2 (Re/a)^2 cos i.
        let env = Environment::new(Epoch::from_j2000_seconds(0.0));
        let a = R_EQ + 500_000.0;
        let el = Elements {
            semi_major_axis: a,
            eccentricity: 0.0,
            inclination: 53.0,
            raan: 0.0,
            arg_perigee: 0.0,
            true_anomaly: 0.0,
            perigee_km: 0.0,
            apogee_km: 0.0,
            period_min: 0.0,
            mean: false,
        };
        let (r, v) = el.to_state(MU_EARTH);
        let mut s = State {
            r,
            v,
            prop: 0.0,
            aux: 0.0,
        };
        let cfg = coast_cfg();
        let cmd = Command::coast(Steering::InertialPrograde);
        let days = 1.0;
        let h = 10.0;
        let steps = (days * 86_400.0 / h) as usize;
        for i in 0..steps {
            s = rk4(&env, &cfg, &cmd, i as f64 * h, &s, h);
        }
        let back = Elements::from_state(s.r, s.v);
        let n = (MU_EARTH / a.powi(3)).sqrt();
        let rate = -1.5 * n * crate::constants::J2 * (R_EQ / a).powi(2) * 53f64.to_radians().cos();
        let expected = (rate * days * 86_400.0).to_degrees();
        let got = crate::orbit::normalize_angle_deg(back.raan);
        // Osculating elements wobble; the mean rate must agree to a few percent.
        assert!((got - expected).abs() < 0.1, "raan {got} expected {expected}");
    }
}
