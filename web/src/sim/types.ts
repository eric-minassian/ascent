// The simulator's JSON, as crates/sim serializes it (camelCase).

export type Propellant = 'kerolox' | 'methalox' | 'hydrolox' | 'solid' | 'storable';

export interface Nozzle {
  /** Exit over throat area. */
  expansion: number;
  /** The isentropic exponent that takes the chamber pressure through the area ratio. */
  gamma: number;
  /** Pa at full thrust. */
  chamberPressure: number;
  /** K. */
  chamberTemperature: number;
  /** Thrust chambers on the engine, each with a nozzle like this. */
  chambers?: number;
}

export type SkirtMaterial = 'niobium' | 'carbonCarbon' | 'carbonSiliconCarbide';

/** Gas laid along a skirt's wall where it begins. */
export interface Film {
  /** Its flow as a share of the engine's propellant flow. */
  share: number;
  /** K, as it enters. */
  temperature: number;
  /** J/(kg K). */
  specificHeat: number;
}

/** A nozzle section cooled only by radiating, from area ratio `from` to the exit. */
export interface Skirt {
  from: number;
  material: SkirtMaterial;
  /** Wall thickness, m. */
  thickness: number;
  film?: Film | null;
}

export interface EngineSpec {
  name: string;
  propellant: Propellant;
  nozzle: Nozzle;
  thrustVac: number;
  ispVac: number;
  thrustSl?: number | null;
  throttleMin: number;
  throttleMax: number;
  throttleMinSl?: number | null;
  skirt?: Skirt | null;
}

export interface StageSpec {
  name: string;
  dryMass: number;
  propellant: number;
  engine: EngineSpec;
  engineCount: number;
  diameter: number;
  length: number;
  /** Vacuum engines that burn beside `engine` whenever the stage burns at full strength. */
  vacuumEngines?: EngineGroup | null;
  /** How it parts from the stage below and lights, where that differs from the flight profile's. */
  staging?: Staging | null;
  /** What it drops partway through its burn. */
  jettisons?: Jettison[];
  look?: StageLook;
}

/** Something a stage drops partway through its burn (crates/sim `Jettison`). */
export interface Jettison {
  name: string;
  mass: number;
  /** How long after the stage lights it goes, s. */
  afterIgnition: number;
}

/** How a stage parts from the one below it and lights (crates/sim `Staging`). */
export interface Staging {
  /** Cutoff of the stage below to separation, s. */
  separationDelay: number;
  /** Separation to this stage's ignition, s. */
  ignitionDelay: number;
  /** Separation impulse, m/s. */
  separationDv: number;
}

/** Engines of one kind and how many there are. */
export interface EngineGroup {
  engine: EngineSpec;
  count: number;
}

/** What a stage looks like from outside (crates/sim `StageLook`). */
export type Finish = 'paint' | 'stainless' | 'carbon';

export interface StageLook {
  finish?: Finish;
  /** Ends in its own nose and carries its payload inside: no fairing or payload on top. */
  nose?: boolean;
  /** Grid fins round the top of a booster that flies back; the usual four without a count. */
  gridFins?: number | null;
  /** Landing legs; the usual four without a count, none on one the tower catches. */
  legs?: number | null;
  /** Two forward and two aft flaps, and a heat shield down the side that faces the flow coming home. */
  flaps?: boolean;
}

export interface SideBoosterSpec {
  name: string;
  count: number;
  dryMass: number;
  propellant: number;
  engine: EngineSpec;
  /** Engines on each booster. */
  engineCount?: number;
  diameter: number;
  length: number;
  thrustCurve: [number, number][];
  cantDeg?: number;
  /** How long solids burn on the pad before the vehicle rises, s. */
  litBeforeLiftoff?: number;
  /** Drag of each falling engines first, for liquid boosters built to fly back. */
  descentDrag?: DragCurve | null;
  liftToDrag?: number;
}

export interface DragCurve {
  points: [number, number][];
}

