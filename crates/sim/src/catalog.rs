//! Built-in vehicles, payloads, launch sites and missions.
//!
//! Numbers are from published specifications where they exist (SpaceX's vehicle pages and user's
//! guides, FCC filings) and otherwise from careful public estimates; comments say which.

use crate::atmosphere::Sounding;
use crate::mission::{
    BoosterRecovery, BurnGoal, BurnPlan, BurnTrigger, EntryBurn, GroundPoint, LandingIgnition, LandingStep,
    LandingTarget, LaunchSite, MissionSpec, Pad, PublishedTimeline, TargetOrbit, TrenchExit, UpperRecovery, Water,
    WaterInto,
};
use crate::nozzle::Nozzle;
use crate::skirt::{Film, Skirt, SkirtMaterial};
use crate::vehicle::{
    DragCurve, ElectricPropulsion, EngineGroup, EngineSpec, FairingSpec, Finish, FlightProfile, Jettison, PayloadShape,
    PayloadSpec, Propellant, SideBoosterSpec, StageLook, StageSpec, Staging, VehicleSpec,
};
use serde::Serialize;

pub fn merlin_1d() -> EngineSpec {
    EngineSpec {
        name: "Merlin 1D".into(),
        propellant: Propellant::Kerolox,
        // 16:1 (SpaceX's 2011 figure). The 9.7 MPa published then was for 654 kN; at Block 5's 845 kN
        // through the same throat, about 12 MPa. γ is the single exponent that takes 12 MPa through
        // 16:1 to the 79 kPa an equilibrium expansion gives at O/F 2.36 (NASA CEA data, Cantera).
        nozzle: Nozzle {
            expansion: 16.0,
            gamma: 1.210,
            chamber_pressure: 12.0e6,
            chamber_temperature: 3_650.0,
            chambers: 1,
        },
        // SpaceX: 7,607 kN at sea level and 8,227 kN in vacuum for nine engines.
        thrust_vac: 914_100.0,
        thrust_sl: Some(845_200.0),
        isp_vac: 311.0,
        // Falcon Heavy's centre core runs at 40-45% while the side boosters burn, by the 2018
        // demo flight's webcast telemetry and by what its 2026 flights' cutoff at T+3:50 leaves
        // it to burn. It throttles back over some 15 s from T+15-20 as it climbs, which fits a
        // floor set by flow separation: the Falcon user's guide (2025) gives 482 kN at sea level,
        // 60% of the chamber pressure.
        throttle_min: 0.40,
        throttle_max: 1.0,
        throttle_min_sl: Some(0.60),
        skirt: None,
    }
}

pub fn merlin_vac() -> EngineSpec {
    EngineSpec {
        name: "Merlin Vacuum".into(),
        propellant: Propellant::Kerolox,
        // 165:1 (Falcon 9 user's guide); the 3.3 m exit implies 9.7 MPa.
        nozzle: Nozzle {
            expansion: 165.0,
            gamma: 1.231,
            chamber_pressure: 9.7e6,
            chamber_temperature: 3_650.0,
            chambers: 1,
        },
        thrust_vac: 981_000.0,
        thrust_sl: None,
        isp_vac: 348.0,
        // Falcon user's guide (2025): 981 kN down to 626 kN.
        throttle_min: 0.64,
        throttle_max: 1.0,
        throttle_min_sl: None,
        // The niobium-alloy skirt hangs from the regenerative nozzle at 18:1, measured against the
        // throat in SpaceX's photo of an engine shipped without it, and the gas generator's exhaust
        // feeds a ring there that lays it along the wall. SpaceX publishes neither the sheet's gauge
        // (0.8 mm here, as such skirts are rolled) nor that flow: a kerosene gas generator burns a
        // few percent of the propellant, and the F-1's, which cooled its extension the same way,
        // left its turbine at about 920 K (1,200 °F).
        skirt: Some(Skirt {
            from: 18.0,
            material: SkirtMaterial::Niobium,
            thickness: 0.8e-3,
            film: Some(Film {
                share: 0.03,
                temperature: 920.0,
                specific_heat: 2_300.0,
            }),
        }),
    }
}

