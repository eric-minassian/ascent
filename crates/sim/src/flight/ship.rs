//! An upper stage coming home from orbit, as Starship does: belly first through entry on the lift
//! its flaps trim to, banked so it comes down on the target; falling belly first once subsonic,
//! steering with what lift it has left; then lit lying on its side, turned upright by its engines
//! and landed or caught.

use super::*;
use crate::mission::UpperRecovery;
use std::f64::consts::FRAC_PI_2;

/// Entry interface, m: 400,000 ft, conventionally where the air starts to matter on the way down.
const ENTRY_INTERFACE: f64 = 121_920.0;
/// The transonic band, Mach: from this down to `SUBSONIC`.
const TRANSONIC: f64 = 1.2;
/// Below this the stage falls belly first, nearly straight down, and bank no longer steers it.
const SUBSONIC: f64 = 0.8;
/// Bank-angle guidance re-plans this often through entry, s.
const ENTRY_CYCLE: f64 = 5.0;

/// The direction of the lift banked `bank` rad from straight up off the air-relative velocity
/// `air` at `r`: positive banks to the right of the flight path.
fn lift_direction(r: DVec3, air: DVec3, bank: f64) -> DVec3 {
    let along = air.normalize_or(DVec3::X);
    let up = r.normalize();
    let lift_up = (up - along * up.dot(along)).normalize_or(up);
    let right = along.cross(lift_up);
    lift_up * bank.cos() + right * bank.sin()
}

/// Where the stage is in its return.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Falling from the deorbit burn to the entry interface.
    Coast,
    /// Banked through entry onto the target.
    Entry,
    /// Belly first and subsonic, steering with its lift.
    Fall,
    /// Lit and turning upright, or upright and landing, on this many engines.
    Landing(u32),
}

