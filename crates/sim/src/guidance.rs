//! Closed-loop upper-stage guidance.
//!
//! The steering is the linear-tangent law u ∝ λ + λ̇ (t − t₀), the form optimal control gives for
//! a vacuum burn in a uniform field, which is also the form the Shuttle's PEG and its successors
//! fly. Instead of the closed-form PEG approximations, the four steering parameters (pitch and yaw
//! of λ, and their rates) are solved by Newton's method against a numerical prediction of the rest
//! of the burn using the same force model the simulation flies (J2 gravity, residual drag, thrust,
//! mass flow, fairing jettison, the acceleration limit). The engine cuts off when the orbit's
//! energy reaches the target's, so the solve only has to place cutoff at the right radius and
//! flight-path angle, in the right plane. Re-solving every couple of seconds closes the loop.
//!
//! Where the mission leaves the node free, only the plane's inclination is held: the sideways
//! position at cutoff is free, so its costate, the out-of-plane part of λ̇, is zero, and the yaw
//! rate stays at zero while pitch, pitch rate and yaw are solved.
//!
//! The law spans every stage still to burn: guidance that starts in the first stage (Atlas V, once
//! its solids are gone) or in a middle stage solves one law across the rest of that burn, each
//! staging coast and each burn after it, to cutoff in whichever stage reaches the orbit. Where the
//! range sets where the spent first stage comes down, that constraint at staging breaks the law in
//! two, as optimal control has it: the booster flies a linear-tangent law of its own, solved with
//! the rest's to put the stage's impact point there as well, and with its two spare degrees of
//! freedom chosen to leave the most propellant at cutoff.

use crate::constants::MU_EARTH;
use crate::dynamics::{BodyConfig, Command, Environment, State, Steering, mass_flow, rk4};
use crate::frames::eci_to_ecef;
use crate::vehicle::Jettison;
use glam::DVec3;
use std::f64::consts::TAU;

/// Steering parameters: the pitch and yaw of λ and their rates (rad, rad/s), then what the first
/// stage adds to each of the four when its drop point is set.
pub type Params = [f64; 8];

/// Cutoff miss (radius, flight-path angle, then out-of-plane position and velocity, or the
/// inclination alone where the node is free), then the first stage's miss east and north of its
/// drop point.
type Miss = [f64; 6];

/// The parameters solved for the cutoff alone, and with the drop point: the booster's pitch and
/// yaw offsets join them, its rate offsets are what's left to choose. With the node free, the yaw
/// rate stays out.
const INSERTION: [usize; 4] = [0, 1, 2, 3];
const WITH_DROP: [usize; 6] = [0, 1, 2, 3, 4, 6];
const INSERTION_FREE_NODE: [usize; 3] = [0, 1, 2];
const WITH_DROP_FREE_NODE: [usize; 5] = [0, 1, 2, 4, 6];

#[derive(Clone, Copy, Debug)]
pub struct InsertionTarget {
    /// Cutoff radius, m.
    pub radius: f64,
    /// Inertial flight-path angle at cutoff, rad.
    pub fpa: f64,
    /// Specific orbital energy of the target orbit, J/kg.
    pub energy: f64,
    /// Unit normal of the target orbit plane (along angular momentum).
    pub normal: DVec3,
    /// Any node will do: of the plane, only its inclination (the normal's tilt from the pole) is
    /// held.
    pub free_node: bool,
    pub mu: f64,
}

/// What the upper stage burns with.
#[derive(Clone, Debug)]
pub struct UpperStage {
    pub cfg: BodyConfig,
    pub engines: u32,
    pub throttle_max: f64,
    pub throttle_min: f64,
    /// Acceleration limit, m/s^2.
    pub accel_limit: f64,
    /// Lower acceleration limit while the fairing is still on, m/s^2.
    pub accel_limit_with_fairing: Option<f64>,
    /// Fairing still attached.
    pub fairing: Option<Fairing>,
    /// When it lit, s: what its jettisons are timed from.
    pub lit: f64,
    /// What it still has to drop partway through its burn.
    pub jettisons: Vec<Jettison>,
}

impl UpperStage {
    /// What the stage coasts as after cutoff, its fairing long gone.
    pub fn after_cutoff(&self) -> BodyConfig {
        let mut cfg = self.cfg.clone();
        if let Some(f) = &self.fairing {
            cfg.fixed_mass -= f.mass;
        }
        cfg
    }
}

