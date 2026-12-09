//! How sunlight crosses the air the flight climbs through, for the renderer: the tables its sky,
//! haze and lighting read, and the colour of sunlight and of hot bodies.
//!
//! The red, green and blue channels stand for 680, 550 and 440 nm, as in Bruneton & Neyret (2008)
//! and Hillaire (2020), whose methods these are. Lengths are metres; everything is per unit
//! illuminance of the Sun at the top of the atmosphere, which [`sun_illuminance`] gives in lux.
//!
//! The planet is a sphere of the equatorial radius. The renderer stretches the Earth-fixed frame
//! along the polar axis by 1/(1 − f), which turns the ellipsoid into that sphere and keeps which
//! side of the horizon every direction falls on.

use crate::atmosphere::Atmosphere;
use crate::constants::{P_SL, R_EQ};
use std::f64::consts::PI;

/// Where light stops meeting air, m above the surface (density there is 4e-7 of sea level's).
pub const TOP: f64 = 100_000.0;
const RB: f64 = R_EQ;
const RT: f64 = R_EQ + TOP;

pub const WAVELENGTHS_NM: [f64; 3] = [680.0, 550.0, 440.0];

/// Number density of the standard air the refractive index below is for (288.15 K, 101 325 Pa).
const N_STANDARD: f64 = 2.546_899e25;
const BOLTZMANN: f64 = 1.380_649e-23;

/// Aerosol optical depth at 550 nm, its Ångström exponent, single-scattering albedo, asymmetry
/// and scale height: a clear coastal day. The day's own aerosol isn't modelled.
const AEROSOL_DEPTH_550: f64 = 0.1;
const ANGSTROM: f64 = 0.8;
const AEROSOL_ALBEDO: f64 = 0.95;
pub const AEROSOL_ASYMMETRY: f64 = 0.7;
pub const AEROSOL_SCALE_HEIGHT: f64 = 1_200.0;

/// Ozone: a 300 Dobson-unit column in a layer peaking at 25 km and gone below 10 km and above
/// 40 km, with cross-sections at 293 K (Serdyuchenko et al. 2014) at the three wavelengths, m².
const OZONE_COLUMN: f64 = 300.0 * 2.687e20;
const OZONE_CROSS_SECTION: [f64; 3] = [1.209e-25, 3.5e-25, 1.582e-26];
const OZONE_PEAK: f64 = 25_000.0;
const OZONE_HALF_WIDTH: f64 = 15_000.0;

/// The Earth's mean albedo, for light the ground sends back up into the sky.
pub const GROUND_ALBEDO: f64 = 0.3;

pub const TRANSMITTANCE_SIZE: (usize, usize) = (256, 64);
pub const MULTIPLE_SCATTERING_SIZE: usize = 32;
pub const IRRADIANCE_SIZE: (usize, usize) = (64, 8);
pub const DENSITY_SAMPLES: usize = 512;
pub const BLACKBODY_SAMPLES: usize = 256;
/// The blackbody table runs log-evenly from 500 K to 50 000 K.
pub const BLACKBODY_RANGE: (f64, f64) = (500.0, 50_000.0);

/// Rayleigh scattering cross-section of air at a wavelength (nm), m²: Bucholtz (1995) and
/// Bodhaine et al. (1999), from the refractive index of standard air (Peck & Reeder 1972) and the
/// King correction for the anisotropy of N₂, O₂, Ar and CO₂ (Bates 1984).
pub fn rayleigh_cross_section(nm: f64) -> f64 {
    let um = nm * 1e-3;
    let s2 = 1.0 / (um * um);
    let n = 1.0 + (8_060.51 + 2_480_990.0 / (132.274 - s2) + 17_455.7 / (39.329_57 - s2)) * 1e-8;
    let f_n2 = 1.034 + 3.17e-4 * s2;
    let f_o2 = 1.096 + 1.385e-3 * s2 + 1.448e-4 * s2 * s2;
    let king = (78.084 * f_n2 + 20.946 * f_o2 + 0.934 + 0.036 * 1.15) / (78.084 + 20.946 + 0.934 + 0.036);
    let lambda = nm * 1e-9;
    let a = n * n - 1.0;
    let b = n * n + 2.0;
    24.0 * PI.powi(3) * a * a / (lambda.powi(4) * N_STANDARD * N_STANDARD * b * b) * king
}

