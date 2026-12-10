//! Radiatively cooled nozzle extensions. Below the cooled part of many upper-stage nozzles hangs a
//! thin skirt that nothing cools but its own glow: the exhaust's boundary layer heats it, both its
//! faces radiate, and it settles where the two balance, dull red to orange hot.
//!
//! The heating is Bartz's correlation (Jet Propulsion 27, 1957) from the chamber state, scaled to a
//! measured extension (see `DIVERGENT`). Where an engine lays its turbine exhaust along the wall at
//! the skirt's top, that film takes the heat instead until it has warmed to the core flow's own
//! recovery temperature, by the energy balance behind Hatch & Papell's film-cooling correlation
//! (NASA TN D-130, 1959). The wall's heat capacity sets how fast it warms at ignition and fades
//! after cutoff.

use crate::nozzle::supersonic_mach;
use crate::record::{BodyInfo, STRIDE, field};
use crate::vehicle::{EngineSpec, Propellant};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Stefan–Boltzmann constant, W/(m² K⁴).
const SIGMA: f64 = 5.670_374_419e-8;

/// Universal gas constant, J/(kmol K).
const R_U: f64 = 8_314.462_618;

/// Wall stations from the skirt's top to its lip, evenly along the axis.
pub const STATIONS: usize = 20;

/// Columns of a body's wall record: time (s), the exhaust whose skirt it is (an index into
/// `RunInfo::exhausts`), then each station's temperature (K).
pub const WALL_STRIDE: usize = STATIONS + 2;

/// Where a cold wall starts and what it settles back to: the stage around it before ignition. A
/// glowing wall's T⁴ dwarfs it.
const SURROUNDINGS: f64 = 290.0;

/// Below this a wall gives off no light worth recording, K.
const QUIET: f64 = 600.0;

/// Bartz's closed form overstates how hard the boundary layer heats a nozzle's wall past the
/// throat. Scaled by this it brings Vinci's extension to the 1,710 K measured on its outside in
/// full-scale altitude-simulation firings (Coperet, IAC-17-C4.1.7).
const DIVERGENT: f64 = 0.46;

/// Time step of the heat balance and the spacing of recorded rows, s.
const STEP: f64 = 0.05;
const ROW: f64 = 0.25;

/// What a radiatively cooled skirt is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkirtMaterial {
    /// C-103 niobium alloy (Nb-10Hf-1Ti) under a silicide coating that keeps oxygen out.
    Niobium,
    /// Carbon fibre in a carbon matrix.
    CarbonCarbon,
    /// Carbon fibre in a silicon carbide matrix.
    CarbonSiliconCarbide,
}

impl SkirtMaterial {
    /// kg/m³.
    pub fn density(self) -> f64 {
        match self {
            // ATI's C-103 data sheet: 8.86 g/cm³.
            Self::Niobium => 8_860.0,
            Self::CarbonCarbon => 1_700.0,
            Self::CarbonSiliconCarbide => 2_100.0,
        }
    }

    /// Specific heat at `kelvin`, J/(kg K): the constituents' (NIST-JANAF) by mass.
    pub fn specific_heat(self, kelvin: f64) -> f64 {
        // Niobium with C-103's 10% hafnium and 1% titanium; graphite; silicon carbide.
        const NIOBIUM: [[f64; 2]; 3] = [[300.0, 256.0], [1_000.0, 281.0], [1_500.0, 303.0]];
        const GRAPHITE: [[f64; 2]; 6] = [
            [300.0, 710.0],
            [500.0, 1_220.0],
            [800.0, 1_650.0],
            [1_000.0, 1_800.0],
            [1_500.0, 2_000.0],
            [2_000.0, 2_090.0],
        ];
        const SILICON_CARBIDE: [[f64; 2]; 4] = [
            [300.0, 670.0],
            [1_000.0, 1_160.0],
            [1_500.0, 1_250.0],
            [2_000.0, 1_280.0],
        ];
        match self {
            Self::Niobium => lerp_table(&NIOBIUM, kelvin),
            Self::CarbonCarbon => lerp_table(&GRAPHITE, kelvin),
            // About 45% carbon fibre by mass in a silicon carbide matrix.
            Self::CarbonSiliconCarbide => {
                0.45 * lerp_table(&GRAPHITE, kelvin) + 0.55 * lerp_table(&SILICON_CARBIDE, kelvin)
            }
        }
    }

