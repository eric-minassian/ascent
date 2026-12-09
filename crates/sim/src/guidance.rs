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
//! A vehicle whose first stage also flies closed-loop (Atlas V, once its solids are gone) solves
//! one law across the rest of the booster burn, the staging coast and the upper-stage burn.

use crate::dynamics::{BodyConfig, Command, Environment, State, Steering, rk4};
use glam::DVec3;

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

/// Free-molecular heating on a surface facing the flow, ½ρv³ (W/m²): what payload fairings are
/// kept on for.
pub fn fairing_heating(env: &Environment, s: &State) -> f64 {
    let alt = crate::frames::ecef_to_geodetic(s.r).alt;
    let v = env.air_velocity(s.r, s.v).length();
    0.5 * env.atmosphere.at(alt).density * v * v * v
}

impl UpperStage {
    /// Throttle that respects the acceleration limit at the current mass (vacuum thrust).
    pub fn throttle(&self, s: &State) -> f64 {
        let Some(engine) = &self.cfg.engine else { return 0.0 };
        let thrust = engine.thrust_vac * self.engines as f64;
        let mass = self.cfg.mass(s);
        let limit = match (self.fairing, self.accel_limit_with_fairing) {
            (Some(_), Some(a)) => a.min(self.accel_limit),
            _ => self.accel_limit,
        };
        (limit * mass / thrust).clamp(self.throttle_min, self.throttle_max)
    }

    /// Jettisons the fairing once heating has fallen below its limit and its time has come; true
    /// if it went now.
    pub fn drop_fairing_if_due(&mut self, env: &Environment, t: f64, s: &State) -> bool {
        if let Some(f) = self.fairing
            && t >= f.not_before
            && fairing_heating(env, s) <= f.heating_limit
        {
            self.cfg.fixed_mass -= f.mass;
            self.fairing = None;
            return true;
        }
        false
    }
}

/// The rest of a first-stage burn, flown under the same steering law ahead of the upper stage.
#[derive(Clone, Debug)]
pub struct BoosterLeg {
    /// The stack. Its state's propellant is what's left to burn before cutoff (the recovery
    /// reserve, if any, counts as fixed mass).
    pub stage: UpperStage,
    /// Cutoff to upper-stage ignition, s.
    pub coast: f64,
    /// Upper-stage propellant at ignition, kg.
    pub upper_prop: f64,
    /// The fairing stays on through the booster burn and goes this long after upper-stage
    /// ignition at the earliest, s.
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

