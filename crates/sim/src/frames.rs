//! Reference frames.
//!
//! The inertial frame is Earth-centred with z along the rotation axis and x toward the mean
//! equinox (precession, nutation and polar motion are ignored). The Earth-fixed frame turns
//! about z by the Earth rotation angle θ: r_ecef = Rz(θ) r_eci.

use crate::constants::{E2, OMEGA_EARTH, R_EQ};
use glam::DVec3;

/// Earth's angular velocity vector in the inertial frame.
pub const OMEGA_VEC: DVec3 = DVec3::new(0.0, 0.0, OMEGA_EARTH);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geodetic {
    /// Geodetic latitude, rad.
    pub lat: f64,
    /// Longitude, rad, in (-π, π].
    pub lon: f64,
    /// Height above the WGS84 ellipsoid, m.
    pub alt: f64,
}

impl Geodetic {
    pub fn from_degrees(lat: f64, lon: f64, alt: f64) -> Self {
        Self {
            lat: lat.to_radians(),
            lon: lon.to_radians(),
            alt,
        }
    }
}

pub fn geodetic_to_ecef(g: Geodetic) -> DVec3 {
    let (slat, clat) = g.lat.sin_cos();
    let (slon, clon) = g.lon.sin_cos();
    let n = R_EQ / (1.0 - E2 * slat * slat).sqrt();
    DVec3::new(
        (n + g.alt) * clat * clon,
        (n + g.alt) * clat * slon,
        (n * (1.0 - E2) + g.alt) * slat,
    )
}

/// Geodetic coordinates of an Earth-fixed position. Converges to well under a millimetre at
/// any altitude in a few iterations; the height formula stays well conditioned at the poles.
pub fn ecef_to_geodetic(r: DVec3) -> Geodetic {
    let p = (r.x * r.x + r.y * r.y).sqrt();
    let lon = r.y.atan2(r.x);
    if p < 1e-9 {
        let lat = if r.z >= 0.0 {
            std::f64::consts::FRAC_PI_2
        } else {
            -std::f64::consts::FRAC_PI_2
        };
        let b = R_EQ * (1.0 - E2).sqrt();
        return Geodetic {
            lat,
            lon,
            alt: r.z.abs() - b,
        };
    }
    let mut lat = r.z.atan2(p * (1.0 - E2));
    for _ in 0..6 {
        let (s, c) = lat.sin_cos();
        let n = R_EQ / (1.0 - E2 * s * s).sqrt();
        let alt = p * c + r.z * s - R_EQ * (1.0 - E2 * s * s).sqrt();
        let next = r.z.atan2(p * (1.0 - E2 * n / (n + alt)));
        let done = (next - lat).abs() < 1e-13;
        lat = next;
        if done {
            break;
        }
    }
    let (s, c) = lat.sin_cos();
    let alt = p * c + r.z * s - R_EQ * (1.0 - E2 * s * s).sqrt();
    Geodetic { lat, lon, alt }
}

/// Rotates an inertial vector into the Earth-fixed frame for Earth rotation angle `theta`.
pub fn eci_to_ecef(v: DVec3, theta: f64) -> DVec3 {
    let (s, c) = theta.sin_cos();
    DVec3::new(c * v.x + s * v.y, -s * v.x + c * v.y, v.z)
}

pub fn ecef_to_eci(v: DVec3, theta: f64) -> DVec3 {
    eci_to_ecef(v, -theta)
}

/// Velocity relative to the rotating Earth, expressed in the inertial frame.
pub fn relative_velocity(r: DVec3, v: DVec3) -> DVec3 {
    v - OMEGA_VEC.cross(r)
}

/// East, north and up unit vectors at a geodetic position, in the Earth-fixed frame.
pub fn enu_basis(lat: f64, lon: f64) -> (DVec3, DVec3, DVec3) {
    let (slat, clat) = lat.sin_cos();
    let (slon, clon) = lon.sin_cos();
    let east = DVec3::new(-slon, clon, 0.0);
    let north = DVec3::new(-slat * clon, -slat * slon, clat);
    let up = DVec3::new(clat * clon, clat * slon, slat);
    (east, north, up)
}

/// Great-circle distance on a sphere of mean Earth radius between two geodetic points, m.
pub fn surface_distance(a: Geodetic, b: Geodetic) -> f64 {
    const R_MEAN: f64 = 6_371_008.8;
    let dlat = b.lat - a.lat;
    let dlon = b.lon - a.lon;
    let h = (dlat / 2.0).sin().powi(2) + a.lat.cos() * b.lat.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R_MEAN * h.sqrt().min(1.0).asin()
}

/// Initial bearing from `a` to `b`, rad clockwise from north.
pub fn bearing(a: Geodetic, b: Geodetic) -> f64 {
    let dlon = b.lon - a.lon;
    let y = dlon.sin() * b.lat.cos();
    let x = a.lat.cos() * b.lat.sin() - a.lat.sin() * b.lat.cos() * dlon.cos();
    y.atan2(x)
}

/// The point `distance` metres from `a` along a great circle starting at `bearing`.
pub fn destination(a: Geodetic, bearing: f64, distance: f64) -> Geodetic {
    const R_MEAN: f64 = 6_371_008.8;
    let d = distance / R_MEAN;
    let lat = (a.lat.sin() * d.cos() + a.lat.cos() * d.sin() * bearing.cos()).asin();
    let lon = a.lon + (bearing.sin() * d.sin() * a.lat.cos()).atan2(d.cos() - a.lat.sin() * lat.sin());
    Geodetic {
        lat,
        lon: wrap_pi(lon),
        alt: a.alt,
    }
}

pub fn wrap_pi(a: f64) -> f64 {
    let t = (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU);
    t - std::f64::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geodetic_round_trip() {
        for &(lat, lon, alt) in &[
            (28.5618, -80.5772, 0.0),
            (34.632, -120.611, 100.0),
            (-89.9, 10.0, 550_000.0),
            (0.0, 179.9, 35_786_000.0),
            (89.99999, 0.0, -50.0),
        ] {
            let g = Geodetic::from_degrees(lat, lon, alt);
            let back = ecef_to_geodetic(geodetic_to_ecef(g));
            assert!((back.lat - g.lat).abs() < 1e-11, "lat {lat}");
            assert!((wrap_pi(back.lon - g.lon)).abs() < 1e-11, "lon {lon}");
            assert!((back.alt - g.alt).abs() < 1e-4, "alt {alt}: {}", back.alt);
        }
    }

    #[test]
    fn equator_and_pole_radii() {
        let eq = geodetic_to_ecef(Geodetic::from_degrees(0.0, 0.0, 0.0));
        assert!((eq.length() - R_EQ).abs() < 1e-6);
        let pole = geodetic_to_ecef(Geodetic::from_degrees(90.0, 0.0, 0.0));
        assert!((pole.z - 6_356_752.314_2).abs() < 1e-3);
    }

    #[test]
    fn destination_and_distance_agree() {
        let a = Geodetic::from_degrees(28.5, -80.5, 0.0);
        let b = destination(a, 45f64.to_radians(), 600_000.0);
        assert!((surface_distance(a, b) - 600_000.0).abs() < 1e-3);
        assert!((bearing(a, b) - 45f64.to_radians()).abs() < 1e-9);
    }
}