    /// Total hemispherical emissivity at `kelvin`.
    pub fn emissivity(self, kelvin: f64) -> f64 {
        match self {
            // Materion's silicide-coated C-103: 0.70 at 800 °C and 0.82 at 1,200 °C.
            Self::Niobium => lerp_table(&[[1_073.0, 0.70], [1_473.0, 0.82]], kelvin),
            // Rough carbon and silicon carbide surfaces at red heat.
            Self::CarbonCarbon => 0.85,
            Self::CarbonSiliconCarbide => 0.85,
        }
    }

    /// The hottest it serves at, K.
    pub fn limit(self) -> f64 {
        match self {
            // NASA's figure for silicide-coated C-103 thrusters: about 1,370 °C.
            Self::Niobium => 1_643.0,
            // Vinci's C/C-SiC cone has been shown 300 K past its 1,710 K (IAC-17-C4.1.7); carbon
            // under an oxidation coating takes about the same.
            Self::CarbonCarbon => 2_010.0,
            Self::CarbonSiliconCarbide => 2_010.0,
        }
    }
}

/// Piecewise-linear in `table` (rows of x, y, rising x), held flat past its ends.
fn lerp_table(table: &[[f64; 2]], x: f64) -> f64 {
    let first = table[0];
    let last = table[table.len() - 1];
    if x <= first[0] {
        return first[1];
    }
    if x >= last[0] {
        return last[1];
    }
    let i = table.windows(2).position(|w| x < w[1][0]).unwrap_or(table.len() - 2);
    let [x0, y0] = table[i];
    let [x1, y1] = table[i + 1];
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// Gas laid along the skirt's wall where it begins.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Film {
    /// Its flow as a share of the engine's propellant flow.
    pub share: f64,
    /// Its temperature as it enters, K.
    pub temperature: f64,
    /// Its specific heat, J/(kg K).
    pub specific_heat: f64,
}

/// A nozzle section cooled only by radiating, from area ratio `from` to the exit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skirt {
    /// Area ratio where it hangs from the cooled nozzle above.
    pub from: f64,
    pub material: SkirtMaterial,
    /// Wall thickness, m.
    pub thickness: f64,
    #[serde(default)]
    pub film: Option<Film>,
}

/// Mean molar mass of the chamber gas at the usual mixture ratio, kg/kmol (NASA CEA): kerosene at
/// O/F 2.3, methane at 3.5, hydrogen at 5.5-6. Nitrogen tetroxide and UDMH at 2.6: carbon to CO,
/// hydrogen to water and the oxygen left turning CO to CO₂, 8.7 mol of gas from 216 g, as the same
/// count gives kerosene's.
fn molar_mass(propellant: Propellant) -> f64 {
    match propellant {
        Propellant::Kerolox => 23.3,
        Propellant::Methalox => 20.5,
        Propellant::Hydrolox => 13.0,
        Propellant::Solid => 28.0,
        Propellant::Storable => 24.9,
    }
}

/// The bell the renderer draws (web/src/scene/vehicles.ts): 80% of the length of a 15° cone, its
/// radius rising as the square root of the distance from the throat. Returns the radius at
/// fraction `f` of the length, in throat radii, and the length in throat radii.
fn bell(expansion: f64, f: f64) -> (f64, f64) {
    let exit = expansion.sqrt();
    let length = 0.8 * (exit - 1.0) / (15.0_f64.to_radians()).tan();
    (1.0 + (exit - 1.0) * f.max(0.0).sqrt(), length)
}

