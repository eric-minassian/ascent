//! Physical constants. Everything in the crate is SI: metres, seconds, kilograms, radians.

/// Standard gravity, used to convert specific impulse (s) to exhaust velocity (m/s).
pub const G0: f64 = 9.80665;

/// Earth's gravitational parameter (EGM96 / WGS84), m^3/s^2.
pub const MU_EARTH: f64 = 3.986_004_418e14;

/// WGS84 equatorial radius, m.
pub const R_EQ: f64 = 6_378_137.0;

/// WGS84 flattening.
pub const FLATTENING: f64 = 1.0 / 298.257_223_563;

/// First eccentricity squared of the WGS84 ellipsoid.
pub const E2: f64 = FLATTENING * (2.0 - FLATTENING);

/// Earth's rotation rate relative to the stars (IERS), rad/s.
pub const OMEGA_EARTH: f64 = 7.292_115e-5;

/// Unnormalized zonal harmonics of Earth's gravity field (EGM96: J_n = -C_n0).
pub const J2: f64 = 1.082_626_68e-3;
pub const J3: f64 = -2.532_656_49e-6;
pub const J4: f64 = -1.619_621_59e-6;

/// Sea-level standard pressure, Pa.
pub const P_SL: f64 = 101_325.0;

pub const SECONDS_PER_DAY: f64 = 86_400.0;

pub const DEG: f64 = std::f64::consts::PI / 180.0;
