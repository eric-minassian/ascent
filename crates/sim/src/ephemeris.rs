//! Where the Moon is: Meeus, Astronomical Algorithms (2nd ed.), chapter 47, the main terms of
//! Chapront's ELP-2000/82, referred to the mean equator and equinox of date like the rest of the
//! inertial frame. Against JPL's DE441 it is within a few arcseconds and some tens of kilometres.

use crate::time::Epoch;
use glam::DVec3;

/// TT − UTC since 2017 (32.184 s plus 37 leap seconds). The Moon moves half an arcsecond a
/// second, so its theory needs Terrestrial Time where the rest of the simulation reads UTC.
const TT_MINUS_UTC: f64 = 69.184;

/// Multiples of D, M, M′ and F, and the sine coefficient for longitude (1e-6 °) and cosine
/// coefficient for distance (1e-3 km). Meeus table 47.A.
const LONGITUDE_DISTANCE: [(i8, i8, i8, i8, f64, f64); 60] = [
    (0, 0, 1, 0, 6_288_774.0, -20_905_355.0),
    (2, 0, -1, 0, 1_274_027.0, -3_699_111.0),
    (2, 0, 0, 0, 658_314.0, -2_955_968.0),
    (0, 0, 2, 0, 213_618.0, -569_925.0),
    (0, 1, 0, 0, -185_116.0, 48_888.0),
    (0, 0, 0, 2, -114_332.0, -3_149.0),
    (2, 0, -2, 0, 58_793.0, 246_158.0),
    (2, -1, -1, 0, 57_066.0, -152_138.0),
    (2, 0, 1, 0, 53_322.0, -170_733.0),
    (2, -1, 0, 0, 45_758.0, -204_586.0),
    (0, 1, -1, 0, -40_923.0, -129_620.0),
    (1, 0, 0, 0, -34_720.0, 108_743.0),
    (0, 1, 1, 0, -30_383.0, 104_755.0),
    (2, 0, 0, -2, 15_327.0, 10_321.0),
    (0, 0, 1, 2, -12_528.0, 0.0),
    (0, 0, 1, -2, 10_980.0, 79_661.0),
    (4, 0, -1, 0, 10_675.0, -34_782.0),
    (0, 0, 3, 0, 10_034.0, -23_210.0),
    (4, 0, -2, 0, 8_548.0, -21_636.0),
    (2, 1, -1, 0, -7_888.0, 24_208.0),
    (2, 1, 0, 0, -6_766.0, 30_824.0),
    (1, 0, -1, 0, -5_163.0, -8_379.0),
    (1, 1, 0, 0, 4_987.0, -16_675.0),
    (2, -1, 1, 0, 4_036.0, -12_831.0),
    (2, 0, 2, 0, 3_994.0, -10_445.0),
    (4, 0, 0, 0, 3_861.0, -11_650.0),
    (2, 0, -3, 0, 3_665.0, 14_403.0),
    (0, 1, -2, 0, -2_689.0, -7_003.0),
    (2, 0, -1, 2, -2_602.0, 0.0),
    (2, -1, -2, 0, 2_390.0, 10_056.0),
    (1, 0, 1, 0, -2_348.0, 6_322.0),
    (2, -2, 0, 0, 2_236.0, -9_884.0),
    (0, 1, 2, 0, -2_120.0, 5_751.0),
    (0, 2, 0, 0, -2_069.0, 0.0),
    (2, -2, -1, 0, 2_048.0, -4_950.0),
    (2, 0, 1, -2, -1_773.0, 4_130.0),
    (2, 0, 0, 2, -1_595.0, 0.0),
    (4, -1, -1, 0, 1_215.0, -3_958.0),
    (0, 0, 2, 2, -1_110.0, 0.0),
    (3, 0, -1, 0, -892.0, 3_258.0),
    (2, 1, 1, 0, -810.0, 2_616.0),
    (4, -1, -2, 0, 759.0, -1_897.0),
    (0, 2, -1, 0, -713.0, -2_117.0),
    (2, 2, -1, 0, -700.0, 2_354.0),
    (2, 1, -2, 0, 691.0, 0.0),
    (2, -1, 0, -2, 596.0, 0.0),
    (4, 0, 1, 0, 549.0, -1_423.0),
    (0, 0, 4, 0, 537.0, -1_117.0),
    (4, -1, 0, 0, 520.0, -1_571.0),
    (1, 0, -2, 0, -487.0, -1_739.0),
    (2, 1, 0, -2, -399.0, 0.0),
    (0, 0, 2, -2, -381.0, -4_421.0),
    (1, 1, 1, 0, 351.0, 0.0),
    (3, 0, -2, 0, -340.0, 0.0),
    (4, 0, -3, 0, 330.0, 0.0),
    (2, -1, 2, 0, 327.0, 0.0),
    (0, 2, 1, 0, -323.0, 1_165.0),
    (1, 1, -1, 0, 299.0, 0.0),
    (2, 0, 3, 0, 294.0, 0.0),
    (2, 0, -1, -2, 0.0, 8_752.0),
];