    /// Steering for parameters [pitch, pitch rate, yaw, yaw rate] (rad, rad/s).
    pub fn steering(&self, x: [f64; 4]) -> Steering {
        let [p, pd, y, yd] = x;
        let lambda = (self.downrange * p.cos() + self.radial * p.sin()) * y.cos() + self.normal * y.sin();
        let lambda_dot = self.radial * pd + self.normal * yd;
        Steering::LinearTangent {
            lambda,
            lambda_dot,
            t_ref: self.t_ref,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Prediction {
    pub state: State,
    pub t: f64,
    /// Whether the target energy was reached before the propellant ran out.
    pub reached: bool,
}

pub fn energy(s: &State, mu: f64) -> f64 {
    0.5 * s.v.length_squared() - mu / s.r.length()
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

/// A burn to plan: the stage, the frame its steering is written in, where it must end up, and the
/// integration step for its predictions.
pub struct Problem<'a> {
    pub env: &'a Environment,
    pub stage: &'a UpperStage,
    /// The first stage's remaining burn, when guidance starts before staging.
    pub booster: Option<&'a BoosterLeg>,
    pub frame: &'a Frame,
    pub target: &'a InsertionTarget,
    pub h: f64,
}

/// Flies the rest of the burn from (t0, s0) with fixed steering parameters `x` until the orbit's
/// energy reaches the target's (or the propellant runs out).
pub fn predict(p: &Problem, x: [f64; 4], t0: f64, s0: State) -> Prediction {
    let Problem {
        env, frame, target, h, ..
    } = *p;
    let mut stage = p.stage.clone();
    let steering = frame.steering(x);
    let mut t = t0;
    let mut s = s0;
    if energy(&s, target.mu) >= target.energy {
        return Prediction {
            state: s,
            t,
            reached: true,
        };
    }
    if let Some(leg) = p.booster {
        let mut booster = leg.stage.clone();
        for _ in 0..4000 {
            booster.drop_fairing_if_due(env, t, &s);
            let cmd = Command::burn(booster.engines, booster.throttle(&s), steering);
            let (next, step, _) = step_to_energy(env, &booster.cfg, &cmd, t, &s, h, target);
            s = next;
            t += step;
            if s.prop <= 1e-9 || step <= 0.0 {
                break;
            }
        }
        if booster.fairing.is_none()
            && let Some(f) = stage.fairing.take()
        {
            stage.cfg.fixed_mass -= f.mass;
        }
        let coast = Command::coast(steering);
        let mut left = leg.coast;
        while left > 1e-9 {
            let step = h.min(left);
            s = rk4(env, &stage.cfg, &coast, t, &s, step);
            t += step;
            left -= step;
        }
        s.prop = leg.upper_prop;
        if let (Some(f), Some(after)) = (stage.fairing.as_mut(), leg.fairing_after_ignition) {
            f.not_before = t + after;
        }
    }
    for _ in 0..4000 {
        stage.drop_fairing_if_due(env, t, &s);
        let cmd = Command::burn(stage.engines, stage.throttle(&s), steering);
        let (next, step, reached) = step_to_energy(env, &stage.cfg, &cmd, t, &s, h, target);
        s = next;
        t += step;
        if reached {
            return Prediction {
                state: s,
                t,
                reached: true,
            };
        }
        if s.prop <= 1e-9 || step <= 0.0 {
            break;
        }
    }
    Prediction {
        state: s,
        t,
        reached: false,
    }
}

/// Miss at cutoff, scaled so one unit is about a kilometre of radius or a milliradian of angle.
pub fn residual(p: &Prediction, target: &InsertionTarget) -> [f64; 4] {
    let r = p.state.r;
    let v = p.state.v;
    let rn = r.length();
    let fpa = (r.dot(v) / (rn * v.length())).clamp(-1.0, 1.0).asin();
    [
        (rn - target.radius) / 1000.0,
        (fpa - target.fpa) / 1e-3,
        r.dot(target.normal) / rn / 1e-3,
        v.dot(target.normal) / v.length() / 1e-3,
    ]
}

fn norm(r: &[f64; 4]) -> f64 {
    r.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Solves J dx = -r by Gaussian elimination with partial pivoting.
fn solve4(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let piv = (col..4).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-14 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..4 {
            let f = a[row][col] / a[col][col];
            let pivot_row = a[col];
            for (k, value) in a[row].iter_mut().enumerate().skip(col) {
                *value -= f * pivot_row[k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 4];
    for row in (0..4).rev() {
        let mut sum = b[row];
        for k in row + 1..4 {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

pub struct Solution {
    pub x: [f64; 4],
    pub prediction: Prediction,
    pub residual: f64,
}

const STEPS: [f64; 4] = [1e-4, 1e-6, 1e-4, 1e-6];
const LIMITS: [f64; 4] = [0.15, 0.002, 0.1, 0.002];

/// Runs up to `iterations` damped Newton steps from `x`.
pub fn solve(p: &Problem, mut x: [f64; 4], t0: f64, s0: State, iterations: usize) -> Solution {
    let target = p.target;
    let mut pred = predict(p, x, t0, s0);
    let mut res = residual(&pred, target);
    for _ in 0..iterations {
        if norm(&res) < 0.05 {
            break;
        }
        let mut jac = [[0.0; 4]; 4];
        for j in 0..4 {
            let mut xp = x;
            xp[j] += STEPS[j];
            let rp = residual(&predict(p, xp, t0, s0), target);
            for i in 0..4 {
                jac[i][j] = (rp[i] - res[i]) / STEPS[j];
            }
        }
        let Some(mut dx) = solve4(jac, res.map(|r| -r)) else {
            break;
        };
        // Keep the step inside the region where the linearisation holds.
        let scale = (0..4).map(|i| (dx[i].abs() / LIMITS[i]).max(1.0)).fold(1.0, f64::max);
        for d in &mut dx {
            *d /= scale;
        }
        let mut accepted = false;
        for _ in 0..5 {
            let xn = [x[0] + dx[0], x[1] + dx[1], x[2] + dx[2], x[3] + dx[3]];
            let pn = predict(p, xn, t0, s0);
            let rn = residual(&pn, target);
            if norm(&rn) < norm(&res) {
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
        residual: norm(&res),
    }
}

/// A first solve from scratch: tries a spread of initial pitch programs and refines the best.
pub fn initial_solve(p: &Problem, t0: f64, s0: State) -> Solution {
    let burn_time = |stage: &UpperStage, prop: f64| {
        stage
            .cfg
            .engine
            .as_ref()
            .map_or(300.0, |e| prop / (e.mass_flow() * stage.engines as f64))
    };
    let burn = match p.booster {
        Some(leg) => burn_time(&leg.stage, s0.prop) + leg.coast + burn_time(p.stage, leg.upper_prop),
        None => burn_time(p.stage, s0.prop),
    }
    .max(30.0);
    let mut best: Option<Solution> = None;
    for pitch_deg in [5.0, 15.0, 25.0, 35.0, 45.0] {
        let pitch: f64 = f64::to_radians(pitch_deg);
        // Pitch that falls to a little below horizontal by the end of the burn.
        let rate = -(pitch.sin() + 0.1) / burn;
        let sol = solve(p, [pitch, rate, 0.0, 0.0], t0, s0, 3);
        if best.as_ref().is_none_or(|b| sol.residual < b.residual) {
            best = Some(sol);
        }
    }
    let b = best.expect("at least one guess");
    solve(p, b.x, t0, s0, 25)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve4_solves() {
        let a = [
            [2.0, 1.0, 0.0, 0.0],
            [1.0, 3.0, 1.0, 0.0],
            [0.0, 1.0, 4.0, 1.0],
            [0.0, 0.0, 1.0, 5.0],
        ];
        let x = [1.0, -2.0, 3.0, -4.0];
        let b = [
            a[0][0] * x[0] + a[0][1] * x[1],
            a[1][0] * x[0] + a[1][1] * x[1] + a[1][2] * x[2],
            a[2][1] * x[1] + a[2][2] * x[2] + a[2][3] * x[3],
            a[3][2] * x[2] + a[3][3] * x[3],
        ];
        let got = solve4(a, b).unwrap();
        for i in 0..4 {
            assert!((got[i] - x[i]).abs() < 1e-12);
        }
    }
}