/// Scattering and absorption coefficients of the air, m⁻¹.
#[derive(Clone, Copy, Debug, Default)]
pub struct Medium {
    pub rayleigh: [f64; 3],
    pub mie: [f64; 3],
    pub extinction: [f64; 3],
}

/// The air's optics, from the atmosphere the flight flies through.
pub struct Air {
    /// ln(n / n_standard), every `TOP / (DENSITY_SAMPLES − 1)` m from the surface.
    log_density: Vec<f64>,
    /// ln(p / 101 325 Pa) at the same heights.
    log_pressure: Vec<f64>,
    /// Coefficients at standard density (Rayleigh), at the surface (aerosol) and at the ozone peak.
    pub rayleigh: [f64; 3],
    pub mie_scattering: [f64; 3],
    pub mie_extinction: [f64; 3],
    pub ozone: [f64; 3],
    /// The coefficients every `MEDIUM_STEP` m, which the tables' millions of samples interpolate.
    media: Vec<Medium>,
}

const MEDIUM_STEP: f64 = 50.0;

impl Air {
    pub fn new(atmosphere: &Atmosphere) -> Self {
        let step = TOP / (DENSITY_SAMPLES - 1) as f64;
        let states: Vec<_> = (0..DENSITY_SAMPLES).map(|i| atmosphere.at(i as f64 * step)).collect();
        let log_density = states
            .iter()
            .map(|a| (a.pressure / (BOLTZMANN * a.temperature) / N_STANDARD).ln())
            .collect();
        let log_pressure = states.iter().map(|a| (a.pressure / P_SL).ln()).collect();
        let mie_extinction =
            WAVELENGTHS_NM.map(|nm| AEROSOL_DEPTH_550 * (nm / 550.0).powf(-ANGSTROM) / AEROSOL_SCALE_HEIGHT);
        let ozone_peak = OZONE_COLUMN / OZONE_HALF_WIDTH;
        let mut air = Self {
            log_density,
            log_pressure,
            rayleigh: WAVELENGTHS_NM.map(|nm| rayleigh_cross_section(nm) * N_STANDARD),
            mie_scattering: mie_extinction.map(|e| e * AEROSOL_ALBEDO),
            mie_extinction,
            ozone: OZONE_CROSS_SECTION.map(|s| s * ozone_peak),
            media: Vec::new(),
        };
        air.media = (0..=(TOP / MEDIUM_STEP) as usize)
            .map(|i| air.exactly_at(i as f64 * MEDIUM_STEP))
            .collect();
        air
    }

    /// The air's number density over standard, from the surface up.
    pub fn density_ratio(&self, h: f64) -> f64 {
        let x = (h.max(0.0) / TOP).min(1.0) * (DENSITY_SAMPLES - 1) as f64;
        let i = (x as usize).min(DENSITY_SAMPLES - 2);
        let f = x - i as f64;
        (self.log_density[i] * (1.0 - f) + self.log_density[i + 1] * f).exp()
    }

    pub fn at(&self, h: f64) -> Medium {
        let x = (h.max(0.0) / MEDIUM_STEP).min((self.media.len() - 1) as f64);
        let i = (x as usize).min(self.media.len() - 2);
        let f = x - i as f64;
        let (a, b) = (&self.media[i], &self.media[i + 1]);
        let mix = |p: [f64; 3], q: [f64; 3]| [0, 1, 2].map(|c| p[c] + (q[c] - p[c]) * f);
        Medium {
            rayleigh: mix(a.rayleigh, b.rayleigh),
            mie: mix(a.mie, b.mie),
            extinction: mix(a.extinction, b.extinction),
        }
    }