/// The share of what a small surface at axial position `x` and radius `y` radiates that passes
/// through a disc of `radius` about the axis at `plane`, the surface facing `normal` (unit, its
/// axial and radial parts). Nothing may stand between them, as nothing does inside a bell that only
/// widens.
fn view_to_disc(x: f64, y: f64, normal: [f64; 2], plane: f64, radius: f64) -> f64 {
    let [l, m] = normal;
    let h = plane - x;
    if h <= 1e-9 * radius {
        // In the disc's own plane, at its rim: everything heading downstream leaves.
        return 0.5 * (1.0 + l);
    }
    // The contour integral round the disc's rim (Siegel & Howell's form for a surface element to
    // a finite area), whose terms over the circle are ∫dφ/(a − b cos φ) and ∫cos φ dφ/(a − b cos φ).
    let a = h * h + radius * radius + y * y;
    let b = 2.0 * radius * y;
    let root = (a * a - b * b).sqrt();
    let i0 = 1.0 / root;
    let i1 = if b > 0.0 { (a / root - 1.0) / b } else { 0.0 };
    (l * radius * radius * i0 - (l * y + m * h) * radius * i1).abs()
}

/// One place along the skirt.
#[derive(Clone, Debug)]
struct Station {
    area_ratio: f64,
    /// 1 + (γ−1)/2 M² of the core flow here.
    stagnation: f64,
    /// Temperature the core flow's boundary layer brings an insulated wall to, K.
    recovery: f64,
    /// Wall area between the station before and this one, m².
    area: f64,
    /// The share of what the inner face radiates that leaves through the exit.
    exit_view: f64,
}

/// One engine's skirt with everything its heat balance needs worked out.
#[derive(Clone, Debug)]
pub struct Wall {
    skirt: Skirt,
    chamber_temperature: f64,
    /// Bartz's h at the throat at full thrust before σ and the divergent scale, W/(m² K): it falls
    /// as (A*/A)^0.9 down the nozzle and as the chamber pressure^0.8 when throttled.
    throat_coefficient: f64,
    /// The film's flow times its specific heat at full thrust, W/K.
    film_capacity: f64,
    stations: Vec<Station>,
}

/// The wall's temperature at each station, K.
pub type Temperatures = [f64; STATIONS];

impl Wall {
    pub fn new(engine: &EngineSpec) -> Option<Self> {
        let skirt = engine.skirt?;
        let n = &engine.nozzle;
        let g = n.gamma;
        let chambers = n.chambers.max(1) as f64;
        let throat_area = engine.throat_area() / chambers;
        let flow = engine.mass_flow() / chambers;
        let rt = (throat_area / PI).sqrt();
        let dt = 2.0 * rt;
        let c_star = n.chamber_pressure * throat_area / flow;
        // Bartz's transport properties of the chamber gas: viscosity from its molar mass and
        // temperature (46.6e-10 M^0.5 T^0.6 lb/(in s), T in °R; a lb/(in s) is 17.858 kg/(m s)),
        // and Eucken's Prandtl number.
        let m = molar_mass(engine.propellant);
        let viscosity = 46.6e-10 * 17.858 * m.sqrt() * (1.8 * n.chamber_temperature).powf(0.6);
        let cp = g * R_U / ((g - 1.0) * m);
        let prandtl = 4.0 * g / (9.0 * g - 5.0);
        // The throat's mean radius of curvature: Rao's arcs of 1.5 and 0.382 throat radii.
        let curvature = 0.941 * rt;
        let throat_coefficient = 0.026 / dt.powf(0.2) * viscosity.powf(0.2) * cp / prandtl.powf(0.6)
            * (n.chamber_pressure / c_star).powf(0.8)
            * (dt / curvature).powf(0.1);
        let film_capacity = skirt.film.map_or(0.0, |f| f.share * flow * f.specific_heat);

        let recovery_factor = prandtl.cbrt();
        let (_, length) = bell(n.expansion, 1.0);
        let top = ((skirt.from.sqrt() - 1.0) / (n.expansion.sqrt() - 1.0))
            .powi(2)
            .clamp(0.0, 1.0);
        let exit_radius = n.expansion.sqrt();
        let mut stations: Vec<Station> = Vec::with_capacity(STATIONS);
        for i in 0..STATIONS {
            let f = top + (1.0 - top) * i as f64 / (STATIONS - 1) as f64;
            let (r, _) = bell(n.expansion, f);
            let area_ratio = r * r;
            let mach = supersonic_mach(area_ratio, g);
            let stagnation = 1.0 + 0.5 * (g - 1.0) * mach * mach;
            let recovery = n.chamber_temperature * (1.0 + recovery_factor * (stagnation - 1.0)) / stagnation;
            // Wall area back to the station before, summed in short slant lengths (m).
            let area = if i == 0 {
                0.0
            } else {
                let f0 = top + (1.0 - top) * (i - 1) as f64 / (STATIONS - 1) as f64;
                let k = 16;
                (0..k)
                    .map(|j| {
                        let a = f0 + (f - f0) * j as f64 / k as f64;
                        let b = f0 + (f - f0) * (j + 1) as f64 / k as f64;
                        let (ra, _) = bell(n.expansion, a);
                        let (rb, _) = bell(n.expansion, b);
                        let slant = ((b - a) * length).hypot(rb - ra);
                        PI * (ra + rb) * slant * rt * rt
                    })
                    .sum()
            };
            // The wall's slope dr/dx and its inward normal, tilted toward the exit.
            let slope = (exit_radius - 1.0) / (2.0 * f.max(1e-9).sqrt() * length);
            let norm = slope.hypot(1.0);
            let exit_view = view_to_disc(f * length, r, [slope / norm, -1.0 / norm], length, exit_radius);
            stations.push(Station {
                area_ratio,
                stagnation,
                recovery,
                area,
                exit_view,
            });
        }
        Some(Self {
            skirt,
            chamber_temperature: n.chamber_temperature,
            throat_coefficient,
            film_capacity,
            stations,
        })
    }

