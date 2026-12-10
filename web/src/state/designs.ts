// Vehicles and payloads built in the editor. They stay in this browser; a mission file takes them
// anywhere else.
import type { Catalog, MissionSpec, PayloadSpec, VehicleSpec } from '../sim/types.ts';

export interface Designs {
  vehicles: VehicleSpec[];
  payloads: PayloadSpec[];
}

export const NO_DESIGNS: Designs = { vehicles: [], payloads: [] };

const KEY = 'ascent.designs.v1';
const PREFIX = 'custom-';

/** Whether an id names something built in the editor rather than a catalog entry. */
export const isDesign = (id: string): boolean => id.startsWith(PREFIX);

const newId = () => `${PREFIX}${crypto.randomUUID()}`;

/** The browser's storage, where there is any to use (not in some private windows). */
export function browserStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);

// Only the outline of a design is checked here: the simulator checks every number in it, with a
// message, whenever it's used.
const isVehicle = (v: unknown): v is VehicleSpec =>
  isRecord(v) &&
  typeof v.id === 'string' &&
  typeof v.name === 'string' &&
  Array.isArray(v.stages) &&
  isRecord(v.ascentDrag) &&
  isRecord(v.flightProfile);

const isPayload = (v: unknown): v is PayloadSpec =>
  isRecord(v) &&
  typeof v.id === 'string' &&
  typeof v.name === 'string' &&
  typeof v.mass === 'number' &&
  typeof v.count === 'number' &&
  Array.isArray(v.size);

const isMission = (v: unknown): v is MissionSpec =>
  isRecord(v) &&
  typeof v.id === 'string' &&
  typeof v.name === 'string' &&
  isVehicle(v.vehicle) &&
  isPayload(v.payload) &&
  isRecord(v.site) &&
  typeof v.launchTime === 'string' &&
  isRecord(v.orbit);

/** What's kept, or nothing if what's kept can't be read. */
export function loadDesigns(storage = browserStorage()): Designs {
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return NO_DESIGNS;
    const kept: unknown = JSON.parse(raw);
    if (!isRecord(kept)) return NO_DESIGNS;
    return {
      vehicles: Array.isArray(kept.vehicles) ? kept.vehicles.filter(isVehicle) : [],
      payloads: Array.isArray(kept.payloads) ? kept.payloads.filter(isPayload) : [],
    };
  } catch {
    return NO_DESIGNS;
  }
}

export function saveDesigns(designs: Designs, storage = browserStorage()): void {
  try {
    storage?.setItem(KEY, JSON.stringify(designs));
  } catch {
    // Full or blocked storage keeps the designs for this visit only.
  }
}

const upsert = <T extends { id: string }>(list: T[], item: T): T[] =>
  list.some((x) => x.id === item.id) ? list.map((x) => (x.id === item.id ? item : x)) : [...list, item];

/** The designs with a mission's own vehicle and payload kept, if it flies any. */
export function keep(designs: Designs, mission: MissionSpec): Designs {
  const { vehicle, payload } = mission;
  const kept = (list: { id: string }[], item: { id: string }) => !isDesign(item.id) || list.includes(item);
  if (kept(designs.vehicles, vehicle) && kept(designs.payloads, payload)) return designs;
  return {
    vehicles: isDesign(vehicle.id) ? upsert(designs.vehicles, vehicle) : designs.vehicles,
    payloads: isDesign(payload.id) ? upsert(designs.payloads, payload) : designs.payloads,
  };
}

export function remove(designs: Designs, id: string): Designs {
  return {
    vehicles: designs.vehicles.filter((v) => v.id !== id),
    payloads: designs.payloads.filter((p) => p.id !== id),
  };
}

/** A catalog vehicle as a design of one's own to change; a design as it is. */
export function ownVehicle(v: VehicleSpec): VehicleSpec {
  if (isDesign(v.id)) return v;
  const copy = structuredClone(v);
  return {
    ...copy,
    id: newId(),
    name: `${v.name} (modified)`,
    provider: 'Custom',
    description: `Built from ${v.name}`,
    // The pitch-over fitted to the real vehicle's flights fits no other; the simulator solves one.
    flightProfile: { ...copy.flightProfile, pitchKickDeg: null },
  };
}

