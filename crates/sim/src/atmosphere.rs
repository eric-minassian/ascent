//! The air a flight climbs through: the U.S. Standard Atmosphere, 1976, or a radiosonde sounding
//! from near the launch blended into it.
//!
//! Below 86 km: the standard's seven geopotential layers, computed exactly. From 86 to 1000 km:
//! its tabulated temperature, pressure and density, interpolated log-linearly. The upper
//! atmosphere really varies by an order of magnitude with solar activity; the standard sits
//! between solar minimum and maximum.

use serde::{Deserialize, Serialize};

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

/// A radiosonde profile from near the launch: the temperature, pressure and wind the vehicle
/// actually climbed through, up to where the balloon burst (about 30 km).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sounding {
    /// Where the balloon went up, e.g. "Cape Canaveral (USM00074794)".
    pub station: String,
    /// When it went up, UTC.
    pub released: String,
    /// Geometric altitude (m), temperature (K) and pressure (Pa), rising.
    pub levels: Vec<[f64; 3]>,
    /// Geometric altitude (m) and the wind's speed toward east and toward north (m/s), rising.
    pub winds: Vec<[f64; 3]>,
    /// Geometric altitude (m) and dew point (K), rising, wherever the sonde measured humidity.
    #[serde(default)]
    pub dewpoints: Vec<[f64; 2]>,
}

/// Height over which a sounding's departure from the standard fades out above its top, m.
const BLEND: f64 = 5_000.0;

/// The atmosphere a flight flies through.
#[derive(Clone, Debug, Default)]
pub struct Atmosphere {
    sounding: Option<Sounding>,
}

impl Atmosphere {
    /// The standard atmosphere, or this sounding blended into it (one with fewer than two levels
    /// is ignored).
    pub fn new(sounding: Option<Sounding>) -> Self {
        Self {
            sounding: sounding.filter(|s| s.levels.len() >= 2),
        }
    }

    /// The air at a geometric altitude (m) above the ellipsoid.
    pub fn at(&self, altitude: f64) -> AtmosphereState {
        let Some(s) = &self.sounding else {
            return ussa76(altitude);
        };
        let [z0, t0, p0] = s.levels[0];
        let [zt, tt, pt] = s.levels[s.levels.len() - 1];
        let (t, p) = if altitude <= z0 {
            (t0, p0 * (-G0 * (altitude - z0) / (R_AIR * t0)).exp())
        } else if altitude <= zt {
            let i = s
                .levels
                .partition_point(|l| l[0] <= altitude)
                .clamp(1, s.levels.len() - 1);
            let ([za, ta, pa], [zb, tb, pb]) = (s.levels[i - 1], s.levels[i]);
            let f = (altitude - za) / (zb - za);
            (ta + (tb - ta) * f, (pa.ln() + (pb / pa).ln() * f).exp())
        } else {
            // Above the burst the standard takes over, the sounding's offset from it at the top
            // fading out.
            let f = (-(altitude - zt) / BLEND).exp();
            if f < 1e-9 {
                return ussa76(altitude);
            }
            let (std, top) = (ussa76(altitude), ussa76(zt));
            (
                std.temperature + (tt - top.temperature) * f,
                std.pressure * (pt / top.pressure).powf(f),
            )
        };
        AtmosphereState {
            temperature: t,
            pressure: p,
            density: p / (R_AIR * t),
            speed_of_sound: (GAMMA * R_AIR * t).sqrt(),
        }
    }

    /// The wind toward east and toward north (m/s) at a geometric altitude: none without a
    /// sounding, and above its top level fading out over `BLEND`.
    pub fn wind(&self, altitude: f64) -> (f64, f64) {
        let Some(w) = self.sounding.as_ref().map(|s| &s.winds).filter(|w| !w.is_empty()) else {
            return (0.0, 0.0);
        };
        let [zt, et, nt] = w[w.len() - 1];
        if altitude >= zt {
            let f = (-(altitude - zt) / BLEND).exp();
            return (et * f, nt * f);
        }
        if altitude <= w[0][0] {
            return (w[0][1], w[0][2]);
        }
        let i = w.partition_point(|l| l[0] <= altitude).clamp(1, w.len() - 1);
        let ([za, ea, na], [zb, eb, nb]) = (w[i - 1], w[i]);
        let f = (altitude - za) / (zb - za);
        (ea + (eb - ea) * f, na + (nb - na) * f)
    }

