//! Built-in vehicles, payloads, launch sites and missions.
//!
//! Numbers are from published specifications where they exist (SpaceX's vehicle pages and user's
//! guides, FCC filings) and otherwise from careful public estimates; comments say which.

use crate::mission::{
    BoosterRecovery, BurnGoal, BurnPlan, BurnTrigger, EntryBurn, LandingTarget, LaunchSite, MissionSpec, TargetOrbit,
};
use crate::vehicle::{
    DragCurve, ElectricPropulsion, EngineSpec, FairingSpec, FlightProfile, PayloadSpec, StageSpec, VehicleSpec,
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
            throttle_schedule: Vec::new(),
            max_accel_g: 5.0,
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

pub fn sites() -> Vec<LaunchSite> {
    vec![slc40(), lc39a(), slc4e()]
}

pub fn vehicles() -> Vec<VehicleSpec> {
    vec![falcon9()]
}

pub fn payloads() -> Vec<PayloadSpec> {
    vec![starlink_v2_mini()]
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
