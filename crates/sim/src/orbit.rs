//! Orbital elements: two-body (osculating) ones, and the mean ones satellite catalogues list.

use crate::constants::{MU_EARTH, R_EQ};
use crate::frames::wrap_pi;
use crate::time::Epoch;
use glam::DVec3;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Elements {
    /// Semi-major axis, m (negative for hyperbolic orbits).
    pub semi_major_axis: f64,
    pub eccentricity: f64,
    /// Inclination, deg.
    pub inclination: f64,
    /// Right ascension of the ascending node, deg.
    pub raan: f64,
    /// Argument of perigee, deg.
    pub arg_perigee: f64,
    /// True anomaly, deg.
    pub true_anomaly: f64,
    /// Perigee and apogee heights above the equatorial radius, km (the convention launch
    /// providers and catalogues use).
    pub perigee_km: f64,
    pub apogee_km: f64,
    /// Orbital period, minutes (infinite when unbound).
    pub period_min: f64,
    /// Mean elements, as a catalogue gives them (`mean_elements`), rather than osculating ones.
    pub mean: bool,
}

impl Elements {
    pub fn from_state(r: DVec3, v: DVec3) -> Self {
        Self::from_state_mu(r, v, MU_EARTH)
    }

    pub fn from_state_mu(r: DVec3, v: DVec3, mu: f64) -> Self {
        let rn = r.length();
        let h = r.cross(v);
        let hn = h.length();
        let energy = 0.5 * v.length_squared() - mu / rn;
        let a = -mu / (2.0 * energy);
        let e_vec = (v.cross(h) / mu) - r / rn;
        let e = e_vec.length();
        let inc = (h.z / hn).clamp(-1.0, 1.0).acos();
        let node = DVec3::Z.cross(h);
        let nn = node.length();
        let raan = if nn > 1e-12 {
            node.y.atan2(node.x).rem_euclid(TAU)
        } else {
            0.0
        };
        let argp = if nn > 1e-12 && e > 1e-10 {
            let w = (node.dot(e_vec) / (nn * e)).clamp(-1.0, 1.0).acos();
            if e_vec.z < 0.0 { TAU - w } else { w }
        } else if e > 1e-10 {
            e_vec.y.atan2(e_vec.x).rem_euclid(TAU)
        } else {
            0.0
        };
        let nu = if e > 1e-10 {
            let c = (e_vec.dot(r) / (e * rn)).clamp(-1.0, 1.0).acos();
            if r.dot(v) < 0.0 { TAU - c } else { c }
        } else if nn > 1e-12 {
            // Circular: argument of latitude from the node.
            let c = (node.dot(r) / (nn * rn)).clamp(-1.0, 1.0).acos();
            if r.z < 0.0 { TAU - c } else { c }
        } else {
            r.y.atan2(r.x).rem_euclid(TAU)
        };
        let (rp, ra) = if e < 1.0 {
            (a * (1.0 - e), a * (1.0 + e))
        } else {
            (hn * hn / mu / (1.0 + e), f64::INFINITY)
        };
        let period = if e < 1.0 {
            TAU * (a.powi(3) / mu).sqrt() / 60.0
        } else {
            f64::INFINITY
        };
        Self {
            semi_major_axis: a,
            eccentricity: e,
            inclination: inc.to_degrees(),
            raan: raan.to_degrees(),
            arg_perigee: argp.to_degrees(),
            true_anomaly: nu.to_degrees(),
            perigee_km: (rp - R_EQ) / 1000.0,
            apogee_km: if ra.is_finite() {
                (ra - R_EQ) / 1000.0
            } else {
                f64::INFINITY
            },
            period_min: period,
            mean: false,
        }
    }

    /// Position and velocity for these elements (angles in degrees).
    pub fn to_state(&self, mu: f64) -> (DVec3, DVec3) {
        let a = self.semi_major_axis;
        let e = self.eccentricity;
        let p = a * (1.0 - e * e);
        let nu = self.true_anomaly.to_radians();
        let r_pf = p / (1.0 + e * nu.cos());
        let pos_pf = DVec3::new(r_pf * nu.cos(), r_pf * nu.sin(), 0.0);
        let vel_pf = DVec3::new(-(mu / p).sqrt() * nu.sin(), (mu / p).sqrt() * (e + nu.cos()), 0.0);
        let rot = |v: DVec3| {
            rotate_z(
                rotate_x(
                    rotate_z(v, self.arg_perigee.to_radians()),
                    self.inclination.to_radians(),
                ),
                self.raan.to_radians(),
            )
        };
        (rot(pos_pf), rot(vel_pf))
    }
}