export interface FlightProfile {
  pitchKickTime: number;
  pitchKickDuration: number;
  pitchKickDeg?: number | null;
  boosterGuidanceAfter?: number | null;
  throttleSchedule: [number, number][];
  /** The first stage's schedule while liquid strap-ons burn alongside it. */
  coreThrottleWithStrapOns?: [number, number][];
  strapOnThrottleSchedule?: [number, number][];
  /** Liquid strap-on cutoff to their separation, s. */
  strapOnSeparationDelay?: number;
  maxAccelG: number;
  maxAccelGWithFairing?: number | null;
  maxQKpa?: number | null;
  upperMaxAccelG: number;
  mecoAltitudeKm: number;
  separationDelay: number;
  ignitionDelay: number;
  fairingHeatingLimit: number;
  fairingAfterIgnition?: number;
  separationDv: number;
  /** First-stage engines that burn on at their lowest throttle through hot staging; 0 for cold staging. */
  hotStagingEngines?: number;
  /** How long the first stage's engines run held down on the pad before release, s. */
  holdDown?: number;
}

export interface VehicleSpec {
  id: string;
  name: string;
  provider: string;
  description: string;
  stages: StageSpec[];
  sideBoosters?: SideBoosterSpec | null;
  /** Null when the payload rides uncovered on top of the upper stage. */
  fairing: {
    mass: number;
    diameter: number;
    length: number;
    enclosesUpperStage?: boolean;
    recovered?: boolean;
    finish?: Finish;
  } | null;
  ascentDrag: DragCurve;
  boosterDescentDrag?: DragCurve | null;
  boosterLiftToDrag: number;
  /** Drag of an upper stage that comes back from orbit, belly first, on its planform. */
  upperDescentDrag?: DragCurve | null;
  /** The lift-to-drag ratio its flaps trim it to: through entry, and falling subsonic. */
  upperLiftToDrag?: [number, number];
  flightProfile: FlightProfile;
}

export interface PayloadSpec {
  id: string;
  name: string;
  operator: string;
  mass: number;
  count: number;
  adapterMass: number;
  size: [number, number, number];
  dragArea: number;
  dragCd: number;
  separationSpeed: number;
  propulsion?: { name: string; thrust: number; isp: number; propellant: number } | null;
  operationalAltitudeKm?: number | null;
  /** A capsule rides uncovered on top of the upper stage; a satellite needs a fairing. */
  shape?: 'satellite' | 'capsule';
}

export interface LaunchSite {
  id: string;
  name: string;
  lat: number;
  lon: number;
  alt: number;
  /** How the pad takes the exhaust; a flat deck without deluge when not given. */
  pad?: Pad;
}

/** A pad's flame trench and sound-suppression water (crates/sim `Pad`). */
export interface Pad {
  /** Width of the opening under the engines, m; null on a flat deck. */
  opening?: number | null;
  /** From the engines' exits down to the deflector, m. */
  depth?: number;
  exits?: TrenchExit[];
  water?: Water[];
}

export interface TrenchExit {
  /** Direction the exhaust leaves along, deg from true north. */
  azimuthDeg: number;
  /** From the vehicle's axis to the exit, m. */
  distance: number;
  width: number;
  height: number;
  /** Share of the trench's exhaust that leaves this way. */
  share: number;
}

/** Deluge water, kg/s, into the trench or over the deck, from `start` to `end` s from liftoff. */
export interface Water {
  into: 'trench' | 'deck';
  rate: number;
  start: number;
  end: number;
}

export interface TargetOrbit {
  perigeeKm: number;
  apogeeKm: number;
  inclinationDeg: number;
  insertionKm?: number | null;
  insertionBeforePerigee?: boolean;
  /** Mission time of the coast's first apogee, where the next burn is planned. */
  apogeeAt?: number | null;
  /** Mean node of a plane fixed beforehand (a station's), deg; otherwise the plane through the pad. */
  raanDeg?: number | null;
  /** Pitch-over azimuth the range sets, deg; guidance yaws into the plane on the way up. */
  launchAzimuthDeg?: number | null;
  /** Where the range has the spent first stage come down; a closed-loop first stage shapes its burn to drop it there. */
  firstStageDrop?: GroundPoint | null;
  northbound: boolean;
}

/** A place on the ground, geodetic deg. */
export interface GroundPoint {
  lat: number;
  lon: number;
}

export type LandingTarget =
  | { kind: 'droneShip'; name: string; downrangeKm?: number | null }
  | { kind: 'landingZone'; name: string; lat: number; lon: number }
  /** Caught by a launch tower's arms, with its engines `height` m above the pad. */
  | { kind: 'tower'; name: string; lat: number; lon: number; height: number }
  | { kind: 'splashdown'; name: string; lat: number; lon: number };