/// Multiples of D, M, M′ and F, and the sine coefficient for latitude (1e-6 °). Meeus table 47.B.
const LATITUDE: [(i8, i8, i8, i8, f64); 60] = [
    (0, 0, 0, 1, 5_128_122.0),
    (0, 0, 1, 1, 280_602.0),
    (0, 0, 1, -1, 277_693.0),
    (2, 0, 0, -1, 173_237.0),
    (2, 0, -1, 1, 55_413.0),
    (2, 0, -1, -1, 46_271.0),
    (2, 0, 0, 1, 32_573.0),
    (0, 0, 2, 1, 17_198.0),
    (2, 0, 1, -1, 9_266.0),
    (0, 0, 2, -1, 8_822.0),
    (2, -1, 0, -1, 8_216.0),
    (2, 0, -2, -1, 4_324.0),
    (2, 0, 1, 1, 4_200.0),
    (2, 1, 0, -1, -3_359.0),
    (2, -1, -1, 1, 2_463.0),
    (2, -1, 0, 1, 2_211.0),
    (2, -1, -1, -1, 2_065.0),
    (0, 1, -1, -1, -1_870.0),
    (4, 0, -1, -1, 1_828.0),
    (0, 1, 0, 1, -1_794.0),
    (0, 0, 0, 3, -1_749.0),
    (0, 1, -1, 1, -1_565.0),
    (1, 0, 0, 1, -1_491.0),
    (0, 1, 1, 1, -1_475.0),
    (0, 1, 1, -1, -1_410.0),
    (0, 1, 0, -1, -1_344.0),
    (1, 0, 0, -1, -1_335.0),
    (0, 0, 3, 1, 1_107.0),
    (4, 0, 0, -1, 1_021.0),
    (4, 0, -1, 1, 833.0),
    (0, 0, 1, -3, 777.0),
    (4, 0, -2, 1, 671.0),
    (2, 0, 0, -3, 607.0),
    (2, 0, 2, -1, 596.0),
    (2, -1, 1, -1, 491.0),
    (2, 0, -2, 1, -451.0),
    (0, 0, 3, -1, 439.0),
    (2, 0, 2, 1, 422.0),
    (2, 0, -3, -1, 421.0),
    (2, 1, -1, 1, -366.0),
    (2, 1, 0, 1, -351.0),
    (4, 0, 0, 1, 331.0),
    (2, -1, 1, 1, 315.0),
    (2, -2, 0, -1, 302.0),
    (0, 0, 1, 3, -283.0),
    (2, 1, 1, -1, -229.0),
    (1, 1, 0, -1, 223.0),
    (1, 1, 0, 1, 223.0),
    (0, 1, -2, -1, -220.0),
    (2, 1, -1, -1, -220.0),
    (1, 0, 1, 1, -185.0),
    (2, -1, -2, -1, 181.0),
    (0, 1, 2, 1, -177.0),
    (4, 0, -2, -1, 176.0),
    (4, -1, -1, -1, 166.0),
    (1, 0, 1, -1, -164.0),
    (4, 0, 1, -1, 132.0),
    (1, 0, -1, -1, -119.0),
    (4, -1, 0, -1, 115.0),
    (2, -2, 0, 1, 107.0),
];

