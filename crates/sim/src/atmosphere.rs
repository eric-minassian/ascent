//! The U.S. Standard Atmosphere, 1976.
//!
//! Below 86 km: the standard's seven geopotential layers, computed exactly. From 86 to 1000 km:
//! its tabulated temperature, pressure and density, interpolated log-linearly. The upper
//! atmosphere really varies by an order of magnitude with solar activity; the standard sits
//! between solar minimum and maximum.

const R_AIR: f64 = 287.053_07; // J/(kg K): R* / M0 = 8314.32 / 28.9644
const GAMMA: f64 = 1.4;
const G0: f64 = 9.80665;
/// Effective Earth radius for geopotential altitude, m.
const R0: f64 = 6_356_766.0;

/// (geopotential base altitude m, base temperature K, lapse rate K/m, base pressure Pa)
const LAYERS: [(f64, f64, f64, f64); 7] = [
    (0.0, 288.15, -0.0065, 101_325.0),
    (11_000.0, 216.65, 0.0, 22_632.06),
    (20_000.0, 216.65, 0.001, 5_474.889),
    (32_000.0, 228.65, 0.0028, 868.018_7),
    (47_000.0, 270.65, 0.0, 110.906_3),
    (51_000.0, 270.65, -0.0028, 66.938_87),
    (71_000.0, 214.65, -0.002, 3.956_420),
];

/// Geometric altitude (km), kinetic temperature (K), pressure (Pa), density (kg/m^3), from the
/// standard's tables for 86–1000 km.
const UPPER: [(f64, f64, f64, f64); 25] = [
    (86.0, 186.87, 3.7338e-1, 6.958e-6),
    (90.0, 186.87, 1.8359e-1, 3.416e-6),
    (95.0, 188.42, 7.5966e-2, 1.393e-6),
    (100.0, 195.08, 3.2011e-2, 5.604e-7),
    (105.0, 208.84, 1.4477e-2, 2.325e-7),
    (110.0, 240.00, 7.1042e-3, 9.708e-8),
    (115.0, 300.00, 4.0096e-3, 4.289e-8),
    (120.0, 360.00, 2.5382e-3, 2.222e-8),
    (130.0, 469.27, 1.2505e-3, 8.152e-9),
    (140.0, 559.63, 7.2028e-4, 3.831e-9),
    (150.0, 634.39, 4.5422e-4, 2.076e-9),
    (160.0, 696.29, 3.0395e-4, 1.233e-9),
    (180.0, 790.07, 1.5271e-4, 5.194e-10),
    (200.0, 854.56, 8.4736e-5, 2.541e-10),
    (250.0, 941.33, 2.4767e-5, 6.073e-11),
    (300.0, 976.01, 8.7704e-6, 1.916e-11),
    (350.0, 990.06, 3.4518e-6, 7.014e-12),
    (400.0, 995.83, 1.4518e-6, 2.803e-12),
    (450.0, 998.22, 6.4468e-7, 1.184e-12),
    (500.0, 999.24, 3.0236e-7, 5.215e-13),
    (600.0, 999.85, 8.2130e-8, 1.137e-13),
    (700.0, 999.97, 3.1908e-8, 3.070e-14),
    (800.0, 999.99, 1.7036e-8, 1.136e-14),
    (900.0, 1000.0, 1.0873e-8, 5.759e-15),
    (1000.0, 1000.0, 7.5138e-9, 3.561e-15),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereState {
    pub temperature: f64,
    pub pressure: f64,
    pub density: f64,
    pub speed_of_sound: f64,
}

impl AtmosphereState {
    pub const VACUUM: Self = Self {
        temperature: 1000.0,
        pressure: 0.0,
        density: 0.0,
        speed_of_sound: 634.0,
    };
}

/// The atmosphere at a geometric altitude (m) above the ellipsoid.
pub fn ussa76(altitude: f64) -> AtmosphereState {
    if altitude >= 1_000_000.0 {
        return AtmosphereState::VACUUM;
    }
    if altitude < 86_000.0 {
        let h = R0 * altitude / (R0 + altitude);
        let mut layer = LAYERS[0];
        for l in LAYERS {
            if h >= l.0 {
                layer = l;
            }
        }
        let (hb, tb, lapse, pb) = layer;
        let t = tb + lapse * (h - hb);
        let p = if lapse == 0.0 {
            pb * (-G0 * (h - hb) / (R_AIR * tb)).exp()
        } else {
            pb * (tb / t).powf(G0 / (R_AIR * lapse))
        };
        let rho = p / (R_AIR * t);
        return AtmosphereState {
            temperature: t,
            pressure: p,
            density: rho,
            speed_of_sound: (GAMMA * R_AIR * t).sqrt(),
        };
    }
    let km = altitude / 1000.0;
    let i = UPPER.partition_point(|row| row.0 <= km).clamp(1, UPPER.len() - 1);
    let (h0, t0, p0, d0) = UPPER[i - 1];
    let (h1, t1, p1, d1) = UPPER[i];
    let f = (km - h0) / (h1 - h0);
    let t = t0 + (t1 - t0) * f;
    let p = (p0.ln() + (p1.ln() - p0.ln()) * f).exp();
    let rho = (d0.ln() + (d1.ln() - d0.ln()) * f).exp();
    AtmosphereState {
        temperature: t,
        pressure: p,
        density: rho,
        speed_of_sound: (GAMMA * R_AIR * t).sqrt(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        ((a - b) / b).abs() < rel
    }

    #[test]
    fn matches_published_table() {
        // Geometric altitude, T, p, rho from the 1976 standard's tables.
        for &(h, t, p, rho) in &[
            (0.0, 288.15, 101_325.0, 1.2250),
            (5_000.0, 255.676, 54_048.0, 0.736_43),
            (11_019.0, 216.65, 22_632.0, 0.363_92),
            (20_000.0, 216.65, 5_529.3, 0.088_91),
            (32_000.0, 228.49, 889.06, 0.013_555),
            (50_000.0, 270.65, 79.779, 0.001_026_9),
            (80_000.0, 198.64, 1.0524, 1.8458e-5),
        ] {
            let a = ussa76(h);
            assert!(close(a.temperature, t, 1e-3), "T at {h}: {}", a.temperature);
            assert!(close(a.pressure, p, 2e-3), "p at {h}: {}", a.pressure);
            assert!(close(a.density, rho, 2e-3), "rho at {h}: {}", a.density);
        }
        assert!(close(ussa76(0.0).speed_of_sound, 340.294, 1e-4));
    }

    #[test]
    fn continuous_at_86_km() {
        let below = ussa76(85_999.0);
        let above = ussa76(86_001.0);
        assert!(
            close(below.density, above.density, 0.02),
            "{} vs {}",
            below.density,
            above.density
        );
        assert!(close(below.pressure, above.pressure, 0.02));
    }

    #[test]
    fn upper_atmosphere_values() {
        assert!(close(ussa76(400_000.0).density, 2.803e-12, 1e-6));
        assert!(close(
            ussa76(550_000.0).density,
            (5.215e-13f64.ln() * 0.5 + 1.137e-13f64.ln() * 0.5).exp(),
            1e-9
        ));
        assert_eq!(ussa76(2_000_000.0).density, 0.0);
    }
}