/// A payload fairing still on the stack.
#[derive(Clone, Copy, Debug)]
pub struct Fairing {
    pub mass: f64,
    /// It's jettisoned once free-molecular heating has fallen to this, W/m²,
    pub heating_limit: f64,
    /// and not before this mission time, s.
    pub not_before: f64,
}

/// Free-molecular heating on a surface facing the flow at mission time `t`, ½ρv³ (W/m²): what
/// payload fairings are kept on for.
pub fn fairing_heating(env: &Environment, t: f64, s: &State) -> f64 {
    let alt = crate::frames::ecef_to_geodetic(s.r).alt;
    let v = env.air_velocity(t, s.r, s.v).length();
    0.5 * env.air(t).at(alt).density * v * v * v
}

impl UpperStage {
    /// Throttle that respects the acceleration limit at the current mass (vacuum thrust).
    pub fn throttle(&self, s: &State) -> f64 {
        let Some(engine) = &self.cfg.engine else { return 0.0 };
        let thrust = engine.thrust_vac * self.engines as f64
            + self
                .cfg
                .vacuum_engines
                .as_ref()
                .map_or(0.0, |g| g.engine.thrust_vac * g.count as f64);
        let mass = self.cfg.mass(s);
        let limit = match (self.fairing, self.accel_limit_with_fairing) {
            (Some(_), Some(a)) => a.min(self.accel_limit),
            _ => self.accel_limit,
        };
        (limit * mass / thrust).clamp(self.throttle_min, self.throttle_max)
    }

    /// Drops whatever of its jettisons is due by `t`, and returns them.
    pub fn jettison_due(&mut self, t: f64) -> Vec<Jettison> {
        let lit = self.lit;
        let due = |j: &Jettison| t >= lit + j.after_ignition - 1e-9;
        if !self.jettisons.iter().any(due) {
            return Vec::new();
        }
        let (gone, left) = std::mem::take(&mut self.jettisons).into_iter().partition(due);
        self.jettisons = left;
        for j in &gone {
            self.cfg.fixed_mass -= j.mass;
        }
        gone
    }

    /// Jettisons the fairing once heating has fallen below its limit and its time has come; true
    /// if it went now.
    pub fn drop_fairing_if_due(&mut self, env: &Environment, t: f64, s: &State) -> bool {
        if let Some(f) = self.fairing
            && t >= f.not_before
            && fairing_heating(env, t, s) <= f.heating_limit
        {
            self.cfg.fixed_mass -= f.mass;
            self.fairing = None;
            return true;
        }
        false
    }
}

/// A stage to burn after the one burning now, under the same steering law.
#[derive(Clone, Debug)]
pub struct Later {
    /// It, with everything it carries.
    pub stage: UpperStage,
    /// Cutoff of the stage before it to its ignition, s.
    pub coast: f64,
    /// Its propellant at ignition, kg.
    pub prop: f64,
    /// The fairing, if it's still on, goes no sooner than this long after it lights, s.
    pub fairing_after_ignition: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Radial, downrange and plane-normal unit vectors at the guidance epoch.
    pub radial: DVec3,
    pub downrange: DVec3,
    pub normal: DVec3,
    pub t_ref: f64,
}

impl Frame {
    pub fn new(r: DVec3, normal: DVec3, t_ref: f64) -> Self {
        let radial = r.normalize();
        let normal = (normal - radial * normal.dot(radial)).normalize();
        Self {
            radial,
            downrange: normal.cross(radial),
            normal,
            t_ref,
        }
    }

    /// The upper stage's steering.
    pub fn steering(&self, x: Params) -> Steering {
        let [p, pd, y, yd, ..] = x;
        let lambda = (self.downrange * p.cos() + self.radial * p.sin()) * y.cos() + self.normal * y.sin();
        let lambda_dot = self.radial * pd + self.normal * yd;
        Steering::LinearTangent {
            lambda,
            lambda_dot,
            t_ref: self.t_ref,
        }
    }