    /// Area ratio at each station.
    pub fn area_ratios(&self) -> Vec<f64> {
        self.stations.iter().map(|s| s.area_ratio).collect()
    }

    /// A wall that hasn't been fired.
    pub fn cold() -> Temperatures {
        [SURROUNDINGS; STATIONS]
    }

    /// Bartz's hot-gas coefficient at station `s` against a wall at `wall` K, W/(m² K).
    fn coefficient(&self, s: &Station, wall: f64, throttle: f64) -> f64 {
        // σ: the boundary layer's properties taken at the mean of wall and free-stream
        // temperatures, with viscosity going as T^0.6.
        let w = s.stagnation;
        let sigma = 1.0 / ((0.5 * wall / self.chamber_temperature * w + 0.5).powf(0.68) * w.powf(0.12));
        self.throat_coefficient * throttle.powf(0.8) * s.area_ratio.powf(-0.9) * sigma * DIVERGENT
    }

    /// The gas temperature that drives heat into the wall at each station: the core flow's
    /// recovery temperature, or the film's as it warms toward it.
    fn drive(&self, h: &[f64; STATIONS], throttle: f64) -> Temperatures {
        let mut out = [0.0; STATIONS];
        match self.skirt.film {
            None => {
                for (o, s) in out.iter_mut().zip(&self.stations) {
                    *o = s.recovery;
                }
            }
            Some(film) => {
                let capacity = self.film_capacity * throttle;
                let mut t = film.temperature;
                for (i, s) in self.stations.iter().enumerate() {
                    if i > 0 {
                        // The heat the core flow gives up to the film over this stretch.
                        let mean = 0.5 * (h[i - 1] + h[i]);
                        t = s.recovery - (s.recovery - t) * (-mean * s.area / capacity).exp();
                    }
                    out[i] = t;
                }
            }
        }
        out
    }