impl Plan<'_> {
    /// The upper stage coming back: its own engines (the vacuum ones stay dark), and the drag of
    /// its planform falling belly first.
    fn ship_config(&self, cfg: &BodyConfig) -> BodyConfig {
        let v = &self.m.vehicle;
        let s2 = v.stages.last().expect("an upper stage");
        BodyConfig {
            fixed_mass: cfg.fixed_mass,
            engine: Some(s2.engine.clone()),
            vacuum_engines: None,
            strap_ons: None,
            drag: v.upper_descent_drag.clone().unwrap_or_else(|| DragCurve::constant(1.2)),
            ref_area: s2.length * s2.diameter,
        }
    }

    /// The lift-to-drag ratio the flaps trim to at `mach`: the entry value hypersonic, easing to
    /// the subsonic one through the transonic band.
    fn upper_lift_to_drag(&self, mach: f64) -> f64 {
        let [entry, subsonic] = self.m.vehicle.upper_lift_to_drag;
        let f = ((mach - SUBSONIC) / (3.0 - SUBSONIC)).clamp(0.0, 1.0);
        subsonic + (entry - subsonic) * f
    }

    /// Air-relative velocity, Mach number and drag deceleration (m/s²) at (t, s).
    fn ship_aero(&self, cfg: &BodyConfig, t: f64, s: &State) -> (DVec3, f64, f64) {
        let atm = self.env.air(t).at(altitude(s.r).max(0.0));
        let air = self.env.air_velocity(t, s.r, s.v);
        let speed = air.length();
        let mach = if atm.speed_of_sound > 0.0 {
            speed / atm.speed_of_sound
        } else {
            0.0
        };
        let drag = 0.5 * atm.density * speed * speed * cfg.drag.cd(mach) * cfg.drag_area() / cfg.mass(s);
        (air, mach, drag)
    }

    /// Gliding with the lift along `lift` (a unit vector across the air-relative velocity), at the
    /// trimmed L/D. The nose stands at the angle of attack that makes that L/D for a long body in
    /// hypersonic flow, where the air presses only on the side it faces and lift over drag is the
    /// angle's cotangent: about 60° for 0.6, near broadside falling subsonic.
    fn ship_glide(&self, cfg: &BodyConfig, t: f64, s: &State, lift: Option<DVec3>) -> Command {
        let (air, mach, drag) = self.ship_aero(cfg, t, s);
        let ld = self.upper_lift_to_drag(mach);
        let along = air.normalize_or(-s.r.normalize());
        let lift = lift.unwrap_or_else(|| lift_direction(s.r, air, 0.0));
        let alpha = 1f64.atan2(ld.max(1e-3));
        let mut cmd = Command::coast(Steering::Inertial(along * alpha.cos() + lift * alpha.sin()));
        cmd.aero_accel = lift * (ld * drag);
        cmd
    }

    /// Glides the rest of the way down from (t, s) at a fixed bank, without lift once subsonic,
    /// to the height the landing burn lights at; returns the time and state there.
    fn predict_glide(&self, cfg: &BodyConfig, (mut t, mut s): (f64, State), bank: f64, ignite_at: f64) -> (f64, State) {
        for _ in 0..50_000 {
            let alt = altitude(s.r);
            if alt <= ignite_at {
                break;
            }
            let (air, mach, _) = self.ship_aero(cfg, t, &s);
            let cmd = if mach > SUBSONIC {
                self.ship_glide(cfg, t, &s, Some(lift_direction(s.r, air, bank)))
            } else {
                let mut cmd = self.ship_glide(cfg, t, &s, None);
                cmd.aero_accel = DVec3::ZERO;
                cmd
            };
            let h = if alt > 60_000.0 {
                4.0
            } else if alt > 15_000.0 {
                2.0
            } else {
                1.0
            };
            s = rk4(&self.env, cfg, &cmd, t, &s, h);
            t += h;
        }
        (t, s)
    }

    /// Lying on its side with the nose toward the target, across the air-relative velocity `air`:
    /// the way a stage falls belly first, set so the turn upright throws it at the target. Falling
    /// short and steering long, it never passes over the target.
    fn belly_nose(&self, tg: &Target, t: f64, r: DVec3, air: DVec3) -> DVec3 {
        let up = r.normalize();
        let to = ecef_to_eci(tg.ecef, self.env.theta(t)) - r;
        let toward = to - up * to.dot(up);
        let along = air.normalize_or(-up);
        (toward - along * toward.dot(along)).normalize_or(lift_direction(r, air, 0.0))
    }

    /// Where a landing burn lit at (t, s), the stage on its side at `nose`, sets it down if it
    /// steers only to kill its drift (Earth-fixed, m): the turn upright throws the stage along its
    /// nose, and taking that way off again carries it on.
    fn predict_burn_end(
        &self,
        cfg: &BodyConfig,
        landing: &BoosterRecovery,
        (mut t, mut s): (f64, State),
        ground: f64,
        (mut nose, rate): (DVec3, f64),
    ) -> DVec3 {
        let mut lit = landing.landing_start().0;
        let h = 0.05;
        for _ in 0..2_000 {
            let (_, _, alt, _, _, up) = local_frame(s.r);
            let v_rel = relative_velocity(s.r, s.v);
            if alt <= ground || v_rel.dot(up) >= 0.0 || s.prop <= 0.0 {
                break;
            }
            if let Some(next) = landing.step_down(lit, v_rel.length()) {
                lit = next;
            }
            let mut cmd = self.landing_command(landing, cfg, None, (t, &s), ground, lit);
            if let Steering::Inertial(want) = cmd.steering {
                nose = turn_toward(nose, want, rate * h);
            }
            cmd.steering = Steering::Inertial(nose);
            s = rk4(&self.env, cfg, &cmd, t, &s, h);
            t += h;
        }
        eci_to_ecef(s.r, self.env.theta(t))
    }

    /// How far a stage coming down at (te, se) lands past the target, and to the right of it, m,
    /// measured along the great circle that runs to the target from `from` (where the stage is
    /// now, Earth-fixed): the turn a steep bank makes on the way leaves the path at the end
    /// pointing anywhere.
    fn ship_miss(&self, tg: &Target, from: DVec3, te: f64, se: &State) -> (f64, f64) {
        let up = tg.ecef.normalize();
        let flat = |d: DVec3| d - up * d.dot(up);
        let along = flat(tg.ecef - from).normalize_or(up.any_orthonormal_vector());
        let right = along.cross(up);
        let d = flat(eci_to_ecef(se.r, self.env.theta(te)) - tg.ecef);
        (d.dot(along), d.dot(right))
    }

    /// The bank that brings the glide down on the target, from `bank` on: Newton's method on the
    /// predicted overshoot, which shrinks as the bank steepens and less of the lift holds the stage
    /// up. Returns it and the predicted miss (along, across) at it.
    fn solve_bank(
        &self,
        cfg: &BodyConfig,
        tg: &Target,
        (t, s): (f64, State),
        bank: f64,
        ignite_at: f64,
    ) -> (f64, f64, f64) {
        let from = eci_to_ecef(s.r, self.env.theta(t));
        let miss = |b: f64| {
            let (te, se) = self.predict_glide(cfg, (t, s), b, ignite_at);
            self.ship_miss(tg, from, te, &se)
        };
        let sign = if bank < 0.0 { -1.0 } else { 1.0 };
        let mut mag = bank.abs();
        let (mut along, mut across) = miss(sign * mag);
        for _ in 0..3 {
            if along.abs() < 500.0 {
                break;
            }
            let step = if mag > 2.5 { -0.05 } else { 0.05 };
            let (along2, _) = miss(sign * (mag + step));
            let slope = (along2 - along) / step;
            if slope.abs() < 1.0 {
                // Range no longer answers to bank: hold all the lift up, or all of it down.
                mag = if along < 0.0 { 0.0 } else { PI * 0.95 };
                (along, across) = miss(sign * mag);
                break;
            }
            mag = (mag - (along / slope).clamp(-0.5, 0.5)).clamp(0.0, PI * 0.95);
            (along, across) = miss(sign * mag);
        }
        (sign * mag, along, across)
    }

    /// Flies the upper stage home from (t, s), records it into body `id`, and says how it ended.
    pub(super) fn fly_upper_home(&self, out: &mut Output, leg: &mut Leg, rec: &UpperRecovery) -> String {
        let id = leg.id;
        let cfg = self.ship_config(&leg.cfg);
        let landing = rec.landing();
        let (target, _, name) = self.upper_target(rec);
        let ground = target.geo.alt;
        let rate = rec.flip_rate_deg.max(1.0).to_radians();
        let (mut t, mut s) = (leg.t, leg.s);
        let mut phase = Phase::Coast;
        let mut bank = 0.0;
        let mut next_plan = f64::NEG_INFINITY;
        let mut ignite_at = ground + 1_000.0;
        let mut next_stop_check = f64::NEG_INFINITY;
        let mut armed = false;
        let mut nose = s.v.normalize_or(s.r.normalize());
        let (mut transonic, mut subsonic, mut upright) = (false, false, false);
        let mut fall_miss = DVec3::ZERO;
        let mut fall_t_land = t;
        let mut last_predict = f64::NEG_INFINITY;
        let (mut prop_out, mut engines_cut) = (false, false);
        let ship = out.bodies[id].name.clone();
        out.tracks[id].interval = SAMPLE_FINE;
        for _ in 0..2_000_000 {
            if t >= self.m.duration {
                record(
                    &self.env,
                    &mut out.tracks[id],
                    &cfg,
                    &Command::coast(Steering::Inertial(nose)),
                    t,
                    &s,
                );
                leg.t = t;
                leg.s = s;
                return "End of simulation".into();
            }
            let (_, _, alt, _, _, up) = local_frame(s.r);
            let v_rel = relative_velocity(s.r, s.v);
            let v_down = -v_rel.dot(up);
            if alt <= ground {
                let v_h = (v_rel + up * v_down).length();
                let landed_at = Geodetic {
                    alt: ground,
                    ..ecef_to_geodetic(eci_to_ecef(s.r, self.env.theta(t)))
                };
                let soft = matches!(phase, Phase::Landing(_)) && !prop_out;
                record(
                    &self.env,
                    &mut out.tracks[id],
                    &cfg,
                    &Command::coast(Steering::Inertial(up)),
                    t,
                    &s,
                );
                let miss = surface_distance(landed_at, target.geo);
                let success = soft && v_down < SOFT_LANDING_SPEED && v_h < 2.5 && miss < 25.0;
                let (kind, label) = match (&rec.target, success) {
                    (LandingTarget::Tower { .. }, true) => ("landing", "Tower catch"),
                    (LandingTarget::Splashdown { .. }, true) => ("landing", "Splashdown"),
                    (_, true) => ("landing", "Landing"),
                    _ => ("impact", "Impact"),
                };
                out.event(
                    t,
                    id,
                    kind,
                    format!("{ship} {}", label.to_lowercase()),
                    format!("{v_down:.1} m/s"),
                );
                if !success {
                    out.summary.warnings.push(format!(
                        "{ship} landing failed: {}",
                        if soft {
                            format!("came down {miss:.0} m from the target at {v_down:.1} m/s")
                        } else {
                            "it hit the ground before its landing burn stopped it".into()
                        }
                    ));
                }
                out.summary.upper_landing = Some(Landing {
                    booster: ship.clone(),
                    target: name.clone(),
                    ship: false,
                    caught: rec.target.is_catch(),
                    splashdown: matches!(rec.target, LandingTarget::Splashdown { .. }),
                    lat: target.geo.lat.to_degrees(),
                    lon: target.geo.lon.to_degrees(),
                    downrange_km: surface_distance(self.site, target.geo) / 1000.0,
                    success,
                    t,
                    miss_m: miss,
                    vertical_speed: v_down,
                    horizontal_speed: v_h,
                    prop_left: s.prop,
                });
                leg.t = t;
                leg.s = s;
                return if success {
                    end_of_landing(&rec.target).into()
                } else {
                    "Impact".into()
                };
            }

            let (air, mach, drag) = self.ship_aero(&cfg, t, &s);
            let h;
            let mut cmd;
            match phase {
                Phase::Coast => {
                    cmd = Command::coast(Steering::InertialPrograde);
                    h = if alt > 150_000.0 { 2.0 } else { 0.5 };
                    if alt <= ENTRY_INTERFACE && v_down > 0.0 {
                        phase = Phase::Entry;
                        out.event(
                            t,
                            id,
                            "entry",
                            format!("{ship} entry"),
                            format!("{:.0} km/h", v_rel.length() * 3.6),
                        );
                    }
                }
                Phase::Entry => {
                    if t >= next_plan {
                        next_plan = t + ENTRY_CYCLE;
                        let (b, _, across) = self.solve_bank(&cfg, &target, (t, s), bank, ignite_at);
                        bank = b;
                        // Bank reversal: turn the lift the other way once the side it's on would
                        // carry the stage past the target by more than a share of the way left.
                        let left = surface_distance(ecef_to_geodetic(eci_to_ecef(s.r, self.env.theta(t))), target.geo);
                        let deadband = (0.04 * left).max(2_000.0);
                        if across * bank.signum() > deadband && bank.abs() > 0.02 {
                            bank = -bank;
                            let (b, _, _) = self.solve_bank(&cfg, &target, (t, s), bank, ignite_at);
                            bank = b;
                        }
                    }
                    // Never lift a stage that's climbing back out of the air: a skip carries it
                    // off along its orbit, far past anything banking can bring back.
                    let fly = if v_down < 0.0 && bank.abs() < FRAC_PI_2 {
                        FRAC_PI_2.copysign(bank)
                    } else {
                        bank
                    };
                    cmd = self.ship_glide(&cfg, t, &s, Some(lift_direction(s.r, air, fly)));
                    h = if alt > 60_000.0 { 0.5 } else { 0.2 };
                    if mach < SUBSONIC {
                        phase = Phase::Fall;
                    }
                }
                Phase::Fall => {
                    // Steer what lift there is so the landing burn sets the stage down on the
                    // target, from a fresh prediction of where the fall takes it and where the
                    // burn carries it from there.
                    if t - last_predict >= 1.0 {
                        last_predict = t;
                        let (te, se) = self.predict_glide(&cfg, (t, s), 0.0, ignite_at);
                        fall_t_land = te;
                        let at = self.belly_nose(&target, te, se.r, self.env.air_velocity(te, se.r, se.v));
                        let here = self.predict_burn_end(&cfg, &landing, (te, se), ground, (at, rate));
                        let u = here.normalize();
                        let d = here - target.ecef;
                        fall_miss = ecef_to_eci(d - u * d.dot(u), self.env.theta(t));
                    }
                    let t_go = (fall_t_land - t).max(2.0);
                    let along = air.normalize_or(-up);
                    let mut want = -fall_miss * (3.0 / (t_go * t_go));
                    want -= along * want.dot(along);
                    let cap = self.upper_lift_to_drag(mach) * drag;
                    if want.length() > cap {
                        want = want.normalize_or_zero() * cap;
                    }
                    cmd = self.ship_glide(&cfg, t, &s, Some(self.belly_nose(&target, t, s.r, air)));
                    cmd.aero_accel = want;
                    h = 0.1;
                    // Light at the last moment the burn, turning upright as it goes, still stops
                    // at the target's height.
                    if alt - ground < 6_000.0 && t >= next_stop_check {
                        let stop =
                            self.predict_stop_altitude(&cfg, &landing, (t, s), ground, Some((nose, rate))) - ground;
                        if stop > 30.0 {
                            armed = true;
                        }
                        next_stop_check = t + if stop > 400.0 { 0.5 } else { 0.0 };
                        // Falling at its terminal speed, the stage stops as much lower as it lights
                        // later: where the burn will light, for the predictions.
                        ignite_at = (alt - stop).max(ground);
                        if armed && stop <= 0.0 {
                            let lit = landing.landing_start().0;
                            phase = Phase::Landing(lit);
                            ignite_at = alt;
                            out.event(
                                t,
                                id,
                                "landingBurn",
                                format!("{ship} landing burn"),
                                format!("{} at {:.0} m", engines(lit), alt - ground),
                            );
                        }
                    }
                }
                Phase::Landing(lit) => {
                    if s.prop <= 0.0 {
                        prop_out = true;
                    }
                    let h_agl = (alt - ground).max(0.1);
                    if !prop_out && !engines_cut && v_down < 0.3 && h_agl < 2.0 {
                        engines_cut = true;
                    }
                    let mut lit = lit;
                    if let Some(next) = landing.step_down(lit, v_rel.length()) {
                        lit = next;
                        out.event(
                            t,
                            id,
                            "landingHandover",
                            format!("Landing burn on {}", engines(lit)),
                            format!("at {:.0} m", h_agl),
                        );
                    }
                    phase = Phase::Landing(lit);
                    h = if h_agl < 50.0 { 0.01 } else { 0.02 };
                    cmd = if engines_cut || prop_out {
                        Command::coast(Steering::Inertial(up))
                    } else {
                        let mut c = self.landing_command(&landing, &cfg, Some(&target), (t, &s), ground, lit);
                        // The engines swing the stage up from lying on its side no faster than
                        // they can turn it; until then the thrust points where the nose does.
                        if let Steering::Inertial(want) = c.steering {
                            nose = turn_toward(nose, want, rate * h);
                            if !upright && nose.angle_between(want) < 10f64.to_radians() {
                                upright = true;
                                out.event(t, id, "landingFlip", "Landing flip", format!("at {:.0} m", h_agl));
                            }
                        }
                        c.steering = Steering::Inertial(nose);
                        c
                    };
                }
            }
            if let Steering::Inertial(d) = cmd.steering
                && !matches!(phase, Phase::Landing(_))
            {
                nose = d;
            }
            if !transonic && phase != Phase::Coast && mach < TRANSONIC {
                transonic = true;
                out.event(t, id, "transonic", "Transonic", format!("{:.1} km", alt / 1000.0));
            }
            if !subsonic && phase != Phase::Coast && mach < SUBSONIC {
                subsonic = true;
                out.event(t, id, "subsonic", "Subsonic", format!("{:.1} km", alt / 1000.0));
            }
            if cmd.throttle > 0.0 && s.prop <= 0.0 {
                cmd = Command::coast(cmd.steering);
            }
            record_if_due(&self.env, Some(&mut out.tracks[id]), &cfg, &cmd, t, &s);
            let (step, _) = dynamics::step_to_depletion(&cfg, &cmd, &s, h, 0.0);
            let step = if step > 1e-9 { step } else { h };
            s = rk4(&self.env, &cfg, &cmd, t, &s, step);
            t += step;
        }
        leg.t = t;
        leg.s = s;
        "Lost".into()
    }

    /// The point the upper stage comes home to, and its name.
    fn upper_target(&self, rec: &UpperRecovery) -> (Target, f64, String) {
        let (geo, name) = match &rec.target {
            LandingTarget::Tower { name, lat, lon, height } => (
                Geodetic::from_degrees(*lat, *lon, self.m.site.alt + height),
                name.clone(),
            ),
            LandingTarget::LandingZone { name, lat, lon } => {
                (Geodetic::from_degrees(*lat, *lon, self.m.site.alt), name.clone())
            }
            LandingTarget::Splashdown { name, lat, lon } => (Geodetic::from_degrees(*lat, *lon, 0.0), name.clone()),
            LandingTarget::DroneShip { name, .. } => (self.site, name.clone()),
        };
        (
            Target {
                geo,
                ecef: geodetic_to_ecef(geo),
            },
            0.0,
            name,
        )
    }
}