    /// The first stage's.
    pub fn booster_steering(&self, x: Params) -> Steering {
        self.steering(std::array::from_fn(|i| if i < 4 { x[i] + x[i + 4] } else { 0.0 }))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Prediction {
    pub state: State,
    pub t: f64,
    /// Whether the target energy was reached before the propellant ran out.
    pub reached: bool,
    /// Where the stage burning now comes down, Earth-fixed, when its drop point is set.
    pub drop: Option<DVec3>,
}

pub fn energy(s: &State, mu: f64) -> f64 {
    0.5 * s.v.length_squared() - mu / s.r.length()
}

/// Where a stage coasting from (t, s) through no air comes down on a sphere of `radius`, Earth-
/// fixed: its instantaneous impact point. On an orbit that clears the sphere, the perigee.
pub fn impact_point(env: &Environment, t: f64, s: &State, radius: f64) -> DVec3 {
    let h = s.r.cross(s.v);
    let ecc = s.v.cross(h) / MU_EARTH - s.r.normalize();
    let e = ecc.length().max(1e-9);
    let semi_latus = h.length_squared() / MU_EARTH;
    let axis = if ecc.length() > 1e-9 { ecc / e } else { s.r.normalize() };
    let side = h.normalize().cross(axis);
    let nu0 = s.r.dot(side).atan2(s.r.dot(axis)).rem_euclid(TAU);
    // On the way down, between apogee and perigee.
    let nu = (TAU - ((semi_latus / radius - 1.0) / e).clamp(-1.0, 1.0).acos()).max(nu0);
    let a = semi_latus / (1.0 - e * e);
    let mean = |nu: f64| {
        let ea = 2.0 * ((1.0 - e).sqrt() * (nu / 2.0).sin()).atan2((1.0 + e).sqrt() * (nu / 2.0).cos());
        ea - e * ea.sin()
    };
    let flight = (mean(nu) - mean(nu0)) / (MU_EARTH / a.powi(3)).sqrt();
    let r = (axis * nu.cos() + side * nu.sin()) * radius;
    eci_to_ecef(r, env.theta(t + flight))
}

/// One step of at most `h` that stops exactly where the orbit's energy reaches `target` (energy
/// grows almost linearly over a step, so a few interpolations find the crossing) or where the
/// propellant runs out. Returns the new state, the step taken and whether the energy was reached.
pub fn step_to_energy(
    env: &Environment,
    cfg: &BodyConfig,
    cmd: &Command,
    t: f64,
    s: &State,
    h: f64,
    goal: &InsertionTarget,
) -> (State, f64, bool) {
    let (target, mu) = (goal.energy, goal.mu);
    let mdot = crate::dynamics::mass_flow(cfg, cmd);
    let h = if mdot > 0.0 && s.prop / mdot < h {
        s.prop / mdot
    } else {
        h
    };
    let next = rk4(env, cfg, cmd, t, s, h);
    let e0 = energy(s, mu);
    let e1 = energy(&next, mu);
    if e1 < target {
        return (next, h, false);
    }
    let (mut lo, mut hi, mut e_lo, mut e_hi) = (0.0, h, e0, e1);
    let mut best = (next, h);
    for _ in 0..4 {
        let step = lo + (hi - lo) * ((target - e_lo) / (e_hi - e_lo)).clamp(0.0, 1.0);
        let st = rk4(env, cfg, cmd, t, s, step);
        let e = energy(&st, mu);
        best = (st, step);
        if (e - target).abs() < 1e-4 {
            break;
        }
        if e < target {
            lo = step;
            e_lo = e;
        } else {
            hi = step;
            e_hi = e;
        }
    }
    (best.0, best.1, true)
}

/// A burn to plan: the stages still to burn, the frame their steering is written in, where they
/// must end up, and the integration step for their predictions.
pub struct Problem<'a> {
    pub env: &'a Environment,
    /// The stage burning now. The state's propellant is what it has left to burn before cutoff (a
    /// recovery reserve counts as fixed mass).
    pub stage: &'a UpperStage,
    /// The stages to burn after it, in order, for as long as the orbit isn't reached.
    pub later: &'a [Later],
    /// Where the stage burning now has to come down, Earth-fixed, m, when the range sets it: a
    /// point on the ground. It then flies a law of its own, the rest's offset by `x[4..8]`.
    pub drop: Option<DVec3>,
    pub frame: &'a Frame,
    pub target: &'a InsertionTarget,
    pub h: f64,
}

/// Flies the rest of the burn from (t0, s0) with fixed steering parameters `x`, stage by stage,
/// until the orbit's energy reaches the target's (or the last stage's propellant runs out).
pub fn predict(p: &Problem, x: Params, t0: f64, s0: State) -> Prediction {
    let Problem {
        env, frame, target, h, ..
    } = *p;
    let mut t = t0;
    let mut s = s0;
    let mut drop = None;
    if energy(&s, target.mu) >= target.energy {
        return Prediction {
            state: s,
            t,
            reached: true,
            drop,
        };
    }
    let mut stage = p.stage.clone();
    let mut steering = if p.drop.is_some() {
        frame.booster_steering(x)
    } else {
        frame.steering(x)
    };
    let mut later = p.later.iter();
    loop {
        let mut reached = false;
        for _ in 0..4000 {
            stage.drop_fairing_if_due(env, t, &s);
            stage.jettison_due(t);
            let cmd = Command::burn(stage.engines, stage.throttle(&s), steering);
            let (next, step, hit) = step_to_energy(env, &stage.cfg, &cmd, t, &s, h, target);
            s = next;
            t += step;
            if hit {
                reached = true;
                break;
            }
            if s.prop <= 1e-9 || step <= 0.0 {
                break;
            }
        }
        if drop.is_none() {
            drop = p.drop.map(|at| impact_point(env, t, &s, at.length()));
        }
        if reached {
            return Prediction {
                state: s,
                t,
                reached,
                drop,
            };
        }
        let Some(next) = later.next() else { break };
        let mut up = next.stage.clone();
        if stage.fairing.is_none()
            && let Some(f) = up.fairing.take()
        {
            up.cfg.fixed_mass -= f.mass;
        }
        let coast = Command::coast(steering);
        let mut left = next.coast;
        while left > 1e-9 {
            let step = h.min(left);
            s = rk4(env, &up.cfg, &coast, t, &s, step);
            t += step;
            left -= step;
        }
        s.prop = next.prop;
        up.lit = t;
        if let (Some(f), Some(after)) = (up.fairing.as_mut(), next.fairing_after_ignition) {
            f.not_before = t + after;
        }
        stage = up;
        steering = frame.steering(x);
    }
    Prediction {
        state: s,
        t,
        reached: false,
        drop,
    }
}

fn has_drop(p: &Problem) -> bool {
    p.drop.is_some()
}

/// What's solved for the cutoff alone.
fn insertion_vars(p: &Problem) -> &'static [usize] {
    if p.target.free_node {
        &INSERTION_FREE_NODE
    } else {
        &INSERTION
    }
}