/// Apogee height beyond which an orbit has no mean elements, km: SDP4 treats the Sun and Moon as
/// small perturbations, which they aren't for an orbit reaching a quarter of the way to the Moon.
/// Missions give such departures by C3 instead.
const MAX_MEAN_APOGEE_KM: f64 = 100_000.0;

/// Mean elements as a satellite catalogue lists them: the SGP4 elements (WGS-72, as for TLEs)
/// whose prediction at `at`, their epoch, is this state. Osculating elements carry J2's
/// short-period terms and J3's long-period ones, which swing a low orbit's perigee and apogee by
/// 10 km and more around each revolution; the mean ones don't, so they're the ones to compare
/// with catalogued orbits. Orbits of 225 minutes and more take SDP4's lunisolar terms too, which
/// move a transfer orbit's mean perigee by tens of km with the Sun and Moon's places at `at`.
/// SGP4's short-period terms don't take all of J2's pull near the perigee of an orbit that
/// eccentric, so its mean apogee still swings by about 0.5% around a revolution: these are the
/// elements at this state, as an element set made from it would have them.
/// The simulation's inertial frame is TEME's (Earth turned by GMST 1982). None for departures
/// (see `MAX_MEAN_APOGEE_KM`) or where SGP4 can't reproduce the state.
pub fn mean_elements(r: DVec3, v: DVec3, at: Epoch) -> Option<Elements> {
    let geo = sgp4::WGS72;
    let osc = Elements::from_state(r, v);
    if osc.eccentricity >= 1.0 || osc.apogee_km > MAX_MEAN_APOGEE_KM {
        return None;
    }
    let years = at.julian_years_since_j2000();
    // Non-singular for near-circular orbits: a (Earth radii), e cos ω, e sin ω, i, Ω, ω + M.
    let vars = |el: &Elements| {
        let e = el.eccentricity;
        let w = el.arg_perigee.to_radians();
        [
            el.semi_major_axis / 1000.0 / geo.ae,
            e * w.cos(),
            e * w.sin(),
            el.inclination.to_radians(),
            el.raan.to_radians(),
            w + mean_anomaly(e, el.true_anomaly.to_radians()),
        ]
    };
    let goal = vars(&osc);
    let mut x = goal;
    // Fixed-point iteration: shift the mean elements by what SGP4's prediction misses by. SGP4
    // holds the eccentricity to at least 1e-6, so a mean orbit circular to within metres stalls
    // short of an exact fit; a miss of 1e-5 is 60 m.
    let mut last = f64::INFINITY;
    for _ in 0..50 {
        let e = x[1].hypot(x[2]);
        let w = x[2].atan2(x[1]);
        let (r, v) = sgp4_state(x[3], x[4], e, w, x[5] - w, x[0], years)?;
        let got = vars(&Elements::from_state(r, v));
        let mut miss = 0.0_f64;
        for k in 0..6 {
            let d = if k >= 3 {
                wrap_pi(goal[k] - got[k])
            } else {
                goal[k] - got[k]
            };
            x[k] += d;
            miss = miss.max(d.abs());
        }
        if miss < 1e-12 || (miss >= 0.5 * last && miss < 1e-5) {
            let (a, e, w) = (x[0] * geo.ae * 1000.0, x[1].hypot(x[2]), x[2].atan2(x[1]));
            return Some(Elements {
                semi_major_axis: a,
                eccentricity: e,
                inclination: x[3].to_degrees(),
                raan: x[4].rem_euclid(TAU).to_degrees(),
                arg_perigee: w.rem_euclid(TAU).to_degrees(),
                true_anomaly: true_anomaly(e, x[5] - w).rem_euclid(TAU).to_degrees(),
                perigee_km: (a * (1.0 - e) - R_EQ) / 1000.0,
                apogee_km: (a * (1.0 + e) - R_EQ) / 1000.0,
                period_min: TAU / (geo.ke / x[0].powf(1.5)),
                mean: true,
            });
        }
        last = miss;
    }
    None
}