    fn exactly_at(&self, h: f64) -> Medium {
        let air = self.density_ratio(h);
        let aerosol = (-h.max(0.0) / AEROSOL_SCALE_HEIGHT).exp();
        let ozone = (1.0 - (h - OZONE_PEAK).abs() / OZONE_HALF_WIDTH).max(0.0);
        let mut m = Medium::default();
        for c in 0..3 {
            m.rayleigh[c] = self.rayleigh[c] * air;
            m.mie[c] = self.mie_scattering[c] * aerosol;
            m.extinction[c] = m.rayleigh[c] + self.mie_extinction[c] * aerosol + self.ozone[c] * ozone;
        }
        m
    }

    /// ln(n / n_standard) sampled evenly from the surface to `TOP`, for the renderer.
    pub fn log_density(&self) -> &[f64] {
        &self.log_density
    }

    /// ln(p / 101 325 Pa) at the same heights, for the renderer's exhaust plumes.
    pub fn log_pressure(&self) -> &[f64] {
        &self.log_pressure
    }
}

fn texel(x: f64, size: usize) -> f64 {
    0.5 / size as f64 + x * (1.0 - 1.0 / size as f64)
}

fn unit_from_texel(u: f64, size: usize) -> f64 {
    (u - 0.5 / size as f64) / (1.0 - 1.0 / size as f64)
}

fn distance_to_top(r: f64, mu: f64) -> f64 {
    (-r * mu + (r * r * (mu * mu - 1.0) + RT * RT).max(0.0).sqrt()).max(0.0)
}

fn distance_to_ground(r: f64, mu: f64) -> Option<f64> {
    let disc = r * r * (mu * mu - 1.0) + RB * RB;
    (mu < 0.0 && disc >= 0.0).then(|| (-r * mu - disc.sqrt()).max(0.0))
}

/// Bruneton's mapping of (radius, cosine of zenith angle) to the transmittance table.
fn transmittance_uv(r: f64, mu: f64) -> (f64, f64) {
    let h = (RT * RT - RB * RB).sqrt();
    let rho = (r * r - RB * RB).max(0.0).sqrt();
    let d = distance_to_top(r, mu);
    let d_min = RT - r;
    let d_max = rho + h;
    let x_mu = (d - d_min) / (d_max - d_min);
    let x_r = rho / h;
    (texel(x_mu, TRANSMITTANCE_SIZE.0), texel(x_r, TRANSMITTANCE_SIZE.1))
}

fn transmittance_r_mu(u: f64, v: f64) -> (f64, f64) {
    let x_mu = unit_from_texel(u, TRANSMITTANCE_SIZE.0);
    let x_r = unit_from_texel(v, TRANSMITTANCE_SIZE.1);
    let h = (RT * RT - RB * RB).sqrt();
    let rho = h * x_r;
    let r = (rho * rho + RB * RB).sqrt();
    let d_min = RT - r;
    let d_max = rho + h;
    let d = d_min + x_mu * (d_max - d_min);
    let mu = if d == 0.0 {
        1.0
    } else {
        ((h * h - rho * rho - d * d) / (2.0 * r * d)).clamp(-1.0, 1.0)
    };
    (r, mu)
}

/// The tables, each texel RGBA (alpha unused) in rows from the bottom.
pub struct SkyTables {
    /// Transmittance from a point to the top of the atmosphere, by radius and view zenith.
    pub transmittance: Vec<f32>,
    /// Hillaire's multiple-scattering term Ψ, by radius and Sun zenith.
    pub multiple_scattering: Vec<f32>,
    /// Sky irradiance on a horizontal surface, by radius and Sun zenith.
    pub irradiance: Vec<f32>,
    /// ln(n / n_standard) of the air from the surface to `TOP`.
    pub density: Vec<f32>,
    /// ln(p / 101 325 Pa) at the same heights.
    pub pressure: Vec<f32>,
    pub rayleigh: [f64; 3],
    pub mie_scattering: [f64; 3],
    pub mie_extinction: [f64; 3],
    pub ozone: [f64; 3],
}

struct Tables<'a> {
    air: &'a Air,
    transmittance: Vec<[f64; 3]>,
    multiple_scattering: Vec<[f64; 3]>,
}

