//! Built-in vehicles, payloads, launch sites and missions.
//!
//! Numbers are from published specifications where they exist (SpaceX's vehicle pages and user's
//! guides, FCC filings) and otherwise from careful public estimates; comments say which.

use crate::mission::{
    BoosterRecovery, BurnGoal, BurnPlan, BurnTrigger, EntryBurn, LandingTarget, LaunchSite, MissionSpec, TargetOrbit,
};
use crate::vehicle::{
    DragCurve, ElectricPropulsion, EngineSpec, FairingSpec, FlightProfile, PayloadSpec, SideBoosterSpec, StageSpec,
    VehicleSpec,
};
use serde::Serialize;

pub fn merlin_1d() -> EngineSpec {
    EngineSpec {
        name: "Merlin 1D".into(),
        // SpaceX: 7,607 kN at sea level and 8,227 kN in vacuum for nine engines.
        thrust_vac: 914_100.0,
        thrust_sl: Some(845_200.0),
        isp_vac: 311.0,
        // Falcon user's guide (2025): 845 kN down to 482 kN at sea level.
        throttle_min: 0.57,
        throttle_max: 1.0,
    }
}

pub fn merlin_vac() -> EngineSpec {
    EngineSpec {
        name: "Merlin Vacuum".into(),
        thrust_vac: 981_000.0,
        thrust_sl: None,
        isp_vac: 348.0,
        // Falcon user's guide (2025): 981 kN down to 626 kN.
        throttle_min: 0.64,
        throttle_max: 1.0,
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
            },
            StageSpec {
                name: "Falcon 9 second stage".into(),
                dry_mass: 4_000.0,
                propellant: 107_500.0,
                engine: merlin_vac(),
                engine_count: 1,
                diameter: 3.66,
                length: 13.8,
            },
        ],
        side_boosters: None,
        fairing: FairingSpec {
            mass: 1_750.0,
            diameter: 5.2,
            length: 13.2,
            encloses_upper_stage: false,
            recovered: true,
        },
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
        flight_profile: FlightProfile {
            pitch_kick_time: 11.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: None,
            booster_guidance_after: None,
            throttle_schedule: Vec::new(),
            max_accel_g: 5.0,
            max_accel_g_with_fairing: None,
            upper_max_accel_g: 6.0,
            meco_altitude_km: 63.0,
            // SpaceX timelines: MECO, separation 3 s later, second-stage ignition 7 s after that.
            separation_delay: 3.0,
            ignition_delay: 7.0,
            // Falcon user's guide: jettison once free-molecular heating is below 1,135 W/m².
            fairing_heating_limit: 1_135.0,
            separation_dv: 1.5,
        },
    }
}

pub fn rd180() -> EngineSpec {
    EngineSpec {
        name: "RD-180".into(),
        // Atlas V user's guide: 3,827 kN at sea level, 4,152 kN in vacuum, 311.3 / 337.8 s.
        thrust_vac: 4_152_000.0,
        thrust_sl: Some(3_827_000.0),
        isp_vac: 337.8,
        throttle_min: 0.47,
        throttle_max: 1.0,
    }
}

pub fn rl10c_1_1() -> EngineSpec {
    EngineSpec {
        name: "RL10C-1-1".into(),
        // L3Harris: 106.0 kN (23,825 lbf), 453.8 s. It doesn't throttle.
        thrust_vac: 106_000.0,
        thrust_sl: None,
        isp_vac: 453.8,
        throttle_min: 1.0,
        throttle_max: 1.0,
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
            thrust_vac: 1_649_600.0,
            // 1.49 m nozzle exit: 178 kN less at sea level.
            thrust_sl: Some(1_472_100.0),
            isp_vac: 276.1,
            throttle_min: 1.0,
            throttle_max: 1.0,
        },
        diameter: 1.6,
        length: 20.1,
        thrust_curve: CURVE.iter().map(|[t, lbf]| [t / 108.0, lbf / 376.0]).collect(),
        cant_deg: 3.0,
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
            },
        ],
        side_boosters: Some(gem63(5)),
        fairing: FairingSpec {
            // The medium fairing (4,003 kg) and the Centaur forward load reactor (275 kg) that
            // goes with it.
            mass: 4_278.0,
            diameter: 5.4,
            length: 23.4,
            encloses_upper_stage: true,
            recovered: false,
        },
        // No published curve: the same generic shape as Falcon 9's, on the 5.4 m fairing.
        ascent_drag: falcon9().ascent_drag,
        booster_descent_drag: None,
        booster_lift_to_drag: 0.0,
        // ULA doesn't publish the 551's pitch program or RD-180 throttle profile. These are
        // solved together so Amazon Leo 7, carrying ULA's payload figure, reaches max-Q at
        // T+0:53, separates its fairing at T+3:05, cuts off the booster at T+4:22 and the
        // Centaur at T+18:21. With them the model also matches the fact sheet's capacity:
        // 18,510 kg to a 400 km circular orbit at 28.5° leaves the Centaur about its 2.33-sigma
        // reserve. Holding the core at full thrust beside the solids instead overshoots both by
        // about 1.5 t, and reaches max-Q 15 s early.
        flight_profile: FlightProfile {
            pitch_kick_time: 6.0,
            pitch_kick_duration: 8.0,
            pitch_kick_deg: Some(5.0),
            // User's guide: closed-loop steering 6 s after the first solids are jettisoned.
            booster_guidance_after: Some(6.0),
            throttle_schedule: vec![[8.0, 0.5], [40.0, 0.75], [80.0, 1.0]],
            // Up to 4.6 g near burnout; 2.5 g while the fairing is still on.
            max_accel_g: 4.6,
            max_accel_g_with_fairing: Some(2.5),
            upper_max_accel_g: 6.0,
            // Unused: the pitch-over is given.
            meco_altitude_km: 120.0,
            // Amazon Leo 7: BECO T+4:22, separation T+4:28, Centaur ignition T+4:38.
            separation_delay: 6.0,
            ignition_delay: 10.0,
            fairing_heating_limit: 1_135.0,
            separation_dv: 1.0,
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
        // The dispenser stays on the Centaur.
        adapter_mass: 2_000.0,
        size: [1.8, 0.7, 0.4],
        drag_area: 4.0,
        drag_cd: 2.2,
        separation_speed: 0.3,
        // Krypton Hall thrusters, specifications unpublished.
        propulsion: None,
        operational_altitude_km: Some(630.0),
    }
}