/// The state SGP4 predicts at epoch for mean elements: angles in rad, `a` in Earth radii, the
/// epoch in Julian years since J2000.
fn sgp4_state(inc: f64, raan: f64, e: f64, w: f64, m: f64, a: f64, years: f64) -> Option<(DVec3, DVec3)> {
    let geo = sgp4::WGS72;
    let orbit = sgp4::Orbit {
        inclination: inc,
        right_ascension: raan,
        eccentricity: e,
        argument_of_perigee: w,
        mean_anomaly: m,
        mean_motion: geo.ke / a.powf(1.5),
    };
    let p = sgp4::Constants::new(geo, sgp4::iau_epoch_to_sidereal_time, years, 0.0, orbit)
        .ok()?
        .propagate(sgp4::MinutesSinceEpoch(0.0))
        .ok()?;
    Some((DVec3::from(p.position) * 1000.0, DVec3::from(p.velocity) * 1000.0))
}

/// The osculating state for mean elements at their epoch (`mean_elements` the other way round).
pub fn osculating_state(mean: &Elements, at: Epoch) -> Option<(DVec3, DVec3)> {
    let e = mean.eccentricity;
    sgp4_state(
        mean.inclination.to_radians(),
        mean.raan.to_radians(),
        e,
        mean.arg_perigee.to_radians(),
        mean_anomaly(e, mean.true_anomaly.to_radians()),
        mean.semi_major_axis / 1000.0 / sgp4::WGS72.ae,
        at.julian_years_since_j2000(),
    )
}

/// The orbit as missions give orbits: mean elements where SGP4 applies, osculating elsewhere.
pub fn catalogued(r: DVec3, v: DVec3, at: Epoch) -> Elements {
    mean_elements(r, v, at).unwrap_or_else(|| Elements::from_state(r, v))
}

/// Mean anomaly from true anomaly (rad) on an ellipse.
fn mean_anomaly(e: f64, nu: f64) -> f64 {
    let ea = 2.0 * ((1.0 - e).sqrt() * (nu / 2.0).sin()).atan2((1.0 + e).sqrt() * (nu / 2.0).cos());
    ea - e * ea.sin()
}

/// True anomaly from mean anomaly (rad) on an ellipse, solving Kepler's equation by Newton's
/// method.
fn true_anomaly(e: f64, m: f64) -> f64 {
    let mut ea = m;
    for _ in 0..30 {
        let step = (ea - e * ea.sin() - m) / (1.0 - e * ea.cos());
        ea -= step;
        if step.abs() < 1e-14 {
            break;
        }
    }
    2.0 * ((1.0 + e).sqrt() * (ea / 2.0).sin()).atan2((1.0 - e).sqrt() * (ea / 2.0).cos())
}

fn rotate_z(v: DVec3, a: f64) -> DVec3 {
    let (s, c) = a.sin_cos();
    DVec3::new(c * v.x - s * v.y, s * v.x + c * v.y, v.z)
}

fn rotate_x(v: DVec3, a: f64) -> DVec3 {
    let (s, c) = a.sin_cos();
    DVec3::new(v.x, c * v.y - s * v.z, s * v.y + c * v.z)
}

/// Speed and flight-path angle (rad) at radius `r` on an orbit with perigee and apogee radii
/// `rp`, `ra` (on the outbound half: the angle is non-negative).
pub fn conditions_at_radius(rp: f64, ra: f64, r: f64, mu: f64) -> Option<(f64, f64)> {
    if r < rp * (1.0 - 1e-9) || r > ra * (1.0 + 1e-9) {
        return None;
    }
    let a = 0.5 * (rp + ra);
    let v = (mu * (2.0 / r - 1.0 / a)).sqrt();
    // Angular momentum from perigee: h = rp * vp.
    let vp = (mu * (2.0 / rp - 1.0 / a)).sqrt();
    let h = rp * vp;
    let cos_gamma = (h / (r * v)).clamp(-1.0, 1.0);
    Some((v, cos_gamma.acos()))
}

