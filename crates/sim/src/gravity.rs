//! Earth's gravity: the central term plus the zonal harmonics J2–J4.
//!
//! The zonal terms are symmetric about the rotation axis, so the field can be evaluated directly in
//! the inertial frame. J2 (Earth's oblateness) is the term that matters: it moves orbit planes by
//! several degrees a day and shifts a launch's insertion by kilometres; J3 and J4 are a thousand
//! times smaller.

use crate::constants::{J2, J3, J4, MU_EARTH, R_EQ};
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GravityModel {
    pub mu: f64,
    /// Highest zonal degree included (0 = point mass, up to 4).
    pub zonal_degree: u8,
}

impl Default for GravityModel {
    fn default() -> Self {
        Self {
            mu: MU_EARTH,
            zonal_degree: 4,
        }
    }
}

impl GravityModel {
    pub fn point_mass() -> Self {
        Self {
            mu: MU_EARTH,
            zonal_degree: 0,
        }
    }

    pub fn acceleration(&self, r: DVec3) -> DVec3 {
        let r2 = r.length_squared();
        let rn = r2.sqrt();
        let mut a = -self.mu / (r2 * rn) * r;
        if self.zonal_degree < 2 {
            return a;
        }
        let (x, y, z) = (r.x, r.y, r.z);
        let z2 = z * z / r2;
        let r5 = r2 * r2 * rn;
        let k2 = -1.5 * J2 * self.mu * R_EQ * R_EQ / r5;
        a += DVec3::new(
            k2 * x * (1.0 - 5.0 * z2),
            k2 * y * (1.0 - 5.0 * z2),
            k2 * z * (3.0 - 5.0 * z2),
        );
        if self.zonal_degree >= 3 {
            let r7 = r5 * r2;
            let k3 = -2.5 * J3 * self.mu * R_EQ.powi(3) / r7;
            let xy = 3.0 * z - 7.0 * z * z2;
            a += DVec3::new(
                k3 * x * xy,
                k3 * y * xy,
                k3 * (6.0 * z * z - 7.0 * z * z * z2 - 0.6 * r2),
            );
        }
        if self.zonal_degree >= 4 {
            let r7 = r5 * r2;
            let k4 = 1.875 * J4 * self.mu * R_EQ.powi(4) / r7;
            let xy = 1.0 - 14.0 * z2 + 21.0 * z2 * z2;
            a += DVec3::new(
                k4 * x * xy,
                k4 * y * xy,
                k4 * z * (5.0 - 70.0 / 3.0 * z2 + 21.0 * z2 * z2),
            );
        }
        a
    }

    /// Gravitational potential (positive, m^2/s^2); its gradient is [`Self::acceleration`].
    pub fn potential(&self, r: DVec3) -> f64 {
        let rn = r.length();
        let s = r.z / rn;
        let mut sum = 1.0;
        if self.zonal_degree >= 2 {
            let p2 = 0.5 * (3.0 * s * s - 1.0);
            sum -= J2 * (R_EQ / rn).powi(2) * p2;
        }
        if self.zonal_degree >= 3 {
            let p3 = 0.5 * (5.0 * s.powi(3) - 3.0 * s);
            sum -= J3 * (R_EQ / rn).powi(3) * p3;
        }
        if self.zonal_degree >= 4 {
            let p4 = (35.0 * s.powi(4) - 30.0 * s * s + 3.0) / 8.0;
            sum -= J4 * (R_EQ / rn).powi(4) * p4;
        }
        self.mu / rn * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceleration_is_gradient_of_potential() {
        let g = GravityModel::default();
        for r in [
            DVec3::new(6_700_000.0, 1_000_000.0, 2_500_000.0),
            DVec3::new(-3_000_000.0, 4_000_000.0, -5_000_000.0),
            DVec3::new(100.0, -200.0, 6_400_000.0),
        ] {
            let a = g.acceleration(r);
            let h = 1.0;
            let grad = DVec3::new(
                (g.potential(r + DVec3::X * h) - g.potential(r - DVec3::X * h)) / (2.0 * h),
                (g.potential(r + DVec3::Y * h) - g.potential(r - DVec3::Y * h)) / (2.0 * h),
                (g.potential(r + DVec3::Z * h) - g.potential(r - DVec3::Z * h)) / (2.0 * h),
            );
            assert!((a - grad).length() < 1e-6, "{a:?} vs {grad:?}");
        }
    }

    #[test]
    fn surface_gravity_is_about_9_8() {
        let g = GravityModel::default();
        let a = g.acceleration(DVec3::new(R_EQ, 0.0, 0.0)).length();
        // Gravitation alone (no centrifugal term) at the equator: 9.814 m/s^2.
        assert!((a - 9.814).abs() < 0.003, "{a}");
    }
}