/** A landing burn that lights more engines than it lands on and steps down as it slows. */
export interface LandingIgnition {
  engines: number;
  throttle: number;
  /** Ground speed at which the extra engines shut down, m/s. */
  handoverSpeed: number;
  /** A step on the way down, before `landingEngines` take over. */
  then?: { engines: number; handoverSpeed: number } | null;
}

export interface BoosterRecovery {
  target: LandingTarget;
  reserveKg: number;
  /** Separation to the end of the flip, when the boostback can light, s. */
  flipTime?: number;
  boostbackEngines: number;
  boostbackPitchDeg: number;
  boostbackThrottle: number;
  entryBurn?: { engines: number; throttle: number; startKm: number; endSpeed: number } | null;
  landingEngines: number;
  landingThrottle: number;
  landingIgnition?: LandingIgnition | null;
}

/** How an upper stage built to come back from orbit lands after its deorbit burn. */
export interface UpperRecovery {
  target: LandingTarget;
  landingEngines: number;
  landingThrottle: number;
  landingIgnition?: LandingIgnition | null;
  /** How fast the landing burn swings it upright, deg/s. */
  flipRateDeg: number;
}

export type BurnTrigger = { kind: 'at'; t: number } | { kind: 'apogee' } | { kind: 'perigee' };

export type BurnGoal =
  | { kind: 'raisePerigee'; km: number }
  | { kind: 'raiseApogee'; km: number }
  | { kind: 'lowerPerigee'; km: number }
  | { kind: 'raiseEnergy'; c3: number }
  | { kind: 'orbit'; perigeeKm: number; apogeeKm: number; inclinationDeg: number };

export interface BurnPlan {
  name: string;
  trigger: BurnTrigger;
  goal: BurnGoal;
  throttle: number;
  /** On this many of the stage's main engines alone, vacuum engines dark. */
  engines?: number | null;
}

/**
 * A radiosonde release: levels are [altitude m, temperature K, pressure Pa], winds [altitude m,
 * east m/s, north m/s], dew points [altitude m, K] (absent from missions exported before they were).
 */
export interface Sounding {
  station: string;
  released: string;
  levels: [number, number, number][];
  winds: [number, number, number][];
  dewpoints?: [number, number][];
}

export interface MissionSpec {
  id: string;
  name: string;
  description: string;
  vehicle: VehicleSpec;
  payload: PayloadSpec;
  site: LaunchSite;
  launchTime: string;
  orbit: TargetOrbit;
  recovery?: BoosterRecovery | null;
  /** How each liquid strap-on comes back, in order; any without one is expended. */
  sideRecovery?: BoosterRecovery[];
  /** The upper stage's way home after its disposal burn, for one built to come back. */
  upperRecovery?: UpperRecovery | null;
  burns: BurnPlan[];
  deployTime?: number | null;
  deployDuration?: number;
  disposal?: BurnPlan | null;
  weather?: Sounding | null;
  /** The air on a later day a stage comes home through: a sounding from near its landing. */
  landingWeather?: Sounding | null;
  duration: number;
  /** The flight as its provider published it; edits that change the flight drop it. */
  published?: PublishedTimeline | null;
}

export interface PublishedTimeline {
  source: string;
  /** The provider's clock at liftoff, s. */
  liftoff?: number;
  /** By the simulator's event kind; `nth` counts events of that kind in time order. */
  events: { kind: string; nth: number; t: number }[];
}

export interface Compared {
  kind: string;
  nth: number;
  label: string;
  /** On the provider's clock. */
  published: number;
  simulated: number | null;
  /** Simulated minus published, both counted from liftoff. */
  difference: number | null;
}

export interface Comparison {
  source: string;
  events: Compared[];
}

export interface Catalog {
  missions: MissionSpec[];
  vehicles: VehicleSpec[];
  payloads: PayloadSpec[];
  sites: LaunchSite[];
  /** Every engine the vehicles fly, once each, to build vehicles from. */
  engines: EngineSpec[];
  /** Every strap-on motor the vehicles fly, once each. */
  strapOns: SideBoosterSpec[];
}

/** One burn on paper. */
export interface Burn {
  name: string;
  /** At full throttle, s. */
  duration: number;
  startMass: number;
  endMass: number;
  /** The rocket equation's velocity change in vacuum, m/s. */
  deltaV: number;
}