/// The velocity to have at `r` to be on an orbit with perigee and apogee radii `rp` and `ra` and
/// inclination `inc` (rad) whose plane passes through `r`. Of the two such planes it takes the
/// one nearer the current orbit's, and the flight-path angle on the side `v` is on. Where `r` is
/// outside [rp, ra] it flies level, and where the inclination is below the latitude it takes the
/// nearest plane there is.
pub fn required_velocity(r: DVec3, v: DVec3, rp: f64, ra: f64, inc: f64, mu: f64) -> DVec3 {
    let rn = r.length();
    let up = r / rn;
    let speed = (mu * (2.0 / rn - 2.0 / (rp + ra))).max(0.0).sqrt();
    // h² = μp, with the semi-latus rectum p = 2 rp ra / (rp + ra).
    let h = (mu * 2.0 * rp * ra / (rp + ra)).sqrt();
    let cos_g = if speed > 0.0 { (h / (rn * speed)).min(1.0) } else { 1.0 };
    let sin_g = (1.0 - cos_g * cos_g).sqrt().copysign(v.dot(up));
    // Unit normals of planes through r: cos φ e1 + sin φ e2, e1 the current orbit's. Their z
    // component is k cos(φ − φ0), and the inclination asks for cos(inc).
    let n_now = r.cross(v);
    let e1 = (n_now - up * n_now.dot(up)).normalize();
    let e2 = up.cross(e1);
    let k = e1.z.hypot(e2.z);
    let phi0 = e2.z.atan2(e1.z);
    let d = (inc.cos() / k).clamp(-1.0, 1.0).acos();
    let phi = [wrap_pi(phi0 + d), wrap_pi(phi0 - d)]
        .into_iter()
        .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap_or(0.0);
    let n = e1 * phi.cos() + e2 * phi.sin();
    (n.cross(up) * cos_g + up * sin_g) * speed
}

/// Specific orbital energy of an orbit with these perigee and apogee radii.
pub fn energy_of(rp: f64, ra: f64, mu: f64) -> f64 {
    -mu / (rp + ra)
}

/// Mean motion (rad/s) for a semi-major axis.
pub fn mean_motion(a: f64, mu: f64) -> f64 {
    (mu / a.powi(3)).sqrt()
}

pub fn normalize_angle_deg(a: f64) -> f64 {
    let x = a.rem_euclid(360.0);
    if x > 180.0 { x - 360.0 } else { x }
}

pub const HALF_TURN: f64 = PI;

#[cfg(test)]
mod tests {
    use super::*;

    /// The ISS's elements from a TLE come back from the state SGP4 predicts at its epoch, while
    /// the osculating ones from that state are kilometres off.
    #[test]
    fn mean_elements_recover_a_tle() {
        let deg = |d: f64| d.to_radians();
        // 2 25544  51.6461 221.2784 0001413  89.1723 280.4612 15.49507896236008
        let orbit = sgp4::Orbit::from_kozai_elements(
            &sgp4::WGS72,
            deg(51.6461),
            deg(221.2784),
            0.000_141_3,
            deg(89.1723),
            deg(280.4612),
            15.495_078_96 * TAU / 1440.0,
        )
        .expect("valid elements");
        let n = orbit.mean_motion;
        let p = sgp4::Constants::new(sgp4::WGS72, sgp4::iau_epoch_to_sidereal_time, 20.5, 0.0, orbit)
            .expect("valid orbit")
            .propagate(sgp4::MinutesSinceEpoch(0.0))
            .expect("propagates");
        let (r, v) = (DVec3::from(p.position) * 1000.0, DVec3::from(p.velocity) * 1000.0);
        let mean = mean_elements(r, v, years(20.5)).expect("converges");
        let a = (sgp4::WGS72.ke / n).powf(2.0 / 3.0) * sgp4::WGS72.ae * 1000.0;
        assert!((mean.semi_major_axis - a).abs() < 1e-3, "{mean:?}");
        assert!((mean.eccentricity - 0.000_141_3).abs() < 1e-10, "{mean:?}");
        assert!((mean.inclination - 51.6461).abs() < 1e-8, "{mean:?}");
        assert!((mean.raan - 221.2784).abs() < 1e-8, "{mean:?}");
        assert!((mean.arg_perigee - 89.1723).abs() < 1e-5, "{mean:?}");
        let osc = Elements::from_state(r, v);
        assert!((osc.apogee_km - mean.apogee_km).abs() > 3.0, "{osc:?}");
    }

    fn years(y: f64) -> Epoch {
        Epoch::from_j2000_seconds(y * 365.25 * 86_400.0)
    }