/// What's solved for the cutoff and the drop point.
fn drop_vars(p: &Problem) -> &'static [usize] {
    if p.target.free_node {
        &WITH_DROP_FREE_NODE
    } else {
        &WITH_DROP
    }
}

/// Miss at cutoff, scaled so one unit is about a kilometre of radius or a milliradian of angle,
/// then the first stage's miss east and north of its drop point in units of 10 km.
pub fn residual(p: &Problem, pred: &Prediction) -> Miss {
    let target = p.target;
    let r = pred.state.r;
    let v = pred.state.v;
    let rn = r.length();
    let fpa = (r.dot(v) / (rn * v.length())).clamp(-1.0, 1.0).asin();
    let (east, north) = match (p.drop, pred.drop) {
        (Some(aim), Some(got)) => {
            let up = aim.normalize();
            let east = DVec3::Z.cross(up).normalize();
            let miss = (got.normalize() - up) * aim.length() / 1e4;
            (miss.dot(east), miss.dot(up.cross(east)))
        }
        _ => (0.0, 0.0),
    };
    let radius = (rn - target.radius) / 1000.0;
    let fpa = (fpa - target.fpa) / 1e-3;
    if target.free_node {
        let tilt = |n: DVec3| n.z.clamp(-1.0, 1.0).acos();
        let inclination = (tilt(r.cross(v).normalize()) - tilt(target.normal)) / 1e-3;
        [radius, fpa, inclination, east, north, 0.0]
    } else {
        [
            radius,
            fpa,
            r.dot(target.normal) / rn / 1e-3,
            v.dot(target.normal) / v.length() / 1e-3,
            east,
            north,
        ]
    }
}