/** What a design can do before it flies (`ascent_sim::design::Performance`). */
export interface Performance {
  liftoffMass: number;
  /** Sea-level thrust as the vehicle rises, N. */
  liftoffThrust: number;
  thrustToWeight: number;
  burns: Burn[];
  /** m/s. */
  deltaV: number;
}

/** A vehicle and payload on paper: what stops them flying together, or what they can do. */
export type DesignCheck = { problem: string; performance: null } | { problem: null; performance: Performance };

export interface RunInfo {
  missionId: string;
  missionName: string;
  epoch: string;
  /** Earth rotation angle at liftoff, rad. */
  theta0: number;
  omega: number;
  sun: [number, number, number];
  /** Earth–Sun distance at liftoff, AU. */
  sunDistance: number;
  /** Every 600 s from liftoff: [t, Sun unit vector, Moon position m], inertial. */
  ephemeris: [number, number, number, number, number, number, number][];
  site: [number, number, number];
  /** The exhaust of each stage's engines in order, then of the strap-ons'. */
  exhausts: Exhaust[];
  fields: string[];
  duration: number;
  /** The ground cloud's layout (its samples are `SimRun.cloud`). */
  cloud: CloudInfo;
}

/** The exhaust cloud's record: `lumps` capsules with `fields` each, at each of `times` (s from liftoff). */
export interface CloudInfo {
  lumps: number;
  fields: string[];
  times: number[];
  /** The stack's exhaust jet at each firing. */
  jet: JetSample[];
  /** Stations along each firing's jet, and their fields (the stations are `SimRun.jet`). */
  stations: number;
  jetFields: string[];
}

/** How far behind the engines' exits the exhaust is still a jet: to where the column begins, or to the ground while it reaches it. */
export interface JetSample {
  /** s from liftoff. */
  t: number;
  /** m behind the exits down their axis; 0 when nothing fires or it isn't followed. */
  reach: number;
  /** Where it ends, east, north and up from the pad, m. */
  end: number[];
  /** Whether it gives out in the air and feeds the column there. */
  column: boolean;
  /** Exhaust, kg/s; its alumina's and soot's shares; and the air's speed past the vehicle along the jet, m/s. */
  flow: number;
  alumina: number;
  soot: number;
  coflow: number;
}

export type PartKind = 'stage' | 'fairing' | 'payload' | 'sideBoosters' | 'fairingHalf' | 'satellite' | 'capsule';

export interface Part {
  kind: PartKind;
  label: string;
  diameter: number;
  length: number;
  count: number;
  engines: number;
  propellant: Propellant | null;
  /** Which of the run's exhausts those engines make. */
  exhaust: number | null;
  /** Vacuum engines beside them, and their exhaust. */
  vacuumEngines: number;
  vacuumExhaust: number | null;
  look: StageLook;
}

/** One engine's exhaust, for drawing its plume. */
export interface Exhaust {
  /** Of each of the engine's nozzles, m, and its exit over throat area. */
  exitDiameter: number;
  expansion: number;
  chambers: number;
  /** Rated vacuum thrust, N, and the chamber pressure at it, Pa. */
  thrustVac: number;
  chamberPressure: number;
  /** Exit over chamber pressure. */
  exitPressureRatio: number;
  /** K. */
  exitTemperature: number;
  chamberTemperature: number;
  gamma: number;
  jetStep: number;
  /**
   * The jet with the air ever thinner against the chamber: row i has ln(chamber / ambient) =
   * i · jetStep, and holds the lip angle (rad) and the expanded diameter, shock-cell length and
   * supersonic-core length in exit diameters.
   */
  jet: [number, number, number, number][];
  skirt: SkirtView | null;
}

/** A radiatively cooled skirt as the renderer draws it. */
export interface SkirtView {
  material: SkirtMaterial;
  /** Area ratio of each station, top to lip: a body's wall record holds their temperatures. */
  stations: number[];
  /** Emissivity against temperature (K), rows of both. */
  emissivity: [number, number][];
}

export type BodyKind = 'upper' | 'booster' | 'stage' | 'sideBooster' | 'fairing' | 'payload';

/** How a stack too heavy to rise ends: it stands down on the pad (`flight::pad_abort`). */
export const PAD_ABORT = 'Pad abort';