pub fn falcon9() -> VehicleSpec {
    VehicleSpec {
        id: "falcon9".into(),
        name: "Falcon 9".into(),
        provider: "SpaceX".into(),
        description: "Block 5, reusable first stage".into(),
        stages: vec![
            StageSpec {
                name: "Falcon 9 first stage".into(),
                // Including legs, grid fins and interstage: what closes SpaceX's 549,054 kg liftoff
                // mass (without payload) given the stage-two, fairing and 410.9 t propellant
                // figures (LOX 287.4 t + RP-1 123.5 t).
                dry_mass: 24_900.0,
                // 2026 Starlink flights cut off at T+145-146 at full thrust (2.70 t/s) with about
                // 26 t held back for the entry and landing burns (~21 s on three engines, ~23 s
                // on one, ~2.3 t left at touchdown), which takes about 419 t loaded: colder,
                // denser propellant than the 2016 figures above.
                propellant: 419_000.0,
                engine: merlin_1d(),
                engine_count: 9,
                diameter: 3.66,
                length: 47.7,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            StageSpec {
                name: "Falcon 9 second stage".into(),
                dry_mass: 4_000.0,
                propellant: 107_500.0,
                engine: merlin_vac(),
                engine_count: 1,
                diameter: 3.66,
                length: 13.8,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: None,
        fairing: Some(FairingSpec {
            mass: 1_750.0,
            diameter: 5.2,
            length: 13.2,
            encloses_upper_stage: false,
            recovered: true,
            finish: Finish::Paint,
        }),
        ascent_drag: DragCurve {
            points: vec![
                [0.0, 0.30],
                [0.6, 0.29],
                [0.8, 0.33],
                [0.95, 0.45],
                [1.05, 0.55],
                [1.2, 0.56],
                [1.5, 0.50],
                [2.0, 0.42],
                [3.0, 0.34],
                [4.0, 0.29],
                [6.0, 0.25],
                [10.0, 0.23],
            ],
        },
        // Engines-first, from DLR's RFZ model of a Falcon 9-like first stage (EUCASS2023-018 at
        // Mach 5.4, AFMC2024-35 through the transonic range).
        booster_descent_drag: Some(DragCurve {
            points: vec![
                [0.0, 1.0],
                [0.75, 1.014],
                [0.85, 1.063],
                [0.95, 1.178],
                [1.05, 1.502],
                [1.15, 1.616],
                [1.25, 1.664],
                [1.35, 1.699],
                [1.45, 1.725],
                [5.4, 1.645],
                [10.0, 1.6],
            ],
        }),
        booster_lift_to_drag: 0.2,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            pitch_kick_time: 11.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: None,
            booster_guidance_after: None,
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            max_accel_g: 5.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            // SXM-11's 47 s SES-2 from its parking orbit to its catalogued transfer orbit: the
            // stage throttles back to 5 g for the last 30 s of it (at 6 g it takes 42 s).
            upper_max_accel_g: 5.0,
            meco_altitude_km: 63.0,
            // SpaceX timelines: MECO, separation 3 s later, second-stage ignition 7 s after that.
            separation_delay: 3.0,
            ignition_delay: 7.0,
            // Falcon user's guide: jettison once free-molecular heating is below 1,135 W/m².
            fairing_heating_limit: 1_135.0,
            fairing_after_ignition: None,
            separation_dv: 1.5,
            hot_staging_engines: 0,
            // Merlin ignition at T−3 s, liftoff at T−0 (SpaceX countdowns).
            hold_down: 3.0,
        },
    }
}

/// Falcon 9 flying Dragon: the capsule rides uncovered on top of the second stage. Cargo flights
/// fly Falcon 9's usual profile: CRS-34 and CRS-35 cut off at T+2:15-2:17 and T+8:30, as it gives.
pub fn falcon9_dragon() -> VehicleSpec {
    let mut v = falcon9();
    v.id = "falcon9-dragon".into();
    v.name = "Falcon 9 (Dragon)".into();
    v.description = "Block 5 with Dragon on top, no fairing".into();
    v.fairing = None;
    v
}

/// Falcon 9 flying crew, held to gentler loads: Crew-12 and Crew-13 cut off at T+2:24 and T+8:47
/// with a lighter Dragon to a lower orbit than the cargo flights.
pub fn falcon9_crew() -> VehicleSpec {
    let mut v = falcon9_dragon();
    v.id = "falcon9-crew".into();
    v.name = "Falcon 9 (Crew Dragon)".into();
    v.description = "Block 5 with crew aboard, held to 20.5 kPa and 4 g".into();
    let p = &mut v.flight_profile;
    // Demo-1's webcast telemetry: the engines throttle back from T+44 to T+71 to hold dynamic
    // pressure at 20.3-20.7 kPa, the first stage holds 4 g until cutoff, and the second stage
    // tops out at 3.6 g before throttling back.
    p.max_q_kpa = Some(20.5);
    p.max_accel_g = 4.0;
    p.upper_max_accel_g = 3.6;
    v
}

/// Falcon Heavy's side boosters: Falcon 9 first stages with the same tanks and a 3.4 m composite
/// nose cone in place of the interstage (Spaceflight101), built to fly back to the Cape.
fn falcon_heavy_side_booster() -> SideBoosterSpec {
    let f9 = falcon9();
    SideBoosterSpec {
        name: "Falcon Heavy side booster".into(),
        count: 2,
        // SpaceX publishes no masses. Falcon 9's stage, with the nose cone and the struts and
        // pushers that hold it to the core in place of the interstage: about a tonne more.
        dry_mass: 25_900.0,
        propellant: f9.stages[0].propellant,
        engine: merlin_1d(),
        engine_count: 9,
        diameter: 3.66,
        length: 44.6,
        thrust_curve: Vec::new(),
        cant_deg: 0.0,
        lit_before_liftoff: 0.0,
        descent_drag: f9.booster_descent_drag,
        lift_to_drag: f9.booster_lift_to_drag,
    }
}

/// Falcon Heavy as it has flown since 2022: two side boosters that fly back to the Cape and a
/// centre core thrown away, flying without its legs and grid fins.
pub fn falcon_heavy() -> VehicleSpec {
    let f9 = falcon9();
    VehicleSpec {
        id: "falcon-heavy".into(),
        name: "Falcon Heavy".into(),
        provider: "SpaceX".into(),
        description: "Three Falcon 9 first stages side by side, centre core expended".into(),
        stages: vec![
            StageSpec {
                name: "Falcon Heavy centre core".into(),
                // Thicker tank walls and the side boosters' separation system, less the legs and
                // grid fins Falcon 9 flies with (Falcon user's guide; Spaceflight Now). Its mass
                // isn't published: estimates run 25-27 t.
                dry_mass: 26_000.0,
                ..f9.stages[0].clone()
            },
            f9.stages[1].clone(),
        ],
        side_boosters: Some(falcon_heavy_side_booster()),
        // The standard fairing; the extended one hasn't flown yet.
        fairing: f9.fairing,
        // Falcon 9's coefficient on all three cores' cross-section: the side boosters' nose cones
        // stand level with the core's interstage, in its shadow.
        ascent_drag: f9.ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            // Fitted to the 2018 demo flight's webcast telemetry (github.com/shahar603/
            // Telemetry-Data), whose side boosters cut off at 1,756 m/s and 54.8 km at T+145 and
            // flew back: 4.4° gives 1,759 m/s and 55.7 km, and tracks its climb within 30 m/s and
            // a kilometre from T+100 on. Lofted, as boosters that return to the Cape need.
            pitch_kick_deg: Some(4.4),
            // The core flies on under closed-loop guidance once the side boosters are away.
            booster_guidance_after: Some(2.0),
            // "The center booster throttles down shortly after liftoff to conserve fuel, and
            // resumes full thrust after the side boosters have separated" (SpaceX). The demo
            // flight's telemetry has it falling to 40-45% from about T+15-20 s, as the Merlin's
            // floor falls with the air; the 2026 flights' cutoff at T+3:50 needs the lowest.
            core_throttle_with_strap_ons: vec![[0.0, 1.0], [17.0, 0.40]],
            // The same telemetry: the whole stack's thrust falls about a fifth from T+38 to T+72
            // through max-Q, the side boosters to about 72%.
            strap_on_throttle_schedule: vec![[0.0, 1.0], [38.0, 0.72], [72.0, 1.0]],
            // SpaceX's 2026 timelines: side boosters away 3-4 s after cutoff.
            strap_on_separation_delay: 3.5,
            // Every Falcon Heavy timeline since 2024 has the fairing go 15-18 s after SES-1, on
            // trajectories that differ by tens of seconds in when heating allows it.
            fairing_after_ignition: Some(15.0),
            ..f9.flight_profile
        },
    }
}

pub fn raptor_3() -> EngineSpec {
    EngineSpec {
        name: "Raptor 3".into(),
        propellant: Propellant::Methalox,
        // Wikipedia, citing SpaceX: a 1.3 m exit at 34.34:1 and an O/F of 3.6. The thrust through
        // that throat puts the chamber at 36 MPa.
        nozzle: Nozzle {
            expansion: 34.34,
            gamma: 1.2,
            chamber_pressure: 36.0e6,
            chamber_temperature: 3_600.0,
            chambers: 1,
        },
        // Wikipedia, citing SpaceX: 2,452 kN at sea level, 350 s in vacuum against 330 s there,
        // which scales the thrust to vacuum.
        thrust_vac: 2_600_600.0,
        thrust_sl: Some(2_452_000.0),
        isp_vac: 350.0,
        // Unpublished: taken as 40%.
        throttle_min: 0.4,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

pub fn raptor_3_vacuum() -> EngineSpec {
    EngineSpec {
        name: "Raptor 3 Vacuum".into(),
        propellant: Propellant::Methalox,
        // Raptor Vacuum's bell is about 90:1. Its chamber is taken at the sea-level engine's,
        // scaled by the smaller mass flow its thrust and Isp give.
        nozzle: Nozzle {
            expansion: 90.0,
            gamma: 1.2,
            chamber_pressure: 34.0e6,
            chamber_temperature: 3_600.0,
            chambers: 1,
        },
        // Wikipedia, citing SpaceX: 2,697 kN; 380 s is SpaceX's figure for Raptor Vacuum.
        thrust_vac: 2_697_000.0,
        thrust_sl: None,
        isp_vac: 380.0,
        throttle_min: 0.4,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// Block 3 Starship: Super Heavy and the ship, both of bare stainless steel and both built to be
/// caught by the launch tower's arms.
pub fn starship() -> VehicleSpec {
    let stainless = |look: StageLook| StageLook {
        finish: Finish::Stainless,
        ..look
    };
    VehicleSpec {
        id: "starship".into(),
        name: "Starship".into(),
        provider: "SpaceX".into(),
        description: "Block 3: 33 Raptors on Super Heavy, six on the ship; both come back".into(),
        stages: vec![
            // Wikipedia, citing SpaceX: 72.3 m, 3,650 t of propellant. SpaceX gives no Block 3 dry
            // mass; Block 2's 275 t is used.
            StageSpec {
                name: "Super Heavy".into(),
                dry_mass: 275_000.0,
                propellant: 3_650_000.0,
                engine: raptor_3(),
                engine_count: 33,
                diameter: 9.0,
                length: 72.3,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: stainless(StageLook {
                    grid_fins: Some(3),
                    legs: Some(0),
                    ..StageLook::default()
                }),
            },
            // 52.1 m and 1,600 t (Wikipedia, citing SpaceX), three sea-level Raptors that steer
            // and land it and three Raptor Vacuums that only burn to orbit. The dry mass is
            // unpublished: with the payload dispenser and what can't be drained, this much brings
            // Flight 15's cutoff to SpaceX's T+8:09.
            StageSpec {
                name: "Starship".into(),
                dry_mass: 160_000.0,
                propellant: 1_600_000.0,
                engine: raptor_3(),
                engine_count: 3,
                diameter: 9.0,
                length: 52.1,
                vacuum_engines: Some(EngineGroup {
                    engine: raptor_3_vacuum(),
                    count: 3,
                }),
                staging: None,
                jettisons: Vec::new(),
                look: stainless(StageLook {
                    nose: true,
                    flaps: true,
                    ..StageLook::default()
                }),
            },
        ],
        side_boosters: None,
        fairing: None,
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: falcon9().booster_descent_drag,
        booster_lift_to_drag: 0.2,
        // Belly first, on its planform. Hypersonic, the air presses only on the side it faces:
        // Newtonian flow over a long cylinder at the 63° an L/D of 0.5 trims to, with the
        // stagnation pressure coefficient of 1.84 behind a strong shock, gives 0.8, the flaps
        // adding some. Falling broadside below that, nothing is published; this much takes
        // Flight 15 the two minutes SpaceX's timeline gives from subsonic to the landing burn.
        upper_descent_drag: Some(DragCurve {
            points: vec![
                [0.0, 1.1],
                [0.8, 1.25],
                [1.1, 1.5],
                [1.5, 1.4],
                [3.0, 1.0],
                [25.0, 0.85],
            ],
        }),
        upper_lift_to_drag: [0.5, 0.15],
        flight_profile: FlightProfile {
            pitch_kick_time: 12.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: None,
            booster_guidance_after: None,
            // SpaceX: throttle down for max-Q at T+58. How far is unpublished; this deep is what
            // leaves Super Heavy, cut off at T+2:19, the propellant its boostback on 32 engines
            // and its landing burn take.
            throttle_schedule: vec![[0.0, 1.0], [58.0, 0.65], [85.0, 1.0]],
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            max_accel_g: 6.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            // Unpublished: with the dry mass above, what brings cutoff to T+8:09.
            upper_max_accel_g: 3.4,
            meco_altitude_km: 62.0,
            // SpaceX: MECO at T+2:19, hot staging at T+2:21, the ship's engines lighting as it
            // separates while the booster's inner five burn on.
            separation_delay: 2.0,
            ignition_delay: 0.0,
            fairing_heating_limit: 1_135.0,
            fairing_after_ignition: None,
            separation_dv: 0.0,
            hot_staging_engines: 5,
            // Raptor ignition at T−3 s.
            hold_down: 3.0,
        },
    }
}

pub fn rd180() -> EngineSpec {
    EngineSpec {
        name: "RD-180".into(),
        propellant: Propellant::Kerolox,
        // Two chambers on one turbopump, each 25.66 MPa and 36.87:1, O/F 2.72 (Pratt & Whitney / NPO
        // Energomash fact sheet).
        nozzle: Nozzle {
            expansion: 36.87,
            gamma: 1.191,
            chamber_pressure: 25.66e6,
            chamber_temperature: 3_890.0,
            chambers: 2,
        },
        // Atlas V user's guide: 3,827 kN at sea level, 4,152 kN in vacuum, 311.3 / 337.8 s.
        thrust_vac: 4_152_000.0,
        thrust_sl: Some(3_827_000.0),
        isp_vac: 337.8,
        throttle_min: 0.47,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

pub fn rl10c_1_1() -> EngineSpec {
    EngineSpec {
        name: "RL10C-1-1".into(),
        propellant: Propellant::Hydrolox,
        // 155:1, 1.57 m exit, O/F 5.5 (L3Harris). Chamber pressure isn't published; the RL10B-2's
        // 4.4 MPa reproduces the exit diameter.
        nozzle: Nozzle {
            expansion: 155.0,
            gamma: 1.243,
            chamber_pressure: 4.4e6,
            chamber_temperature: 3_400.0,
            chambers: 1,
        },
        // L3Harris: 106.0 kN (23,825 lbf), 453.8 s. It doesn't throttle.
        thrust_vac: 106_000.0,
        thrust_sl: None,
        isp_vac: 453.8,
        throttle_min: 1.0,
        throttle_max: 1.0,
        throttle_min_sl: None,
        // The RL10B-2's tube-wall nozzle ends at 77:1 (Ellis et al., AIAA 98-3363), and a shortened
        // version of its carbon-carbon extension (ULA, 2014) runs from there; its thickness isn't
        // published.
        skirt: Some(Skirt {
            from: 77.0,
            material: SkirtMaterial::CarbonCarbon,
            thickness: 2e-3,
            film: None,
        }),
    }
}

/// Northrop Grumman's GEM 63, as on Atlas V since 2020.
pub fn gem63(count: u32) -> SideBoosterSpec {
    // Catalog figures: 49,342 kg loaded, 44,087 kg of propellant and 4,811 kg at burnout, so
    // 444 kg of liner and insulation also leaves through the nozzle; counting it as propellant
    // keeps the mass history, and 276.1 s keeps the 120.6 MN·s total impulse.
    // The 73°F nominal vacuum thrust curve, read off the catalog's plot: 1,649.6 kN peak at
    // 15 s, a regressive middle, then tail-off to burnout at 108 s.
    const CURVE: [[f64; 2]; 28] = [
        [0.0, 340.0],
        [3.0, 345.0],
        [8.0, 358.0],
        [12.0, 372.0],
        [15.0, 376.0],
        [20.0, 371.0],
        [23.0, 370.0],
        [25.0, 362.0],
        [28.0, 335.0],
        [32.0, 305.0],
        [36.0, 280.0],
        [40.0, 263.0],
        [44.0, 255.0],
        [50.0, 256.0],
        [60.0, 260.0],
        [70.0, 264.0],
        [77.0, 263.0],
        [80.0, 257.0],
        [84.0, 248.0],
        [87.0, 240.0],
        [89.0, 225.0],
        [91.0, 175.0],
        [93.0, 110.0],
        [95.0, 60.0],
        [98.0, 30.0],
        [101.0, 12.0],
        [105.0, 3.0],
        [108.0, 0.0],
    ];
    SideBoosterSpec {
        name: "GEM 63".into(),
        count,
        dry_mass: 4_811.0,
        propellant: 44_531.0,
        engine: EngineSpec {
            name: "GEM 63".into(),
            propellant: Propellant::Solid,
            // Northrop Grumman publishes neither chamber pressure nor area ratio. These are what the
            // 1.49 m exit and 276 s take with an AP/HTPB/Al c* of 1,570 m/s and 96% efficiency;
            // γ is the two-phase exponent of an aluminised exhaust.
            nozzle: Nozzle {
                expansion: 13.9,
                gamma: 1.18,
                chamber_pressure: 7.6e6,
                chamber_temperature: 3_300.0,
                chambers: 1,
            },
            thrust_vac: 1_649_600.0,
            // 1.49 m nozzle exit: 178 kN less at sea level.
            thrust_sl: Some(1_472_100.0),
            isp_vac: 276.1,
            throttle_min: 1.0,
            throttle_max: 1.0,
            throttle_min_sl: None,
            skirt: None,
        },
        engine_count: 1,
        diameter: 1.6,
        length: 20.1,
        thrust_curve: CURVE.iter().map(|[t, lbf]| [t / 108.0, lbf / 376.0]).collect(),
        cant_deg: 3.0,
        // ULA lights them at T-0; the Amazon Leo timelines have liftoff at T+1.0.
        lit_before_liftoff: 1.0,
        descent_drag: None,
        lift_to_drag: 0.0,
    }
}

/// Atlas V 551: the Common Core Booster, five GEM 63s, a single-engine Centaur III and the 5-m
/// medium fairing, as flown for Amazon Leo. Figures from ULA's Atlas V user's guide and mission
/// pages unless noted.
pub fn atlas_v_551() -> VehicleSpec {
    VehicleSpec {
        id: "atlas-v-551".into(),
        name: "Atlas V 551".into(),
        provider: "United Launch Alliance".into(),
        description: "Five solid boosters, single-engine Centaur, 5-m fairing".into(),
        stages: vec![
            StageSpec {
                name: "Atlas V Common Core Booster".into(),
                // 21,351 kg of booster, plus the adapters that stay with it at separation: the
                // 500-series Centaur interstage adapter with aft stub and boattail (2,212 kg) and
                // the cylindrical interstage adapter (285 kg).
                dry_mass: 23_848.0,
                propellant: 284_089.0,
                engine: rd180(),
                engine_count: 1,
                diameter: 3.81,
                length: 32.46,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            StageSpec {
                name: "Centaur III".into(),
                // Inert mass with the RL10A-4-2 it was designed around.
                dry_mass: 2_247.0,
                propellant: 20_830.0,
                engine: rl10c_1_1(),
                engine_count: 1,
                diameter: 3.05,
                length: 12.68,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: Some(gem63(5)),
        fairing: Some(FairingSpec {
            // The medium fairing (4,003 kg) and the Centaur forward load reactor (275 kg) that
            // goes with it.
            mass: 4_278.0,
            diameter: 5.4,
            length: 23.4,
            encloses_upper_stage: true,
            recovered: false,
            finish: Finish::Paint,
        }),
        // No published curve: the same generic shape as Falcon 9's, on the 5.4 m fairing.
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        // ULA doesn't publish the 551's pitch program or RD-180 throttle profile. These are
        // solved together so Amazon Leo 7, carrying ULA's payload figure, separates its fairing
        // at T+3:05, cuts off the booster at T+4:22 and the Centaur at T+18:21, with dynamic
        // pressure on its broad peak at ULA's max-Q, T+0:53. With them the model also matches
        // the fact sheet's capacity: 18,510 kg to a 400 km circular orbit at 28.5° leaves the
        // Centaur about its 2.33-sigma reserve. Holding the core at full thrust beside the solids
        // instead overshoots both by about 1.5 t, and reaches max-Q 15 s early. The cost is
        // Mach 1, 10 s after ULA's T+34.9: starting from ULA's pitch-over at T+4.1, every kick
        // and three-step throttle tried that passes Mach 1 within 4 s of it has dynamic
        // pressure more than 4% below its peak by T+0:53.
        flight_profile: FlightProfile {
            pitch_kick_time: 6.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: Some(5.0),
            // User's guide: closed-loop steering 6 s after the first solids are jettisoned.
            booster_guidance_after: Some(6.0),
            throttle_schedule: vec![[8.0, 0.5], [40.0, 0.75], [80.0, 1.0]],
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            // Up to 4.6 g near burnout; 2.5 g while the fairing is still on.
            max_accel_g: 4.6,
            max_accel_g_with_fairing: Some(2.5),
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            // Unused: the pitch-over is given.
            meco_altitude_km: 120.0,
            // Amazon Leo 7: BECO T+4:22, separation T+4:28, Centaur ignition T+4:38.
            separation_delay: 6.0,
            ignition_delay: 10.0,
            fairing_heating_limit: 1_135.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // RD-180 ignition at T−2.7 s (ULA countdowns), liftoff once the solids lit at T−0 lift it.
            hold_down: 2.7 + gem63(5).lit_before_liftoff,
        },
    }
}

/// Blue Origin's BE-4 as on Vulcan.
pub fn be4() -> EngineSpec {
    EngineSpec {
        name: "BE-4".into(),
        propellant: Propellant::Methalox,
        // 13.4 MPa (Blue Origin, as reported); the area ratio isn't published. 14.6:1 is what puts
        // the throat that pressure and the mass flow need under the exit area above, at a methalox
        // c* of 1,860 m/s.
        nozzle: Nozzle {
            expansion: 14.6,
            gamma: 1.21,
            chamber_pressure: 13.4e6,
            chamber_temperature: 3_630.0,
            chambers: 1,
        },
        // Blue Origin and ULA: 550,000 lbf at sea level. Neither publishes Isp: the FAA's New
        // Glenn assessment models the engine at 939 kg/s for 660,000 lbf, 319 s at sea level, and
        // Blue Origin has quoted 340 s in vacuum. That mass flow empties ULA's 481.7 t load (366.5 t
        // LOX, 115.2 t LNG) about when the timelines' BECO comes, after the start-up before
        // liftoff and the residuals.
        thrust_vac: 2_607_600.0,
        thrust_sl: Some(2_446_500.0),
        isp_vac: 340.0,
        // Blue Origin's 2026 engine page: the uprated BE-4 throttles down to 220,000 lbf, which is
        // 40% of this engine's rating.
        throttle_min: 0.4,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

pub fn rl10c_1_1a() -> EngineSpec {
    EngineSpec {
        name: "RL10C-1-1A".into(),
        // L3Harris rates it as the RL10C-1-1: 23,825 lbf, 453.8 s.
        ..rl10c_1_1()
    }
}

/// Northrop Grumman's GEM 63XL, Vulcan's strap-on.
pub fn gem63xl(count: u32) -> SideBoosterSpec {
    // Catalog figures: 116,920 lb loaded, 105,497 lb of propellant and 9,966 lb at burnout. As
    // for the GEM 63, the 1,457 lb of liner and insulation that also leaves through the nozzle
    // counts as propellant (48,513 kg in all), and 276.5 s keeps the 29.57 Mlbf·s total impulse.
    // The 73°F nominal vacuum thrust curve, klbf, read off the catalog's plot: up to 454 at 13 s
    // (the 463 peak is a spike the plotted line smooths over), a long regressive section from
    // 22 s to a 305 floor at 40 s, a slow rise to 316, then burnout at 82-86 s. Read this way the
    // curve holds 29.48 Mlbf·s, 0.3% short of the catalog's total.
    const CURVE: [[f64; 2]; 40] = [
        [0.0, 390.0],
        [1.0, 403.0],
        [2.0, 413.0],
        [4.0, 414.0],
        [6.0, 421.0],
        [8.0, 431.0],
        [10.0, 442.0],
        [12.0, 452.0],
        [13.0, 454.0],
        [15.0, 451.0],
        [18.0, 447.0],
        [21.0, 445.0],
        [23.0, 439.0],
        [24.0, 430.0],
        [25.0, 416.0],
        [26.0, 400.0],
        [28.0, 382.0],
        [31.0, 358.0],
        [34.0, 336.0],
        [37.0, 315.0],
        [39.0, 306.0],
        [42.0, 305.0],
        [50.0, 311.0],
        [60.0, 316.0],
        [66.0, 316.0],
        [72.0, 313.0],
        [74.0, 306.0],
        [77.0, 299.0],
        [80.0, 286.0],
        [80.6, 282.0],
        [81.5, 249.0],
        [82.5, 206.0],
        [83.5, 163.0],
        [84.5, 104.0],
        [85.5, 57.0],
        [86.5, 32.0],
        [88.0, 15.0],
        [90.0, 7.0],
        [92.0, 4.0],
        [95.0, 2.0],
    ];
    SideBoosterSpec {
        name: "GEM 63XL".into(),
        count,
        dry_mass: 4_520.0,
        propellant: 48_513.0,
        engine: EngineSpec {
            name: "GEM 63XL".into(),
            propellant: Propellant::Solid,
            // As for the GEM 63, from the 1.53 m exit and 276.5 s.
            nozzle: Nozzle {
                expansion: 14.3,
                gamma: 1.18,
                chamber_pressure: 9.2e6,
                chamber_temperature: 3_300.0,
                chambers: 1,
            },
            // 463,249 lbf peak.
            thrust_vac: 2_060_600.0,
            // 1.53 m nozzle exit: 187 kN less at sea level.
            thrust_sl: Some(1_873_900.0),
            isp_vac: 276.5,
            throttle_min: 1.0,
            throttle_max: 1.0,
            throttle_min_sl: None,
            skirt: None,
        },
        engine_count: 1,
        diameter: 1.62,
        length: 21.98,
        thrust_curve: CURVE.iter().map(|[t, klbf]| [t / 95.0, klbf / 463.249]).collect(),
        cant_deg: 3.0,
        // ULA lights them at T-0, and the more there are the sooner the vehicle rises: liftoff
        // at T+1.1 on Cert-1 (two), T+1.0 on USSF-87 and USSF-106 (four), T+0.9 on LV-01 (six).
        lit_before_liftoff: match count {
            0..=2 => 1.1,
            3..=4 => 1.0,
            _ => 0.9,
        },
        descent_drag: None,
        lift_to_drag: 0.0,
    }
}

/// Centaur V comes in two sizes: the high-energy stage Vulcan was designed around and the
/// shorter LEO version first flown for Amazon Leo in 2026, which carries a third less propellant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CentaurV {
    HighEnergy,
    Leo,
}

/// Vulcan Centaur with `solids` GEM 63XLs, a Centaur V and the standard (15.5 m) or long (21.3 m)
/// fairing. Figures from ULA's Vulcan user's guide (2023), vehicle poster and mission pages
/// unless noted.
pub fn vulcan(solids: u32, centaur: CentaurV, long_fairing: bool) -> VehicleSpec {
    let config = format!("VC{solids}{}", if long_fairing { "L" } else { "S" });
    let (upper_name, upper_dry, upper_prop, upper_length) = match centaur {
        // 120,000 lb of propellant, 11.7 m.
        CentaurV::HighEnergy => ("Centaur V", 6_000.0, 54_431.0, 11.7),
        // About 6 ft shorter, "a third less" propellant.
        CentaurV::Leo => ("Centaur V LEO", 5_000.0, 36_287.0, 10.7),
    };
    // Beyond Gravity builds these and Atlas V's 5-m fairings, whose masses (3,524, 4,003 and
    // 4,379 kg at 20.7, 23.4 and 26.5 m) grow about 147 kg per metre; scaled the same way.
    let (fairing_mass, fairing_length) = if long_fairing { (3_610.0, 21.3) } else { (2_760.0, 15.5) };
    let solids_label = match solids {
        0 => "No solids".to_string(),
        n => format!("{n} GEM 63XL solids"),
    };
    VehicleSpec {
        id: format!("vulcan-{}", config.to_lowercase()),
        name: format!("Vulcan {config}"),
        provider: "United Launch Alliance".into(),
        description: format!(
            "{solids_label}, {upper_name}, {} fairing",
            if long_fairing { "long" } else { "standard" }
        ),
        stages: vec![
            StageSpec {
                name: "Vulcan booster".into(),
                // Unpublished, with the interstage adapter, which stays with the booster. Set by
                // Cert-1's MECO-1 time once the Centaur's burn times fix its mass at ignition
                // (see `vulcan_cert1`), and it leaves Centaur propellant at MECO-1 for the
                // GTO example in the user's guide to finish its second burn.
                dry_mass: 37_000.0,
                // "Over a million pounds"; what two BE-4s at full flow (1,565 kg/s) burn by
                // ULA's BECO times, less the throttling near burnout.
                propellant: 464_000.0,
                engine: be4(),
                engine_count: 2,
                diameter: 5.4,
                length: 33.3,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            StageSpec {
                name: upper_name.into(),
                dry_mass: upper_dry,
                propellant: upper_prop,
                engine: rl10c_1_1a(),
                engine_count: 2,
                diameter: 5.4,
                length: upper_length,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: (solids > 0).then(|| gem63xl(solids)),
        fairing: Some(FairingSpec {
            mass: fairing_mass,
            diameter: 5.4,
            length: fairing_length,
            encloses_upper_stage: false,
            recovered: false,
            finish: Finish::Paint,
        }),
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            // ULA's timelines (Cert-1, USSF-106 and LV-01), less where liftoff falls on its
            // clock: the pitch-over starts sooner the more solids there are.
            pitch_kick_time: match solids {
                0..=2 => 7.9 - 1.1,
                3..=4 => 6.0 - 1.0,
                _ => 5.3 - 0.9,
            },
            pitch_kick_duration: 8.0,
            // Fitted per configuration: two solids to Cert-1's max-Q and MECO-1, four to USSF-87
            // and USSF-106's max-Q. With two the vehicle is slow off the pad and turns over almost
            // on its own; with two or four it reaches Mach 1 2-3 s after ULA's times whatever the
            // kick. LV-01 is fitted on its later events instead: its published max-Q (T+54.7)
            // would take a 14.5° kick, which lays the booster so flat that MECO-1 comes almost
            // two minutes early. The user's guide's 25.6 t to the ISS orbit takes 5.5°, which
            // brings LV-01's MECO-1 34 s early, so the six-solid figures are the least certain.
            pitch_kick_deg: Some(match solids {
                0..=2 => 0.16,
                3..=4 => 4.0,
                _ => 3.75,
            }),
            // User's guide: closed-loop steering from at least 80,000 ft and 5 s after the solids
            // are jettisoned.
            booster_guidance_after: Some(5.0),
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            // User's guide: the BE-4s throttle near burnout to hold axial acceleration to 4.6 g.
            max_accel_g: 4.6,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            // Unused: the pitch-over is given.
            meco_altitude_km: 120.0,
            // ULA's timelines: separation 6 s after BECO, Centaur ignition 10 s after that.
            separation_delay: 6.0,
            ignition_delay: 10.0,
            fairing_heating_limit: 1_135.0,
            // ULA's timelines: 8 s after Centaur ignition on every flight.
            fairing_after_ignition: Some(8.0),
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // BE-4 start at T−5 s (ULA countdowns), liftoff once the solids lit at T−0 lift it.
            hold_down: 5.0 + gem63xl(solids).lit_before_liftoff,
        },
    }
}

/// The "V2 Mini Optimized" flown since 2025: about 225 kg lighter than the original 800 kg.
pub fn starlink_v2_mini() -> PayloadSpec {
    PayloadSpec {
        id: "starlink-v2-mini".into(),
        name: "Starlink V2 Mini".into(),
        operator: "SpaceX".into(),
        mass: 575.0,
        count: 29,
        adapter_mass: 0.0,
        size: [4.1, 2.7, 0.3],
        drag_area: 12.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: Some(ElectricPropulsion {
            name: "Argon Hall thruster".into(),
            thrust: 0.17,
            isp: 2500.0,
            propellant: 50.0,
        }),
        operational_altitude_km: Some(480.0),
        shape: PayloadShape::Satellite,
    }
}

/// Amazon Leo (formerly Project Kuiper) production satellites. Amazon doesn't publish their
/// mass: ULA gave 15,400 kg for the first 27 on Atlas V, which with Jonathan McDowell's 2,000 kg
/// dispenser leaves about 495 kg each.
pub fn amazon_leo() -> PayloadSpec {
    PayloadSpec {
        id: "amazon-leo".into(),
        name: "Amazon Leo".into(),
        operator: "Amazon".into(),
        mass: 495.0,
        count: 29,
        // The dispenser stays on the upper stage. Falcon 9 flies its own, of unpublished mass.
        adapter_mass: 2_000.0,
        size: [1.8, 0.7, 0.4],
        drag_area: 4.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        // Krypton Hall thrusters, specifications unpublished.
        propulsion: None,
        operational_altitude_km: Some(630.0),
        shape: PayloadShape::Satellite,
    }
}

/// Starlink V3, launched only on Starship. SpaceX's Flight 13 manifest gave 20 at about 34,100 kg;
/// its size and propulsion are unpublished, and the bus here fills the slot it leaves the
/// payload bay through.
pub fn starlink_v3() -> PayloadSpec {
    PayloadSpec {
        id: "starlink-v3".into(),
        name: "Starlink V3".into(),
        operator: "SpaceX".into(),
        mass: 1_705.0,
        count: 26,
        adapter_mass: 0.0,
        size: [6.5, 2.9, 0.5],
        drag_area: 25.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

pub fn slc40() -> LaunchSite {
    LaunchSite {
        id: "slc-40".into(),
        name: "SLC-40, Cape Canaveral".into(),
        lat: 28.561_857,
        lon: -80.577_366,
        alt: 0.0,
        pad: Pad {
            // The mount stands over the Titan-era concrete diverter, which SpaceX lined with
            // water-cooled steel pipes in 2017. The opening and the drop to the diverter (8–12 m)
            // are estimates.
            opening: Some(10.0),
            depth: 10.0,
            // A covered duct running east (imagery: about 18 m wide, ending 22 m out); its height
            // is an estimate.
            exits: vec![exit(90.0, 22.0, 18.0, 7.5, 1.0)],
            // No more than 379 m³ a launch (FAA's 2025 draft EA). Deck water from T−7 s, the
            // diverter's heavy flow from ignition; the rates are estimates that put about 70% of
            // that through these minutes, the rest wetting the pad beforehand.
            water: vec![
                water(WaterInto::Deck, 3_000.0, -7.0, 20.0),
                water(WaterInto::Trench, 8_000.0, -3.0, 20.0),
            ],
        },
    }
}

pub fn lc39a() -> LaunchSite {
    LaunchSite {
        id: "lc-39a".into(),
        name: "LC-39A, Kennedy Space Center".into(),
        lat: 28.608_389,
        lon: -80.604_333,
        alt: 0.0,
        pad: Pad {
            // The Shuttle-era trench, 17.7 m wide and 12.8 m deep (NASA's LC-39 fact sheet),
            // roofed over; the exhaust drops through an opening under the mount (estimated) and
            // leaves by the north portal. The south half lies under the erector's ramp.
            opening: Some(10.0),
            depth: 12.0,
            exits: vec![exit(0.0, 58.0, 17.7, 12.8, 1.0)],
            // Falcon's flows here are unpublished: taken as SLC-40's.
            water: vec![
                water(WaterInto::Deck, 3_000.0, -7.0, 20.0),
                water(WaterInto::Trench, 8_000.0, -3.0, 20.0),
            ],
        },
    }
}

pub fn slc4e() -> LaunchSite {
    LaunchSite {
        id: "slc-4e".into(),
        name: "SLC-4E, Vandenberg".into(),
        lat: 34.632_093,
        lon: -120.610_829,
        alt: 0.0,
        pad: Pad {
            // A flame bucket under the mount, pre-filled with water, into a concrete duct south
            // toward Spring Canyon (imagery: 11 m wide, covered to about 37 m). The opening, the
            // drop and the duct's height are estimates.
            opening: Some(10.0),
            depth: 10.0,
            exits: vec![exit(182.0, 37.0, 11.0, 7.0, 1.0)],
            // 416–435 m³ a launch, a third to a half of it vaporised (Central Coast Water Board,
            // 2026), from towers spraying into the exhaust and the bucket; the rates are estimates
            // that put about 70% of it through these minutes, as at SLC-40.
            water: vec![
                water(WaterInto::Deck, 3_500.0, -7.0, 20.0),
                water(WaterInto::Trench, 9_000.0, -3.0, 20.0),
            ],
        },
    }
}

pub fn slc41() -> LaunchSite {
    LaunchSite {
        id: "slc-41".into(),
        name: "SLC-41, Cape Canaveral".into(),
        lat: 28.583_468,
        lon: -80.582_876,
        alt: 0.0,
        pad: Pad {
            // The launch platform's opening (about 10 m on Vulcan's, 8 m on Atlas's, both
            // estimated) over a flame bucket in the Titan-era duct, which runs east to a portal
            // about 38 m out and 16 m wide (imagery); its height and the drop are estimates.
            opening: Some(10.0),
            depth: 12.5,
            exits: vec![exit(92.0, 38.0, 16.0, 7.5, 1.0)],
            // The acoustic suppression system injects water into the plume over the pad, more
            // into the duct, from just before ignition. ULA's same-design SLC-3E uses 651 m³ for
            // Atlas V and 680 m³ for Vulcan; the rates and times are estimates.
            water: vec![
                water(WaterInto::Deck, 8_000.0, -8.0, 25.0),
                water(WaterInto::Trench, 4_000.0, -8.0, 25.0),
            ],
        },
    }
}

pub fn lc36() -> LaunchSite {
    LaunchSite {
        id: "lc-36".into(),
        name: "LC-36, Cape Canaveral".into(),
        lat: 28.470_6,
        lon: -80.538_1,
        alt: 0.0,
        pad: Pad {
            // A one-sided trench sending the plume and the water north-east (FAA's 2026 draft
            // EA); its opening, depth and portal are estimated from imagery.
            opening: Some(14.0),
            depth: 15.0,
            exits: vec![exit(40.0, 32.0, 25.0, 11.0, 1.0)],
            // Up to 3,785 m³ a launch, about 90% of it to steam (Florida DEP permit FLAB07454), on
            // from T−30 s (NASA's ESCAPADE timeline), from nozzles at the base of the mount aimed
            // at the engines and plume. About 52 m³/s at the peak, from an unverified source.
            water: vec![
                water(WaterInto::Deck, 30_000.0, -30.0, 20.0),
                water(WaterInto::Trench, 22_000.0, -30.0, 20.0),
            ],
        },
    }
}

/// Ariane 6's pad at Europe's Spaceport, Kourou.
pub fn ela4() -> LaunchSite {
    LaunchSite {
        id: "ela-4".into(),
        name: "ELA-4, Kourou".into(),
        lat: 5.262_58,
        lon: -52.790_74,
        alt: 0.0,
        pad: Pad {
            // A wedge deflector 21 m under Vulcain's exit splits the jet into two ducts, each
            // 16 m wide and 20 m high at its portal 90 m out, east and west (CNES's ELA-4 permit
            // application). The launch table's opening is about 11 m.
            opening: Some(11.0),
            depth: 21.0,
            exits: vec![exit(70.0, 90.0, 16.0, 20.0, 0.5), exit(250.0, 90.0, 16.0, 20.0, 0.5)],
            // CNES and ESA: 16 m³/s into the ducts from T−8 s, and a 30 m³/s carpet over the table
            // from liftoff, about 625 m³ in 20 s; the mast and deflector spray from T−30 s at an
            // estimated 2 m³/s.
            water: vec![
                water(WaterInto::Trench, 16_000.0, -8.0, 12.0),
                water(WaterInto::Deck, 30_000.0, 0.0, 20.0),
                water(WaterInto::Trench, 2_000.0, -30.0, 20.0),
            ],
        },
    }
}

/// H3's pad at Tanegashima's Yoshinobu complex (McDowell's launch-site list).
pub fn tnsc_lp2() -> LaunchSite {
    LaunchSite {
        id: "tnsc-lp2".into(),
        name: "LP-2, Tanegashima".into(),
        lat: 30.4009,
        lon: 130.9754,
        alt: 0.0,
        pad: Pad {
            // ML5's single opening for every jet (an estimated 13.5 m) over a one-sided deflector
            // turning the exhaust into a tunnel south-east to a portal about 32 m out, then an
            // open trench to the sea (GSI terrain); the drop and the portal are estimates.
            opening: Some(13.5),
            depth: 19.0,
            exits: vec![exit(135.0, 32.0, 17.0, 13.0, 1.0)],
            // JAXA: the water curtain from X−35 s and the deflector's cooling, rated 3.3 m³/s,
            // from X−33 s; the tunnel's injection and the curtain's rate are estimates. None on
            // the launcher.
            water: vec![
                water(WaterInto::Trench, 3_300.0, -33.0, 15.0),
                water(WaterInto::Trench, 2_500.0, -33.0, 15.0),
                water(WaterInto::Deck, 600.0, -35.0, 15.0),
            ],
        },
    }
}

pub fn starbase_olp2() -> LaunchSite {
    LaunchSite {
        id: "starbase-olp-2".into(),
        name: "OLP-2, Starbase".into(),
        // Launch Library 2.
        lat: 25.996_77,
        lon: -97.157_99,
        alt: 0.0,
        pad: Pad {
            // Pad 2 sits low over a flame trench instead of the first pad's open-sided mount: a
            // water-cooled steel diverter under the engines turns the exhaust both ways along it.
            // SpaceX publishes none of its dimensions; these are estimates from imagery.
            opening: Some(12.0),
            depth: 14.0,
            exits: vec![exit(45.0, 40.0, 20.0, 12.0, 0.5), exit(225.0, 40.0, 20.0, 12.0, 0.5)],
            // Unpublished: the mount's deluge ring and the diverter's cooling, scaled from the
            // Falcon pads' for nine times the thrust, from ignition until the vehicle is clear.
            water: vec![
                water(WaterInto::Deck, 25_000.0, -5.0, 15.0),
                water(WaterInto::Trench, 30_000.0, -5.0, 15.0),
            ],
        },
    }
}

pub fn lc1b() -> LaunchSite {
    LaunchSite {
        id: "lc-1b".into(),
        name: "LC-1B, Māhia".into(),
        // McDowell's catalog. The pad stands about 100 m up on the peninsula's southern tip; the
        // sites here are all taken at sea level.
        lat: -39.2604,
        lon: 177.8652,
        alt: 0.0,
        pad: Pad {
            // Electron stands on its strongback's mount over a small flame duct that vents out to
            // the side of the pad, towards the sea; its dimensions are estimates from imagery.
            opening: Some(2.5),
            depth: 4.0,
            exits: vec![exit(135.0, 8.0, 3.0, 2.5, 1.0)],
            // Rocket Lab: the deluge comes on 45 s before launch, "hundreds of gallons" onto the
            // pad, and floods it at ignition. The rates are estimates, the flood scaled from the
            // Falcon pads' by thrust.
            water: vec![
                water(WaterInto::Deck, 40.0, -45.0, 10.0),
                water(WaterInto::Trench, 200.0, -2.0, 10.0),
            ],
        },
    }
}

fn exit(azimuth_deg: f64, distance: f64, width: f64, height: f64, share: f64) -> TrenchExit {
    TrenchExit {
        azimuth_deg,
        distance,
        width,
        height,
        share,
    }
}

fn water(into: WaterInto, rate: f64, start: f64, end: f64) -> Water {
    Water { into, rate, start, end }
}

pub fn sites() -> Vec<LaunchSite> {
    vec![
        slc40(),
        lc39a(),
        slc41(),
        lc36(),
        slc4e(),
        ela4(),
        tnsc_lp2(),
        lc1b(),
        starbase_olp2(),
    ]
}

/// Vulcan as flown: VC2S on its certification flights, VC4S for the Space Force and VC6L with the
/// LEO Centaur for Amazon Leo.
pub fn vulcan_vc2s() -> VehicleSpec {
    vulcan(2, CentaurV::HighEnergy, false)
}

pub fn vulcan_vc4s() -> VehicleSpec {
    vulcan(4, CentaurV::HighEnergy, false)
}

pub fn vulcan_vc6l() -> VehicleSpec {
    vulcan(6, CentaurV::Leo, true)
}

/// BE-3U at NG-2's rating, 175,000 lbf in vacuum, or from NG-3 on 200,000 lbf (Blue Origin). Blue
/// Origin publishes no Isp; the FAA's New Glenn models pair a 225,000 lbf rating with 220 kg/s,
/// which is 464 s.
pub fn be3u(block: NewGlenn) -> EngineSpec {
    EngineSpec {
        name: "BE-3U".into(),
        propellant: Propellant::Hydrolox,
        // Blue Origin publishes no chamber pressure, area ratio or exit size. 7 MPa at the uprated
        // thrust and 100:1 give a 2.9 m exit, which two nozzles under New Glenn's 7 m upper stage
        // show; the earlier rating is the same nozzle at proportionally less pressure.
        nozzle: Nozzle {
            expansion: 100.0,
            gamma: 1.24,
            chamber_pressure: match block {
                NewGlenn::Initial => 6.1e6,
                NewGlenn::Uprated => 7.0e6,
            },
            chamber_temperature: 3_400.0,
            chambers: 1,
        },
        thrust_vac: match block {
            NewGlenn::Initial => 778_400.0,
            NewGlenn::Uprated => 889_600.0,
        },
        thrust_sl: None,
        isp_vac: 464.0,
        // User's guide: 88-100%.
        throttle_min: 0.88,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// The BE-4 as uprated for New Glenn from NG-3 on: 640,000 lbf at sea level (Blue Origin), taken
/// at the 550,000 lbf engine's Isp, and down to 220,000 lbf.
pub fn be4_uprated() -> EngineSpec {
    EngineSpec {
        thrust_vac: 3_034_300.0,
        thrust_sl: Some(2_846_900.0),
        // The chamber pressure in proportion to the thrust; 17:1 under the exit area above.
        nozzle: Nozzle {
            expansion: 17.0,
            gamma: 1.21,
            chamber_pressure: 15.6e6,
            chamber_temperature: 3_630.0,
            chambers: 1,
        },
        throttle_min: 0.344,
        ..be4()
    }
}

/// New Glenn's engine ratings: NG-1 and NG-2 flew 550,000 lbf BE-4s and 175,000 lbf BE-3Us, and
/// from NG-3 on they run at 640,000 and 200,000.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewGlenn {
    Initial,
    Uprated,
}

/// New Glenn: seven BE-4s on the booster and two BE-3Us above. Dimensions from Blue Origin's
/// graphics and the payload user's guide; masses from NG-2 (see the stages).
pub fn new_glenn(block: NewGlenn) -> VehicleSpec {
    let (id, name, description, be4) = match block {
        NewGlenn::Initial => (
            "new-glenn-2025",
            "New Glenn (2025)",
            "As flown on NG-1 and NG-2, with 550,000 lbf BE-4s",
            be4(),
        ),
        NewGlenn::Uprated => (
            "new-glenn",
            "New Glenn",
            "Seven BE-4s on a reusable first stage, two BE-3Us above",
            be4_uprated(),
        ),
    };
    VehicleSpec {
        id: id.into(),
        name: name.into(),
        provider: "Blue Origin".into(),
        description: description.into(),
        stages: vec![
            // Blue Origin publishes no stage masses. Seven BE-4s burn 1,013 t (1,178 t uprated) in
            // the 185 s to MECO, and the booster keeps its landing propellant on top of that. What
            // it carries out of MECO, 175 t on NG-2 and 215 t on NG-3, is what leaves GS2 the
            // energy its first burn's length calls for; the three-engine entry burns, 30 s and
            // 31 s, take about that much booster to stretch so long.
            StageSpec {
                name: "GS1".into(),
                dry_mass: 70_000.0,
                propellant: match block {
                    NewGlenn::Initial => 1_118_000.0,
                    NewGlenn::Uprated => 1_323_000.0,
                },
                engine: be4,
                engine_count: 7,
                diameter: 7.0,
                length: 57.4,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            // At the BE-3Us' mass flow the burn times fix the stage: SES-2's length to its goal
            // (NG-2's 104 s to C3 -0.20 km²/s², NG-3's planned 68 s turning 13° of plane) sets
            // what GS2 carries into it, and the burn from SES-1 to SECO-1 what it burns before.
            StageSpec {
                name: "GS2".into(),
                dry_mass: 30_000.0,
                propellant: match block {
                    NewGlenn::Initial => 237_000.0,
                    NewGlenn::Uprated => 274_000.0,
                },
                engine: be3u(block),
                engine_count: 2,
                diameter: 7.0,
                // What shows between the booster and the fairing of the 98 m stack.
                length: 18.7,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: None,
        fairing: Some(FairingSpec {
            mass: 4_800.0,
            diameter: 7.0,
            length: 21.9,
            encloses_upper_stage: false,
            recovered: false,
            finish: Finish::Paint,
        }),
        ascent_drag: falcon9().ascent_drag,
        // Nothing is published for New Glenn's booster. NG-3's falls more slowly after its entry
        // burn than flown; 25% less drag would fit it but light NG-2's landing burn 22 s early.
        booster_descent_drag: falcon9().booster_descent_drag,
        booster_lift_to_drag: 0.2,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            pitch_kick_time: 12.0,
            pitch_kick_duration: 8.0,
            // Solved for the MECO altitude. Blue Origin calls max-Q at T+1:35 on NG-2 and T+1:36 on
            // NG-3; in each day's air the model passes it at T+1:27 and T+1:23, and a throttle
            // bucket only moves it to the throttle-down.
            pitch_kick_deg: None,
            booster_guidance_after: None,
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            // User's guide: payload axial loads held under 6 g by throttling.
            max_accel_g: 6.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            // Brings SECO-1, the fairing (on the heating limit) and the booster's entry burn to
            // NG-2's T+12:53, T+3:50 and T+6:48, and NG-3's T+13:01, T+3:42 and T+7:06.
            meco_altitude_km: match block {
                NewGlenn::Initial => 75.0,
                NewGlenn::Uprated => 79.5,
            },
            // NG-2 timeline: separation 4 s after MECO, GS2 ignition 8 s after that.
            separation_delay: 4.0,
            ignition_delay: 8.0,
            // User's guide: 3-sigma free-molecular heating on the payload under 1,009 W/m².
            fairing_heating_limit: 1_009.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // BE-4 ignition at T−5.6 s, liftoff at T−0 (NASA's ESCAPADE timeline).
            hold_down: 5.6,
        },
    }
}

pub fn vulcain_2_1() -> EngineSpec {
    EngineSpec {
        name: "Vulcain 2.1".into(),
        propellant: Propellant::Hydrolox,
        // 11.88 MPa, O/F 6.03, 2.1 m exit, 326 kg/s (ArianeGroup); those make the area ratio 56.
        nozzle: Nozzle {
            expansion: 56.0,
            gamma: 1.227,
            chamber_pressure: 11.88e6,
            chamber_temperature: 3_500.0,
            chambers: 1,
        },
        // ESA: 1,371 kN, burning 154 t of LOX and LH2 in 468 s (329 kg/s), which is 424.8 s.
        // Sea-level thrust isn't published. Vulcain 2's nozzle loses 399 kN at sea level (960
        // against 1,359 kN); with four P120Cs at ESA's 3,500 kN that makes the launch kits'
        // 15,000 kN at liftoff.
        thrust_vac: 1_371_000.0,
        thrust_sl: Some(972_000.0),
        isp_vac: 424.8,
        throttle_min: 1.0,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

pub fn vinci() -> EngineSpec {
    EngineSpec {
        name: "Vinci".into(),
        propellant: Propellant::Hydrolox,
        // 6.0 MPa, O/F 6.1, 1.84 m exit (ArianeGroup), which is 175:1.
        nozzle: Nozzle {
            expansion: 175.0,
            gamma: 1.229,
            chamber_pressure: 6.0e6,
            chamber_temperature: 3_500.0,
            chambers: 1,
        },
        // The launch kits: 180 kN.
        thrust_vac: 180_000.0,
        thrust_sl: None,
        isp_vac: 457.2,
        throttle_min: 1.0,
        throttle_max: 1.0,
        throttle_min_sl: None,
        // The extension runs from 22.5:1 (Coperet, IAC-17-C4.1.7): an oxidation-protected
        // carbon-carbon forward cone, the hotter, then a C/C-SiC aft cone much like it in emissivity
        // and heat capacity. Its thickness isn't published.
        skirt: Some(Skirt {
            from: 22.5,
            material: SkirtMaterial::CarbonCarbon,
            thickness: 2e-3,
            film: None,
        }),
    }
}

/// Europropulsion's P120C, Ariane 6's strap-on and Vega C's first stage.
pub fn p120c(count: u32) -> SideBoosterSpec {
    // The high-performance grain's vacuum thrust, kN, read off the curve in EUCASS2023-096
    // (fig. 6, on its 0-5,000 kN and 0-160 s grid): 4,714 kN at 5 s, a trough at 40-45 s, a
    // progressive rise to 93 s, then a tail-off that runs past 140 s. It holds 389 MN·s, which
    // with Vega C's 141,634 kg of propellant is 280 s, the published Isp.
    // The half-second ignition transient comes before liftoff.
    const CURVE: [[f64; 2]; 56] = [
        [0.0, 3_900.0],
        [1.0, 4_108.0],
        [2.0, 4_310.0],
        [3.0, 4_450.0],
        [4.0, 4_596.0],
        [5.0, 4_714.0],
        [6.0, 4_690.0],
        [8.0, 4_673.0],
        [10.0, 4_697.0],
        [12.0, 4_646.0],
        [14.0, 4_535.0],
        [16.0, 4_367.0],
        [18.0, 4_165.0],
        [20.0, 3_939.0],
        [22.0, 3_704.0],
        [25.0, 3_397.0],
        [28.0, 3_168.0],
        [31.0, 2_998.0],
        [34.0, 2_906.0],
        [37.0, 2_852.0],
        [40.0, 2_811.0],
        [45.0, 2_795.0],
        [50.0, 2_865.0],
        [55.0, 2_960.0],
        [60.0, 3_061.0],
        [65.0, 3_155.0],
        [70.0, 3_234.0],
        [75.0, 3_300.0],
        [80.0, 3_350.0],
        [85.0, 3_391.0],
        [90.0, 3_424.0],
        [93.0, 3_453.0],
        [95.0, 3_434.0],
        [96.0, 3_389.0],
        [97.0, 3_316.0],
        [98.0, 3_229.0],
        [100.0, 3_045.0],
        [102.0, 2_928.0],
        [104.0, 2_869.0],
        [106.0, 2_842.0],
        [108.0, 2_828.0],
        [109.0, 2_818.0],
        [110.0, 2_744.0],
        [111.0, 2_428.0],
        [112.0, 2_042.0],
        [113.0, 1_732.0],
        [114.0, 1_438.0],
        [116.0, 1_118.0],
        [118.0, 872.0],
        [120.0, 677.0],
        [123.0, 451.0],
        [126.0, 286.0],
        [130.0, 152.0],
        [135.0, 77.0],
        [140.0, 40.0],
        [143.6, 27.0],
    ];
    SideBoosterSpec {
        name: "P120C".into(),
        count,
        // EUCASS2023-096: 153 t in all.
        dry_mass: 153_000.0 - 141_634.0,
        propellant: 141_634.0,
        engine: EngineSpec {
            name: "P120C".into(),
            propellant: Propellant::Solid,
            // Avio publishes neither; as for the GEM 63, from the 4.9 m² exit and 280 s.
            nozzle: Nozzle {
                expansion: 17.4,
                gamma: 1.18,
                chamber_pressure: 9.5e6,
                chamber_temperature: 3_300.0,
                chambers: 1,
            },
            thrust_vac: 4_714_000.0,
            // ESA's 3,500 kN at liftoff, where the curve starts near 4,000 kN in vacuum: a nozzle
            // exit of about 4.9 m².
            thrust_sl: Some(4_214_000.0),
            isp_vac: 280.1,
            throttle_min: 1.0,
            throttle_max: 1.0,
            throttle_min_sl: None,
            skirt: None,
        },
        engine_count: 1,
        diameter: 3.4,
        // With its nose cone, as Arianespace's launch kits give it.
        length: 22.0,
        thrust_curve: CURVE.iter().map(|[t, kn]| [t / 143.6, kn / 4_714.0]).collect(),
        cant_deg: 0.0,
        lit_before_liftoff: 0.0,
        descent_drag: None,
        lift_to_drag: 0.0,
    }
}

/// Ariane 64: four P120Cs, the Vulcain 2.1 core (LLPM), the Vinci upper stage (ULPM) and the
/// 20 m fairing. Figures from ESA, Arianespace's launch kits and Ariane 6 user's manual (issue 2)
/// unless noted.
pub fn ariane64() -> VehicleSpec {
    VehicleSpec {
        id: "ariane-64".into(),
        name: "Ariane 64".into(),
        provider: "Arianespace".into(),
        description: "4 P120C solids, Vinci upper stage, long fairing".into(),
        stages: vec![
            StageSpec {
                name: "Ariane 6 core stage".into(),
                // ESA: 23 t without propellant.
                dry_mass: 23_000.0,
                // The Vulcain lights 7 s before liftoff: ESA's 154 t less what it burns by then.
                propellant: 151_700.0,
                engine: vulcain_2_1(),
                engine_count: 1,
                diameter: 5.4,
                length: 32.0,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            StageSpec {
                name: "Ariane 6 upper stage".into(),
                // McDowell's catalog: 6 t in orbit. ESA: 30 t of propellant.
                dry_mass: 6_000.0,
                propellant: 30_000.0,
                engine: vinci(),
                engine_count: 1,
                diameter: 5.4,
                length: 9.0,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: Some(p120c(4)),
        // Beyond Gravity builds it as well as Atlas V's and Vulcan's; scaled as Vulcan's are.
        fairing: Some(FairingSpec {
            mass: 3_420.0,
            diameter: 5.4,
            length: 20.0,
            encloses_upper_stage: false,
            recovered: false,
            finish: Finish::Paint,
        }),
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            pitch_kick_time: 7.0,
            pitch_kick_duration: 8.0,
            // Fits the launch kits' fairing separations (T+3:11 and 3:14), which come when
            // heating falls to the manual's 1,135 W/m² and so date the climb.
            pitch_kick_deg: Some(22.0),
            booster_guidance_after: Some(5.0),
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            max_accel_g: 6.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            // Unused: the pitch-over is given.
            meco_altitude_km: 120.0,
            // User's manual: separation 6 s after the core stage's cutoff. The launch kits have
            // Vinci lighting 8-9 s after that.
            separation_delay: 6.0,
            ignition_delay: 8.5,
            fairing_heating_limit: 1_135.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // Vulcain 2.1 ignition 7 s before the boosters light and lift it (CNES).
            hold_down: 7.0,
        },
    }
}

/// JAXA and MHI's LE-9 (Type 1A), H3's first-stage engine.
pub fn le9() -> EngineSpec {
    EngineSpec {
        name: "LE-9".into(),
        propellant: Propellant::Hydrolox,
        // 10.0 MPa, O/F 5.9 (IHI Engineering Review 57(3), 2017); 37:1 (MHI).
        nozzle: Nozzle {
            expansion: 37.0,
            gamma: 1.213,
            chamber_pressure: 10.0e6,
            chamber_temperature: 3_500.0,
            chambers: 1,
        },
        // 150 tf and 422 s in vacuum (JAXA's H3 pages).
        thrust_vac: 1_471_000.0,
        isp_vac: 422.0,
        // Unpublished. An ideal nozzle at its 10.0 MPa chamber pressure and 37:1 area ratio has a
        // 1.9 m exit, which loses 294 kN to the air at sea level.
        thrust_sl: Some(1_177_000.0),
        // Throttles to about 66% near burnout on H3-2x flights; HTV-X1's flew it at full thrust.
        throttle_min: 0.63,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// LE-5B-3, H3's second-stage engine (JAXA's H3 pages and the F10 press kit).
pub fn le5b3() -> EngineSpec {
    EngineSpec {
        name: "LE-5B-3".into(),
        propellant: Propellant::Hydrolox,
        // 3.61 MPa, 110:1, O/F 5.0 (Terakado et al., EUCASS 2019).
        nozzle: Nozzle {
            expansion: 110.0,
            gamma: 1.255,
            chamber_pressure: 3.61e6,
            chamber_temperature: 3_300.0,
            chambers: 1,
        },
        thrust_vac: 137_000.0,
        isp_vac: 448.0,
        thrust_sl: None,
        throttle_min: 1.0,
        throttle_max: 1.0,
        throttle_min_sl: None,
        // Below its dump-cooled tubes the turbine's hydrogen is laid along an uncooled skirt (MHI
        // Technical Review 35-5, 1998), but neither where that skirt begins nor what it's made of is
        // published.
        skirt: None,
    }
}

/// IHI's SRB-3, H3's strap-on (JAXA's H3 pages and launch plans).
pub fn srb3(count: u32) -> SideBoosterSpec {
    // JAXA gives a 2,300 kN maximum, a burn of about 110 s and separation at T+116 s, and no
    // curve. This regressive shape is an assumption that holds those with the total impulse of
    // the 67.2 t of propellant at 283.6 s, kN against s.
    const CURVE: [[f64; 2]; 10] = [
        [0.0, 2_050.0],
        [1.5, 2_300.0],
        [15.0, 2_180.0],
        [40.0, 1_880.0],
        [70.0, 1_580.0],
        [95.0, 1_330.0],
        [102.0, 1_100.0],
        [106.0, 700.0],
        [110.0, 180.0],
        [116.0, 0.0],
    ];
    SideBoosterSpec {
        name: "SRB-3".into(),
        count,
        // 76.1 t loaded.
        dry_mass: 8_900.0,
        propellant: 67_200.0,
        engine: EngineSpec {
            name: "SRB-3".into(),
            propellant: Propellant::Solid,
            // JAXA publishes neither. The SRB-A3's reported 11.1 MPa puts a throat under the 1.25 m²
            // exit at 10.7:1 (c* 1,570 m/s).
            nozzle: Nozzle {
                expansion: 10.7,
                gamma: 1.18,
                chamber_pressure: 11.1e6,
                chamber_temperature: 3_300.0,
                chambers: 1,
            },
            thrust_vac: 2_300_000.0,
            // JAXA's 2020 firing of a flight-spec qualification motor at Tanegashima peaked at
            // 2,173 kN: against the 2,300 kN maximum in vacuum, a 1.25 m² nozzle exit.
            thrust_sl: Some(2_173_000.0),
            isp_vac: 283.6,
            throttle_min: 1.0,
            throttle_max: 1.0,
            throttle_min_sl: None,
            skirt: None,
        },
        engine_count: 1,
        diameter: 2.5,
        length: 15.0,
        thrust_curve: CURVE.iter().map(|[t, kn]| [t / 116.0, kn / 2_300.0]).collect(),
        cant_deg: 0.0,
        lit_before_liftoff: 0.0,
        descent_drag: None,
        lift_to_drag: 0.0,
    }
}

/// H3's fairings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum H3Fairing {
    /// 10.4 m long, for medium satellites.
    Short,
    /// 16.6 m long and 5.4 m across, first flown with HTV-X1.
    Wide,
}

/// H3 with two LE-9s, `solids` SRB-3s and a fairing, each configuration as on its reference
/// flight: H3-22S as on F3 (ALOS-4), H3-24W as on F7 (HTV-X1). Figures from JAXA's launch plans,
/// press kits and H3 pages unless noted.
pub fn h3(solids: u32, fairing: H3Fairing) -> VehicleSpec {
    let suffix = match fairing {
        H3Fairing::Short => "S",
        H3Fairing::Wide => "W",
    };
    let config = format!("H3-2{solids}{suffix}");
    let lighter = solids <= 2;
    VehicleSpec {
        id: config.to_lowercase(),
        name: config,
        provider: "JAXA / Mitsubishi Heavy Industries".into(),
        description: format!(
            "Two LE-9s, {} SRB-3 solids, {} fairing",
            match solids {
                2 => "two".to_string(),
                4 => "four".to_string(),
                n => n.to_string(),
            },
            match fairing {
                H3Fairing::Short => "short",
                H3Fairing::Wide => "wide",
            }
        ),
        stages: vec![
            StageSpec {
                name: "H3 first stage".into(),
                // About 240 t loaded, and the engines burn 4.5 t in the 6.3 s before liftoff. F7
                // ran them at full thrust throughout, 208 t by MECO at T+4:53; the 28.7 t left
                // aboard (241.5 t loaded) brings MECO to the plan's 5.7 km/s. The same load,
                // throttled for its last 20 s as F3 flew it, burns out at T+5:00, F3's MECO.
                dry_mass: 28_700.0,
                propellant: 208_300.0,
                engine: le9(),
                engine_count: 2,
                diameter: 5.2,
                length: 37.0,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
            StageSpec {
                name: "H3 second stage".into(),
                // About 28 t with the most it holds, 24.6 t. The plans give the burn time each
                // flight is loaded for at the LE-5B-3's 31.2 kg/s: 694 s on F3, 686 s (21.4 t)
                // on F7. Only that lighter load fits F7's plan: with 24.6 t aboard, adding the
                // energy between its SELI1 and SECO1 states in 513 s would take steering with no
                // loss at all.
                dry_mass: 3_400.0,
                propellant: if lighter { 21_650.0 } else { 21_400.0 },
                engine: le5b3(),
                engine_count: 1,
                diameter: 5.2,
                length: 12.0,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: StageLook::default(),
            },
        ],
        side_boosters: (solids > 0).then(|| srb3(solids)),
        fairing: Some(match fairing {
            H3Fairing::Short => FairingSpec {
                mass: 1_800.0,
                diameter: 5.2,
                length: 10.4,
                encloses_upper_stage: false,
                recovered: false,
                finish: Finish::Paint,
            },
            H3Fairing::Wide => FairingSpec {
                mass: 2_400.0,
                diameter: 5.4,
                length: 16.6,
                encloses_upper_stage: false,
                // The halves float and are picked up at sea, without parafoils.
                recovered: false,
                finish: Finish::Paint,
            },
        }),
        // No published curve: the same generic shape as Falcon 9's.
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            pitch_kick_time: 8.0,
            pitch_kick_duration: 8.0,
            // Fitted to each reference flight's plan. F7's puts the vehicle at 127 km at fairing
            // separation, 216 km at MECO and 228 km at second-stage ignition; 14.6° flies
            // through all three within 2 km. F3's has 120 km at T+3:30 and 278 km at MECO; 9°
            // gives 122 and 274.
            pitch_kick_deg: Some(if lighter { 9.0 } else { 14.6 }),
            booster_guidance_after: Some(4.0),
            // "About 66% for about the last 20 s" of the first-stage burn on H3-22, to ease the
            // load on the satellite as the stage empties; F7's heavier payload flew without it.
            throttle_schedule: if lighter { vec![[280.0, 0.66]] } else { Vec::new() },
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            max_accel_g: 6.0,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 6.0,
            meco_altitude_km: if lighter { 278.0 } else { 216.0 },
            // MECO to separation took 7 s on TF2 and F7 and 8 s on F3; ignition followed 13 s
            // later on all three.
            separation_delay: 7.0,
            ignition_delay: 13.0,
            // JAXA drops the fairing at T+2:56 and 127 km on F7 and at T+3:27 and 119 km on F3. In
            // each launch's air the free-molecular heating is down to about 90 W/m² by then, far
            // under the 1,135 W/m² most user's guides allow; that limit drops them 0.3 s early
            // and 1.3 s late.
            fairing_heating_limit: 90.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // LE-9 ignition at X−6.3 s, liftoff at X−0 (JAXA).
            hold_down: 6.3,
        },
    }
}

pub fn h3_22s() -> VehicleSpec {
    h3(2, H3Fairing::Short)
}

pub fn h3_24w() -> VehicleSpec {
    h3(4, H3Fairing::Wide)
}

/// Rocket Lab's Rutherford: kerosene and oxygen pumped by battery-driven electric motors.
pub fn rutherford() -> EngineSpec {
    EngineSpec {
        name: "Rutherford".into(),
        propellant: Propellant::Kerolox,
        // Rocket Lab publishes neither the chamber pressure nor the expansion; about 5.5 MPa is
        // the figure usually quoted. The sea-level and vacuum thrusts put the exit at 0.0375 m²
        // (22 cm across), which at that pressure is 14.8:1.
        nozzle: Nozzle {
            expansion: 14.8,
            gamma: 1.210,
            chamber_pressure: 5.5e6,
            chamber_temperature: 3_600.0,
            chambers: 1,
        },
        // Rocket Lab: 190 kN at liftoff and 224 kN at peak for the nine, 311 s.
        thrust_vac: 24_900.0,
        thrust_sl: Some(21_100.0),
        isp_vac: 311.0,
        // The pumps' motors set the flow, so the engine throttles by their speed. Rocket Lab
        // doesn't say how far; the flown second-stage burns need it down to about 45%.
        throttle_min: 0.4,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// The second stage's Rutherford, on a nozzle about 60 cm across (Rocket Lab's photographs).
pub fn rutherford_vacuum() -> EngineSpec {
    EngineSpec {
        name: "Rutherford Vacuum".into(),
        propellant: Propellant::Kerolox,
        nozzle: Nozzle {
            expansion: 115.0,
            gamma: 1.23,
            chamber_pressure: 5.5e6,
            chamber_temperature: 3_600.0,
            chambers: 1,
        },
        // Rocket Lab: 5,800 lbf (25.8 kN) and 343 s.
        thrust_vac: 25_800.0,
        thrust_sl: None,
        isp_vac: 343.0,
        throttle_min: 0.4,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// The kick stage's Curie: 120 N, pressure-fed. Rocket Lab calls its propellant only a "liquid
/// bi-propellant"; it's taken as the nitrogen tetroxide and hydrazine its successor HyperCurie
/// burns. 320 s is the usual estimate of its specific impulse, and the nozzle is an estimate.
pub fn curie() -> EngineSpec {
    EngineSpec {
        name: "Curie".into(),
        propellant: Propellant::Storable,
        nozzle: Nozzle {
            expansion: 100.0,
            gamma: 1.25,
            chamber_pressure: 1.5e6,
            chamber_temperature: 3_100.0,
            chambers: 1,
        },
        thrust_vac: 120.0,
        thrust_sl: None,
        isp_vac: 320.0,
        throttle_min: 1.0,
        throttle_max: 1.0,
        throttle_min_sl: None,
        skirt: None,
    }
}

/// Electron with its Curie kick stage, as flown from Māhia in 2025. Rocket Lab's figures don't
/// agree with its flights: at the rated thrusts the 13,000 kg it gives for liftoff would go
/// supersonic at T+44 s and burn the stages' usually quoted 9,250 kg and 2,000 kg in 126 s and
/// 261 s, where 'Fasten Your Space Belts' went supersonic at T+57 s, reached max-Q at T+69 s and
/// burned its stages for 160 s and 387 s. The thrusts and specific impulses are taken as
/// published; the loads are fitted to that flight's times, and its webcast's calls (the first
/// stage throttling back for max-Q and again before cutoff) to the acceleration limits that
/// stretch the burns.
pub fn electron() -> VehicleSpec {
    let look = StageLook {
        finish: Finish::Carbon,
        ..StageLook::default()
    };
    VehicleSpec {
        id: "electron".into(),
        name: "Electron".into(),
        provider: "Rocket Lab".into(),
        description: "Nine Rutherfords, a Rutherford Vacuum and a Curie kick stage".into(),
        stages: vec![
            StageSpec {
                name: "Electron first stage".into(),
                // McDowell's catalog: 950 kg dry. With the interstage, what the 18 m stack leaves
                // after the second stage and fairing.
                dry_mass: 950.0,
                propellant: 10_800.0,
                engine: rutherford(),
                engine_count: 9,
                diameter: 1.2,
                length: 13.1,
                vacuum_engines: None,
                staging: None,
                jettisons: Vec::new(),
                look: look.clone(),
            },
            StageSpec {
                name: "Electron second stage".into(),
                dry_mass: 250.0,
                propellant: 2_620.0,
                engine: rutherford_vacuum(),
                engine_count: 1,
                diameter: 1.2,
                length: 2.4,
                vacuum_engines: None,
                staging: None,
                // Rocket Lab's timelines drop two of the three batteries that drive the pumps 230 s
                // into the burn. Their mass isn't published: the pumps draw about 37 kW, so the
                // two spent ones held some 2.4 kWh, about 15 kg of lithium-polymer cells at
                // 160 Wh/kg, and 20 kg with their casings.
                jettisons: vec![Jettison {
                    name: "Battery hot-swap".into(),
                    mass: 20.0,
                    after_ignition: 230.0,
                }],
                look: look.clone(),
            },
            StageSpec {
                name: "Kick Stage".into(),
                // McDowell's catalog: 40 kg as left in orbit (marked uncertain). Rocket Lab loads
                // it for each mission.
                dry_mass: 40.0,
                propellant: 110.0,
                engine: curie(),
                engine_count: 1,
                diameter: 1.2,
                length: 0.4,
                vacuum_engines: None,
                // Second-stage cutoff to its release, 4 s on Rocket Lab's timelines. It lights
                // when its burns are scheduled.
                staging: Some(Staging {
                    separation_delay: 4.0,
                    ignition_delay: 2.0,
                    separation_dv: 0.5,
                }),
                jettisons: Vec::new(),
                look: look.clone(),
            },
        ],
        side_boosters: None,
        // Rocket Lab: 2.5 m long over the kick stage and payload, 44 kg.
        fairing: Some(FairingSpec {
            mass: 44.0,
            diameter: 1.2,
            length: 2.5,
            encloses_upper_stage: true,
            recovered: false,
            finish: Finish::Carbon,
        }),
        // No published curve: the same generic shape as Falcon 9's.
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        upper_descent_drag: None,
        upper_lift_to_drag: [0.0, 0.0],
        flight_profile: FlightProfile {
            pitch_kick_time: 6.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: None,
            booster_guidance_after: None,
            throttle_schedule: Vec::new(),
            core_throttle_with_strap_ons: Vec::new(),
            strap_on_throttle_schedule: Vec::new(),
            strap_on_separation_delay: 0.0,
            // MECO at T+2:38 and SECO at T+9:11, as 'Fasten Your Space Belts' flew them.
            max_accel_g: 3.25,
            max_accel_g_with_fairing: None,
            max_q_kpa: None,
            upper_max_accel_g: 1.88,
            // Rocket Lab's user's guide: stage separation at about 78 km.
            meco_altitude_km: 78.0,
            // MECO, separation 3 s later and second-stage ignition 3 s after that (2025 timelines).
            separation_delay: 3.0,
            ignition_delay: 3.0,
            // The fairing went at T+3:32 and T+3:12 on the two 2025 flights here, both near
            // 100 W/m².
            fairing_heating_limit: 100.0,
            fairing_after_ignition: None,
            separation_dv: 1.0,
            hot_staging_engines: 0,
            // Rutherford ignition at T−2 s (Rocket Lab's countdowns).
            hold_down: 2.0,
        },
    }
}

pub fn vehicles() -> Vec<VehicleSpec> {
    vec![
        falcon9(),
        falcon9_dragon(),
        falcon9_crew(),
        falcon_heavy(),
        atlas_v_551(),
        vulcan_vc2s(),
        vulcan_vc4s(),
        vulcan_vc6l(),
        new_glenn(NewGlenn::Initial),
        new_glenn(NewGlenn::Uprated),
        ariane64(),
        h3_22s(),
        h3_24w(),
        electron(),
        starship(),
    ]
}

/// Every engine the catalog's vehicles fly, once each, for building vehicles from.
pub fn engines() -> Vec<EngineSpec> {
    let mut out: Vec<EngineSpec> = Vec::new();
    let stage_engines = |s: StageSpec| std::iter::once(s.engine).chain(s.vacuum_engines.map(|g| g.engine));
    for e in vehicles().into_iter().flat_map(|v| v.stages).flat_map(stage_engines) {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// Every strap-on motor the catalog's vehicles fly, once each, at the count it first flies in.
pub fn strap_ons() -> Vec<SideBoosterSpec> {
    let mut out: Vec<SideBoosterSpec> = Vec::new();
    for b in vehicles().into_iter().filter_map(|v| v.side_boosters) {
        if !out.iter().any(|o| o.name == b.name) {
            out.push(b);
        }
    }
    out
}

pub fn payloads() -> Vec<PayloadSpec> {
    vec![
        starlink_v2_mini(),
        amazon_leo(),
        peregrine(),
        escapade(),
        bluebird_block2(),
        echostar_xxv(),
        sxm_11(),
        cygnus_xl(),
        crew_dragon(),
        cargo_dragon(),
        alos4(),
        htv_x1(),
        viasat3(),
        roman(),
        blacksky_gen3(),
        raise4(),
        starlink_v3(),
    ]
}

/// Drone-ship recovery as flown on Starlink missions: no boostback, a three-engine entry burn and
/// a single-engine landing burn.
fn falcon9_recovery(ship: &str, downrange_km: Option<f64>) -> BoosterRecovery {
    BoosterRecovery {
        target: LandingTarget::DroneShip {
            name: ship.into(),
            downrange_km,
        },
        // Entry burn ~21 s on three engines, landing burn ~23 s on one, ~2.3 t left at touchdown
        // (Bahamas EBS for the residual).
        reserve_kg: 26_000.0,
        flip_time: 13.0,
        boostback_engines: 3,
        boostback_pitch_deg: 0.0,
        boostback_throttle: 1.0,
        entry_burn: Some(EntryBurn {
            engines: 3,
            throttle: 1.0,
            start_km: 70.0,
            end_speed: 1_000.0,
        }),
        landing_engines: 1,
        // Planned for a ~23 s landing burn, as the timelines give.
        landing_throttle: 0.65,
        landing_ignition: None,
    }
}

/// A Starlink mission as SpaceX flies them since 2025: SECO-1 into a low transfer
/// orbit, SES-2 at its apogee about 45 minutes later to circularise, deployment some ten
/// minutes after that, then a deorbit burn.
struct Starlink {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    site: LaunchSite,
    launch_time: &'static str,
    satellites: u32,
    /// SECO-1 orbit (perigee, apogee) km and inclination.
    transfer: (f64, f64, f64),
    northbound: bool,
    /// Perigee SES-2 raises to, km.
    deploy_perigee_km: f64,
    /// SpaceX's SES-2 ignition, s after liftoff: where the transfer orbit's apogee is.
    ses2: f64,
    deploy_time: f64,
    /// Deorbit burn time, s after liftoff.
    deorbit_time: f64,
    ship: &'static str,
    ship_downrange_km: Option<f64>,
    /// MECO altitude when the drone ship needs a different trajectory from the usual 63 km: a
    /// higher MECO keeps the booster aloft longer and lands it farther downrange.
    meco_altitude_km: Option<f64>,
}

impl Starlink {
    fn mission(self) -> MissionSpec {
        let (perigee_km, apogee_km, inclination_deg) = self.transfer;
        let mut vehicle = falcon9();
        // SpaceX drops the fairing about 23 s after SES-1 on its own Starlink flights, some 15 km
        // lower than the 1,135 W/m² customers get: about 13 kW/m².
        vehicle.flight_profile.fairing_heating_limit = 13_000.0;
        if let Some(km) = self.meco_altitude_km {
            vehicle.flight_profile.meco_altitude_km = km;
        }
        MissionSpec {
            id: self.id.into(),
            name: self.name.into(),
            description: self.description.into(),
            vehicle,
            payload: PayloadSpec {
                count: self.satellites,
                ..starlink_v2_mini()
            },
            site: self.site,
            launch_time: self.launch_time.into(),
            orbit: TargetOrbit {
                perigee_km,
                apogee_km,
                inclination_deg,
                insertion_km: None,
                insertion_before_perigee: false,
                apogee_at: Some(self.ses2),
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: self.northbound,
            },
            recovery: Some(falcon9_recovery(self.ship, self.ship_downrange_km)),
            upper_recovery: None,
            side_recovery: Vec::new(),
            burns: vec![BurnPlan {
                name: "SES-2".into(),
                trigger: BurnTrigger::Apogee,
                goal: BurnGoal::RaisePerigee {
                    km: self.deploy_perigee_km,
                },
                throttle: 1.0,
                engines: None,
            }],
            deploy_time: Some(self.deploy_time),
            // The stack goes all at once.
            deploy_duration: 0.0,
            disposal: Some(BurnPlan {
                name: "Deorbit burn".into(),
                trigger: BurnTrigger::At { t: self.deorbit_time },
                goal: BurnGoal::LowerPerigee { km: -50.0 },
                throttle: 1.0,
                engines: None,
            }),
            duration: 3.0 * 3600.0,
            weather: weather(self.id),
            landing_weather: None,
            published: published(self.id),
        }
    }
}

/// An Amazon Leo flight on Atlas V 551: one long Centaur burn straight into a ~450 km orbit at
/// 51.9°, the satellites released over the next quarter hour, then a disposal burn.
struct AtlasLeo {
    id: &'static str,
    name: &'static str,
    launch_time: &'static str,
    /// Orbit at Centaur cutoff (perigee, apogee) km, from the first orbital elements.
    orbit: (f64, f64),
}

impl AtlasLeo {
    fn mission(self) -> MissionSpec {
        let (perigee_km, apogee_km) = self.orbit;
        let ula = |t: f64| t - liftoff_on_clock(self.id);
        MissionSpec {
            id: self.id.into(),
            name: self.name.into(),
            description: "29 satellites from Cape Canaveral to 51.9°, deployed around 450 km".into(),
            vehicle: atlas_v_551(),
            payload: amazon_leo(),
            site: slc41(),
            launch_time: self.launch_time.into(),
            orbit: TargetOrbit {
                perigee_km,
                apogee_km,
                inclination_deg: 51.9,
                insertion_km: Some(perigee_km),
                insertion_before_perigee: false,
                apogee_at: None,
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: true,
            },
            recovery: None,
            upper_recovery: None,
            side_recovery: Vec::new(),
            burns: Vec::new(),
            // ULA's plan for these flights: deployment from T+21:10 to T+37:41, the Centaur's
            // second burn at T+54:52.6 for 9.7 s, which is about what it takes to bring the
            // perigee down to -140 km.
            deploy_time: Some(ula(1_270.0)),
            deploy_duration: 2_261.0 - 1_270.0,
            disposal: Some(BurnPlan {
                name: "Disposal burn".into(),
                trigger: BurnTrigger::At { t: ula(3_292.6) },
                goal: BurnGoal::LowerPerigee { km: -140.0 },
                throttle: 1.0,
                engines: None,
            }),
            duration: 2.5 * 3600.0,
            weather: weather(self.id),
            landing_weather: None,
            published: published(self.id),
        }
    }
}

/// An Amazon Leo flight on Falcon 9 (2025): SECO-1 into a transfer orbit up to the
/// deployment altitude, a 3 s SES-2 at its apogee some 45 minutes later to raise the perigee,
/// the 24 satellites released over the next seven and a half minutes, then a deorbit burn.
struct FalconLeo {
    id: &'static str,
    name: &'static str,
    launch_time: &'static str,
    /// The second stage's first orbit after SES-2 (perigee, apogee) km, from McDowell's catalog.
    orbit: (f64, f64),
    /// SpaceX's SES-2 ignition, s after liftoff: where the transfer orbit's apogee is.
    ses2: f64,
    /// Deployment sequence start and end, s after liftoff.
    deploy: (f64, f64),
    /// Deorbit burn time, s after liftoff: what brings the stage down where McDowell's catalog
    /// has it re-enter.
    deorbit_time: f64,
}

impl FalconLeo {
    fn mission(self) -> MissionSpec {
        let (perigee_km, apogee_km) = self.orbit;
        MissionSpec {
            id: self.id.into(),
            name: self.name.into(),
            description: "24 satellites from Cape Canaveral to 51.9°, booster on A Shortfall of Gravitas".into(),
            // A customer payload: the fairing goes at the user's guide's 1,135 W/m², not at the
            // Starlink flights' 13 kW/m², which the timelines' T+3:25-3:30 bear out.
            vehicle: falcon9(),
            // With the Atlas dispenser's 2,000 kg SECO-1 comes within a second of the timelines;
            // each extra tonne would bring it 3.4 s later.
            payload: PayloadSpec {
                count: 24,
                ..amazon_leo()
            },
            site: slc40(),
            launch_time: self.launch_time.into(),
            orbit: TargetOrbit {
                // The transfer orbit isn't published. A Starlink-like 140 km perigee takes a 2.1 s
                // SES-2 at full thrust, against the timelines' 3 s from ignition to cutoff (a
                // Starlink SES-2 published as 1 s takes 0.7 s here).
                perigee_km: 140.0,
                apogee_km,
                inclination_deg: 51.88,
                insertion_km: None,
                insertion_before_perigee: false,
                apogee_at: Some(self.ses2),
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: true,
            },
            // The drone ship waited where the booster came down; its position isn't published.
            recovery: Some(falcon9_recovery("A Shortfall of Gravitas", None)),
            upper_recovery: None,
            side_recovery: Vec::new(),
            burns: vec![BurnPlan {
                name: "SES-2".into(),
                trigger: BurnTrigger::Apogee,
                goal: BurnGoal::RaisePerigee { km: perigee_km },
                throttle: 1.0,
                engines: None,
            }],
            deploy_time: Some(self.deploy.0),
            deploy_duration: self.deploy.1 - self.deploy.0,
            disposal: Some(BurnPlan {
                name: "Deorbit burn".into(),
                trigger: BurnTrigger::At { t: self.deorbit_time },
                goal: BurnGoal::LowerPerigee { km: -50.0 },
                throttle: 1.0,
                engines: None,
            }),
            duration: self.deorbit_time + 3_600.0,
            weather: weather(self.id),
            landing_weather: None,
            published: published(self.id),
        }
    }
}

/// An Amazon Leo flight on Ariane 64: Vinci's first burn into a transfer orbit up to the
/// deployment altitude, its second near the apogee to raise the perigee, the 32 satellites
/// released over 25 minutes, then a third burn to bring the stage down.
struct ArianeLeo {
    id: &'static str,
    name: &'static str,
    launch_time: &'static str,
    /// The upper stage's first catalogued orbit (perigee, apogee) km, after the second burn.
    orbit: (f64, f64),
}

impl ArianeLeo {
    fn mission(self) -> MissionSpec {
        let (perigee_km, apogee_km) = self.orbit;
        MissionSpec {
            id: self.id.into(),
            name: self.name.into(),
            description: "32 satellites from Kourou to 51.9° on the first four-booster Ariane 6s".into(),
            vehicle: ariane64(),
            payload: PayloadSpec {
                count: 32,
                // Arianespace: "a total payload of approximately 20 tons".
                adapter_mass: 20_000.0 - 32.0 * amazon_leo().mass,
                ..amazon_leo()
            },
            site: ela4(),
            launch_time: self.launch_time.into(),
            // McDowell's launch log: 150 km perigee before the second burn. Vinci cuts off on the
            // way down to it, some 35° short of perigee, which puts apogee and so the second burn
            // at the launch kits' H0+1:11.
            orbit: TargetOrbit {
                perigee_km: 150.0,
                apogee_km,
                inclination_deg: 51.88,
                insertion_km: Some(176.0),
                insertion_before_perigee: true,
                apogee_at: None,
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: true,
            },
            recovery: None,
            upper_recovery: None,
            side_recovery: Vec::new(),
            burns: vec![BurnPlan {
                name: "Vinci 2nd burn".into(),
                trigger: BurnTrigger::Apogee,
                goal: BurnGoal::RaisePerigee { km: perigee_km },
                throttle: 1.0,
                engines: None,
            }],
            // The launch kits: separations from H0+1:29 to H0+1:54, the third burn at H0+2:42.
            deploy_time: Some(5_340.0),
            deploy_duration: 6_840.0 - 5_340.0,
            // McDowell's catalog has the stage down about 3h08 after launch near 6°S 107°W, which
            // a perigee this deep reaches from a burn at H0+2:42.
            disposal: Some(BurnPlan {
                name: "Vinci 3rd burn".into(),
                trigger: BurnTrigger::At { t: 9_720.0 },
                goal: BurnGoal::LowerPerigee { km: -300.0 },
                throttle: 1.0,
                engines: None,
            }),
            duration: 4.0 * 3600.0,
            weather: weather(self.id),
            landing_weather: None,
            published: published(self.id),
        }
    }
}

/// A geostationary satellite on Falcon 9 with the booster on a drone ship: SECO-1 into a low
/// parking orbit, a coast to the equator, SES-2 there into a transfer orbit with its apogee at
/// the next crossing (turning the plane a little toward the equator as it goes), release, and
/// at the first apogee a burn that brings the stage down.
struct FalconGto {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    launch_time: &'static str,
    payload: PayloadSpec,
    /// The stage's first orbit after SES-2 (perigee, apogee) km and inclination, from McDowell's
    /// catalog.
    transfer: (f64, f64, f64),
    /// SES-2 and deployment, s after liftoff, from the timeline.
    ses2: f64,
    deploy: f64,
}

impl FalconGto {
    fn mission(self) -> MissionSpec {
        let (perigee_km, apogee_km, inclination_deg) = self.transfer;
        MissionSpec {
            id: self.id.into(),
            name: self.name.into(),
            description: self.description.into(),
            vehicle: falcon9(),
            payload: self.payload,
            site: slc40(),
            launch_time: self.launch_time.into(),
            // SES-2 lights where the transfer orbit's perigee is to be, so the parking orbit is
            // circular at that height, as low as the pad's latitude allows.
            orbit: TargetOrbit {
                perigee_km,
                apogee_km: perigee_km,
                inclination_deg: 28.5,
                insertion_km: None,
                insertion_before_perigee: false,
                apogee_at: None,
                raan_deg: None,
                launch_azimuth_deg: None,
                first_stage_drop: None,
                northbound: true,
            },
            recovery: Some(falcon9_recovery("A Shortfall of Gravitas", None)),
            upper_recovery: None,
            side_recovery: Vec::new(),
            burns: vec![BurnPlan {
                name: "SES-2".into(),
                trigger: BurnTrigger::At { t: self.ses2 },
                goal: BurnGoal::Orbit {
                    perigee_km,
                    apogee_km,
                    inclination_deg,
                },
                throttle: 1.0,
                engines: None,
            }],
            deploy_time: Some(self.deploy),
            deploy_duration: 0.0,
            // Unpublished, but McDowell's catalog has the stages down within hours rather than
            // left in the transfer orbit; at apogee it takes a few tens of m/s. That brings
            // EchoStar XXV's down at T+6:44 against the catalog's approximate T+7:08; SXM-11's
            // comes down at T+7:27, two hours after the catalog's approximate time.
            disposal: Some(BurnPlan {
                name: "Disposal burn".into(),
                trigger: BurnTrigger::Apogee,
                goal: BurnGoal::LowerPerigee { km: -50.0 },
                throttle: 1.0,
                engines: None,
            }),
            duration: 9.0 * 3600.0,
            weather: weather(self.id),
            landing_weather: None,
            published: published(self.id),
        }
    }
}

/// EchoStar XXV, a Maxar 1300 for DISH, as launched.
pub fn echostar_xxv() -> PayloadSpec {
    PayloadSpec {
        id: "echostar-xxv".into(),
        name: "EchoStar XXV".into(),
        operator: "EchoStar".into(),
        // McDowell's catalog.
        mass: 6_800.0,
        count: 1,
        adapter_mass: 0.0,
        size: [3.0, 3.0, 7.0],
        drag_area: 21.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// SXM-11, a Maxar 1300 for SiriusXM with a large unfurlable reflector, as launched.
pub fn sxm_11() -> PayloadSpec {
    PayloadSpec {
        id: "sxm-11".into(),
        name: "SXM-11".into(),
        operator: "SiriusXM".into(),
        // McDowell's catalog.
        mass: 7_000.0,
        count: 1,
        adapter_mass: 0.0,
        size: [3.0, 3.0, 7.5],
        drag_area: 22.5,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// Cygnus XL, Northrop Grumman's stretched ISS cargo ship, as launched on NG-24.
pub fn cygnus_xl() -> PayloadSpec {
    PayloadSpec {
        id: "cygnus-xl".into(),
        name: "Cygnus XL".into(),
        operator: "Northrop Grumman".into(),
        // NG-23's 10,200 kg at launch with 4,911 kg of cargo, and NG-24 carried 5,000 kg.
        mass: 10_290.0,
        count: 1,
        adapter_mass: 0.0,
        size: [3.07, 3.07, 7.9],
        drag_area: 24.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// JAXA's ALOS-4 (Daichi-4) L-band radar satellite.
pub fn alos4() -> PayloadSpec {
    PayloadSpec {
        id: "alos-4".into(),
        name: "ALOS-4".into(),
        operator: "JAXA".into(),
        // "About 3 t" (JAXA); 2,900 kg in McDowell's catalog.
        mass: 2_900.0,
        count: 1,
        adapter_mass: 0.0,
        // JAXA gives 6.3 by 20.2 by 10.0 m deployed, across the arrays and along the radar
        // antenna. Its stowed size isn't published: a body 6.3 m tall inside the short
        // fairing's envelope.
        size: [3.5, 3.5, 6.3],
        drag_area: 30.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// JAXA's HTV-X cargo ship as launched on its first flight.
pub fn htv_x1() -> PayloadSpec {
    PayloadSpec {
        id: "htv-x1".into(),
        name: "HTV-X1".into(),
        operator: "JAXA".into(),
        // "Just under 14.5 t" at JAXA's pre-launch briefing; the design allows 16 t.
        mass: 14_500.0,
        count: 1,
        adapter_mass: 0.0,
        // 4.4 m across and 8.0 m long with the arrays stowed; 18.2 m across them.
        size: [4.4, 4.4, 8.0],
        drag_area: 35.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// Crew Dragon with its trunk, four crew and cargo, as launched on Crew-12 (McDowell's catalog).
pub fn crew_dragon() -> PayloadSpec {
    PayloadSpec {
        id: "crew-dragon".into(),
        name: "Crew Dragon".into(),
        operator: "SpaceX".into(),
        mass: 13_055.0,
        count: 1,
        adapter_mass: 0.0,
        // 4 m across and 8.1 m tall with the trunk.
        size: [4.0, 4.0, 8.1],
        drag_area: 12.6,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Capsule,
    }
}

/// Cargo Dragon with pressurised cargo and two payloads in its trunk, as launched on CRS-34
/// (McDowell's catalog).
pub fn cargo_dragon() -> PayloadSpec {
    PayloadSpec {
        id: "cargo-dragon".into(),
        name: "Cargo Dragon".into(),
        mass: 15_248.0,
        ..crew_dragon()
    }
}

/// LZ-40's concrete pad, east of SLC-40 across Rocket Road, from the FAA's 2025 environmental
/// assessment map (OpenStreetMap's outline sits some 20 m west of it).
fn lz40() -> LandingTarget {
    LandingTarget::LandingZone {
        name: "LZ-40".into(),
        lat: 28.5635,
        lon: -80.5742,
    }
}

/// Return to the launch site, as Falcon 9 flies it with ISS cargo: a three-engine boostback 13 s
/// after separation, a three-engine entry burn and a single-engine landing burn on the pad.
///
/// Webcast telemetry of four earlier returns (SAOCOM 1A, CRS-12, Zuma, NROL-76, from
/// github.com/shahar603/Telemetry-Data) shows how: the boostback thrusts 1-22° below the horizon,
/// taking 1,240-1,650 m/s over 46-53 s, and the entry burn lights at 50-65 km and ends at
/// 590-860 m/s, slowing at 40-45 m/s². Neither is possible at full thrust on three engines with
/// the propellant a booster has left, so both burns are throttled back. The settings here are
/// the ones that fly NG-24's timeline within that range.
fn falcon9_rtls() -> BoosterRecovery {
    BoosterRecovery {
        target: lz40(),
        // What cuts the engines at NG-24's T+2:13. About 6.4 t is left at touchdown.
        reserve_kg: 60_000.0,
        flip_time: 13.0,
        boostback_engines: 3,
        boostback_pitch_deg: -5.0,
        boostback_throttle: 0.8,
        entry_burn: Some(EntryBurn {
            engines: 3,
            throttle: 0.6,
            start_km: 58.0,
            end_speed: 700.0,
        }),
        landing_engines: 1,
        landing_throttle: 0.65,
        landing_ignition: None,
    }
}

/// Return to LZ-40 as Dragon flights fly it, fitted to Crew-12's published times: boostback
/// 3° below the horizon, a lower entry burn cut off sooner than NG-24's. CRS-34 comes back on
/// time with the same burns.
fn dragon_rtls(reserve_kg: f64) -> BoosterRecovery {
    BoosterRecovery {
        reserve_kg,
        boostback_pitch_deg: -3.0,
        boostback_throttle: 0.85,
        entry_burn: Some(EntryBurn {
            engines: 3,
            throttle: 0.6,
            start_km: 50.0,
            end_speed: 860.0,
        }),
        ..falcon9_rtls()
    }
}

/// LZ-2, the pad beside the old LZ-1 on Cape Canaveral's LC-13, kept for Falcon Heavy's side
/// boosters (Launch Library 2's coordinates).
fn lz2() -> LandingTarget {
    LandingTarget::LandingZone {
        name: "LZ-2".into(),
        lat: 28.48775,
        lon: -80.544964,
    }
}

/// A Falcon Heavy side booster's return to the Cape as SpaceX's 2026 timelines give it: the flip
/// 5 s after separation and a three-engine boostback 16 s after it that runs about 65 s, which
/// is too long for full thrust on what the booster keeps; a short entry burn on three engines;
/// and a landing burn that lights three and lands on one 17 s later. SpaceX tailors the cutoff
/// to each flight, so the propellant kept back, how far the boostback is pitched up (which
/// sets how high the booster climbs, and so when it comes down) and where the entry burn ends
/// are fitted to each flight's times.
fn falcon_heavy_rtls(
    target: LandingTarget,
    reserve_kg: f64,
    boostback_pitch_deg: f64,
    entry_end: f64,
) -> BoosterRecovery {
    BoosterRecovery {
        target,
        reserve_kg,
        flip_time: 16.0,
        boostback_engines: 3,
        boostback_pitch_deg,
        boostback_throttle: 0.75,
        entry_burn: Some(EntryBurn {
            engines: 3,
            throttle: 0.6,
            start_km: 50.0,
            end_speed: entry_end,
        }),
        landing_engines: 1,
        landing_throttle: 0.65,
        // The outer two shut down at 60 m/s and the centre one lands it.
        landing_ignition: Some(LandingIgnition {
            engines: 3,
            throttle: 0.6,
            handover_speed: 60.0,
            then: None,
        }),
    }
}

/// ViaSat-3 F3 (Asia-Pacific), a Boeing 702MP+ that finishes the climb to geostationary orbit on
/// its own electric thrusters.
pub fn viasat3() -> PayloadSpec {
    PayloadSpec {
        id: "viasat-3".into(),
        name: "ViaSat-3".into(),
        operator: "Viasat".into(),
        // Neither Viasat nor Boeing gives it: "six metric tons" (Spaceflight Now), 6,400 kg in
        // most listings.
        mass: 6_400.0,
        count: 1,
        adapter_mass: 0.0,
        // McDowell's estimate of the stowed body, 7.0 m long and 3.0 m wide.
        size: [3.0, 3.0, 7.0],
        drag_area: 21.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// NASA's Nancy Grace Roman Space Telescope, bound for the Sun-Earth L2 point.
pub fn roman() -> PayloadSpec {
    PayloadSpec {
        id: "roman".into(),
        name: "Roman Space Telescope".into(),
        operator: "NASA".into(),
        // 8,058 kg dry and 1,116 kg of hydrazine (McDowell, from the Roman team); the 10.5 t
        // quoted elsewhere was the design allowance.
        mass: 9_174.0,
        count: 1,
        adapter_mass: 0.0,
        // 4.4 m across and 12.7 m long with its aperture cover open (NASA); folded for launch it
        // fits the standard fairing's 11 m envelope.
        size: [4.4, 4.4, 11.0],
        drag_area: 48.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// ViaSat-3 F3 on Falcon Heavy (29 April 2026): SECO-1 into a low parking orbit, SES-2 at the
/// equator into a transfer orbit whose apogee comes 4 h 20 min later at the next crossing, and
/// SES-3 there, raising the perigee to 23,000 km and turning the plane nearly to the equator.
/// Both side boosters fly back to the Cape; the centre core is expended.
fn viasat3_f3() -> MissionSpec {
    // The parking orbit isn't published.
    let parking_km = 185.0;
    MissionSpec {
        id: "viasat-3-f3".into(),
        name: "ViaSat-3 F3".into(),
        description: "A 6.4 t satellite most of the way to geostationary orbit, side boosters back on LZ-2 and LZ-40"
            .into(),
        vehicle: falcon_heavy(),
        payload: viasat3(),
        site: lc39a(),
        launch_time: "2026-04-29T14:13:00Z".into(),
        orbit: TargetOrbit {
            perigee_km: parking_km,
            apogee_km: parking_km,
            inclination_deg: 28.6,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        recovery: None,
        upper_recovery: None,
        // B1072 to LZ-2 and B1075 to LZ-40 (Launch Library 2). About 6.6 t is left at touchdown.
        side_recovery: vec![
            falcon_heavy_rtls(lz2(), 66_000.0, 13.5, 775.0),
            falcon_heavy_rtls(lz40(), 66_000.0, 13.5, 775.0),
        ],
        burns: vec![
            // SpaceX's timeline: SES-2 at T+26:05, and SES-3 at T+4:47:47 where its apogee is.
            BurnPlan {
                name: "SES-2".into(),
                trigger: BurnTrigger::At { t: 1_565.0 },
                goal: BurnGoal::Orbit {
                    perigee_km: parking_km,
                    apogee_km: 30_000.0,
                    inclination_deg: 27.0,
                },
                throttle: 1.0,
                engines: None,
            },
            // The orbit McDowell catalogues for the satellite.
            BurnPlan {
                name: "SES-3".into(),
                trigger: BurnTrigger::At { t: 17_267.0 },
                goal: BurnGoal::Orbit {
                    perigee_km: 22_983.0,
                    apogee_km: 33_152.0,
                    inclination_deg: 2.7,
                },
                throttle: 1.0,
                engines: None,
            },
        ],
        // ViaSat-3 away at T+4:57:31. The stage stays in the same orbit with no disposal burn.
        deploy_time: Some(17_851.0),
        deploy_duration: 0.0,
        disposal: None,
        duration: 6.0 * 3600.0,
        weather: weather("viasat-3-f3"),
        landing_weather: None,
        published: published("viasat-3-f3"),
    }
}

/// The Roman Space Telescope on Falcon Heavy (30 August 2026): a parking orbit north-east at
/// 33.6°, then SES-2 onto the long ellipse that carries it out toward L2. The side boosters land
/// on LZ-2 and LZ-40; the centre core is expended.
fn roman_mission() -> MissionSpec {
    MissionSpec {
        id: "roman".into(),
        name: "Roman Space Telescope".into(),
        description: "NASA's 9.2 t telescope toward L2, side boosters back on LZ-2 and LZ-40".into(),
        vehicle: {
            // SpaceX's SES-2 runs 119 s, half again what it takes at full thrust to reach Roman's
            // departure energy: held to 2.7 g as the stage lightens, it takes that long. NASA
            // doesn't publish Roman's load limits.
            let mut v = falcon_heavy();
            v.flight_profile.upper_max_accel_g = 2.7;
            v
        },
        payload: roman(),
        site: lc39a(),
        // JPL Horizons; McDowell's 11:25:49 is when the window opened.
        launch_time: "2026-08-30T11:26:04Z".into(),
        // McDowell's catalog.
        orbit: TargetOrbit {
            perigee_km: 182.0,
            apogee_km: 183.0,
            inclination_deg: 33.6,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            // McDowell has the centre core in the Atlantic about 9 minutes after launch near
            // 33° N, 65° W.
            first_stage_drop: Some(GroundPoint { lat: 33.0, lon: -65.0 }),
            northbound: true,
        },
        recovery: None,
        upper_recovery: None,
        // B1072 to LZ-2 and B1104 to LZ-40 (SpaceX, Launch Library 2). Cut off 3 s later than
        // ViaSat-3 F3's with less held back; about 5.6 t is left at touchdown.
        side_recovery: vec![
            falcon_heavy_rtls(lz2(), 62_000.0, 10.5, 850.0),
            falcon_heavy_rtls(lz40(), 62_000.0, 10.5, 850.0),
        ],
        // SES-2 at T+24:33. GSFC's post-launch trajectory in JPL Horizons gives the departure as
        // a C3 of -0.663 km²/s², a 190 km by 1.19 million km ellipse.
        burns: vec![BurnPlan {
            name: "SES-2".into(),
            trigger: BurnTrigger::At { t: 1_473.0 },
            goal: BurnGoal::RaiseEnergy { c3: -0.663 },
            throttle: 1.0,
            engines: None,
        }],
        // Roman away at T+31:31. The stage followed it out and left Earth for good.
        deploy_time: Some(1_891.0),
        deploy_duration: 0.0,
        disposal: None,
        duration: 3.0 * 3600.0,
        weather: weather("roman"),
        landing_weather: None,
        published: published("roman"),
    }
}

/// Cygnus NG-24 to the ISS, the second Cygnus XL, with the booster back on LZ-40.
fn cygnus_ng24() -> MissionSpec {
    // McDowell's catalog has the stage down about T+1:12:39 near 160° W, which a burn at T+47:50
    // gives (at 38° S: on this orbit the track is nowhere near the catalog's 48° S there).
    let deorbit_time = 2_870.0;
    MissionSpec {
        id: "cygnus-ng-24".into(),
        name: "Cygnus NG-24".into(),
        description: "A 10.3 t Cygnus XL to the space station's orbit, booster back on LZ-40".into(),
        vehicle: falcon9(),
        payload: cygnus_xl(),
        site: slc40(),
        launch_time: "2026-04-11T11:41:21Z".into(),
        // Cygnus and the stage's first orbit, from McDowell's catalog.
        orbit: TargetOrbit {
            perigee_km: 242.0,
            apogee_km: 251.0,
            inclination_deg: 51.66,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        recovery: Some(falcon9_rtls()),
        upper_recovery: None,
        side_recovery: Vec::new(),
        burns: Vec::new(),
        // Cygnus away at T+14:44 (SpaceX's timeline).
        deploy_time: Some(884.0),
        deploy_duration: 0.0,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: deorbit_time },
            goal: BurnGoal::LowerPerigee { km: -50.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: deorbit_time + 3_600.0,
        weather: weather("cygnus-ng-24"),
        landing_weather: None,
        published: published("cygnus-ng-24"),
    }
}

/// ALOS-4 on H3 F3 from Tanegashima into a noon sun-synchronous orbit, the stage brought down in
/// the Indian Ocean. Times from JAXA's launch plan and its report to MEXT on the flight.
fn alos4_mission() -> MissionSpec {
    // JAXA: second burn from T+1:46:17 to T+1:46:33 as flown, 7.5 km/s down to 7.1, into a zone
    // of the Indian Ocean between 37° and 51° S that lies west of the orbit's ground track. A
    // retrograde burn that long brings the stage down north-east of it, so the burn must turn
    // the plane as well; JAXA doesn't say how. This orbit takes 16 s and 7.1 km/s and enters
    // the atmosphere mid-zone. JAXA's stage was some 30 km higher when it lit (646 km), after a
    // manoeuvre its plan doesn't list.
    let deorbit_time = 6_377.0;
    MissionSpec {
        id: "alos-4".into(),
        name: "ALOS-4".into(),
        description: "JAXA's radar satellite to a sun-synchronous orbit on H3, turning south from an eastward climb"
            .into(),
        vehicle: h3_22s(),
        payload: alos4(),
        site: tnsc_lp2(),
        launch_time: "2024-07-01T03:06:42Z".into(),
        orbit: TargetOrbit {
            // JAXA's planned orbit at separation (osculating, true of date): a 6,995.5 km, e
            // 0.00137, i 97.88°, and the node's longitude 313.24° at that moment, which is
            // 283.74° from the equinox: a descending node at 12:14 local time, as ALOS-4 holds.
            // As mean elements: 607 x 609 km at 97.885°.
            perigee_km: 607.0,
            apogee_km: 609.0,
            inclination_deg: 97.885,
            // SECO-1 at 613 km.
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: Some(283.74),
            // JAXA: pitch plane turned to 90.5° soon after liftoff, out over the Pacific; the
            // orbit's plane crosses Tanegashima's latitude 11° farther east, and guidance turns
            // south into it.
            launch_azimuth_deg: Some(90.5),
            // The middle of the plan's first-stage drop zone, a 235 by 376 km box east of the
            // Philippines: guidance has to drop it there, short of Palau, which lofts the climb.
            first_stage_drop: Some(GroundPoint { lat: 12.76, lon: 132.2 }),
            northbound: false,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        burns: Vec::new(),
        // JAXA: ALOS-4 away at T+16:34.
        deploy_time: Some(994.0),
        deploy_duration: 0.0,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: deorbit_time },
            goal: BurnGoal::Orbit {
                perigee_km: -800.0,
                apogee_km: 610.0,
                inclination_deg: 99.6,
            },
            throttle: 1.0,
            engines: None,
        }),
        duration: deorbit_time + 3_600.0,
        weather: weather("alos-4"),
        landing_weather: None,
        published: published("alos-4"),
    }
}

/// HTV-X1 on H3 F7 from Tanegashima, the stage brought down in the South Pacific. Times from
/// JAXA's launch plan and its launch-day sequence.
fn htv_x1_mission() -> MissionSpec {
    // JAXA: deorbit burn from T+1:37:42 to T+1:39:04, 7.7 km/s down to 7.6, into the South
    // Pacific between 45° and 53° S and 105° and 165° W. It opens in the LE-5B-3's low-thrust idle
    // mode, whose thrust JAXA doesn't publish, so this one lowers the perigee at full thrust
    // instead: about 80 m/s in 5 s, entering the atmosphere at the zone's western edge.
    let deorbit_time = 5_862.0;
    MissionSpec {
        id: "htv-x1".into(),
        name: "HTV-X1".into(),
        description: "JAXA's new cargo ship to the space station's orbit on H3, with a dogleg".into(),
        vehicle: h3_24w(),
        payload: htv_x1(),
        site: tnsc_lp2(),
        launch_time: "2025-10-26T00:00:15Z".into(),
        orbit: TargetOrbit {
            // JAXA: about 200 x 300 km at 51.65°, released at 288 km just past apogee.
            perigee_km: 200.0,
            apogee_km: 300.0,
            inclination_deg: 51.65,
            insertion_km: Some(289.0),
            insertion_before_perigee: true,
            apogee_at: None,
            // JAXA's map puts SECO-1 at 6.76° N 155.74° E and the release 18 s later at 5.81° N
            // 156.42° E, both on the plane with this node.
            raan_deg: Some(19.21),
            // JAXA: pitch plane turned to 105.5° soon after liftoff, away from the islands;
            // guidance yaws into the station's plane on the way.
            launch_azimuth_deg: Some(105.5),
            first_stage_drop: None,
            northbound: false,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        burns: Vec::new(),
        // JAXA: HTV-X1 away at T+14:04.
        deploy_time: Some(844.0),
        deploy_duration: 0.0,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: deorbit_time },
            goal: BurnGoal::LowerPerigee { km: -50.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: deorbit_time + 3_600.0,
        weather: weather("htv-x1"),
        landing_weather: None,
        published: published("htv-x1"),
    }
}

/// Crew-12 to the ISS from LC-39A, the booster back on LZ-40.
fn crew_12() -> MissionSpec {
    // McDowell's catalog has the stage down about T+1:14 near 156° W 35° S, which a burn at
    // T+49:20 gives.
    let deorbit_time = 2_960.0;
    MissionSpec {
        id: "crew-12".into(),
        name: "Crew-12".into(),
        description: "Crew Dragon Freedom to the space station's orbit, booster back on LZ-40".into(),
        vehicle: falcon9_crew(),
        payload: crew_dragon(),
        site: lc39a(),
        launch_time: "2026-02-13T10:15:55Z".into(),
        // Dragon's first orbit, from McDowell's catalog.
        orbit: TargetOrbit {
            perigee_km: 208.0,
            apogee_km: 241.0,
            inclination_deg: 51.63,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        // What cuts the engines at T+2:24. About 3.2 t is left at touchdown.
        recovery: Some(dragon_rtls(50_000.0)),
        upper_recovery: None,
        side_recovery: Vec::new(),
        burns: Vec::new(),
        // Dragon away at T+9:37 (SpaceX's timeline).
        deploy_time: Some(577.0),
        deploy_duration: 0.0,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: deorbit_time },
            goal: BurnGoal::LowerPerigee { km: -50.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: deorbit_time + 3_600.0,
        weather: weather("crew-12"),
        landing_weather: None,
        published: published("crew-12"),
    }
}

/// CRS-34, Cargo Dragon to the ISS from SLC-40, the booster back on LZ-40.
fn crs_34() -> MissionSpec {
    // McDowell's catalog has the stage down near 159° W 36° S about T+1:12:19; a burn at T+45:00
    // brings it in there a minute later.
    let deorbit_time = 2_700.0;
    MissionSpec {
        id: "crs-34".into(),
        name: "CRS-34".into(),
        description: "A 15.2 t Cargo Dragon to the space station's orbit, booster back on LZ-40".into(),
        vehicle: falcon9_dragon(),
        payload: cargo_dragon(),
        site: slc40(),
        launch_time: "2026-05-15T22:05:41Z".into(),
        // Dragon's first orbit, from McDowell's catalog.
        orbit: TargetOrbit {
            perigee_km: 207.0,
            apogee_km: 305.0,
            inclination_deg: 51.65,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        // What cuts the engines at T+2:15, two seconds before the published T+2:17: the
        // boostback, entry and landing then come on time. About 4.8 t is left at touchdown.
        recovery: Some(dragon_rtls(55_000.0)),
        upper_recovery: None,
        side_recovery: Vec::new(),
        burns: Vec::new(),
        // Dragon away at T+9:22 (SpaceX's timeline).
        deploy_time: Some(562.0),
        deploy_duration: 0.0,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: deorbit_time },
            goal: BurnGoal::LowerPerigee { km: -50.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: deorbit_time + 3_600.0,
        weather: weather("crs-34"),
        landing_weather: None,
        published: published("crs-34"),
    }
}

/// The presets. Times, orbits and recovery positions are from the launch providers' mission pages,
/// Jonathan McDowell's catalog (first orbital elements of the stage and satellites) and the
/// navigational warnings and AIS positions for the drone ships.
pub fn missions() -> Vec<MissionSpec> {
    [
        Starlink {
            id: "starlink-10-50",
            name: "Starlink 10-50",
            description: "29 satellites from Cape Canaveral to 53°, booster on A Shortfall of Gravitas",
            site: slc40(),
            launch_time: "2026-07-05T10:50:00Z",
            satellites: 29,
            transfer: (143.0, 251.0, 53.16),
            northbound: true,
            deploy_perigee_km: 240.0,
            ses2: 3_250.0,
            deploy_time: 3_811.0,
            deorbit_time: 7_200.0,
            ship: "A Shortfall of Gravitas",
            ship_downrange_km: Some(618.0),
            meco_altitude_km: None,
        },
        Starlink {
            id: "starlink-6-100",
            name: "Starlink 6-100",
            description: "29 satellites from Cape Canaveral to 43° on a southeast trajectory, at night",
            site: slc40(),
            launch_time: "2026-01-18T23:31:40Z",
            satellites: 29,
            transfer: (135.0, 277.0, 43.0),
            northbound: false,
            deploy_perigee_km: 253.0,
            ses2: 3_232.0,
            deploy_time: 3_899.0,
            deorbit_time: 6_600.0,
            ship: "Drone ship",
            ship_downrange_km: None,
            meco_altitude_km: None,
        },
        Starlink {
            id: "starlink-17-52",
            name: "Starlink 17-52",
            description: "24 satellites from Vandenberg to a 97° polar orbit, booster on Of Course I Still Love You",
            site: slc4e(),
            launch_time: "2026-08-01T03:08:43Z",
            satellites: 24,
            transfer: (135.0, 271.0, 97.29),
            northbound: false,
            deploy_perigee_km: 261.0,
            ses2: 3_157.0,
            deploy_time: 3_688.0,
            deorbit_time: 5_400.0,
            ship: "Of Course I Still Love You",
            ship_downrange_km: Some(612.0),
            meco_altitude_km: None,
        },
        Starlink {
            id: "starlink-15-18",
            name: "Starlink 15-18",
            description: "27 satellites from Vandenberg to 70°, booster on Of Course I Still Love You",
            site: slc4e(),
            launch_time: "2026-10-31T04:04:34Z",
            satellites: 27,
            transfer: (135.0, 266.0, 70.0),
            northbound: false,
            deploy_perigee_km: 251.0,
            ses2: 3_187.0,
            deploy_time: 3_719.0,
            deorbit_time: 5_400.0,
            ship: "Of Course I Still Love You",
            ship_downrange_km: Some(636.0),
            meco_altitude_km: Some(65.0),
        },
    ]
    .into_iter()
    .map(Starlink::mission)
    .chain(
        [
            AtlasLeo {
                id: "amazon-leo-la-05",
                name: "Amazon Leo LA-05",
                launch_time: "2026-04-04T05:46:00Z",
                orbit: (450.0, 460.0),
            },
            AtlasLeo {
                id: "amazon-leo-la-06",
                name: "Amazon Leo LA-06",
                launch_time: "2026-04-28T00:53:30Z",
                orbit: (451.0, 464.0),
            },
            AtlasLeo {
                id: "amazon-leo-la-07",
                name: "Amazon Leo LA-07",
                launch_time: "2026-05-29T23:53:00Z",
                orbit: (452.0, 468.0),
            },
            AtlasLeo {
                id: "amazon-leo-la-08",
                name: "Amazon Leo LA-08",
                launch_time: "2026-07-02T04:30:15Z",
                orbit: (451.0, 468.0),
            },
        ]
        .into_iter()
        .map(AtlasLeo::mission),
    )
    .chain(
        [
            FalconLeo {
                id: "amazon-leo-kf-02",
                name: "Amazon Leo KF-02",
                launch_time: "2025-08-11T12:35:00Z",
                orbit: (456.0, 465.0),
                ses2: 3_163.0,
                deploy: (3_378.0, 3_838.0),
                // Down at 52° S, 113° E about T+4:14.
                deorbit_time: 13_250.0,
            },
            FalconLeo {
                id: "amazon-leo-kf-03",
                name: "Amazon Leo KF-03",
                launch_time: "2025-10-14T01:58:00Z",
                orbit: (460.0, 468.0),
                ses2: 3_170.0,
                deploy: (3_385.0, 3_846.0),
                // Down at 49° S, 99° E about T+2:33.
                deorbit_time: 7_250.0,
            },
        ]
        .into_iter()
        .map(FalconLeo::mission),
    )
    .chain(
        [
            ArianeLeo {
                id: "amazon-leo-le-01",
                name: "Amazon Leo LE-01",
                launch_time: "2026-02-12T16:45:30Z",
                orbit: (459.0, 461.0),
            },
            ArianeLeo {
                id: "amazon-leo-le-02",
                name: "Amazon Leo LE-02",
                launch_time: "2026-04-30T08:57:15Z",
                orbit: (457.0, 470.0),
            },
        ]
        .into_iter()
        .map(ArianeLeo::mission),
    )
    .chain(
        [
            FalconGto {
                id: "echostar-xxv",
                name: "EchoStar XXV",
                description: "A 6.8 t geostationary satellite to a subsynchronous transfer orbit, booster on A Shortfall of Gravitas",
                launch_time: "2026-03-10T04:19:00Z",
                payload: echostar_xxv(),
                transfer: (264.0, 22_015.0, 26.89),
                ses2: 26.0 * 60.0 + 51.0,
                deploy: 34.0 * 60.0 + 53.0,
            },
            FalconGto {
                id: "sxm-11",
                name: "SXM-11",
                description: "A 7 t geostationary satellite to a subsynchronous transfer orbit, booster on A Shortfall of Gravitas",
                launch_time: "2026-06-29T02:25:00Z",
                payload: sxm_11(),
                transfer: (244.0, 24_639.0, 26.88),
                ses2: 25.0 * 60.0 + 56.0,
                deploy: 34.0 * 60.0 + 34.0,
            },
        ]
        .into_iter()
        .map(FalconGto::mission),
    )
    .chain([
        cygnus_ng24(),
        crew_12(),
        crs_34(),
        viasat3_f3(),
        roman_mission(),
        alos4_mission(),
        htv_x1_mission(),
        vulcan_cert1(),
        amazon_leo_lv01(),
        ng2(),
        ng3(),
        electron_f60(),
        electron_f77(),
        starship_flight_15(),
    ])
    .collect()
}

/// Astrobotic's Peregrine lunar lander, as launched (fuelled).
pub fn peregrine() -> PayloadSpec {
    PayloadSpec {
        id: "peregrine".into(),
        name: "Peregrine".into(),
        operator: "Astrobotic".into(),
        mass: 1_283.0,
        count: 1,
        adapter_mass: 0.0,
        size: [2.5, 2.5, 1.9],
        drag_area: 6.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// Vulcan's first flight (8 January 2024): two Centaur burns to send Peregrine toward the Moon,
/// then a third that took the Centaur into solar orbit.
fn vulcan_cert1() -> MissionSpec {
    let ula = |t: f64| t - liftoff_on_clock("vulcan-cert-1");
    MissionSpec {
        id: "vulcan-cert-1".into(),
        name: "Vulcan Cert-1".into(),
        description: "Peregrine to a lunar transfer orbit on Vulcan's first flight".into(),
        vehicle: {
            // ULA's burn times fix the Centaur's mass. Two RL10C-1-1As burn 47.6 kg/s, so the
            // 241.3 s lunar injection used 11.5 t, and its 3.07 km/s from the 482 km parking
            // orbit means the Centaur and Peregrine weighed 23.1 t when it began. The first burn
            // (MES-1 to MECO-1, 630.5 s) adds 30.0 t: 53.1 t at ignition, so about 45.8 t
            // loaded, well short of the 54.4 t capacity, as a 1.3 t payload allows.
            let mut v = vulcan_vc2s();
            v.stages[1].propellant = 45_800.0;
            v
        },
        payload: peregrine(),
        site: slc41(),
        launch_time: "2024-01-08T07:18:38Z".into(),
        // The parking orbit: 10 km under Peregrine's 490.09 km perigee, which the injection
        // raises as it burns either side of it.
        orbit: TargetOrbit {
            perigee_km: 479.6,
            apogee_km: 479.6,
            inclination_deg: 30.03,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        // ULA: MES-2 at T+43:35.7 for Peregrine's C3 of -2.01 km²/s², an apogee near the Moon's
        // distance.
        burns: vec![BurnPlan {
            name: "MES-2".into(),
            trigger: BurnTrigger::At { t: ula(2_615.7) },
            goal: BurnGoal::RaiseEnergy { c3: -2.01 },
            throttle: 1.0,
            engines: None,
        }],
        // Peregrine away at T+50:26.
        deploy_time: Some(ula(3_026.0)),
        deploy_duration: 0.0,
        // MES-3 at T+1:18:23.9 into solar orbit; the escape energy is what makes it last ULA's
        // 19.9 s.
        disposal: Some(BurnPlan {
            name: "Disposal burn".into(),
            trigger: BurnTrigger::At { t: ula(4_703.9) },
            goal: BurnGoal::RaiseEnergy { c3: 4.3 },
            throttle: 1.0,
            engines: None,
        }),
        duration: 4.5 * 3600.0,
        weather: weather("vulcan-cert-1"),
        landing_weather: None,
        published: published("vulcan-cert-1"),
    }
}

/// Vulcan's first Amazon Leo flight, as ULA planned it: a low transfer orbit, circularisation at
/// its apogee, 40 satellites released over 26 minutes, then disposal. On the day (15 November
/// 2026) the booster underperformed, starved of fuel, and the Centaur couldn't make orbit.
fn amazon_leo_lv01() -> MissionSpec {
    let ula = |t: f64| t - liftoff_on_clock("amazon-leo-lv-01");
    MissionSpec {
        id: "amazon-leo-lv-01".into(),
        name: "Amazon Leo LV-01".into(),
        description: "40 satellites on Vulcan's first six-solid flight, as planned".into(),
        vehicle: vulcan_vc6l(),
        // ULA: more than 50,000 lb (22.7 t) for the 40. The planned SECO-1 puts it at 23.2 t, so
        // 3.4 t of dispenser at 495 kg a satellite (Atlas V's for 29 is about 2 t); each 100 kg
        // is 2 s of Centaur.
        payload: PayloadSpec {
            count: 40,
            adapter_mass: 3_400.0,
            ..amazon_leo()
        },
        site: slc41(),
        launch_time: "2026-11-15T17:40:30Z".into(),
        // MECO-1 into a transfer orbit whose apogee is the first deployment orbit's
        // (228.5 x 238.5 nmi), low enough that raising it takes about as long as ULA's MES-2.
        orbit: TargetOrbit {
            perigee_km: 150.0,
            apogee_km: 441.7,
            inclination_deg: 51.9,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: Some(ula(3_949.5)),
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: true,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        // ULA lights MES-2 at T+1:05:49.5, 2,931 s after MECO-1 and so longer than half this
        // orbit's period: its first burn ends short of perigee, on the way down from the lofted
        // climb.
        burns: vec![BurnPlan {
            name: "MES-2".into(),
            trigger: BurnTrigger::Apogee,
            goal: BurnGoal::RaisePerigee { km: 423.2 },
            throttle: 1.0,
            engines: None,
        }],
        // ULA: deployment from T+1:09:41.5 to T+1:35:21.5; MES-3 at T+1:55:04.3 for 8.5 s, which
        // takes the perigee about 160 km under the surface for a steep entry.
        deploy_time: Some(ula(4_181.5)),
        deploy_duration: 5_721.5 - 4_181.5,
        disposal: Some(BurnPlan {
            name: "Disposal burn".into(),
            trigger: BurnTrigger::At { t: ula(6_904.3) },
            goal: BurnGoal::LowerPerigee { km: -160.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: 2.5 * 3600.0,
        weather: weather("amazon-leo-lv-01"),
        landing_weather: None,
        published: published("amazon-leo-lv-01"),
    }
}

/// NASA's twin ESCAPADE Mars probes, built by Rocket Lab: 535 kg each, fuelled (GCAT).
pub fn escapade() -> PayloadSpec {
    PayloadSpec {
        id: "escapade".into(),
        name: "ESCAPADE".into(),
        operator: "NASA".into(),
        mass: 535.0,
        count: 2,
        adapter_mass: 0.0,
        size: [0.9, 0.9, 0.5],
        drag_area: 2.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// New Glenn's second flight (13 November 2025): ESCAPADE onto a loiter orbit that swings out
/// past the Sun-Earth L2 point until the Mars window, and the first booster landing, on Jacklyn.
fn ng2() -> MissionSpec {
    MissionSpec {
        id: "ng-2".into(),
        name: "New Glenn NG-2".into(),
        description: "NASA's ESCAPADE toward Mars, booster landing on Jacklyn".into(),
        vehicle: new_glenn(NewGlenn::Initial),
        payload: escapade(),
        site: lc36(),
        launch_time: "2025-11-13T20:55:01Z".into(),
        // Unpublished parking orbit; the injection leaves the probes at GCAT's 199 km perigee.
        // Blue Origin's ground track runs a little south of east: the southbound side of 29.53°.
        orbit: TargetOrbit {
            perigee_km: 201.0,
            apogee_km: 201.0,
            inclination_deg: 29.53,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: false,
        },
        upper_recovery: None,
        // Blue Origin: Jacklyn 375 miles downrange; a three-engine reentry burn from T+6:48 to
        // T+7:18, then a one-engine landing burn from T+8:27 to touchdown at T+9:09. Blue Origin
        // lists no boostback, but from the MECO that GS2's burn times require the booster coasts
        // about 80 km past Jacklyn, more than its entry-burn tilt and glide can take back, so here
        // it boosts back for 10 s. That also leaves the entry burn 20 s of the flown 30. (Were the
        // 375 nautical miles, 694 km, it would need none; Blue Origin says "several hundred".)
        side_recovery: Vec::new(),
        recovery: Some(BoosterRecovery {
            target: LandingTarget::DroneShip {
                name: "Jacklyn".into(),
                downrange_km: Some(603.5),
            },
            reserve_kg: 105_000.0,
            flip_time: 13.0,
            boostback_engines: 3,
            // Pitched up a little: level, the entry burn would light 12 s before the flown T+6:48.
            boostback_pitch_deg: 8.5,
            boostback_throttle: 1.0,
            entry_burn: Some(EntryBurn {
                engines: 3,
                throttle: 1.0,
                // Lights it at T+6:51.
                start_km: 76.0,
                end_speed: 1_000.0,
            }),
            landing_engines: 1,
            // NG-2's landing burn took 42 s.
            landing_throttle: 0.52,
            landing_ignition: None,
        }),
        // SES-2 at T+25:00, SECO-2 at T+26:44: GCAT's elements for both probes, 199 x 3,971,603 km
        // at 29.53°, are a C3 of -0.20 km²/s².
        burns: vec![BurnPlan {
            name: "SES-2".into(),
            trigger: BurnTrigger::At { t: 1_500.0 },
            goal: BurnGoal::RaiseEnergy { c3: -0.20 },
            throttle: 1.0,
            engines: None,
        }],
        // ESCAPADE Blue at T+33:18, Gold 30 s later.
        deploy_time: Some(1_998.0),
        deploy_duration: 30.0,
        // GCAT has GS2 leaving Earth afterwards with a 263 km perigee and a C3 of +0.21 km²/s². A
        // prograde burn to that C3 raises the perigee more the farther out it fires; it reaches
        // 263 km at T+1:30:50.
        disposal: Some(BurnPlan {
            name: "Disposal burn".into(),
            trigger: BurnTrigger::At { t: 5_450.0 },
            goal: BurnGoal::RaiseEnergy { c3: 0.21 },
            throttle: 1.0,
            engines: None,
        }),
        duration: 6_120.0,
        weather: weather("ng-2"),
        landing_weather: None,
        published: published("ng-2"),
    }
}

/// AST SpaceMobile's BlueBird 7, the first Block 2 satellite: 5,850 kg (GCAT), against the
/// 6,100 kg NSF gives for the launch, the difference taken as its adapter. It flies folded, 4.3 m
/// across and 1.6 m thick, and opens its 15 m array only in its working orbit.
pub fn bluebird_block2() -> PayloadSpec {
    PayloadSpec {
        id: "bluebird-block-2".into(),
        name: "BlueBird Block 2".into(),
        operator: "AST SpaceMobile".into(),
        mass: 5_850.0,
        count: 1,
        adapter_mass: 250.0,
        size: [4.3, 4.3, 1.6],
        drag_area: 6.9,
        drag_cd: 2.2,
        separation_speed: 0.3,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// New Glenn's third flight (19 April 2026), NG-2's booster again, now on the uprated engines:
/// BlueBird 7 as Blue Origin planned it. GS2 first went into a low orbit at 36.1°, the most
/// northerly the southeast launch corridor reaches, and was to turn its plane to 49.4° in a second
/// burn at the ascending node. On the flight one BE-3U fell short of thrust in that burn and
/// BlueBird 7 was left too low to keep.
fn ng3() -> MissionSpec {
    MissionSpec {
        id: "ng-3".into(),
        name: "New Glenn NG-3".into(),
        description: "BlueBird 7 to 49.4°, the plane turned in orbit, as planned".into(),
        vehicle: new_glenn(NewGlenn::Uprated),
        payload: bluebird_block2(),
        site: lc36(),
        launch_time: "2026-04-19T11:25:00Z".into(),
        // Space Force tracking at SECO-1 (McDowell): 154 x 494 km at 36.1°.
        orbit: TargetOrbit {
            perigee_km: 154.0,
            apogee_km: 494.0,
            inclination_deg: 36.1,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: false,
        },
        upper_recovery: None,
        // Blue Origin gives no position for Jacklyn this time and lists no boostback: the ship
        // waits where the booster comes down on its own. The landing burn lit three engines at
        // T+8:45, shut the outer two at T+9:03, and the last one hovered the booster down to
        // touchdown at T+9:23. Here the three brake at their lowest setting and hand over at
        // 45 m/s, and the last engine flies 19 s of the 20. The entry burn matches the flight's
        // but the booster falls more slowly after it, lighting the landing burn 13 s late, so its
        // three engines need only 13 s of the 18.
        side_recovery: Vec::new(),
        recovery: Some(BoosterRecovery {
            target: LandingTarget::DroneShip {
                name: "Jacklyn".into(),
                downrange_km: None,
            },
            reserve_kg: 145_000.0,
            flip_time: 13.0,
            boostback_engines: 3,
            boostback_pitch_deg: 0.0,
            boostback_throttle: 1.0,
            entry_burn: Some(EntryBurn {
                engines: 3,
                throttle: 1.0,
                start_km: 76.0,
                // Down to 950 m/s takes the flown 31 s.
                end_speed: 950.0,
            }),
            landing_engines: 1,
            landing_throttle: 0.53,
            landing_ignition: Some(LandingIgnition {
                engines: 3,
                throttle: 0.4,
                handover_speed: 45.0,
                then: None,
            }),
        }),
        // Blue Origin's timeline: SES-2 at T+1:09:41 for 68 s, onto 460 km circular at 49.4°.
        burns: vec![BurnPlan {
            name: "SES-2".into(),
            trigger: BurnTrigger::At { t: 4_181.0 },
            goal: BurnGoal::Orbit {
                perigee_km: 460.0,
                apogee_km: 460.0,
                inclination_deg: 49.4,
            },
            throttle: 1.0,
            engines: None,
        }],
        // Spacecraft separation at T+1:15:44.
        deploy_time: Some(4_544.0),
        deploy_duration: 0.0,
        // A 12 s deorbit burn from T+2:49:12; GS2 came down at T+3:05:08.
        disposal: Some(BurnPlan {
            name: "Disposal burn".into(),
            trigger: BurnTrigger::At { t: 10_152.0 },
            goal: BurnGoal::LowerPerigee { km: -940.0 },
            throttle: 1.0,
            engines: None,
        }),
        duration: 11_400.0,
        weather: weather("ng-3"),
        landing_weather: None,
        published: published("ng-3"),
    }
}

/// The sounding released nearest each launch, from NOAA's IGRA2 archive (scripts/sounding.py).
/// Cape Canaveral's own releases have a gap through April and May 2026; Tampa Bay's fill it.
/// Where Starship comes home to: the arms of OLP-2's tower. The height is where the engines are
/// when the arms close on it, an estimate.
fn olp2_tower(height: f64) -> LandingTarget {
    let site = starbase_olp2();
    LandingTarget::Tower {
        name: "OLP-2 tower".into(),
        lat: site.lat,
        lon: site.lon,
        height,
    }
}

/// Starship's fifteenth flight, the first orbital flight to bring the ship home: 26 Starlink V3
/// satellites to a 276 x 278 km orbit at 30.5°, and the ship caught by the tower it left from
/// the next day. Booster 22's catch was called off by its return checks, and it diverted to the
/// Gulf.
fn starship_flight_15() -> MissionSpec {
    MissionSpec {
        id: "starship-flight-15".into(),
        name: "Starship Flight 15".into(),
        description: "26 Starlink V3 to orbit, the ship caught at Starbase 22 hours later".into(),
        vehicle: starship(),
        payload: starlink_v3(),
        site: starbase_olp2(),
        // The Space Devs.
        launch_time: "2026-11-13T22:47:36Z".into(),
        // The ship cuts off just short of orbit, as every Starship flight has, and its insertion
        // burn at apogee raises the perigee. A 20 s burn on one Raptor (SpaceX) to the catalogued
        // 276 x 278 km leaves a -40 km perigee before it. Cutoff on the way up at this height puts
        // the apogee at the burn.
        orbit: TargetOrbit {
            perigee_km: -40.0,
            apogee_km: 278.0,
            inclination_deg: 30.5,
            insertion_km: Some(167.5),
            insertion_before_perigee: false,
            apogee_at: None,
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: false,
        },
        // SpaceX: 32 of 33 engines relit for a boostback from T+2:26 to T+3:02, and the landing
        // burn from T+6:10 to T+6:35 was flown to the automatic offshore divert point, a few km
        // off the beach (its position here is an estimate). Super Heavy lands on 13 engines,
        // then five, then the centre three. The boostback runs at the engines' lowest throttle,
        // pitched 12° below the horizon so the booster climbs only as high as comes down on time.
        recovery: Some(BoosterRecovery {
            target: LandingTarget::Splashdown {
                name: "Offshore divert".into(),
                lat: 25.99,
                lon: -97.10,
            },
            reserve_kg: 400_000.0,
            flip_time: 5.0,
            boostback_engines: 32,
            boostback_pitch_deg: -12.0,
            boostback_throttle: 0.4,
            entry_burn: None,
            landing_engines: 3,
            landing_throttle: 0.6,
            landing_ignition: Some(LandingIgnition {
                engines: 13,
                throttle: 0.6,
                handover_speed: 150.0,
                then: Some(LandingStep {
                    engines: 5,
                    handover_speed: 40.0,
                }),
            }),
        }),
        // SpaceX: three engines light, two from 5 s in and one for the last second, which only
        // settles the ship into the arms. The three's throttle and the speed one of them shuts
        // down at aren't published: 55% and 45 m/s put the steps on SpaceX's times.
        upper_recovery: Some(UpperRecovery {
            target: olp2_tower(50.0),
            landing_engines: 1,
            landing_throttle: 0.7,
            landing_ignition: Some(LandingIgnition {
                engines: 3,
                throttle: 0.55,
                handover_speed: 45.0,
                then: Some(LandingStep {
                    engines: 2,
                    handover_speed: 3.0,
                }),
            }),
            // SpaceX: upright 2 s after the landing burn lights, from falling 8° nose down.
            flip_rate_deg: 45.0,
        }),
        side_recovery: Vec::new(),
        // The throttle of both burns in orbit is unpublished: this much takes the 20 s SpaceX
        // gives the insertion, and the deorbit burn then lasts the 10 s it gives.
        burns: vec![BurnPlan {
            name: "Orbital insertion".into(),
            trigger: BurnTrigger::Apogee,
            goal: BurnGoal::Orbit {
                perigee_km: 276.0,
                apogee_km: 278.0,
                inclination_deg: 30.5,
            },
            throttle: 0.57,
            engines: Some(1),
        }],
        // SpaceX: the first at T+35:01, the last at T+1:17:40.
        deploy_time: Some(2_101.0),
        deploy_duration: 2_559.0,
        // SpaceX: a 10 s burn from T+21:35:57, after three return checks over Hawaii and Chile.
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::At { t: 77_757.0 },
            goal: BurnGoal::LowerPerigee { km: 80.0 },
            throttle: 0.57,
            engines: Some(1),
        }),
        duration: 81_300.0,
        weather: weather("starship-flight-15"),
        // Brownsville's sonde nearest the catch, 1.7 h after it.
        landing_weather: weather("starship-flight-15-landing"),
        published: published("starship-flight-15"),
    }
}

/// BlackSky's third-generation imaging satellite: 138 kg (McDowell's catalog), 1.5 m tall on its
/// 1 m bus (BlackSky). Its arrays and drag are estimates.
pub fn blacksky_gen3() -> PayloadSpec {
    PayloadSpec {
        id: "blacksky-gen-3".into(),
        name: "BlackSky Gen-3".into(),
        operator: "BlackSky".into(),
        mass: 138.0,
        count: 1,
        adapter_mass: 0.0,
        size: [1.0, 1.0, 1.5],
        drag_area: 2.0,
        drag_cd: 2.2,
        separation_speed: 0.5,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// JAXA's RAISE-4 technology demonstrator: about 110 kg, 0.79 by 1.0 by 1.01 m (JAXA).
pub fn raise4() -> PayloadSpec {
    PayloadSpec {
        id: "raise-4".into(),
        name: "RAISE-4".into(),
        operator: "JAXA".into(),
        mass: 110.0,
        count: 1,
        adapter_mass: 0.0,
        size: [0.79, 1.0, 1.01],
        drag_area: 1.5,
        drag_cd: 2.2,
        separation_speed: 0.5,
        propulsion: None,
        operational_altitude_km: None,
        shape: PayloadShape::Satellite,
    }
}

/// Electron loaded for one mission: Rocket Lab fills the kick stage for the burns it has to make.
fn electron_with_kick(propellant: f64) -> VehicleSpec {
    let mut v = electron();
    v.stages[2].propellant = propellant;
    v
}

/// A Curie burn raising the perigee, lit when Rocket Lab's timeline lights it. Its orbit puts apogee
/// mid-burn, where a burn this long wastes least.
fn circularise(t: f64, km: f64) -> BurnPlan {
    BurnPlan {
        name: "Curie burn".into(),
        trigger: BurnTrigger::At { t },
        goal: BurnGoal::RaisePerigee { km },
        throttle: 1.0,
        engines: None,
    }
}

fn electron_f60() -> MissionSpec {
    MissionSpec {
        id: "electron-f60".into(),
        name: "Fasten Your Space Belts".into(),
        description:
            "BlackSky's first Gen-3 satellite from Māhia to 470 km at 59°, the orbit rounded off by the kick stage"
                .into(),
        // Curie burns from T+51:20 to T+54:43 to raise the perigee by 290 km, about 84 m/s:
        // 120 N does that in 203 s with some 290 kg in tow, the satellite and about 155 kg of
        // kick stage.
        vehicle: electron_with_kick(115.0),
        payload: blacksky_gen3(),
        site: lc1b(),
        // Rocket Lab's launch-safety notice planned T−0 for 23:17:40 UTC, and it flew then.
        launch_time: "2025-02-18T23:17:40Z".into(),
        orbit: TargetOrbit {
            // The second stage's catalogued orbit (McDowell).
            perigee_km: 175.0,
            apogee_km: 474.0,
            inclination_deg: 59.0,
            insertion_km: None,
            insertion_before_perigee: false,
            // The middle of the Curie burn.
            apogee_at: Some(3_181.5),
            raan_deg: None,
            // Rocket Lab's launch-safety notice puts the first stage down in its first hazard
            // area: flown along 149°, it comes down in the middle of it, where along the plane
            // (140.5°) it would come down some 55 km east of it.
            launch_azimuth_deg: Some(149.0),
            first_stage_drop: None,
            northbound: false,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        // BlackSky's orbit as catalogued after deployment: 466 x 476 km.
        burns: vec![circularise(3_080.0, 466.0)],
        // "About T+55:28" (Rocket Lab).
        deploy_time: Some(3_328.0),
        deploy_duration: 0.0,
        disposal: None,
        duration: 5_400.0,
        weather: weather("electron-f60"),
        landing_weather: None,
        published: published("electron-f60"),
    }
}

fn electron_f77() -> MissionSpec {
    MissionSpec {
        id: "electron-f77".into(),
        name: "RAISE and Shine".into(),
        description: "JAXA's RAISE-4 from Māhia to a 540 km sun-synchronous orbit, the kick stage raising the perigee"
            .into(),
        // Curie burns from T+51:43 to T+53:54 to raise the perigee by 264 km, about 75 m/s: some
        // 210 kg in tow, the satellite and about 100 kg of kick stage. Rocket Lab flew this one's
        // stages harder at the end: MECO 7 s and SECO 6 s sooner than 'Fasten Your Space Belts'
        // for a heavier climb to a higher orbit. It went supersonic 6 s later, which this doesn't
        // reproduce.
        vehicle: {
            let mut v = electron_with_kick(61.0);
            v.flight_profile.max_accel_g = 3.9;
            v.flight_profile.upper_max_accel_g = 2.03;
            v
        },
        payload: raise4(),
        site: lc1b(),
        launch_time: "2025-12-14T03:09:00Z".into(),
        orbit: TargetOrbit {
            // The second stage's catalogued orbit (McDowell); RAISE-4's is 0.05° steeper, a turn
            // the kick stage made that isn't modelled.
            perigee_km: 263.0,
            apogee_km: 547.0,
            inclination_deg: 97.48,
            insertion_km: None,
            insertion_before_perigee: false,
            apogee_at: Some(3_168.5),
            raan_deg: None,
            launch_azimuth_deg: None,
            first_stage_drop: None,
            northbound: false,
        },
        recovery: None,
        upper_recovery: None,
        side_recovery: Vec::new(),
        // RAISE-4 as catalogued after deployment: 527 x 545 km.
        burns: vec![circularise(3_103.0, 527.0)],
        // "About T+54:44" (Rocket Lab); JAXA timed it at T+54:37.
        deploy_time: Some(3_277.0),
        deploy_duration: 0.0,
        disposal: None,
        duration: 5_400.0,
        weather: weather("electron-f77"),
        landing_weather: None,
        published: published("electron-f77"),
    }
}

fn weather(id: &str) -> Option<Sounding> {
    let json = match id {
        "starlink-10-50" => include_str!("../data/weather/starlink-10-50.json"),
        "starlink-6-100" => include_str!("../data/weather/starlink-6-100.json"),
        "starlink-17-52" => include_str!("../data/weather/starlink-17-52.json"),
        "starlink-15-18" => include_str!("../data/weather/starlink-15-18.json"),
        "amazon-leo-la-05" => include_str!("../data/weather/amazon-leo-la-05.json"),
        "amazon-leo-la-06" => include_str!("../data/weather/amazon-leo-la-06.json"),
        "amazon-leo-la-07" => include_str!("../data/weather/amazon-leo-la-07.json"),
        "amazon-leo-la-08" => include_str!("../data/weather/amazon-leo-la-08.json"),
        "amazon-leo-kf-02" => include_str!("../data/weather/amazon-leo-kf-02.json"),
        "amazon-leo-kf-03" => include_str!("../data/weather/amazon-leo-kf-03.json"),
        "amazon-leo-le-01" => include_str!("../data/weather/amazon-leo-le-01.json"),
        "amazon-leo-le-02" => include_str!("../data/weather/amazon-leo-le-02.json"),
        "vulcan-cert-1" => include_str!("../data/weather/vulcan-cert-1.json"),
        "amazon-leo-lv-01" => include_str!("../data/weather/amazon-leo-lv-01.json"),
        // The Cape's sonde nearest NG-2 burst at 22.8 km, past max-Q.
        "ng-2" => include_str!("../data/weather/ng-2.json"),
        "ng-3" => include_str!("../data/weather/ng-3.json"),
        "echostar-xxv" => include_str!("../data/weather/echostar-xxv.json"),
        "sxm-11" => include_str!("../data/weather/sxm-11.json"),
        "cygnus-ng-24" => include_str!("../data/weather/cygnus-ng-24.json"),
        "crew-12" => include_str!("../data/weather/crew-12.json"),
        "crs-34" => include_str!("../data/weather/crs-34.json"),
        // Kagoshima's sonde 2.3 h before ALOS-4 burst at 20.9 km, past max-Q; the next to reach
        // higher went up 9.6 h after it.
        "alos-4" => include_str!("../data/weather/alos-4.json"),
        "htv-x1" => include_str!("../data/weather/htv-x1.json"),
        "viasat-3-f3" => include_str!("../data/weather/viasat-3-f3.json"),
        "roman" => include_str!("../data/weather/roman.json"),
        "starship-flight-15" => include_str!("../data/weather/starship-flight-15.json"),
        "starship-flight-15-landing" => include_str!("../data/weather/starship-flight-15-landing.json"),
        "electron-f60" => include_str!("../data/weather/electron-f60.json"),
        "electron-f77" => include_str!("../data/weather/electron-f77.json"),
        _ => return None,
    };
    Some(serde_json::from_str(json).expect("weather data is valid"))
}

/// The launch providers' timelines for the presets, as flown where the provider updated it and as
/// planned otherwise. Only what the simulation predicts: payload release, burns the mission
/// schedules by the clock and burns at an apogee the mission places (`apogee_at`) happen when
/// they're told to.
fn published(id: &str) -> Option<PublishedTimeline> {
    let (source, events): (&str, &[(&str, f64)]) = match id {
        "starlink-10-50" => (
            "SpaceX",
            &[
                ("maxq", 71.0),
                ("meco", 146.0),
                ("stageSep", 149.0),
                ("ses1", 156.0),
                ("fairingSep", 179.0),
                ("entryBurn", 360.0),
                ("entryBurnEnd", 382.0),
                ("landingBurn", 476.0),
                ("landing", 499.0),
                ("seco1", 520.0),
                ("burnEnd", 3_251.0),
            ],
        ),
        "starlink-6-100" => (
            "SpaceX",
            &[
                ("maxq", 72.0),
                ("meco", 144.0),
                ("stageSep", 148.0),
                ("ses1", 156.0),
                ("fairingSep", 177.0),
                ("entryBurn", 368.0),
                ("entryBurnEnd", 394.0),
                ("landingBurn", 475.0),
                ("landing", 500.0),
                ("seco1", 520.0),
                ("burnEnd", 3_234.0),
            ],
        ),
        "starlink-17-52" => (
            "SpaceX",
            &[
                ("maxq", 68.0),
                ("meco", 145.0),
                ("stageSep", 149.0),
                ("ses1", 156.0),
                ("fairingSep", 177.0),
                ("entryBurn", 359.0),
                ("entryBurnEnd", 382.0),
                ("landingBurn", 477.0),
                ("landing", 499.0),
                ("seco1", 520.0),
                ("burnEnd", 3_158.0),
            ],
        ),
        "starlink-15-18" => (
            "SpaceX",
            &[
                ("maxq", 68.0),
                ("meco", 146.0),
                ("stageSep", 149.0),
                ("ses1", 156.0),
                ("fairingSep", 178.0),
                ("entryBurn", 361.0),
                ("entryBurnEnd", 384.0),
                ("landingBurn", 478.0),
                ("landing", 500.0),
                ("seco1", 519.0),
                ("burnEnd", 3_188.0),
            ],
        ),
        // ULA gave the same plan for all four.
        "amazon-leo-la-05" | "amazon-leo-la-06" | "amazon-leo-la-07" | "amazon-leo-la-08" => (
            "ULA",
            &[
                ("mach1", 34.9),
                ("maxq", 52.8),
                ("sideBoosterSep", 106.6),
                ("fairingSep", 185.2),
                ("meco", 261.9),
                ("stageSep", 267.9),
                ("ses1", 277.9),
                ("seco1", 1_101.0),
                ("burnEnd", 3_302.3),
            ],
        ),
        "amazon-leo-kf-02" => (
            "SpaceX",
            &[
                ("maxq", 72.0),
                ("meco", 145.0),
                ("stageSep", 149.0),
                ("ses1", 157.0),
                ("fairingSep", 210.0),
                ("entryBurn", 361.0),
                ("entryBurnEnd", 387.0),
                ("landingBurn", 462.0),
                ("landing", 493.0),
                ("seco1", 511.0),
                ("burnEnd", 3_166.0),
            ],
        ),
        "amazon-leo-kf-03" => (
            "SpaceX",
            &[
                ("maxq", 72.0),
                ("meco", 145.0),
                ("stageSep", 148.0),
                ("ses1", 156.0),
                ("fairingSep", 205.0),
                ("entryBurn", 369.0),
                ("entryBurnEnd", 395.0),
                ("landingBurn", 468.0),
                ("landing", 498.0),
                ("seco1", 510.0),
                ("burnEnd", 3_173.0),
            ],
        ),
        // Arianespace gives the second Vinci burn only to the minute.
        "amazon-leo-le-01" => (
            "Arianespace",
            &[
                ("sideBoosterSep", 145.0),
                ("fairingSep", 191.0),
                ("stageSep", 463.0),
                ("ses1", 472.0),
                ("burn", 4_260.0),
            ],
        ),
        "amazon-leo-le-02" => (
            "Arianespace",
            &[
                ("sideBoosterSep", 143.0),
                ("fairingSep", 194.0),
                ("stageSep", 466.0),
                ("ses1", 474.0),
                ("burn", 4_260.0),
            ],
        ),
        "sxm-11" => (
            "SpaceX",
            &[
                ("maxq", 76.0),
                ("meco", 148.0),
                ("stageSep", 152.0),
                ("ses1", 160.0),
                ("fairingSep", 207.0),
                ("entryBurn", 369.0),
                ("entryBurnEnd", 396.0),
                ("landingBurn", 488.0),
                ("landing", 510.0),
                ("seco1", 485.0),
                ("burnEnd", 1_603.0),
            ],
        ),
        "cygnus-ng-24" => (
            "SpaceX",
            &[
                ("maxq", 68.0),
                ("meco", 133.0),
                ("stageSep", 136.0),
                ("ses1", 144.0),
                ("boostback", 149.0),
                ("fairingSep", 173.0),
                ("boostbackEnd", 200.0),
                ("entryBurn", 370.0),
                ("entryBurnEnd", 389.0),
                ("landingBurn", 447.0),
                ("landing", 474.0),
                ("seco1", 513.0),
            ],
        ),
        // SpaceX's max-Q at T+1:12 falls inside the 20.5 kPa hold (T+0:44 to T+1:24 here), where
        // the peak has no one time.
        "crew-12" => (
            "SpaceX",
            &[
                ("meco", 144.0),
                ("stageSep", 147.0),
                ("ses1", 155.0),
                ("boostback", 161.0),
                ("boostbackEnd", 207.0),
                ("entryBurn", 380.0),
                ("entryBurnEnd", 393.0),
                ("landingBurn", 437.0),
                ("landing", 462.0),
                ("seco1", 527.0),
            ],
        ),
        "crs-34" => (
            "SpaceX",
            &[
                ("maxq", 68.0),
                ("meco", 137.0),
                ("stageSep", 138.0),
                ("ses1", 146.0),
                ("boostback", 151.0),
                ("entryBurn", 379.0),
                ("entryBurnEnd", 391.0),
                ("landingBurn", 452.0),
                ("landing", 462.0),
                ("seco1", 510.0),
            ],
        ),
        // JAXA's launch-day sequence (quick-look), and its 19 October plan for the deorbit burn.
        // As flown, from JAXA's report to MEXT.
        "alos-4" => (
            "JAXA",
            &[
                ("sideBoosterSep", 116.0),
                ("fairingSep", 207.0),
                ("meco", 300.0),
                ("stageSep", 308.0),
                ("ses1", 321.0),
                ("seco1", 973.0),
                ("burnEnd", 6_393.0),
            ],
        ),
        "htv-x1" => (
            "JAXA",
            &[
                ("sideBoosterSep", 117.0),
                ("fairingSep", 176.0),
                ("meco", 293.0),
                ("stageSep", 300.0),
                ("ses1", 313.0),
                ("seco1", 826.0),
                // Not the deorbit burn's cutoff: it opens in idle mode, which isn't simulated.
            ],
        ),
        "vulcan-cert-1" => (
            "ULA",
            &[
                ("mach1", 69.9),
                ("maxq", 76.1),
                ("meco", 298.9),
                ("stageSep", 305.0),
                ("ses1", 314.9),
                ("fairingSep", 323.0),
                ("seco1", 945.4),
                ("burnEnd", 2_857.0),
                ("burnEnd", 4_723.8),
            ],
        ),
        "amazon-leo-lv-01" => (
            "ULA",
            &[
                ("mach1", 37.1),
                ("maxq", 54.7),
                ("sideBoosterSep", 96.6),
                ("meco", 297.1),
                ("stageSep", 303.1),
                ("ses1", 313.1),
                ("fairingSep", 321.1),
                ("seco1", 1_018.4),
                ("burnEnd", 3_962.5),
                ("burnEnd", 6_912.8),
            ],
        ),
        "ng-2" => (
            "Blue Origin",
            &[
                ("maxq", 95.0),
                ("meco", 185.0),
                ("stageSep", 189.0),
                ("ses1", 197.0),
                ("fairingSep", 230.0),
                ("entryBurn", 408.0),
                ("landingBurn", 507.0),
                ("landing", 549.0),
                ("seco1", 773.0),
                ("burnEnd", 1_604.0),
            ],
        ),
        "ng-3" => (
            "Blue Origin",
            &[
                ("maxq", 96.0),
                ("meco", 185.0),
                ("stageSep", 189.0),
                ("ses1", 196.0),
                ("fairingSep", 222.0),
                ("entryBurn", 426.0),
                ("entryBurnEnd", 457.0),
                ("landingBurn", 525.0),
                ("landingHandover", 543.0),
                ("landing", 563.0),
                ("seco1", 781.0),
                ("burnEnd", 4_249.0),
                ("burnEnd", 10_164.0),
            ],
        ),
        // SpaceX gives the side boosters' times once for both, as they fly them together.
        "viasat-3-f3" => (
            "SpaceX",
            &[
                ("maxq", 69.0),
                ("beco", 141.0),
                ("sideBoosterSep", 145.0),
                ("boostback", 161.0),
                ("boostback", 161.0),
                ("boostbackEnd", 227.0),
                ("boostbackEnd", 227.0),
                ("meco", 230.0),
                ("stageSep", 234.0),
                ("ses1", 241.0),
                ("fairingSep", 257.0),
                ("entryBurn", 388.0),
                ("entryBurn", 388.0),
                ("entryBurnEnd", 404.0),
                ("entryBurnEnd", 404.0),
                ("landingBurn", 461.0),
                ("landingBurn", 461.0),
                ("landing", 478.0),
                ("landing", 478.0),
                ("seco1", 493.0),
                ("burn", 1_565.0),
                ("burnEnd", 1_653.0),
                ("burn", 17_267.0),
                ("burnEnd", 17_310.0),
            ],
        ),
        "roman" => (
            "SpaceX",
            &[
                ("maxq", 68.0),
                ("beco", 144.0),
                ("sideBoosterSep", 147.0),
                ("boostback", 163.0),
                ("boostback", 163.0),
                ("boostbackEnd", 228.0),
                ("boostbackEnd", 228.0),
                ("meco", 231.0),
                ("stageSep", 234.0),
                ("ses1", 240.0),
                ("fairingSep", 255.0),
                ("entryBurn", 379.0),
                ("entryBurn", 379.0),
                ("entryBurnEnd", 389.0),
                ("entryBurnEnd", 389.0),
                ("landingBurn", 443.0),
                ("landingBurn", 443.0),
                ("landing", 460.0),
                ("landing", 460.0),
                ("seco1", 508.0),
                ("burn", 1_473.0),
                ("burnEnd", 1_592.0),
            ],
        ),
        "starship-flight-15" => (
            "SpaceX",
            &[
                ("meco", 139.0),
                ("stageSep", 141.0),
                ("ses1", 141.0),
                ("boostback", 146.0),
                ("boostbackEnd", 182.0),
                ("landingBurn", 370.0),
                ("landing", 395.0),
                ("seco1", 489.0),
                ("burn", 1_570.0),
                ("burnEnd", 1_590.0),
                ("burn", 77_757.0),
                ("burnEnd", 77_767.0),
                ("entry", 79_846.0),
                ("transonic", 80_974.0),
                ("subsonic", 81_013.0),
                ("landingBurn", 81_136.0),
                ("landingFlip", 81_138.0),
                // Super Heavy's two, untimed.
                ("landingHandover", f64::NAN),
                ("landingHandover", f64::NAN),
                ("landingHandover", 81_141.0),
                ("landingHandover", 81_147.0),
                ("landing", 81_148.0),
            ],
        ),
        // Rocket Lab's press kits. "Vehicle supersonic" is Mach 1; the kick stage's release is the
        // second separation.
        "electron-f60" => (
            "Rocket Lab",
            &[
                ("mach1", 57.0),
                ("maxq", 69.0),
                ("meco", 158.0),
                ("stageSep", 161.0),
                ("ses1", 164.0),
                ("fairingSep", 212.0),
                ("jettison", 394.0),
                ("seco1", 551.0),
                ("stageSep", 555.0),
                ("burn", 3_080.0),
                ("burnEnd", 3_283.0),
            ],
        ),
        "electron-f77" => (
            "Rocket Lab",
            &[
                ("mach1", 63.0),
                ("maxq", 70.0),
                ("meco", 151.0),
                ("stageSep", 155.0),
                ("ses1", 158.0),
                ("fairingSep", 192.0),
                ("jettison", 389.0),
                ("seco1", 545.0),
                ("stageSep", 549.0),
                ("burn", 3_103.0),
                ("burnEnd", 3_234.0),
            ],
        ),
        _ => return None,
    };
    Some(PublishedTimeline::new(source, liftoff_on_clock(id), events))
}

/// Where liftoff falls on the provider's clock, s. ULA's starts when the solids light and its
/// timelines give liftoff (thrust past weight) about a second later, flight by flight; the others
/// count from liftoff.
fn liftoff_on_clock(id: &str) -> f64 {
    match id {
        "vulcan-cert-1" => 1.1,
        "amazon-leo-lv-01" => 0.9,
        id if id.starts_with("amazon-leo-la-") => 1.0,
        _ => 0.0,
    }
}

pub fn mission(id: &str) -> Option<MissionSpec> {
    missions().into_iter().find(|m| m.id == id)
}

/// Everything the web app offers to pick from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub missions: Vec<MissionSpec>,
    pub vehicles: Vec<VehicleSpec>,
    pub payloads: Vec<PayloadSpec>,
    pub sites: Vec<LaunchSite>,
    pub engines: Vec<EngineSpec>,
    pub strap_ons: Vec<SideBoosterSpec>,
}

pub fn catalog() -> Catalog {
    Catalog {
        missions: missions(),
        vehicles: vehicles(),
        payloads: payloads(),
        sites: sites(),
        engines: engines(),
        strap_ons: strap_ons(),
    }
}