    /// Partial pressure of water vapour (Pa) at a geometric altitude: from the sounding's dew
    /// points where it has them, the standard profile's mixing ratio elsewhere, the sounding's
    /// departure from it fading out above its top as the temperature's does.
    pub fn vapour_pressure(&self, altitude: f64) -> f64 {
        let p = self.at(altitude).pressure;
        let standard = |z: f64| standard_water(z) * self.at(z).pressure;
        let Some(d) = self.sounding.as_ref().map(|s| &s.dewpoints).filter(|d| !d.is_empty()) else {
            return standard(altitude);
        };
        let [zt, tdt] = d[d.len() - 1];
        if altitude >= zt {
            let top = saturation_pressure(tdt) / self.at(zt).pressure;
            let f = (-(altitude - zt) / BLEND).exp();
            return p * (standard_water(altitude) + (top - standard_water(zt)) * f).max(0.0);
        }
        let td = if altitude <= d[0][0] {
            d[0][1]
        } else {
            let i = d.partition_point(|l| l[0] <= altitude).clamp(1, d.len() - 1);
            let ([za, ta], [zb, tb]) = (d[i - 1], d[i]);
            ta + (tb - ta) * (altitude - za) / (zb - za)
        };
        saturation_pressure(td).min(p)
    }

    pub fn sounding(&self) -> Option<&Sounding> {
        self.sounding.as_ref()
    }
}

/// Water vapour's volume mixing ratio in the U.S. Standard model of the AFGL constituent profiles
/// (Anderson et al. 1986, AFGL-TR-86-0110), every km from the ground to 15 km; 5 ppmv above.
const STANDARD_WATER: [f64; 16] = [
    7.75e-3, 6.07e-3, 4.63e-3, 3.18e-3, 2.16e-3, 1.40e-3, 9.25e-4, 5.72e-4, 3.67e-4, 1.58e-4, 7.00e-5, 3.61e-5,
    1.91e-5, 1.09e-5, 5.93e-6, 5.00e-6,
];

/// The standard profile's water vapour mixing ratio by volume, log-linear between its levels.
fn standard_water(altitude: f64) -> f64 {
    let km = (altitude / 1_000.0).clamp(0.0, (STANDARD_WATER.len() - 1) as f64);
    let i = (km.floor() as usize).min(STANDARD_WATER.len() - 2);
    let f = km - i as f64;
    (STANDARD_WATER[i].ln() * (1.0 - f) + STANDARD_WATER[i + 1].ln() * f).exp()
}

/// Water's critical point, K and Pa (IAPWS).
const T_CRITICAL: f64 = 647.096;
const P_CRITICAL: f64 = 22.064e6;
const T_TRIPLE: f64 = 273.16;

/// Saturation vapour pressure over liquid water, Pa: IAPWS's saturation line (Wagner & Pruss 1993)
/// from the triple point to the critical point, and Murphy & Koop's (2005) for supercooled water
/// below it. Infinite past the critical point, where no liquid stands.
pub fn saturation_pressure(t: f64) -> f64 {
    if t >= T_CRITICAL {
        return f64::INFINITY;
    }
    if t >= T_TRIPLE {
        let tau = 1.0 - t / T_CRITICAL;
        let sum = -7.859_517_83 * tau + 1.844_082_59 * tau.powf(1.5) - 11.786_649_7 * tau.powi(3)
            + 22.680_741_1 * tau.powf(3.5)
            - 15.961_871_9 * tau.powi(4)
            + 1.801_225_02 * tau.powf(7.5);
        return P_CRITICAL * (T_CRITICAL / t * sum).exp();
    }
    let t = t.max(123.0);
    (54.842_763 - 6_763.22 / t - 4.210 * t.ln()
        + 0.000_367 * t
        + (0.0415 * (t - 218.8)).tanh() * (53.878 - 1_331.22 / t - 9.445_23 * t.ln() + 0.014_025 * t))
        .exp()
}