export interface BodyInfo {
  id: number;
  name: string;
  kind: BodyKind;
  parent: number | null;
  start: number;
  end: number;
  endReason: string;
  shapes: { from: number; parts: Part[] }[];
}

export interface SimEvent {
  t: number;
  body: number;
  kind: string;
  label: string;
  detail: string;
}

export interface Elements {
  semiMajorAxis: number;
  eccentricity: number;
  inclination: number;
  raan: number;
  argPerigee: number;
  trueAnomaly: number;
  perigeeKm: number;
  apogeeKm: number;
  periodMin: number;
  /** Mean elements, as satellite catalogues list them, rather than osculating ones. */
  mean: boolean;
}

export interface Snapshot {
  t: number;
  altKm: number;
  speed: number;
  inertialSpeed: number;
  fpa: number;
  downrangeKm: number;
  mass: number;
  prop: number;
}

export interface Peak {
  t: number;
  value: number;
  altKm: number;
}

export interface Landing {
  /** The body that landed. */
  booster: string;
  target: string;
  /** On a drone ship rather than a landing zone. */
  ship: boolean;
  /** Caught by the launch tower's arms. */
  caught: boolean;
  /** Brought down at sea, where nothing recovers it. */
  splashdown: boolean;
  lat: number;
  lon: number;
  downrangeKm: number;
  success: boolean;
  t: number;
  missM: number;
  verticalSpeed: number;
  horizontalSpeed: number;
  propLeft: number;
}

export interface Weather {
  station: string;
  released: string;
  /** Wind speed (m/s) and the bearing it blows from (degrees) at max-Q. */
  maxQWind: [number, number] | null;
}

export interface Summary {
  outcome: 'success' | 'partial' | 'failure' | '';
  liftoffMass: number;
  payloadMass: number;
  launchAzimuthDeg: number;
  /** Null when nothing left the pad. */
  pitchKickDeg: number | null;
  maxQ: Peak | null;
  maxAccelG: Peak | null;
  meco: Snapshot | null;
  seco: Snapshot | null;
  insertion: Elements | null;
  deploy: Elements | null;
  deployC3: number | null;
  deployTime: number | null;
  landing: Landing | null;
  /** The strap-ons flown back, in order. */
  sideLandings: Landing[];
  /** The upper stage's, for one that comes home. */
  upperLanding: Landing | null;
  upperPropAtSeco: number | null;
  weather: Weather | null;
  /** The sounding a stage comes home through on a later day. */
  landingWeather: Weather | null;
  published: Comparison | null;
  warnings: string[];
}

export interface SimRun {
  mission: MissionSpec;
  info: RunInfo;
  bodies: BodyInfo[];
  tracks: Float64Array[];
  /** Each body's skirt temperatures: rows of time, exhaust index, then each station's K. */
  walls: Float32Array[];
  /** The exhaust cloud, sample by sample and lump by lump (see `RunInfo.cloud`). */
  cloud: Float32Array;
  /** The stack's jet at each firing, station by station (see `RunInfo.cloud`). */
  jet: Float32Array;
  events: SimEvent[];
  summary: Summary;
  /** Wall-clock time the simulation took, ms. */
  elapsedMs: number;
}

/** The sizes and constants of the sky tables (crates/wasm `skyLayout`). */
export interface SkyLayout {
  top: number;
  transmittance: [number, number];
  multipleScattering: number;
  irradiance: [number, number];
  densitySamples: number;
  sunRadius: number;
  aerosolAsymmetry: number;
  aerosolScaleHeight: number;
  groundAlbedo: number;
  /** The Sun's illuminance above the air at 1 AU, lux, linear sRGB. */
  sunAt1Au: [number, number, number];
  blackbodySamples: number;
  blackbodyRange: [number, number];
}

/** How sunlight crosses one flight's air (crates/sim `optics`). */
export interface SkyData {
  layout: SkyLayout;
  transmittance: Float32Array;
  multipleScattering: Float32Array;
  irradiance: Float32Array;
  /** ln(n / n_standard) from the surface to the top. */
  density: Float32Array;
  /** ln(p / 101 325 Pa) at the same heights. */
  pressure: Float32Array;
  /** Rayleigh, aerosol scattering, aerosol extinction and ozone, m⁻¹, three channels each. */
  coefficients: number[];
  /** Blackbody luminance by temperature, RGBA. */
  blackbody: Float32Array;
}