    /// Advances `temps` by `dt` s with the engine at `throttle` of full thrust (0 when off).
    pub fn step(&self, temps: &mut Temperatures, throttle: f64, dt: f64) {
        let firing = throttle > 0.0;
        let mut h = [0.0; STATIONS];
        if firing {
            for (i, s) in self.stations.iter().enumerate() {
                h[i] = self.coefficient(s, temps[i], throttle);
            }
        }
        let drive = if firing {
            self.drive(&h, throttle)
        } else {
            [0.0; STATIONS]
        };
        let m = self.skirt.material;
        for (i, s) in self.stations.iter().enumerate() {
            let t = temps[i];
            let e = m.emissivity(t);
            // The outer face radiates to space; the inner face to whatever it sees through the
            // exit, the rest of its view being the hot skirt and chamber around it.
            let faces = 1.0 + s.exit_view;
            let radiated = e * SIGMA * (t.powi(4) - SURROUNDINGS.powi(4)) * faces;
            let heated = h[i] * (drive[i] - t);
            let capacity = m.density() * m.specific_heat(t) * self.skirt.thickness;
            // Implicit in the wall's own temperature, so a thin, hot wall can't overshoot.
            let stiffness = h[i] + 4.0 * e * SIGMA * t.powi(3) * faces;
            temps[i] = t + dt * (heated - radiated) / (capacity + dt * stiffness);
        }
    }

    /// Where the wall settles at a steady `throttle`.
    pub fn steady(&self, throttle: f64) -> Temperatures {
        let mut temps = Self::cold();
        for _ in 0..10_000 {
            let before = temps;
            self.step(&mut temps, throttle, 100.0);
            if temps.iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-7) {
                break;
            }
        }
        temps
    }
}

/// What a renderer needs to draw a skirt and its glow.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkirtView {
    pub material: SkirtMaterial,
    /// Area ratio of each station, top to lip: a body's wall record holds their temperatures.
    pub stations: Vec<f64>,
    /// Emissivity against temperature (K), rows of both: the whole spectrum's, taken for the
    /// visible's too.
    pub emissivity: Vec<[f64; 2]>,
}

impl SkirtView {
    pub fn new(wall: &Wall) -> Self {
        let m = wall.skirt.material;
        Self {
            material: m,
            stations: wall.area_ratios(),
            emissivity: (0..=10)
                .map(|i| {
                    let t = 500.0 + 200.0 * i as f64;
                    [t, m.emissivity(t)]
                })
                .collect(),
        }
    }
}

