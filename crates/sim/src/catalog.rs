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
        throttle_min: 0.40,
        throttle_max: 1.0,
    }
}

pub fn merlin_vac() -> EngineSpec {
    EngineSpec {
        name: "Merlin Vacuum".into(),
        thrust_vac: 981_000.0,
        thrust_sl: None,
        isp_vac: 348.0,
        throttle_min: 0.39,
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
                // Including legs, grid fins and interstage.
                dry_mass: 25_600.0,
                propellant: 411_000.0,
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
            mass: 1_900.0,
            diameter: 5.2,
            length: 13.1,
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
        booster_descent_drag: Some(DragCurve {
            points: vec![
                [0.0, 0.85],
                [0.8, 0.95],
                [1.0, 1.2],
                [1.5, 1.35],
                [3.0, 1.30],
                [6.0, 1.25],
            ],
        }),
        booster_lift_to_drag: 0.2,
        flight_profile: FlightProfile {
            pitch_kick_time: 11.0,
            pitch_kick_duration: 8.0,
            throttle_schedule: vec![[46.0, 0.80], [72.0, 1.0]],
            max_accel_g: 5.0,
            upper_max_accel_g: 6.0,
            meco_altitude_km: 68.0,
            separation_delay: 3.0,
            ignition_delay: 8.0,
            fairing_separation_km: 112.0,
            separation_dv: 1.5,
        },
    }
}

pub fn starlink_v2_mini() -> PayloadSpec {
    PayloadSpec {
        id: "starlink-v2-mini".into(),
        name: "Starlink V2 Mini".into(),
        operator: "SpaceX".into(),
        mass: 800.0,
        count: 21,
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
        operational_altitude_km: Some(530.0),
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

fn falcon9_recovery(ship: &str) -> BoosterRecovery {
    BoosterRecovery {
        target: LandingTarget::DroneShip {
            name: ship.into(),
            downrange_km: None,
        },
        reserve_kg: 24_000.0,
        boostback_engines: 3,
        entry_burn: Some(EntryBurn {
            engines: 3,
            start_km: 62.0,
            end_speed: 1_300.0,
        }),
        landing_engines: 1,
        landing_throttle: 0.75,
    }
}

pub fn missions() -> Vec<MissionSpec> {
    vec![MissionSpec {
        id: "starlink-6".into(),
        name: "Starlink Group 6".into(),
        description: "Falcon 9 from Cape Canaveral to a 43° shell, booster on a drone ship".into(),
        vehicle: falcon9(),
        payload: starlink_v2_mini(),
        site: slc40(),
        launch_time: "2025-06-01T12:00:00Z".into(),
        orbit: TargetOrbit {
            perigee_km: 200.0,
            apogee_km: 290.0,
            inclination_deg: 43.0,
            insertion_km: None,
            northbound: true,
        },
        recovery: Some(falcon9_recovery("A Shortfall of Gravitas")),
        burns: vec![BurnPlan {
            name: "SES-2".into(),
            trigger: BurnTrigger::Apogee,
            goal: BurnGoal::RaisePerigee { km: 280.0 },
            throttle: 1.0,
        }],
        deploy_time: None,
        disposal: Some(BurnPlan {
            name: "Deorbit burn".into(),
            trigger: BurnTrigger::Apogee,
            goal: BurnGoal::LowerPerigee { km: -50.0 },
            throttle: 1.0,
        }),
        duration: 3.0 * 3600.0,
    }]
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
