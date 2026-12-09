//! Epochs and Earth orientation.
//!
//! Epochs are seconds since J2000.0 (2000-01-01 12:00:00). UTC is used for UT1 (they differ by
//! under a second) and leap seconds are ignored: for orientation and lighting that is far below
//! anything the simulation resolves.

use crate::constants::SECONDS_PER_DAY;
use glam::DVec3;
use std::f64::consts::TAU;

/// Julian date of J2000.0.
const JD_J2000: f64 = 2_451_545.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Epoch {
    /// Seconds since J2000.0.
    pub j2000: f64,
}

impl Epoch {
    pub fn from_j2000_seconds(j2000: f64) -> Self {
        Self { j2000 }
    }

    /// From a proleptic Gregorian calendar date and time (UTC).
    pub fn from_calendar(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: f64) -> Self {
        let jd = julian_day_number(year, month, day) as f64 - 0.5
            + (hour as f64 + minute as f64 / 60.0 + second / 3600.0) / 24.0;
        Self {
            j2000: (jd - JD_J2000) * SECONDS_PER_DAY,
        }
    }

    /// Parses `YYYY-MM-DDTHH:MM[:SS[.fff]][Z]` (UTC).
    pub fn parse_iso(s: &str) -> Option<Self> {
        let s = s.trim().trim_end_matches('Z');
        let (date, time) = s.split_once(['T', ' ']).unwrap_or((s, "00:00:00"));
        let mut d = date.split('-');
        let year: i32 = d.next()?.parse().ok()?;
        let month: u32 = d.next()?.parse().ok()?;
        let day: u32 = d.next()?.parse().ok()?;
        let mut t = time.split(':');
        let hour: u32 = t.next()?.parse().ok()?;
        let minute: u32 = t.next().unwrap_or("0").parse().ok()?;
        let second: f64 = t.next().unwrap_or("0").parse().ok()?;
        if !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour > 23
            || minute > 59
            || !(0.0..61.0).contains(&second)
        {
            return None;
        }
        Some(Self::from_calendar(year, month, day, hour, minute, second))
    }

    pub fn julian_date(self) -> f64 {
        JD_J2000 + self.j2000 / SECONDS_PER_DAY
    }

    /// Julian years (of 365.25 days) since J2000.0, the epoch SGP4 takes.
    pub fn julian_years_since_j2000(self) -> f64 {
        self.j2000 / (365.25 * SECONDS_PER_DAY)
    }

    pub fn plus(self, seconds: f64) -> Self {
        Self {
            j2000: self.j2000 + seconds,
        }
    }

    /// Greenwich mean sidereal time (IAU 1982), radians in [0, 2π).
    pub fn gmst(self) -> f64 {
        let t = self.j2000 / (SECONDS_PER_DAY * 36_525.0);
        let seconds =
            67_310.548_41 + (876_600.0 * 3600.0 + 8_640_184.812_866) * t + 0.093_104 * t * t - 6.2e-6 * t * t * t;
        (seconds / 240.0).to_radians().rem_euclid(TAU)
    }

    /// Unit vector from Earth to the Sun in the inertial frame (mean equator and equinox of
    /// date), from the Astronomical Almanac's low-precision formulae (about 0.01°).
    pub fn sun_direction(self) -> DVec3 {
        let n = self.julian_date() - JD_J2000;
        let l = (280.460 + 0.985_647_4 * n).to_radians();
        let g = (357.528 + 0.985_600_3 * n).to_radians();
        let lambda = l + (1.915f64.to_radians()) * g.sin() + (0.020f64.to_radians()) * (2.0 * g).sin();
        let eps = (23.439 - 0.000_000_4 * n).to_radians();
        DVec3::new(lambda.cos(), eps.cos() * lambda.sin(), eps.sin() * lambda.sin()).normalize()
    }

    /// Distance from Earth to the Sun, AU, from the same formulae.
    pub fn sun_distance_au(self) -> f64 {
        let n = self.julian_date() - JD_J2000;
        let g = (357.528 + 0.985_600_3 * n).to_radians();
        1.000_14 - 0.016_71 * g.cos() - 0.000_14 * (2.0 * g).cos()
    }

    /// Calendar date and time (UTC) as `YYYY-MM-DDTHH:MM:SS.sssZ`.
    pub fn to_iso(self) -> String {
        let jd = self.julian_date() + 0.5;
        let z = jd.floor();
        let mut f = jd - z;
        let (year, month, day) = civil_from_jdn(z as i64);
        let mut secs = f * SECONDS_PER_DAY;
        // Round to milliseconds without spilling into the next day.
        secs = (secs * 1000.0).round() / 1000.0;
        if secs >= SECONDS_PER_DAY {
            secs = SECONDS_PER_DAY - 0.001;
        }
        f = secs;
        let hour = (f / 3600.0).floor();
        let minute = ((f - hour * 3600.0) / 60.0).floor();
        let second = f - hour * 3600.0 - minute * 60.0;
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:06.3}Z",
            hour as u32, minute as u32, second
        )
    }
}

/// Julian day number (at noon) of a Gregorian date.
fn julian_day_number(year: i32, month: u32, day: u32) -> i64 {
    let a = (14 - month as i64) / 12;
    let y = year as i64 + 4800 - a;
    let m = month as i64 + 12 * a - 3;
    day as i64 + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32_045
}

fn civil_from_jdn(jdn: i64) -> (i32, u32, u32) {
    let a = jdn + 32_044;
    let b = (4 * a + 3) / 146_097;
    let c = a - 146_097 * b / 4;
    let d = (4 * c + 3) / 1461;
    let e = c - 1461 * d / 4;
    let m = (5 * e + 2) / 153;
    let day = (e - (153 * m + 2) / 5 + 1) as u32;
    let month = (m + 3 - 12 * (m / 10)) as u32;
    let year = (100 * b + d - 4800 + m / 10) as i32;
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn j2000_is_zero() {
        let e = Epoch::from_calendar(2000, 1, 1, 12, 0, 0.0);
        assert!(e.j2000.abs() < 1e-6);
        assert_eq!(e.to_iso(), "2000-01-01T12:00:00.000Z");
    }

    #[test]
    fn iso_round_trip() {
        let e = Epoch::parse_iso("2025-03-14T01:02:03.5Z").unwrap();
        assert_eq!(e.to_iso(), "2025-03-14T01:02:03.500Z");
    }

    #[test]
    fn gmst_matches_vallado_example() {
        // Vallado, Fundamentals of Astrodynamics, Example 3-5: 1992-08-20 12:14 UT1 → 152.578787886°.
        let e = Epoch::from_calendar(1992, 8, 20, 12, 14, 0.0);
        let gmst = e.gmst().to_degrees();
        assert!((gmst - 152.578_787_886).abs() < 1e-4, "{gmst}");
    }

    #[test]
    fn sun_nearest_in_january() {
        let perihelion = Epoch::from_calendar(2025, 1, 4, 13, 28, 0.0).sun_distance_au();
        let aphelion = Epoch::from_calendar(2025, 7, 3, 19, 55, 0.0).sun_distance_au();
        // The Astronomical Almanac: 0.983 327 and 1.016 644 AU.
        assert!((perihelion - 0.983_327).abs() < 1e-4, "{perihelion}");
        assert!((aphelion - 1.016_644).abs() < 1e-4, "{aphelion}");
    }

    #[test]
    fn sun_near_vernal_equinox_in_march() {
        let e = Epoch::from_calendar(2024, 3, 20, 3, 6, 0.0);
        let s = e.sun_direction();
        assert!(s.x > 0.999, "{s:?}");
    }
}