/** A catalog payload as a design of one's own to change; a design as it is. */
export function ownPayload(p: PayloadSpec): PayloadSpec {
  if (isDesign(p.id)) return p;
  return { ...structuredClone(p), id: newId(), name: `${p.name} (modified)`, operator: 'Custom' };
}

/**
 * The mission flown with its vehicle changed. A first change copies a catalog vehicle, and the
 * range's arrangements for the real one no longer hold: its drone ship waits where this booster
 * comes down, and no drop zone is set for its first stage.
 */
type Recovery = Pick<MissionSpec, 'recovery' | 'sideRecovery' | 'upperRecovery'>;

/**
 * What of a mission's recovery `vehicle` can fly: its first stage back if that's built to land, as
 * many side boosters as it has that are, and its upper stage home if that's built to come back.
 */
export function recoveryFor(vehicle: VehicleSpec, mission: Recovery): Recovery {
  const sides = vehicle.sideBoosters?.descentDrag ? vehicle.sideBoosters.count : 0;
  return {
    recovery: vehicle.boosterDescentDrag ? (mission.recovery ?? null) : null,
    sideRecovery: (mission.sideRecovery ?? []).slice(0, sides),
    upperRecovery: vehicle.upperDescentDrag ? (mission.upperRecovery ?? null) : null,
  };
}

export function withVehicle(mission: MissionSpec, change: (v: VehicleSpec) => VehicleSpec): Partial<MissionSpec> {
  const copied = !isDesign(mission.vehicle.id);
  const vehicle = change(ownVehicle(mission.vehicle));
  let { recovery, ...rest } = recoveryFor(vehicle, mission);
  const target = recovery?.target;
  if (copied && recovery && target?.kind === 'droneShip')
    recovery = { ...recovery, target: { ...target, downrangeKm: null } };
  return {
    vehicle,
    recovery,
    ...rest,
    ...(copied ? { orbit: { ...mission.orbit, firstStageDrop: null } } : {}),
  };
}

export function withPayload(mission: MissionSpec, change: (p: PayloadSpec) => PayloadSpec): Partial<MissionSpec> {
  return { payload: change(ownPayload(mission.payload)) };
}

/** A mission read from a file, or why it can't be one. */
export function parseMission(text: string): MissionSpec {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new Error('The file isn’t JSON');
  }
  if (!isMission(value)) throw new Error('The file isn’t a mission exported from here');
  return value;
}

/** A payload's design: what it is, apart from how many fly and their mass on one flight. */
const payloadDesign = ({ count: _count, mass: _mass, ...design }: PayloadSpec) => JSON.stringify(design);

/**
 * A mission read from a file, its vehicle and payload kept as designs unless they're the catalog's
 * own: one with a catalog id but other numbers is a design too.
 */
export function adopt(mission: MissionSpec, catalog: Catalog): MissionSpec {
  const vehicles = new Set(
    [...catalog.vehicles, ...catalog.missions.map((m) => m.vehicle)].map((v) => JSON.stringify(v)),
  );
  const payloads = new Set([...catalog.payloads, ...catalog.missions.map((m) => m.payload)].map(payloadDesign));
  // A design that took a catalog entry's name says it's been changed, as one made here does.
  const named = (name: string, catalogNames: string[]) => (catalogNames.includes(name) ? `${name} (modified)` : name);
  const { vehicle, payload } = mission;
  return {
    ...mission,
    vehicle:
      isDesign(vehicle.id) || vehicles.has(JSON.stringify(vehicle))
        ? vehicle
        : {
            ...vehicle,
            id: newId(),
            name: named(
              vehicle.name,
              catalog.vehicles.map((v) => v.name),
            ),
          },
    payload:
      isDesign(payload.id) || payloads.has(payloadDesign(payload))
        ? payload
        : {
            ...payload,
            id: newId(),
            name: named(
              payload.name,
              catalog.payloads.map((p) => p.name),
            ),
          },
  };
}

/** A file name from a mission's name. */
export const fileName = (mission: MissionSpec): string =>
  `${
    mission.name
      .toLowerCase()
      .replaceAll(/[^a-z0-9]+/g, '-')
      .replaceAll(/^-|-$/g, '') || 'mission'
  }.json`;