fn norm(r: &Miss, n: usize) -> f64 {
    r[..n].iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Solves the first `n` rows of A x = b by Gaussian elimination with partial pivoting.
fn solve_linear(mut a: [Miss; 6], mut b: Miss, n: usize) -> Option<Miss> {
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-14 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            let pivot_row = a[col];
            for (k, value) in a[row].iter_mut().enumerate().skip(col) {
                *value -= f * pivot_row[k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 6];
    for row in (0..n).rev() {
        let mut sum = b[row];
        for k in row + 1..n {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

pub struct Solution {
    pub x: Params,
    pub prediction: Prediction,
    pub residual: f64,
}

const STEPS: Params = [1e-4, 1e-6, 1e-4, 1e-6, 1e-4, 1e-6, 1e-4, 1e-6];
const LIMITS: Params = [0.15, 0.002, 0.1, 0.002, 0.15, 0.002, 0.1, 0.002];

/// Runs up to `iterations` damped Newton steps from `x`.
pub fn solve(p: &Problem, x: Params, t0: f64, s0: State, iterations: usize) -> Solution {
    if has_drop(p) {
        solve_for(p, drop_vars(p), x, t0, s0, iterations)
    } else {
        solve_for(p, insertion_vars(p), x, t0, s0, iterations)
    }
}

/// Newton steps on the parameters `vars`, against as many residuals.
fn solve_for(p: &Problem, vars: &[usize], mut x: Params, t0: f64, s0: State, iterations: usize) -> Solution {
    let n = vars.len();
    let mut pred = predict(p, x, t0, s0);
    let mut res = residual(p, &pred);
    for _ in 0..iterations {
        if norm(&res, n) < 0.05 {
            break;
        }
        let mut jac = [[0.0; 6]; 6];
        for (j, &var) in vars.iter().enumerate() {
            let mut xp = x;
            xp[var] += STEPS[var];
            let rp = residual(p, &predict(p, xp, t0, s0));
            for i in 0..n {
                jac[i][j] = (rp[i] - res[i]) / STEPS[var];
            }
        }
        let Some(mut dx) = solve_linear(jac, res.map(|r| -r), n) else {
            break;
        };
        // Keep the step inside the region where the linearisation holds.
        let scale = (0..n)
            .map(|j| (dx[j].abs() / LIMITS[vars[j]]).max(1.0))
            .fold(1.0, f64::max);
        for d in &mut dx {
            *d /= scale;
        }
        let mut accepted = false;
        for _ in 0..5 {
            let mut xn = x;
            for (j, &var) in vars.iter().enumerate() {
                xn[var] += dx[j];
            }
            let pn = predict(p, xn, t0, s0);
            let rn = residual(p, &pn);
            // The drop point's rows can be met by trajectories that never make orbit: don't trade
            // one that does for one of those.
            let keeps_orbit = pn.reached || !pred.reached || n == insertion_vars(p).len();
            if keeps_orbit && norm(&rn, n) < norm(&res, n) {
                x = xn;
                pred = pn;
                res = rn;
                accepted = true;
                break;
            }
            for d in &mut dx {
                *d *= 0.5;
            }
        }
        if !accepted {
            break;
        }
    }
    Solution {
        x,
        prediction: pred,
        residual: norm(&res, n),
    }
}

/// A first solve from scratch: tries a spread of initial pitch programs and refines the best.
pub fn initial_solve(p: &Problem, t0: f64, s0: State) -> Solution {
    let burn_time = |stage: &UpperStage, prop: f64| {
        let flow = mass_flow(&stage.cfg, &Command::burn(stage.engines, 1.0, Steering::Prograde));
        if flow > 0.0 { prop / flow } else { 300.0 }
    };
    let burn = p
        .later
        .iter()
        .map(|l| l.coast + burn_time(&l.stage, l.prop))
        .fold(burn_time(p.stage, s0.prop), |a, b| a + b)
        .max(30.0);
    let mut best: Option<Solution> = None;
    for pitch_deg in [5.0, 15.0, 25.0, 35.0, 45.0] {
        let pitch: f64 = f64::to_radians(pitch_deg);
        // Pitch that falls to a little below horizontal by the end of the burn.
        let rate = -(pitch.sin() + 0.1) / burn;
        let sol = solve_for(
            p,
            insertion_vars(p),
            [pitch, rate, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            t0,
            s0,
            3,
        );
        if best.as_ref().is_none_or(|b| sol.residual < b.residual) {
            best = Some(sol);
        }
    }
    let b = solve_for(p, insertion_vars(p), best.expect("at least one guess").x, t0, s0, 25);
    if !has_drop(p) {
        return b;
    }
    // Over the drop point as well. Solutions come in branches, a flat climb and lofted ones among
    // them, and the propellant left isn't single-peaked along them: walk the booster's pitch-rate
    // offset both ways from the first solution, each solve starting from its neighbour's, then
    // refine both rate offsets around the best found.
    let value = |sol: &Solution| {
        if sol.prediction.reached && sol.residual < DROP_TOLERANCE {
            sol.prediction.state.prop
        } else {
            f64::NEG_INFINITY
        }
    };
    let first = solve_for(p, drop_vars(p), b.x, t0, s0, 25);
    if value(&first).is_infinite() {
        return b;
    }
    let start = first.x;
    let mut best = first;
    for dir in [-1.0, 1.0] {
        let mut from = start;
        for _ in 0..SCAN_STEPS {
            let mut x = from;
            x[5] += dir * SCAN_STEP;
            let sol = solve_for(p, drop_vars(p), x, t0, s0, 8);
            if value(&sol).is_infinite() {
                break;
            }
            from = sol.x;
            if value(&sol) > value(&best) {
                best = sol;
            }
        }
    }
    let mut step = SCAN_STEP / 2.0;
    while step >= SCAN_STEP / 8.0 {
        let mut moved = false;
        for var in [5, 7] {
            for dir in [-1.0, 1.0] {
                // Keep going while it pays more than a kilogram a step.
                loop {
                    let mut x = best.x;
                    x[var] += dir * step;
                    let sol = solve_for(p, drop_vars(p), x, t0, s0, 8);
                    if value(&sol) <= value(&best) + 1.0 {
                        break;
                    }
                    best = sol;
                    moved = true;
                }
            }
        }
        if !moved {
            step /= 2.0;
        }
    }
    best
}

/// Whether a solution lands the first stage on its drop point (as near as the search asks) and
/// makes orbit; a problem without one always does.
pub fn meets_drop(p: &Problem, sol: &Solution) -> bool {
    !has_drop(p) || (sol.prediction.reached && norm(&residual(p, &sol.prediction), drop_vars(p).len()) < DROP_TOLERANCE)
}

/// A drop-point solve within this is good enough to search from: half a kilometre or half a
/// milliradian at cutoff, 5 km at the drop point.
const DROP_TOLERANCE: f64 = 0.5;
/// The scan over the booster's pitch-rate offset: its step, rad/s, and how far it goes each way.
const SCAN_STEP: f64 = 0.001;
const SCAN_STEPS: usize = 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve_linear_solves() {
        let a: [Miss; 6] = std::array::from_fn(|i| {
            std::array::from_fn(|j| if i == j { 6.0 } else { 1.0 / (1.0 + i as f64 + j as f64) })
        });
        let x = [1.0, -2.0, 3.0, -4.0, 5.0, -6.0];
        for n in [4, 6] {
            let b: Miss = std::array::from_fn(|i| {
                if i < n {
                    (0..n).map(|j| a[i][j] * x[j]).sum()
                } else {
                    0.0
                }
            });
            let got = solve_linear(a, b, n).unwrap();
            for i in 0..n {
                assert!((got[i] - x[i]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn impact_point_lands_where_a_ballistic_arc_does() {
        use crate::frames::{OMEGA_VEC, ecef_to_eci};
        // Up at 1 km/s, leaning east, from 100 km over the equator, in a point-mass field and no
        // air: the integrated arc comes down where the Kepler solution says.
        let env = Environment {
            gravity: crate::gravity::GravityModel::point_mass(),
            ..Environment::new(crate::time::Epoch::from_j2000_seconds(0.0))
        };
        let radius = crate::constants::R_EQ;
        let r = ecef_to_eci(DVec3::new(radius + 100e3, 0.0, 0.0), env.theta(0.0));
        let s = State {
            r,
            v: OMEGA_VEC.cross(r) + r.normalize() * 1000.0 + DVec3::Z.cross(r).normalize() * 500.0,
            prop: 0.0,
            aux: 0.0,
        };
        let cfg = BodyConfig::coasting(1000.0, crate::vehicle::DragCurve::constant(0.0), 0.0);
        let cmd = Command::coast(Steering::PitchAzimuth {
            pitch: 0.0,
            azimuth: 0.0,
        });
        let (mut t, mut x) = (0.0, s);
        while x.r.length() > radius {
            x = rk4(&env, &cfg, &cmd, t, &x, 0.01);
            t += 0.01;
        }
        let want = eci_to_ecef(x.r, env.theta(t)).normalize();
        let got = impact_point(&env, 0.0, &s, radius).normalize();
        let miss = (got - want).length() * radius;
        assert!(miss < 100.0, "{miss:.0} m apart");
    }
}
