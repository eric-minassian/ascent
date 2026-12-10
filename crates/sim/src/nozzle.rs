//! Isentropic flow through a rocket nozzle and the free jet it makes past the lip: what the
//! exhaust is doing as it leaves, and how it expands or pinches to meet the air around it.
//!
//! Frozen flow at a constant ratio of specific heats, as in Sutton & Biblarz ch. 3.

use crate::skirt::SkirtView;
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

/// A/A* of isentropic flow at Mach `m`.
pub fn area_ratio(m: f64, gamma: f64) -> f64 {
    let g = gamma;
    let t = 2.0 / (g + 1.0) * (1.0 + 0.5 * (g - 1.0) * m * m);
    t.powf((g + 1.0) / (2.0 * (g - 1.0))) / m
}

/// The supersonic Mach number where the flow area is `ratio` times the throat's.
pub fn supersonic_mach(ratio: f64, gamma: f64) -> f64 {
    if ratio <= 1.0 {
        return 1.0;
    }
    // A/A* rises monotonically past Mach 1.
    let mut lo = 1.0;
    let mut hi = 2.0;
    while area_ratio(hi, gamma) < ratio {
        lo = hi;
        hi *= 2.0;
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if area_ratio(mid, gamma) < ratio {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Static over stagnation pressure at Mach `m`.
pub fn pressure_ratio(m: f64, gamma: f64) -> f64 {
    (1.0 + 0.5 * (gamma - 1.0) * m * m).powf(-gamma / (gamma - 1.0))
}

/// The Mach number at which static pressure is `ratio` of stagnation.
pub fn mach_at_pressure_ratio(ratio: f64, gamma: f64) -> f64 {
    let g = gamma;
    (2.0 / (g - 1.0) * (ratio.powf(-(g - 1.0) / g) - 1.0)).max(0.0).sqrt()
}

/// Static over stagnation temperature at Mach `m`.
pub fn temperature_ratio(m: f64, gamma: f64) -> f64 {
    1.0 / (1.0 + 0.5 * (gamma - 1.0) * m * m)
}

/// The Prandtl–Meyer function: how far (rad) a flow at Mach 1 turns expanding to Mach `m`.
pub fn prandtl_meyer(m: f64, gamma: f64) -> f64 {
    if m <= 1.0 {
        return 0.0;
    }
    let g = gamma;
    let k = ((g + 1.0) / (g - 1.0)).sqrt();
    let b = (m * m - 1.0).sqrt();
    k * (b / k).atan() - b.atan()
}

/// The most a sonic flow can turn expanding into a vacuum, rad.
pub fn prandtl_meyer_max(gamma: f64) -> f64 {
    FRAC_PI_2 * (((gamma + 1.0) / (gamma - 1.0)).sqrt() - 1.0)
}

/// How far (rad) a flow at Mach `m` turns through an oblique shock that raises its pressure by
/// `rise` (> 1), or `None` past the strongest attached shock, where the flow separates instead.
pub fn shock_deflection(m: f64, rise: f64, gamma: f64) -> Option<f64> {
    let g = gamma;
    // Normal Mach number from the pressure jump: p2/p1 = 1 + 2γ/(γ+1)(Mn² − 1).
    let mn2 = 1.0 + (rise - 1.0) * (g + 1.0) / (2.0 * g);
    let s2 = mn2 / (m * m);
    if s2 > 1.0 {
        return None;
    }
    let beta = s2.sqrt().asin();
    // The θ–β–M relation.
    let tan_theta = 2.0 / beta.tan() * (m * m * s2 - 1.0) / (m * m * (g + (2.0 * beta).cos()) + 2.0);
    let theta = tan_theta.atan();
    // Past the maximum deflection the weak-shock branch no longer exists.
    let max = max_deflection(m, g);
    (theta <= max + 1e-9).then_some(theta)
}

/// The largest deflection (rad) an attached oblique shock gives a flow at Mach `m`.
fn max_deflection(m: f64, gamma: f64) -> f64 {
    let g = gamma;
    let mu = (1.0 / m).asin();
    let mut best = 0.0_f64;
    let n = 2000;
    for i in 0..=n {
        let beta = mu + (FRAC_PI_2 - mu) * i as f64 / n as f64;
        let s = beta.sin();
        let t = 2.0 / beta.tan() * (m * m * s * s - 1.0) / (m * m * (g + (2.0 * beta).cos()) + 2.0);
        best = best.max(t.atan());
    }
    best
}

/// A nozzle and the gas it expands.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Nozzle {
    /// Exit over throat area.
    pub expansion: f64,
    /// The one isentropic exponent that takes the chamber pressure through the area ratio to the
    /// exit pressure of an equilibrium expansion (between the frozen and shifting values).
    pub gamma: f64,
    /// Chamber pressure at full thrust, Pa.
    pub chamber_pressure: f64,
    /// Chamber temperature, K.
    pub chamber_temperature: f64,
    /// Thrust chambers on the engine, each with a nozzle like this, sharing its thrust.
    #[serde(default = "one")]
    pub chambers: u32,
}

fn one() -> u32 {
    1
}

impl Nozzle {
    /// Mach number at the exit.
    pub fn exit_mach(&self) -> f64 {
        supersonic_mach(self.expansion, self.gamma)
    }

    /// Exit over chamber pressure.
    pub fn exit_pressure_ratio(&self) -> f64 {
        pressure_ratio(self.exit_mach(), self.gamma)
    }

    /// Temperature of the exhaust at the exit, K.
    pub fn exit_temperature(&self) -> f64 {
        self.chamber_temperature * temperature_ratio(self.exit_mach(), self.gamma)
    }

    /// Vacuum thrust over chamber pressure times throat area.
    pub fn vacuum_thrust_coefficient(&self) -> f64 {
        let g = self.gamma;
        let pe = self.exit_pressure_ratio();
        let momentum =
            (2.0 * g * g / (g - 1.0) * (2.0 / (g + 1.0)).powf((g + 1.0) / (g - 1.0)) * (1.0 - pe.powf((g - 1.0) / g)))
                .sqrt();
        momentum + pe * self.expansion
    }

    /// The jet past the lip with the chamber at `throttle` of full pressure, into air at
    /// `ambient` Pa.
    pub fn jet(&self, throttle: f64, ambient: f64) -> Jet {
        let g = self.gamma;
        let me = self.exit_mach();
        let chamber = self.chamber_pressure * throttle.max(1e-3);
        let pe = chamber * pressure_ratio(me, g);
        // Expanded (or compressed) to the ambient pressure, holding the stagnation state.
        let mj = if ambient <= 0.0 {
            f64::INFINITY
        } else {
            mach_at_pressure_ratio(ambient / chamber, g)
        };
        let lip = if pe >= ambient {
            // Underexpanded: a fan of expansion waves at the lip turns the boundary outward.
            let nu = if mj.is_finite() {
                prandtl_meyer(mj, g)
            } else {
                prandtl_meyer_max(g)
            };
            nu - prandtl_meyer(me, g)
        } else {
            // Overexpanded: an oblique shock from the lip turns it in.
            -shock_deflection(me, ambient / pe, g).unwrap_or_else(|| max_deflection(me, g))
        };
        let separated = pe < SEPARATION * ambient;
        let diameter = if mj.is_finite() && mj > 1.0 {
            (area_ratio(mj, g) / area_ratio(me, g)).sqrt()
        } else {
            f64::INFINITY
        };
        let mj_eff = if mj.is_finite() { mj.max(1.0) } else { f64::INFINITY };
        // Pack (1950): a supersonic jet's shock cells repeat every 1.306 √(Mj² − 1) Dj.
        let cell = 1.306 * (mj_eff * mj_eff - 1.0).sqrt() * diameter;
        // The supersonic core (Lau, Morris & Fisher 1979, after Nagamatsu & Horvay):
        // 3.45 (1 + 0.38 Mj)² diameters of the fully expanded jet.
        let core = 3.45 * (1.0 + 0.38 * mj_eff).powi(2) * diameter;
        Jet {
            exit_pressure: pe,
            mach: mj,
            diameter,
            lip_angle: lip,
            cell,
            core,
            separated,
        }
    }
}

/// Steps of ln(chamber / ambient pressure) between rows of [`Exhaust::jet`], and the rows: from
/// the chamber's own pressure to 10⁻¹³ of it, which is a vacuum to the jet.
pub const JET_STEP: f64 = 0.5;
pub const JET_ROWS: usize = 61;

/// Lengths past which the jet is as good as unbounded, in exit diameters.
const JET_FAR: f64 = 1e4;

/// What a renderer needs to draw one engine's exhaust.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exhaust {
    /// Exit diameter of each of the engine's nozzles, m, and its exit over throat area.
    pub exit_diameter: f64,
    pub expansion: f64,
    pub chambers: u32,
    /// Rated vacuum thrust, N, and the chamber pressure at it, Pa: the chamber pressure follows
    /// the thrust as the engine throttles.
    pub thrust_vac: f64,
    pub chamber_pressure: f64,
    /// Exit over chamber pressure.
    pub exit_pressure_ratio: f64,
    /// Gas temperature at the exit and in the chamber, K.
    pub exit_temperature: f64,
    pub chamber_temperature: f64,
    pub gamma: f64,
    pub jet_step: f64,
    /// The jet with the air ever thinner against the chamber: row i has ln(chamber / ambient) =
    /// i · `jet_step`, and holds the lip angle (rad) and the expanded diameter, shock-cell length
    /// and supersonic-core length in exit diameters.
    pub jet: Vec<[f64; 4]>,
    /// Its radiatively cooled skirt, if it has one.
    pub skirt: Option<SkirtView>,
}

impl Exhaust {
    pub fn new(nozzle: &Nozzle, exit_diameter: f64, thrust_vac: f64) -> Self {
        let jet = (0..JET_ROWS)
            .map(|i| {
                let ambient = nozzle.chamber_pressure * (-(i as f64) * JET_STEP).exp();
                let j = nozzle.jet(1.0, ambient);
                [
                    j.lip_angle,
                    j.diameter.min(JET_FAR),
                    j.cell.min(JET_FAR),
                    j.core.min(JET_FAR),
                ]
            })
            .collect();
        Self {
            exit_diameter,
            expansion: nozzle.expansion,
            chambers: nozzle.chambers,
            thrust_vac,
            chamber_pressure: nozzle.chamber_pressure,
            exit_pressure_ratio: nozzle.exit_pressure_ratio(),
            exit_temperature: nozzle.exit_temperature(),
            chamber_temperature: nozzle.chamber_temperature,
            gamma: nozzle.gamma,
            jet_step: JET_STEP,
            jet,
            skirt: None,
        }
    }
}

/// Exit pressure below which the flow leaves the nozzle wall before the lip, as a share of the
/// ambient (Summerfield's criterion, about 0.4 for conical and bell nozzles).
pub const SEPARATION: f64 = 0.4;

/// The free jet past a nozzle's lip. Lengths are in exit diameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jet {
    /// Static pressure at the exit, Pa.
    pub exit_pressure: f64,
    /// Mach number once at the ambient pressure (infinite into a vacuum).
    pub mach: f64,
    /// Diameter once at the ambient pressure.
    pub diameter: f64,
    /// How far the boundary turns at the lip, rad: outward when underexpanded, in when over.
    pub lip_angle: f64,
    /// Length of a shock cell (a diamond).
    pub cell: f64,
    /// Length of the supersonic core, where the diamonds are.
    pub core: f64,
    /// Whether the flow separates from the wall inside the nozzle.
    pub separated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isentropic_flow_matches_naca_1135() {
        // NACA Report 1135, table I (γ = 1.4) at M = 2: A/A* 1.6875, p/p0 0.12780, T/T0 0.5556,
        // ν 26.380°.
        assert!((area_ratio(2.0, 1.4) - 1.6875).abs() < 1e-4);
        assert!((pressure_ratio(2.0, 1.4) - 0.127_80).abs() < 1e-5);
        assert!((temperature_ratio(2.0, 1.4) - 0.555_6).abs() < 1e-4);
        assert!((prandtl_meyer(2.0, 1.4).to_degrees() - 26.380).abs() < 1e-3);
        assert!((prandtl_meyer_max(1.4).to_degrees() - 130.454).abs() < 1e-3);
        assert!((supersonic_mach(1.6875, 1.4) - 2.0).abs() < 1e-6);
        assert!((mach_at_pressure_ratio(0.127_80, 1.4) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn oblique_shock_matches_the_charts() {
        // M = 2, θ = 10°: β = 39.31°, p2/p1 = 1.7066 (NACA 1135 charts; Anderson, Modern
        // Compressible Flow, example 4.1).
        let theta = shock_deflection(2.0, 1.7066, 1.4).unwrap();
        assert!((theta.to_degrees() - 10.0).abs() < 0.05, "{}", theta.to_degrees());
        // At M = 2 no attached shock turns the flow more than 22.97°.
        assert!((max_deflection(2.0, 1.4).to_degrees() - 22.97).abs() < 0.02);
        assert!(shock_deflection(2.0, 5.0, 1.4).is_none());
    }

    #[test]
    fn ideal_thrust_coefficient_matches_sutton() {
        // Sutton & Biblarz fig. 3-7: γ = 1.2, ε = 10 gives a vacuum C_F near 1.76.
        let n = Nozzle {
            expansion: 10.0,
            gamma: 1.2,
            chamber_pressure: 7e6,
            chamber_temperature: 3300.0,
            chambers: 1,
        };
        assert!(
            (n.vacuum_thrust_coefficient() - 1.76).abs() < 0.02,
            "{}",
            n.vacuum_thrust_coefficient()
        );
    }

    #[test]
    fn catalog_nozzles_match_their_published_exits() {
        use crate::catalog::*;
        // Exit diameters, m: SpaceX, L3Harris (62 in), ArianeGroup, JAXA, Northrop Grumman.
        let published = [
            (merlin_vac(), 3.3),
            (rl10c_1_1(), 1.57),
            (vulcain_2_1(), 2.1),
            (vinci(), 1.84),
            (le5b3(), 1.69),
            (gem63(1).engine, 1.49),
            (gem63xl(1).engine, 1.53),
        ];
        for (e, d) in published {
            assert!(
                (e.exit_diameter() / d - 1.0).abs() < 0.03,
                "{}: {}",
                e.name,
                e.exit_diameter()
            );
        }
        // With a sea-level rating, the exit the nozzle has is the one the thrust lost to the air
        // implies.
        for e in [merlin_1d(), rd180(), be4(), le9(), p120c(1).engine, srb3(1).engine] {
            let area = e.nozzle.chambers as f64 * std::f64::consts::PI * e.exit_diameter().powi(2) / 4.0;
            assert!((area / e.exit_area() - 1.0).abs() < 0.05, "{}: {area}", e.name);
        }
    }

    #[test]
    fn exit_temperatures_lie_between_frozen_and_shifting_equilibrium() {
        use crate::catalog::*;
        // Ideal expansions at each engine's chamber pressure, mixture ratio and area ratio, frozen
        // and in shifting equilibrium (NASA CEA thermodynamic data), K.
        let ranges = [
            (merlin_1d(), 1_400.0, 1_830.0),
            (merlin_vac(), 700.0, 1_080.0),
            (rd180(), 1_270.0, 1_930.0),
            (rl10c_1_1(), 650.0, 870.0),
            (vulcain_2_1(), 1_000.0, 1_300.0),
            (vinci(), 620.0, 1_000.0),
            (le9(), 1_120.0, 1_430.0),
            (le5b3(), 670.0, 820.0),
        ];
        for (e, lo, hi) in ranges {
            let t = e.nozzle.exit_temperature();
            assert!((lo..=hi).contains(&t), "{}: {t}", e.name);
        }
    }

    #[test]
    fn jets_flare_in_thin_air_and_pinch_in_thick() {
        let n = Nozzle {
            expansion: 16.0,
            gamma: 1.22,
            chamber_pressure: 9.7e6,
            chamber_temperature: 3600.0,
            chambers: 1,
        };
        let pe = n.jet(1.0, 1.0).exit_pressure;
        // Near design: barely turns, diameter near the exit's.
        let design = n.jet(1.0, pe);
        assert!(design.lip_angle.abs() < 1e-6 && (design.diameter - 1.0).abs() < 1e-6);
        // Into twice the exit pressure: a shock turns it in and the jet narrows.
        let over = n.jet(1.0, 2.0 * pe);
        assert!(over.lip_angle < 0.0 && over.diameter < 1.0 && !over.separated);
        // Into a tenth: an expansion fan turns it out and it widens.
        let under = n.jet(1.0, 0.1 * pe);
        assert!(under.lip_angle > 0.0 && under.diameter > 1.0);
        assert!(under.cell > design.cell && under.core > design.core);
        // Into a vacuum it turns as far as the gas can.
        let vacuum = n.jet(1.0, 0.0);
        let most = prandtl_meyer_max(1.22) - prandtl_meyer(n.exit_mach(), 1.22);
        assert!((vacuum.lip_angle - most).abs() < 1e-9 && vacuum.diameter.is_infinite());
        // Far below the exit pressure's 40% the flow leaves the wall.
        assert!(n.jet(1.0, 3.0 * pe).separated);
    }
}