pub fn slc40() -> LaunchSite {
    LaunchSite {
        id: "slc-40".into(),
        name: "SLC-40, Cape Canaveral".into(),
        lat: 28.561_857,
        lon: -80.577_366,
        alt: 0.0,
    }
}

pub fn lc39a() -> LaunchSite {
    LaunchSite {
        id: "lc-39a".into(),
        name: "LC-39A, Kennedy Space Center".into(),
        lat: 28.608_389,
        lon: -80.604_333,
        alt: 0.0,
    }
}

pub fn slc4e() -> LaunchSite {
    LaunchSite {
        id: "slc-4e".into(),
        name: "SLC-4E, Vandenberg".into(),
        lat: 34.632_093,
        lon: -120.610_829,
        alt: 0.0,
    }
}

pub fn slc41() -> LaunchSite {
    LaunchSite {
        id: "slc-41".into(),
        name: "SLC-41, Cape Canaveral".into(),
        lat: 28.583_468,
        lon: -80.582_876,
        alt: 0.0,
    }
}

pub fn sites() -> Vec<LaunchSite> {
    vec![slc40(), lc39a(), slc41(), slc4e()]
}

pub fn vehicles() -> Vec<VehicleSpec> {
    vec![falcon9(), atlas_v_551()]
}

pub fn payloads() -> Vec<PayloadSpec> {
    vec![starlink_v2_mini(), amazon_leo()]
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
        boostback_engines: 3,
        entry_burn: Some(EntryBurn {
            engines: 3,
            start_km: 70.0,
            end_speed: 1_000.0,
        }),
        landing_engines: 1,
        // Planned for a ~23 s landing burn, as the timelines give.
        landing_throttle: 0.65,
    }
}

/// A Starlink mission as SpaceX flies them since 2025: SECO-1 at the perigee of a low transfer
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
                insertion_km: Some(perigee_km),
                northbound: self.northbound,
            },
            recovery: Some(falcon9_recovery(self.ship, self.ship_downrange_km)),
            burns: vec![BurnPlan {
                name: "SES-2".into(),
                trigger: BurnTrigger::Apogee,
                goal: BurnGoal::RaisePerigee {
                    km: self.deploy_perigee_km,
                },
                throttle: 1.0,
            }],
            deploy_time: Some(self.deploy_time),
            // The stack goes all at once.
            deploy_duration: 0.0,
            disposal: Some(BurnPlan {
                name: "Deorbit burn".into(),
                trigger: BurnTrigger::At { t: self.deorbit_time },
                goal: BurnGoal::LowerPerigee { km: -50.0 },
                throttle: 1.0,
            }),
            duration: 3.0 * 3600.0,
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
                northbound: true,
            },
            recovery: None,
            burns: Vec::new(),
            // Amazon Leo 7: deployment from T+21:10 to T+37:41, the Centaur's second burn at
            // T+54:53 for 9 s, which is about what it takes to bring the perigee down to -140 km.
            deploy_time: Some(1_270.0),
            deploy_duration: 2_261.0 - 1_270.0,
            disposal: Some(BurnPlan {
                name: "Disposal burn".into(),
                trigger: BurnTrigger::At { t: 3_293.0 },
                goal: BurnGoal::LowerPerigee { km: -140.0 },
                throttle: 1.0,
            }),
            duration: 2.5 * 3600.0,
        }
    }
}

/// Missions flown in 2026. Times, orbits and recovery positions are from SpaceX's mission pages,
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
    .collect()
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
}

pub fn catalog() -> Catalog {
    Catalog {
        missions: missions(),
        vehicles: vehicles(),
        payloads: payloads(),
        sites: sites(),
    }
}