/// Saturation vapour pressure over ice, Pa (Murphy & Koop 2005, from 110 K to the triple point).
pub fn ice_saturation_pressure(t: f64) -> f64 {
    let t = t.clamp(110.0, T_TRIPLE);
    (9.550_426 - 5_723.265 / t + 3.530_68 * t.ln() - 0.007_283_32 * t).exp()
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

    fn sounding() -> Sounding {
        Sounding {
            station: "Test".into(),
            released: "2025-01-01T00:00Z".into(),
            levels: vec![
                [0.0, 300.0, 101_000.0],
                [10_000.0, 240.0, 27_000.0],
                [30_000.0, 225.0, 1_200.0],
            ],
            winds: vec![[0.0, 2.0, 0.0], [12_000.0, 40.0, -10.0], [30_000.0, 10.0, 0.0]],
            dewpoints: vec![[0.0, 290.0], [5_000.0, 260.0]],
        }
    }

    #[test]
    fn sounding_interpolates_and_hands_back_to_the_standard() {
        let a = Atmosphere::new(Some(sounding()));
        let mid = a.at(5_000.0);
        assert!(close(mid.temperature, 270.0, 1e-9));
        assert!(close(mid.pressure, (101_000.0_f64 * 27_000.0).sqrt(), 1e-9));
        assert!(close(mid.density, mid.pressure / (R_AIR * 270.0), 1e-12));
        // Continuous through the top, and the standard again well above it.
        let (below, above) = (a.at(29_999.0), a.at(30_001.0));
        assert!(close(below.pressure, above.pressure, 1e-3));
        assert!(close(below.temperature, above.temperature, 1e-3));
        assert_eq!(a.at(150_000.0), ussa76(150_000.0));
        assert_eq!(Atmosphere::new(None).at(12_345.0), ussa76(12_345.0));
    }

    #[test]
    fn sounding_winds_interpolate_and_fade_above_the_top() {
        let a = Atmosphere::new(Some(sounding()));
        assert_eq!(a.wind(6_000.0), (21.0, -5.0));
        assert_eq!(a.wind(-10.0), (2.0, 0.0));
        let (e, n) = a.wind(30_000.0 + BLEND);
        assert!(close(e, 10.0 / std::f64::consts::E, 1e-12) && n == 0.0);
        assert_eq!(Atmosphere::new(None).wind(10_000.0), (0.0, 0.0));
    }

    #[test]
    fn saturation_follows_the_steam_tables() {
        // IAPWS-95 saturation pressures, and Murphy & Koop's table for supercooled water.
        for (t, p) in [
            (273.16, 611.657),
            (293.15, 2_339.2),
            (323.15, 12_352.0),
            (373.124, 101_325.0),
            (453.15, 1_002_800.0),
            (253.15, 125.6),
        ] {
            assert!(
                close(saturation_pressure(t), p, 2e-3),
                "{t} K: {}",
                saturation_pressure(t)
            );
        }
        // Continuous through the triple point.
        assert!(close(
            saturation_pressure(T_TRIPLE - 1e-6),
            saturation_pressure(T_TRIPLE),
            1e-3
        ));
        assert_eq!(saturation_pressure(700.0), f64::INFINITY);
        // Over ice: 611.657 Pa at the triple point, 103.26 Pa at −20 °C, 1.403 mPa at −100 °C.
        assert!(close(ice_saturation_pressure(T_TRIPLE), 611.657, 1e-3));
        assert!(close(ice_saturation_pressure(253.15), 103.26, 2e-3));
        assert!(close(ice_saturation_pressure(173.15), 1.403e-3, 0.01));
    }

    #[test]
    fn humidity_comes_from_the_dew_point_and_the_standard_above() {
        let a = Atmosphere::new(Some(sounding()));
        assert!(close(a.vapour_pressure(2_500.0), saturation_pressure(275.0), 1e-9));
        // Above the sonde's humidity the standard's mixing ratio takes over.
        let high = a.vapour_pressure(5_000.0 + 20.0 * BLEND);
        let p = a.at(5_000.0 + 20.0 * BLEND).pressure;
        assert!(close(high / p, standard_water(5_000.0 + 20.0 * BLEND), 1e-5));
        // The standard alone: 7,750 ppmv at the ground is 46% humidity at 15 °C.
        let std = Atmosphere::new(None);
        assert!(close(std.vapour_pressure(0.0), 7.75e-3 * 101_325.0, 1e-9));
        assert!(close(
            std.vapour_pressure(0.0) / saturation_pressure(288.15),
            0.46,
            0.02
        ));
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
