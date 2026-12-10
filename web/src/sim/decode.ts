// Checks on the JSON the simulator hands back, so a mismatch between the Rust and TypeScript types
// fails loudly at the boundary instead of as undefined values deep in the UI.
import type {
  BodyInfo,
  Burn,
  Catalog,
  CloudInfo,
  JetSample,
  DesignCheck,
  Exhaust,
  Performance,
  RunInfo,
  SimEvent,
  SkirtView,
  SkyLayout,
  Summary,
} from './types.ts';

type Guard<T> = (value: unknown) => value is T;

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const isNumber = (v: unknown): v is number => typeof v === 'number';
const isString = (v: unknown): v is string => typeof v === 'string';
const arrayOf =
  <T>(item: Guard<T>): Guard<T[]> =>
  (v: unknown): v is T[] =>
    Array.isArray(v) && v.every(item);

const SKIRT_MATERIALS = new Set(['niobium', 'carbonCarbon', 'carbonSiliconCarbide']);

const isSkirtView = (v: unknown): v is SkirtView =>
  isRecord(v) &&
  isString(v.material) &&
  SKIRT_MATERIALS.has(v.material) &&
  arrayOf(isNumber)(v.stations) &&
  arrayOf(arrayOf(isNumber))(v.emissivity);

const isExhaust = (v: unknown): v is Exhaust =>
  isRecord(v) &&
  isNumber(v.exitDiameter) &&
  isNumber(v.expansion) &&
  isNumber(v.chambers) &&
  isNumber(v.thrustVac) &&
  isNumber(v.chamberPressure) &&
  isNumber(v.exitPressureRatio) &&
  isNumber(v.exitTemperature) &&
  isNumber(v.chamberTemperature) &&
  isNumber(v.gamma) &&
  isNumber(v.jetStep) &&
  arrayOf(arrayOf(isNumber))(v.jet) &&
  (v.skirt === null || isSkirtView(v.skirt));

const isJetSample = (v: unknown): v is JetSample =>
  isRecord(v) &&
  isNumber(v.t) &&
  isNumber(v.reach) &&
  arrayOf(isNumber)(v.end) &&
  v.end.length === 3 &&
  typeof v.column === 'boolean' &&
  isNumber(v.flow) &&
  isNumber(v.alumina) &&
  isNumber(v.soot) &&
  isNumber(v.coflow);

const isCloudInfo = (v: unknown): v is CloudInfo =>
  isRecord(v) &&
  isNumber(v.lumps) &&
  arrayOf(isString)(v.fields) &&
  arrayOf(isNumber)(v.times) &&
  arrayOf(isJetSample)(v.jet) &&
  isNumber(v.stations) &&
  arrayOf(isString)(v.jetFields);

const isRunInfo = (v: unknown): v is RunInfo =>
  isRecord(v) &&
  isString(v.missionId) &&
  isString(v.epoch) &&
  isNumber(v.theta0) &&
  isNumber(v.omega) &&
  isNumber(v.duration) &&
  arrayOf(isString)(v.fields) &&
  arrayOf(isNumber)(v.sun) &&
  isNumber(v.sunDistance) &&
  arrayOf(arrayOf(isNumber))(v.ephemeris) &&
  arrayOf(isNumber)(v.site) &&
  arrayOf(isExhaust)(v.exhausts) &&
  isCloudInfo(v.cloud);

const BODY_KINDS = new Set(['upper', 'booster', 'stage', 'sideBooster', 'fairing', 'payload']);

const isBodyInfo = (v: unknown): v is BodyInfo =>
  isRecord(v) &&
  isNumber(v.id) &&
  isString(v.name) &&
  isString(v.kind) &&
  BODY_KINDS.has(v.kind) &&
  (v.parent === null || isNumber(v.parent)) &&
  isNumber(v.start) &&
  isNumber(v.end) &&
  isString(v.endReason) &&
  Array.isArray(v.shapes);

const isEvent = (v: unknown): v is SimEvent =>
  isRecord(v) && isNumber(v.t) && isNumber(v.body) && isString(v.kind) && isString(v.label) && isString(v.detail);

const isSummary = (v: unknown): v is Summary =>
  isRecord(v) && isString(v.outcome) && isNumber(v.liftoffMass) && arrayOf(isString)(v.warnings);

export interface RunResult {
  info: RunInfo;
  bodies: BodyInfo[];
  events: SimEvent[];
  summary: Summary;
}

const isRunResult = (v: unknown): v is RunResult =>
  isRecord(v) &&
  isRunInfo(v.info) &&
  arrayOf(isBodyInfo)(v.bodies) &&
  arrayOf(isEvent)(v.events) &&
  isSummary(v.summary);

const isCatalog = (v: unknown): v is Catalog =>
  isRecord(v) &&
  Array.isArray(v.missions) &&
  Array.isArray(v.vehicles) &&
  Array.isArray(v.payloads) &&
  Array.isArray(v.sites) &&
  Array.isArray(v.engines) &&
  Array.isArray(v.strapOns);

const isBurn = (v: unknown): v is Burn =>
  isRecord(v) &&
  isString(v.name) &&
  isNumber(v.duration) &&
  isNumber(v.startMass) &&
  isNumber(v.endMass) &&
  isNumber(v.deltaV);

const isPerformance = (v: unknown): v is Performance =>
  isRecord(v) &&
  isNumber(v.liftoffMass) &&
  isNumber(v.liftoffThrust) &&
  isNumber(v.thrustToWeight) &&
  arrayOf(isBurn)(v.burns) &&
  isNumber(v.deltaV);

const isDesignCheck = (v: unknown): v is DesignCheck =>
  isRecord(v) &&
  ((isString(v.problem) && v.performance === null) || (v.problem === null && isPerformance(v.performance)));

function decode<T>(text: string, guard: Guard<T>, what: string): T {
  const value: unknown = JSON.parse(text);
  if (!guard(value)) throw new Error(`The simulator returned a malformed ${what}`);
  return value;
}

const isSkyLayout = (v: unknown): v is SkyLayout =>
  isRecord(v) &&
  isNumber(v.top) &&
  isNumber(v.multipleScattering) &&
  isNumber(v.densitySamples) &&
  isNumber(v.sunRadius) &&
  arrayOf(isNumber)(v.transmittance) &&
  arrayOf(isNumber)(v.irradiance) &&
  arrayOf(isNumber)(v.sunAt1Au) &&
  arrayOf(isNumber)(v.blackbodyRange);

export const decodeRun = (text: string): RunResult => decode(text, isRunResult, 'result');
export const decodeSkyLayout = (text: string): SkyLayout => decode(text, isSkyLayout, 'sky layout');
export const decodeCatalog = (text: string): Catalog => decode(text, isCatalog, 'catalog');
export const decodeDesign = (text: string): DesignCheck => decode(text, isDesignCheck, 'design');
