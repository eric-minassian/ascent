//! Two-body (osculating) orbital elements.

use crate::constants::{MU_EARTH, R_EQ};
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
    fn circular_speed_at_radius() {
        let r = R_EQ + 400_000.0;
        let (v, g) = conditions_at_radius(r, r, r, MU_EARTH).unwrap();
        assert!((v - 7668.6).abs() < 1.0, "{v}");
        assert!(g.abs() < 1e-6);
    }
}