/// Mean obliquity of the ecliptic (Meeus 22.2), rad, `t` Julian centuries of TT from J2000.
fn mean_obliquity(t: f64) -> f64 {
    (23.439_291_1 - (46.815_0 * t + 0.000_59 * t * t - 0.001_813 * t * t * t) / 3_600.0).to_radians()
}

fn degrees(x: f64) -> f64 {
    x.rem_euclid(360.0).to_radians()
}

/// The Moon's geocentric position, m, in the inertial frame (mean equator and equinox of date).
pub fn moon_position(epoch: Epoch) -> DVec3 {
    let (lambda, beta, distance, t) = moon_ecliptic(epoch);
    to_equator(lambda, beta, distance, mean_obliquity(t))
}

fn to_equator(lambda: f64, beta: f64, distance: f64, eps: f64) -> DVec3 {
    let (x, y, z) = (beta.cos() * lambda.cos(), beta.cos() * lambda.sin(), beta.sin());
    DVec3::new(x, eps.cos() * y - eps.sin() * z, eps.sin() * y + eps.cos() * z) * distance
}

/// Geocentric ecliptic longitude and latitude (rad, mean equinox of date), distance (m), and
/// Julian centuries of TT since J2000.
fn moon_ecliptic(epoch: Epoch) -> (f64, f64, f64, f64) {
    let t = epoch.plus(TT_MINUS_UTC).j2000 / (86_400.0 * 36_525.0);
    let (t2, t3, t4) = (t * t, t * t * t, t * t * t * t);
    let lp = 218.316_447_7 + 481_267.881_234_21 * t - 0.001_578_6 * t2 + t3 / 538_841.0 - t4 / 65_194_000.0;
    let d = degrees(297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t2 + t3 / 545_868.0 - t4 / 113_065_000.0);
    let m = degrees(357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t2 + t3 / 24_490_000.0);
    let mp = degrees(134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t2 + t3 / 69_699.0 - t4 / 14_712_000.0);
    let f = degrees(93.272_095_0 + 483_202.017_523_3 * t - 0.003_653_9 * t2 - t3 / 3_526_000.0 + t4 / 863_310_000.0);
    let a1 = degrees(119.75 + 131.849 * t);
    let a2 = degrees(53.09 + 479_264.290 * t);
    let a3 = degrees(313.45 + 481_266.484 * t);
    let lp_rad = degrees(lp);
    // The Earth's orbit's eccentricity shrinks the terms in the Sun's anomaly.
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t2;
    let ecc = |k: i8| e.powi(k.unsigned_abs().into());

    let (mut sl, mut sr) = (0.0, 0.0);
    for &(kd, km, kmp, kf, l, r) in &LONGITUDE_DISTANCE {
        let arg = f64::from(kd) * d + f64::from(km) * m + f64::from(kmp) * mp + f64::from(kf) * f;
        sl += l * ecc(km) * arg.sin();
        sr += r * ecc(km) * arg.cos();
    }
    let mut sb = 0.0;
    for &(kd, km, kmp, kf, b) in &LATITUDE {
        let arg = f64::from(kd) * d + f64::from(km) * m + f64::from(kmp) * mp + f64::from(kf) * f;
        sb += b * ecc(km) * arg.sin();
    }
    sl += 3_958.0 * a1.sin() + 1_962.0 * (lp_rad - f).sin() + 318.0 * a2.sin();
    sb += -2_235.0 * lp_rad.sin()
        + 382.0 * a3.sin()
        + 175.0 * (a1 - f).sin()
        + 175.0 * (a1 + f).sin()
        + 127.0 * (lp_rad - mp).sin()
        - 115.0 * (lp_rad + mp).sin();

    let lambda = degrees(lp + sl / 1e6);
    let beta = (sb / 1e6).to_radians();
    let distance = (385_000.56 + sr / 1_000.0) * 1_000.0;
    (lambda, beta, distance, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeus_example_47a() {
        // 1992 April 12, 0h TD: λ = 133.162655°, β = −3.229126°, Δ = 368 409.7 km.
        let e = Epoch::from_calendar(1992, 4, 12, 0, 0, 0.0).plus(-TT_MINUS_UTC);
        let p = moon_position(e);
        let eps = mean_obliquity(e.plus(TT_MINUS_UTC).j2000 / (86_400.0 * 36_525.0));
        // Back to ecliptic coordinates of date.
        let (y, z) = (eps.cos() * p.y + eps.sin() * p.z, -eps.sin() * p.y + eps.cos() * p.z);
        let lambda = y.atan2(p.x).to_degrees().rem_euclid(360.0);
        let beta = (z / p.length()).asin().to_degrees();
        assert!((lambda - 133.162_655).abs() < 2e-4, "{lambda}");
        assert!((beta + 3.229_126).abs() < 2e-4, "{beta}");
        assert!((p.length() / 1e3 - 368_409.7).abs() < 0.5, "{}", p.length());
    }

    #[test]
    fn agrees_with_jpl_horizons() {
        // Horizons (DE441), geocentric apparent right ascension and declination (true equator and
        // equinox of date, deg) and range (AU), for UTC instants.
        let horizons = [
            (
                (2024, 1, 15, 0, 0),
                345.130_067_751,
                -9.632_182_743,
                0.002_433_337_995_80,
            ),
            (
                (2025, 6, 30, 12, 0),
                164.508_315_436,
                7.386_328_705,
                0.002_621_200_379_71,
            ),
            (
                (2026, 4, 4, 11, 2),
                217.718_687_878,
                -19.716_582_439,
                0.002_679_450_405_25,
            ),
            (
                (2026, 11, 20, 6, 30),
                359.160_548_384,
                2.806_926_323,
                0.002_555_495_365_48,
            ),
            ((2027, 2, 10, 18, 0), 5.808_755_200, 6.767_353_121, 0.002_612_944_734_64),
        ];
        for ((y, mo, d, h, mi), ra, dec, au) in horizons {
            let epoch = Epoch::from_calendar(y, mo, d, h, mi, 0.0);
            let (lambda, beta, distance, t) = moon_ecliptic(epoch);
            // To the true equator and equinox: nutation's main terms (Meeus 22, to 0.5″).
            let deg = |x: f64| x.to_radians();
            let omega = deg(125.044_52 - 1_934.136_261 * t);
            let l = deg(280.466_5 + 36_000.769_8 * t);
            let lp = deg(218.316_5 + 481_267.881_3 * t);
            let arcsec = |x: f64| (x / 3_600.0).to_radians();
            let dpsi = arcsec(
                -17.20 * omega.sin() - 1.32 * (2.0 * l).sin() - 0.23 * (2.0 * lp).sin() + 0.21 * (2.0 * omega).sin(),
            );
            let deps = arcsec(
                9.20 * omega.cos() + 0.57 * (2.0 * l).cos() + 0.10 * (2.0 * lp).cos() - 0.09 * (2.0 * omega).cos(),
            );
            let p = to_equator(lambda + dpsi, beta, distance, mean_obliquity(t) + deps);
            let expected = DVec3::new(
                deg(dec).cos() * deg(ra).cos(),
                deg(dec).cos() * deg(ra).sin(),
                deg(dec).sin(),
            );
            let off = p.normalize().angle_between(expected).to_degrees() * 3_600.0;
            // Within 3.1″ over these five.
            assert!(off < 5.0, "{y}-{mo}-{d}: {off:.1}″ off");
            let km = distance / 1e3 - au * 149_597_870.7;
            // The truncated series is within 41 km here: a ten-thousandth of the Moon's size in the sky.
            assert!(km.abs() < 50.0, "{y}-{mo}-{d}: {km:.1} km off");
        }
    }
}