/// A body's skirt temperatures over its flight, `WALL_STRIDE` columns a row, every `ROW` s while
/// a skirt is firing or still glowing, from the wall models of the run's exhausts (`walls`, one
/// for each) and the body's track. The core's engines heat it: the lowest stage in its shape.
pub fn record(walls: &[Option<Wall>], body: &BodyInfo, track: &[f64]) -> Vec<f32> {
    let (ct, cthrottle, cengines) = (field("t"), field("throttle"), field("engines"));
    let rows = track.len() / STRIDE;
    let at = |i: usize, c: usize| track[i * STRIDE + c];
    let core = |t: f64| {
        let shape = body
            .shapes
            .iter()
            .rev()
            .find(|s| s.from <= t + 1e-9)
            .or(body.shapes.first())?;
        shape.parts.iter().find(|p| p.kind == "stage")?.exhaust
    };
    let mut out = Vec::new();
    let push = |out: &mut Vec<f32>, t: f64, exhaust: usize, temps: &Temperatures| {
        out.push(t as f32);
        out.push(exhaust as f32);
        out.extend(temps.iter().map(|&k| k as f32));
    };
    let mut state: Option<(usize, Temperatures)> = None;
    let mut active = false;
    let mut next = f64::NEG_INFINITY;
    for i in 0..rows.saturating_sub(1) {
        let (t0, t1) = (at(i, ct), at(i + 1, ct));
        let Some((exhaust, wall)) = core(t0).and_then(|e| walls.get(e)?.as_ref().map(|w| (e, w))) else {
            state = None;
            active = false;
            continue;
        };
        let temps = match &mut state {
            Some((e, temps)) if *e == exhaust => temps,
            _ => &mut state.insert((exhaust, Wall::cold())).1,
        };
        let lit = at(i, cengines) > 0.0;
        let steps = ((t1 - t0) / STEP).ceil().max(1.0) as usize;
        let dt = (t1 - t0) / steps as f64;
        for k in 0..steps {
            let t = t0 + k as f64 * dt;
            let f = (k as f64 + 0.5) / steps as f64;
            let throttle = if lit {
                at(i, cthrottle) + (at(i + 1, cthrottle) - at(i, cthrottle)) * f
            } else {
                0.0
            };
            let glowing = throttle > 0.0 || temps.iter().any(|&kelvin| kelvin > QUIET);
            if glowing && (!active || t >= next) {
                push(&mut out, t, exhaust, temps);
                next = t + ROW;
            } else if !glowing && active {
                // The last row of a fade, so nothing past it reads as glowing.
                push(&mut out, t, exhaust, temps);
            }
            active = glowing;
            wall.step(temps, throttle, dt);
        }
    }
    if active && let (Some((exhaust, temps)), Some(last)) = (&state, rows.checked_sub(1)) {
        push(&mut out, at(last, ct), *exhaust, temps);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::*;

    #[test]
    fn view_factors_match_the_closed_forms() {
        // A small surface facing a coaxial disc of radius R from h away: R² / (h² + R²).
        for (h, r) in [(1.0, 1.0), (2.0, 0.5), (0.3, 2.0)] {
            let f = view_to_disc(0.0, 0.0, [1.0, 0.0], h, r);
            assert!((f - r * r / (h * h + r * r)).abs() < 1e-12, "{h} {r}: {f}");
        }
        // A ring on the inside of a tube of radius R, h from its open end: (X² + 2) / 2√(X² + 4)
        // − X/2 with X = h/R.
        for x in [0.25, 1.0, 3.0] {
            let f = view_to_disc(0.0, 1.0, [0.0, -1.0], x, 1.0);
            let exact = (x * x + 2.0) / (2.0 * (x * x + 4.0).sqrt()) - x / 2.0;
            assert!((f - exact).abs() < 1e-12, "{x}: {f} against {exact}");
        }
        // Inside a cone widening 0.3 a unit, half a unit from its mouth: 0.410966 by summing the
        // disc in 2,000 × 2,000 pieces.
        let n = 0.3_f64.hypot(1.0);
        let f = view_to_disc(0.0, 0.8, [0.3 / n, -1.0 / n], 0.5, 0.95);
        assert!((f - 0.410_966).abs() < 1e-6, "{f}");
        // Closing on the lip it nears the share of the hemisphere heading downstream.
        let lip = view_to_disc(1.0 - 1e-6, 1.0 - 0.3e-6, [0.3 / n, -1.0 / n], 1.0, 1.0);
        assert!((lip - 0.5 * (1.0 + 0.3 / n)).abs() < 1e-4, "{lip}");
    }

    #[test]
    fn a_steady_wall_radiates_what_it_takes_in() {
        let wall = Wall::new(&merlin_vac()).unwrap();
        let temps = wall.steady(1.0);
        let mut h = [0.0; STATIONS];
        for (i, s) in wall.stations.iter().enumerate() {
            h[i] = wall.coefficient(s, temps[i], 1.0);
        }
        let drive = wall.drive(&h, 1.0);
        for (i, s) in wall.stations.iter().enumerate() {
            let t = temps[i];
            let out =
                wall.skirt.material.emissivity(t) * SIGMA * (t.powi(4) - SURROUNDINGS.powi(4)) * (1.0 + s.exit_view);
            let gained = h[i] * (drive[i] - t);
            assert!((gained - out).abs() < 1e-6 * out, "station {i}: {gained} in, {out} out");
        }
    }

    #[test]
    fn the_film_shields_the_top_of_the_skirt() {
        let engine = merlin_vac();
        let film = Wall::new(&engine).unwrap();
        let mut bare_engine = engine.clone();
        bare_engine.skirt.as_mut().unwrap().film = None;
        let bare = Wall::new(&bare_engine).unwrap();
        let (shielded, open) = (film.steady(1.0), bare.steady(1.0));
        assert!(shielded[0] < open[0] - 500.0, "{} against {}", shielded[0], open[0]);
        // The film warms as it goes, but never past the core flow's recovery temperature.
        let mut h = [0.0; STATIONS];
        for (i, s) in film.stations.iter().enumerate() {
            h[i] = film.coefficient(s, shielded[i], 1.0);
        }
        let drive = film.drive(&h, 1.0);
        assert!(drive.windows(2).all(|w| w[1] > w[0]));
        assert!(drive.iter().zip(&film.stations).all(|(d, s)| *d < s.recovery));
    }

    #[test]
    fn heating_falls_down_the_bell_and_with_the_throttle() {
        let wall = Wall::new(&rl10c_1_1()).unwrap();
        let full = wall.steady(1.0);
        assert!(full.windows(2).all(|w| w[1] < w[0]), "{full:?}");
        let throttled = Wall::new(&merlin_vac()).unwrap();
        let (a, b) = (throttled.steady(1.0), throttled.steady(0.64));
        assert!(a.iter().zip(&b).all(|(x, y)| y < x));
    }

    #[test]
    fn vinci_runs_as_hot_as_in_its_firings() {
        let temps = Wall::new(&vinci()).unwrap().steady(1.0);
        let hottest = temps.iter().copied().fold(0.0, f64::max);
        assert!((hottest - 1_710.0).abs() < 10.0, "{temps:?}");
    }

    #[test]
    fn catalog_skirts_hold_at_full_thrust() {
        for engine in [merlin_vac(), rl10c_1_1(), vinci()] {
            let wall = Wall::new(&engine).unwrap();
            let temps = wall.steady(1.0);
            let hottest = temps.iter().copied().fold(0.0, f64::max);
            let limit = wall.skirt.material.limit();
            // Past the Draper point, where a wall starts to glow, and within what the material takes.
            assert!((800.0..limit).contains(&hottest), "{}: {temps:?}", engine.name);
        }
    }

    #[test]
    fn a_skirt_warms_and_fades_over_seconds() {
        let wall = Wall::new(&merlin_vac()).unwrap();
        let steady = wall.steady(1.0);
        let i = STATIONS / 2;
        let mut temps = Wall::cold();
        let mut t = 0.0;
        while temps[i] < SURROUNDINGS + 0.9 * (steady[i] - SURROUNDINGS) {
            wall.step(&mut temps, 1.0, STEP);
            t += STEP;
        }
        assert!((1.0..40.0).contains(&t), "{t} s to warm");
        let mut t = 0.0;
        while temps[i] > QUIET {
            wall.step(&mut temps, 0.0, STEP);
            t += STEP;
        }
        assert!((20.0..300.0).contains(&t), "{t} s to fade");
    }

    #[test]
    fn falcon_9_records_its_upper_stage_skirt() {
        let result = crate::simulate(&mission("starlink-10-50").expect("a Starlink mission")).expect("simulates");
        let upper = result
            .bodies
            .iter()
            .position(|b| b.kind == crate::record::BodyKind::Upper)
            .unwrap();
        let rows = &result.walls[upper];
        assert!(!rows.is_empty() && rows.len().is_multiple_of(WALL_STRIDE));
        let hottest = rows
            .chunks(WALL_STRIDE)
            .flat_map(|r| r[2..].iter().copied())
            .fold(0.0_f32, f32::max);
        assert!((800.0..1_643.0).contains(&hottest), "{hottest}");
        // Nothing glows before the second stage lights.
        let ignition = result.events.iter().find(|e| e.kind == "ses1").map(|e| e.t).unwrap();
        assert!(rows.chunks(WALL_STRIDE).all(|r| f64::from(r[0]) >= ignition - 1.0));
        // No booster records one: their engines are cooled to the lip.
        let booster = result
            .bodies
            .iter()
            .position(|b| b.kind == crate::record::BodyKind::Booster)
            .unwrap();
        assert!(result.walls[booster].is_empty());
    }
}