    /// Transfer orbits like the ones Falcon 9 leaves geostationary satellites in, sub- and
    /// supersynchronous, and a geostationary one (SDP4's synchronous resonance).
    #[test]
    fn mean_elements_recover_deep_space_tles() {
        let deg = |d: f64| d.to_radians();
        for (inc, e, w, m, rev_per_day) in [
            (26.9, 0.6239, 180.0, 5.0, 2.95),
            (26.9, 0.6239, 180.0, 180.0, 2.95),
            (26.8, 0.8218, 179.0, 3.0, 1.168),
            (0.05, 0.0002, 30.0, 100.0, 1.0027),
        ] {
            let orbit = sgp4::Orbit::from_kozai_elements(
                &sgp4::WGS72,
                deg(inc),
                deg(100.0),
                e,
                deg(w),
                deg(m),
                rev_per_day * TAU / 1440.0,
            )
            .expect("valid elements");
            let n = orbit.mean_motion;
            let p = sgp4::Constants::new(sgp4::WGS72, sgp4::iau_epoch_to_sidereal_time, 26.2, 0.0, orbit)
                .expect("valid orbit")
                .propagate(sgp4::MinutesSinceEpoch(0.0))
                .expect("propagates");
            let (r, v) = (DVec3::from(p.position) * 1000.0, DVec3::from(p.velocity) * 1000.0);
            let mean = mean_elements(r, v, years(26.2)).expect("converges");
            let a = (sgp4::WGS72.ke / n).powf(2.0 / 3.0) * sgp4::WGS72.ae * 1000.0;
            let at = format!("{inc}° {e} M {m}°: {mean:?}");
            assert!((mean.semi_major_axis - a).abs() < 1e-3, "{at}");
            assert!((mean.eccentricity - e).abs() < 1e-9, "{at}");
            assert!((mean.inclination - inc).abs() < 1e-7, "{at}");
            assert!(wrap_pi(deg(mean.raan - 100.0)).abs() < 1e-8, "{at}");
            if e > 0.01 {
                assert!(wrap_pi(deg(mean.arg_perigee - w)).abs() < 1e-8, "{at}");
            }
        }
    }

    #[test]
    fn elements_round_trip() {
        let el = Elements {
            semi_major_axis: R_EQ + 500_000.0,
            eccentricity: 0.01,
            inclination: 53.0,
            raan: 120.0,
            arg_perigee: 45.0,
            true_anomaly: 200.0,
            perigee_km: 0.0,
            apogee_km: 0.0,
            period_min: 0.0,
            mean: false,
        };
        let (r, v) = el.to_state(MU_EARTH);
        let back = Elements::from_state(r, v);
        assert!((back.semi_major_axis - el.semi_major_axis).abs() < 1e-3);
        assert!((back.eccentricity - 0.01).abs() < 1e-12);
        assert!((back.inclination - 53.0).abs() < 1e-9);
        assert!((back.raan - 120.0).abs() < 1e-9);
        assert!((back.arg_perigee - 45.0).abs() < 1e-7);
        assert!((back.true_anomaly - 200.0).abs() < 1e-7);
        assert!((back.period_min - 94.0).abs() < 1.0);
    }

    #[test]
    fn required_velocity_turns_the_plane_and_reshapes_the_orbit() {
        let (rp, ra) = (R_EQ + 150_000.0, R_EQ + 500_000.0);
        let el = Elements {
            semi_major_axis: 0.5 * (rp + ra),
            eccentricity: (ra - rp) / (ra + rp),
            inclination: 36.1,
            raan: 30.0,
            arg_perigee: 200.0,
            true_anomaly: 170.0,
            perigee_km: 0.0,
            apogee_km: 0.0,
            period_min: 0.0,
            mean: false,
        };
        let (r, v) = el.to_state(MU_EARTH);
        let same = required_velocity(r, v, rp, ra, 36.1_f64.to_radians(), MU_EARTH);
        assert!((same - v).length() < 1e-6, "{}", (same - v).length());

        let w = required_velocity(
            r,
            v,
            R_EQ + 450_000.0,
            R_EQ + 520_000.0,
            49.4_f64.to_radians(),
            MU_EARTH,
        );
        let got = Elements::from_state(r, w);
        assert!((got.perigee_km - 450.0).abs() < 1e-3, "perigee {}", got.perigee_km);
        assert!((got.apogee_km - 520.0).abs() < 1e-3, "apogee {}", got.apogee_km);
        assert!((got.inclination - 49.4).abs() < 1e-9, "inclination {}", got.inclination);
        // Still climbing, as it was.
        assert!(w.dot(r) > 0.0 && v.dot(r) > 0.0);
    }

    #[test]
    fn circular_speed_at_radius() {
        let r = R_EQ + 400_000.0;
        let (v, g) = conditions_at_radius(r, r, r, MU_EARTH).unwrap();
        assert!((v - 7668.6).abs() < 1.0, "{v}");
        assert!(g.abs() < 1e-6);
    }
}