fn bilinear(table: &[[f64; 3]], (w, h): (usize, usize), u: f64, v: f64) -> [f64; 3] {
    let x = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
    let y = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
    let (i, j) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
    let (fx, fy) = (x - i as f64, y - j as f64);
    let at = |i: usize, j: usize| table[j * w + i];
    let mut out = [0.0; 3];
    for (c, o) in out.iter_mut().enumerate() {
        let top = at(i, j)[c] * (1.0 - fx) + at(i + 1, j)[c] * fx;
        let bottom = at(i, j + 1)[c] * (1.0 - fx) + at(i + 1, j + 1)[c] * fx;
        *o = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// The part of the Sun's disc above the horizon, for a Sun of angular radius `SUN_RADIUS`.
fn sun_visible(r: f64, mu_s: f64) -> f64 {
    let sin_h = RB / r;
    let cos_h = -(1.0 - sin_h * sin_h).max(0.0).sqrt();
    let edge = sin_h * SUN_RADIUS;
    let x = ((mu_s - cos_h + edge) / (2.0 * edge)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The Sun's mean angular radius, rad.
pub const SUN_RADIUS: f64 = 0.004_652;

impl Tables<'_> {
    fn transmittance_to_top(&self, r: f64, mu: f64) -> [f64; 3] {
        let (u, v) = transmittance_uv(r, mu);
        bilinear(&self.transmittance, TRANSMITTANCE_SIZE, u, v)
    }

    fn sun_transmittance(&self, r: f64, mu_s: f64) -> [f64; 3] {
        let vis = sun_visible(r, mu_s);
        self.transmittance_to_top(r, mu_s).map(|t| t * vis)
    }

    fn multiple(&self, r: f64, mu_s: f64) -> [f64; 3] {
        let n = MULTIPLE_SCATTERING_SIZE;
        let u = texel(mu_s * 0.5 + 0.5, n);
        let v = texel(((r - RB) / TOP).clamp(0.0, 1.0), n);
        bilinear(&self.multiple_scattering, (n, n), u, v)
    }
}

fn transmittance_table(air: &Air) -> Vec<[f64; 3]> {
    let (w, h) = TRANSMITTANCE_SIZE;
    let steps = 120;
    let mut out = vec![[0.0; 3]; w * h];
    for j in 0..h {
        for i in 0..w {
            let (r, mu) = transmittance_r_mu((i as f64 + 0.5) / w as f64, (j as f64 + 0.5) / h as f64);
            let d = distance_to_top(r, mu);
            let dx = d / steps as f64;
            let mut depth = [0.0; 3];
            for k in 0..=steps {
                let t = k as f64 * dx;
                let alt = (t * t + 2.0 * r * mu * t + r * r).sqrt() - RB;
                let w = if k == 0 || k == steps { 0.5 } else { 1.0 };
                for (d, e) in depth.iter_mut().zip(air.at(alt).extinction) {
                    *d += e * dx * w;
                }
            }
            out[j * w + i] = depth.map(|x| (-x).exp());
        }
    }
    out
}

/// A view ray from radius `r` at view cosine `mu`, the Sun at cosine `mu_s` from the zenith and
/// `nu` from the view.
struct Ray {
    r: f64,
    mu: f64,
    mu_s: f64,
    nu: f64,
}

/// Light scattered once along a ray to the top or the ground (which reflects GROUND_ALBEDO),
/// plus (with `ms`) everything scattered more than once. `phase` is None for Hillaire's
/// isotropic pass; the second value is the transfer f_ms.
fn integrate(t: &Tables, ray: Ray, steps: usize, phase: Option<(f64, f64)>, ms: bool) -> ([f64; 3], [f64; 3]) {
    let Ray { r, mu, mu_s, nu } = ray;
    let ground = distance_to_ground(r, mu);
    let d = ground.unwrap_or_else(|| distance_to_top(r, mu));
    let mut throughput = [1.0; 3];
    let mut light = [0.0; 3];
    let mut transfer = [0.0; 3];
    let iso = 1.0 / (4.0 * PI);
    // Steps growing with the square of the distance: the air thins along every ray that leaves
    // the ground, fastest near its start.
    let edge = |k: usize| d * (k as f64 / steps as f64).powi(2);
    for k in 0..steps {
        let (a, b) = (edge(k), edge(k + 1));
        let dt = b - a;
        let s = 0.5 * (a + b);
        let rk = (s * s + 2.0 * r * mu * s + r * r).sqrt();
        let mu_sk = (r * mu_s + s * nu) / rk;
        let m = t.air.at(rk - RB);
        let sun = t.sun_transmittance(rk, mu_sk);
        let multi = if ms { t.multiple(rk, mu_sk) } else { [0.0; 3] };
        let (pr, pm) = phase.unwrap_or((iso, iso));
        for c in 0..3 {
            let ext = m.extinction[c].max(1e-30);
            let step_t = (-ext * dt).exp();
            let scatter = m.rayleigh[c] * (sun[c] * pr + multi[c]) + m.mie[c] * (sun[c] * pm + multi[c]);
            light[c] += throughput[c] * (scatter - scatter * step_t) / ext;
            let all = m.rayleigh[c] + m.mie[c];
            transfer[c] += throughput[c] * (all - all * step_t) / ext;
            throughput[c] *= step_t;
        }
    }
    if let Some(g) = ground {
        let rg = RB;
        let mu_sg = (r * mu_s + g * nu) / rg;
        let sun = t.sun_transmittance(rg, mu_sg);
        for c in 0..3 {
            light[c] += throughput[c] * GROUND_ALBEDO / PI * sun[c] * mu_sg.max(0.0);
        }
    }
    (light, transfer)
}

fn multiple_scattering_table(t: &Tables) -> Vec<[f64; 3]> {
    let n = MULTIPLE_SCATTERING_SIZE;
    let dirs = 8;
    let mut out = vec![[0.0; 3]; n * n];
    for j in 0..n {
        for i in 0..n {
            let mu_s = unit_from_texel((i as f64 + 0.5) / n as f64, n) * 2.0 - 1.0;
            let r = RB + unit_from_texel((j as f64 + 0.5) / n as f64, n).clamp(0.0, 1.0) * TOP;
            let r = r.clamp(RB + 1.0, RT - 1.0);
            let mut l2 = [0.0; 3];
            let mut f = [0.0; 3];
            // Directions evenly over the sphere: cos θ and φ on a grid.
            for a in 0..dirs {
                for b in 0..dirs {
                    let mu = 1.0 - 2.0 * (a as f64 + 0.5) / dirs as f64;
                    let phi = 2.0 * PI * (b as f64 + 0.5) / dirs as f64;
                    let sin = (1.0 - mu * mu).sqrt();
                    let nu = mu * mu_s + sin * (1.0 - mu_s * mu_s).max(0.0).sqrt() * phi.cos();
                    let (l, tr) = integrate(t, Ray { r, mu, mu_s, nu }, 20, None, false);
                    for c in 0..3 {
                        l2[c] += l[c];
                        f[c] += tr[c];
                    }
                }
            }
            let count = (dirs * dirs) as f64;
            // Averages over the sphere times the isotropic phase function's 4π: just the mean.
            out[j * n + i] = [0, 1, 2].map(|c| {
                let l = l2[c] / count;
                let fms = f[c] / count;
                l / (1.0 - fms)
            });
        }
    }
    out
}

fn rayleigh_phase(nu: f64) -> f64 {
    3.0 / (16.0 * PI) * (1.0 + nu * nu)
}

/// Cornette–Shanks, as Bruneton uses for aerosols.
pub fn mie_phase(nu: f64, g: f64) -> f64 {
    let k = 3.0 / (8.0 * PI) * (1.0 - g * g) / (2.0 + g * g);
    k * (1.0 + nu * nu) / (1.0 + g * g - 2.0 * g * nu).powf(1.5)
}

fn irradiance_table(t: &Tables) -> Vec<[f64; 3]> {
    let (w, h) = IRRADIANCE_SIZE;
    // 6 × 12 directions and 24 steps come within 2% of 24 × 48 and 200 at every Sun height.
    let (zeniths, azimuths) = (6, 12);
    let mut out = vec![[0.0; 3]; w * h];
    for j in 0..h {
        for i in 0..w {
            let mu_s = unit_from_texel((i as f64 + 0.5) / w as f64, w) * 2.0 - 1.0;
            let r = (RB + unit_from_texel((j as f64 + 0.5) / h as f64, h) * TOP).clamp(RB + 1.0, RT - 1.0);
            let sin_s = (1.0 - mu_s * mu_s).max(0.0).sqrt();
            let mut e = [0.0; 3];
            let dtheta = PI / 2.0 / zeniths as f64;
            let dphi = 2.0 * PI / azimuths as f64;
            for a in 0..zeniths {
                let theta = (a as f64 + 0.5) * dtheta;
                let (mu, sin) = (theta.cos(), theta.sin());
                for b in 0..azimuths {
                    let phi = (b as f64 + 0.5) * dphi;
                    let nu = mu * mu_s + sin * sin_s * phi.cos();
                    let phase = (rayleigh_phase(nu), mie_phase(nu, AEROSOL_ASYMMETRY));
                    let (l, _) = integrate(t, Ray { r, mu, mu_s, nu }, 24, Some(phase), true);
                    for c in 0..3 {
                        e[c] += l[c] * mu * sin * dtheta * dphi;
                    }
                }
            }
            out[j * w + i] = e;
        }
    }
    out
}

fn rgba(table: &[[f64; 3]]) -> Vec<f32> {
    table
        .iter()
        .flat_map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, 1.0])
        .collect()
}

impl SkyTables {
    pub fn new(atmosphere: &Atmosphere) -> Self {
        let air = Air::new(atmosphere);
        let mut tables = Tables {
            air: &air,
            transmittance: transmittance_table(&air),
            multiple_scattering: Vec::new(),
        };
        tables.multiple_scattering = multiple_scattering_table(&tables);
        let irradiance = irradiance_table(&tables);
        Self {
            transmittance: rgba(&tables.transmittance),
            multiple_scattering: rgba(&tables.multiple_scattering),
            irradiance: rgba(&irradiance),
            density: air.log_density().iter().map(|&x| x as f32).collect(),
            pressure: air.log_pressure().iter().map(|&x| x as f32).collect(),
            rayleigh: air.rayleigh,
            mie_scattering: air.mie_scattering,
            mie_extinction: air.mie_extinction,
            ozone: air.ozone,
        }
    }
}

// Colour.

/// The CIE 1931 2° colour-matching functions, from the multi-lobe Gaussian fit of Wyman, Sloan
/// & Shirley (2013), at a wavelength in nm.
pub fn cie_xyz(nm: f64) -> [f64; 3] {
    let g = |mu: f64, s1: f64, s2: f64| {
        let s = if nm < mu { s1 } else { s2 };
        (-0.5 * ((nm - mu) / s).powi(2)).exp()
    };
    [
        1.056 * g(599.8, 37.9, 31.0) + 0.362 * g(442.0, 16.0, 26.7) - 0.065 * g(501.1, 20.4, 26.2),
        0.821 * g(568.8, 46.9, 40.5) + 0.286 * g(530.9, 16.3, 31.1),
        1.217 * g(437.0, 11.8, 36.0) + 0.681 * g(459.0, 26.0, 13.8),
    ]
}

/// CIE XYZ to linear sRGB (D65).
pub fn xyz_to_srgb([x, y, z]: [f64; 3]) -> [f64; 3] {
    [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266_0 * x + 1.876_010_8 * y + 0.041_556_0 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ]
}

/// Luminous efficacy at 555 nm, lm/W.
const KM: f64 = 683.0;

/// Integrates a spectrum (W per nm, from 360 to 830 nm) into linear sRGB in photometric units.
fn photometric(spectrum: impl Fn(f64) -> f64) -> [f64; 3] {
    let mut xyz = [0.0; 3];
    let step = 1.0;
    let mut nm = 360.0;
    while nm <= 830.0 {
        let s = spectrum(nm);
        let c = cie_xyz(nm);
        for i in 0..3 {
            xyz[i] += s * c[i] * step;
        }
        nm += step;
    }
    xyz_to_srgb(xyz.map(|v| v * KM))
}

/// The Sun's spectral irradiance at the top of the atmosphere at 1 AU, W/m²/nm, every 10 nm from
/// 360 to 830 nm (the table Bruneton's reference implementation takes from the ASTM spectrum).
const SOLAR_IRRADIANCE: [f64; 48] = [
    1.11776, 1.14259, 1.01249, 1.14716, 1.72765, 1.73054, 1.6887, 1.61253, 1.91198, 2.03474, 2.02042, 2.02212, 1.93377,
    1.95809, 1.91686, 1.8298, 1.8685, 1.8931, 1.85149, 1.8504, 1.8341, 1.8345, 1.8147, 1.78158, 1.7533, 1.6965,
    1.68194, 1.64654, 1.6048, 1.52143, 1.55622, 1.5113, 1.474, 1.4482, 1.41018, 1.36775, 1.34188, 1.31429, 1.28303,
    1.26758, 1.2367, 1.2082, 1.18737, 1.14683, 1.12362, 1.1058, 1.07124, 1.04992,
];

/// The Sun's illuminance at the top of the atmosphere at `au` astronomical units, lux, as linear
/// sRGB (its luminance is the illuminance).
pub fn sun_illuminance(au: f64) -> [f64; 3] {
    let at_1au = photometric(|nm| {
        let x = ((nm - 360.0) / 10.0).clamp(0.0, 46.999);
        let i = x as usize;
        let f = x - i as f64;
        SOLAR_IRRADIANCE[i] * (1.0 - f) + SOLAR_IRRADIANCE[i + 1] * f
    });
    at_1au.map(|v| v / (au * au))
}

/// Spectral radiance of a blackbody, W/m²/sr/nm.
pub fn planck(nm: f64, kelvin: f64) -> f64 {
    const H: f64 = 6.626_070_15e-34;
    const C: f64 = 299_792_458.0;
    let l = nm * 1e-9;
    let x = H * C / (l * BOLTZMANN * kelvin);
    2.0 * H * C * C / l.powi(5) / x.exp_m1() * 1e-9
}

/// Luminance of a linear sRGB colour (the Y of its XYZ).
pub fn luminance(c: [f64; 3]) -> f64 {
    0.212_6 * c[0] + 0.715_2 * c[1] + 0.072_2 * c[2]
}

/// Luminance of a blackbody as linear sRGB, cd/m²: its colour and how bright it glows.
///
/// Below about 1,900 K the Planckian locus leaves the sRGB gamut and blue (then green) would go
/// negative: light no display or blend can carry, which turns to garbage once it's scaled up. The
/// colour is desaturated toward the grey of its own luminance just far enough to fit, the nearest
/// sRGB can show of it at the same brightness.
pub fn blackbody(kelvin: f64) -> [f64; 3] {
    let c = photometric(|nm| planck(nm, kelvin));
    let y = luminance(c);
    let low = c[0].min(c[1]).min(c[2]);
    if low >= 0.0 || y <= 0.0 {
        return c.map(|v| v.max(0.0));
    }
    let k = y / (y - low);
    c.map(|v| (y + (v - y) * k).max(0.0))
}

/// Blackbody luminance log-evenly over `BLACKBODY_RANGE`, RGBA, for hot gas, soot and stars.
pub fn blackbody_table() -> Vec<f32> {
    let (lo, hi) = BLACKBODY_RANGE;
    (0..BLACKBODY_SAMPLES)
        .flat_map(|i| {
            let t = lo * (hi / lo).powf(i as f64 / (BLACKBODY_SAMPLES - 1) as f64);
            let c = blackbody(t);
            [c[0] as f32, c[1] as f32, c[2] as f32, 1.0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::Atmosphere;

    #[test]
    fn rayleigh_optical_depth_matches_bodhaine() {
        // Bodhaine et al. (1999), table 3: 0.0973 at 550 nm for a 1013.25 hPa column.
        let air = Air::new(&Atmosphere::new(None));
        let sigma = rayleigh_cross_section(550.0);
        assert!((sigma / 4.51e-31 - 1.0).abs() < 0.01, "{sigma}");
        let steps = 20_000;
        let dh = TOP / steps as f64;
        let tau: f64 = (0..steps)
            .map(|i| air.density_ratio((i as f64 + 0.5) * dh) * air.rayleigh[1] * dh)
            .sum();
        assert!((tau / 0.0973 - 1.0).abs() < 0.015, "{tau}");
    }

    #[test]
    fn sunlight_has_the_measured_illuminance_and_reddens_at_the_horizon() {
        // Solar illuminance constant: 128 to 134 klx by source (Darula et al. 2005 give 133.8).
        let e = sun_illuminance(1.0);
        assert!((126_000.0..134_000.0).contains(&luminance(e)), "{e:?}");
        let t = SkyTables::new(&Atmosphere::new(None));
        let (w, _) = TRANSMITTANCE_SIZE;
        let at = |u: f64| {
            let (u, v) = transmittance_uv(RB, u);
            let x = (u * w as f64) as usize;
            let y = (v * TRANSMITTANCE_SIZE.1 as f64) as usize;
            let k = (y * w + x) * 4;
            [t.transmittance[k], t.transmittance[k + 1], t.transmittance[k + 2]].map(f64::from)
        };
        // Sun overhead: Rayleigh 0.097, aerosol 0.1 and ozone 0.03 at 550 nm.
        let zenith = at(1.0);
        assert!(
            (zenith[1] - (-(0.0973 + 0.1 + 0.03_f64)).exp()).abs() < 0.01,
            "{zenith:?}"
        );
        assert!(zenith[0] > zenith[1] && zenith[1] > zenith[2]);
        let horizon = at(0.02);
        assert!(horizon[0] > 10.0 * horizon[2], "{horizon:?}");
    }

    #[test]
    fn clear_sky_lights_the_ground_as_measured() {
        // Diffuse horizontal illuminance under a clear sky with the Sun high: 10–25 klx (CIE
        // standard clear sky; Darula & Kittler 2002).
        let t = SkyTables::new(&Atmosphere::new(None));
        let (w, _) = IRRADIANCE_SIZE;
        let u = texel(0.5 + 0.5 * 0.95, w);
        let i = (u * w as f64) as usize;
        let k = i * 4;
        let e = [t.irradiance[k], t.irradiance[k + 1], t.irradiance[k + 2]].map(f64::from);
        let sun = sun_illuminance(1.0);
        let lux = luminance([0, 1, 2].map(|c| e[c] * sun[c]));
        assert!((10_000.0..25_000.0).contains(&lux), "{lux}");
        // A blue sky.
        assert!(e[2] > e[1] && e[1] > e[0], "{e:?}");
    }

    #[test]
    fn blackbodies_glow_as_measured() {
        // The old candela: 1/60 cm² of a blackbody at platinum's freezing point, 2042 K.
        let pt = luminance(blackbody(2042.0));
        assert!((pt / 6.0e5 - 1.0).abs() < 0.03, "{pt}");
        // 6504 K is the D65 white point, which sits a little off the blackbody locus.
        let d65 = blackbody(6504.0);
        let y = luminance(d65);
        for c in d65 {
            assert!((c / y - 1.0).abs() < 0.05, "{d65:?}");
        }
        let warm = blackbody(1800.0);
        assert!(warm[0] > warm[1] && warm[1] > warm[2]);
    }

    #[test]
    fn cool_blackbodies_keep_their_luminance_inside_srgb() {
        let raw = |t: f64| photometric(|nm| planck(nm, t));
        // The locus leaves the gamut near 1,900 K, blue going negative first.
        let edge = (1_000..4_000).find(|&t| raw(t as f64)[2] >= 0.0);
        assert!(edge.is_some_and(|t| (1_850..1_950).contains(&t)), "{edge:?}");
        for t in [600.0, 900.0, 1_300.0, 1_700.0, 2_500.0] {
            let c = blackbody(t);
            assert!(c.iter().all(|&v| v >= 0.0), "{t}: {c:?}");
            assert!((luminance(c) / luminance(raw(t)) - 1.0).abs() < 1e-9, "{t}");
            // Deep red when it barely glows, orange then yellow as it warms.
            if t < 1_000.0 {
                assert!(c[0] > 10.0 * c[1].max(c[2]), "{t}: {c:?}");
            } else {
                assert!(c[0] > c[1] && c[1] >= c[2], "{t}: {c:?}");
            }
        }
    }
}
