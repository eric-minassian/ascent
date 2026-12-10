import { describe, expect, it } from 'vitest';
import type {
  BoosterRecovery,
  Catalog,
  FlightProfile,
  MissionSpec,
  PayloadSpec,
  UpperRecovery,
  VehicleSpec,
} from '../sim/types.ts';
import {
  adopt,
  fileName,
  isDesign,
  keep,
  loadDesigns,
  NO_DESIGNS,
  ownVehicle,
  parseMission,
  remove,
  saveDesigns,
  withVehicle,
} from './designs.ts';

/** Storage that keeps what it's given, or refuses everything. */
function memory(refuse = false): Storage {
  const items = new Map<string, string>();
  return {
    get length() {
      return items.size;
    },
    clear: () => items.clear(),
    key: (i) => [...items.keys()][i] ?? null,
    getItem: (k) => {
      if (refuse) throw new Error('blocked');
      return items.get(k) ?? null;
    },
    setItem: (k, v) => {
      if (refuse) throw new Error('blocked');
      items.set(k, v);
    },
    removeItem: (k) => items.delete(k),
  };
}

const profile: FlightProfile = {
  pitchKickTime: 10,
  pitchKickDuration: 8,
  pitchKickDeg: 3.5,
  throttleSchedule: [],
  maxAccelG: 6,
  upperMaxAccelG: 6,
  mecoAltitudeKm: 65,
  separationDelay: 3,
  ignitionDelay: 7,
  fairingHeatingLimit: 1_135,
  separationDv: 1,
};

const vehicle = (overrides: Partial<VehicleSpec> = {}): VehicleSpec => ({
  id: 'falcon9',
  name: 'Falcon 9 Block 5',
  provider: 'SpaceX',
  description: 'Block 5',
  stages: [],
  fairing: null,
  ascentDrag: { points: [[0, 0.3]] },
  boosterDescentDrag: { points: [[0, 1.2]] },
  boosterLiftToDrag: 0.2,
  flightProfile: profile,
  ...overrides,
});

const payload = (overrides: Partial<PayloadSpec> = {}): PayloadSpec => ({
  id: 'starlink-v2-mini',
  name: 'Starlink V2 Mini',
  operator: 'SpaceX',
  mass: 575,
  count: 28,
  adapterMass: 0,
  size: [4.1, 2.7, 0.3],
  dragArea: 30,
  dragCd: 2.2,
  separationSpeed: 0.1,
  ...overrides,
});

const recovery: BoosterRecovery = {
  target: { kind: 'droneShip', name: 'ASOG', downrangeKm: 600 },
  reserveKg: 30_000,
  boostbackEngines: 3,
  boostbackPitchDeg: 0,
  boostbackThrottle: 1,
  landingEngines: 1,
  landingThrottle: 1,
};

const mission = (overrides: Partial<MissionSpec> = {}): MissionSpec => ({
  id: 'starlink-10-50',
  name: 'Starlink 10-50',
  description: '',
  vehicle: vehicle(),
  payload: payload(),
  site: { id: 'slc40', name: 'SLC-40', lat: 28.56, lon: -80.58, alt: 0 },
  launchTime: '2026-01-01T00:00:00Z',
  orbit: { perigeeKm: 200, apogeeKm: 300, inclinationDeg: 53, firstStageDrop: { lat: 1, lon: 2 }, northbound: true },
  recovery,
  burns: [],
  duration: 3_600,
  ...overrides,
});

const catalog = (): Catalog => ({
  missions: [mission()],
  vehicles: [vehicle()],
  payloads: [payload({ count: 1 })],
  sites: [],
  engines: [],
  strapOns: [],
});

describe('designs', () => {
  it('copies a catalog vehicle once, then edits the copy', () => {
    const copy = ownVehicle(vehicle());
    expect(isDesign(copy.id)).toBe(true);
    expect(copy.name).toBe('Falcon 9 Block 5 (modified)');
    expect(copy.description).toBe('Built from Falcon 9 Block 5');
    // The fitted pitch-over goes; the simulator solves one for the design.
    expect(copy.flightProfile.pitchKickDeg).toBeNull();
    expect(ownVehicle(copy)).toBe(copy);
  });

  it('moves a drone ship to where the copied booster lands and drops the range’s drop zone', () => {
    const m = mission();
    const first = withVehicle(m, (v) => ({ ...v, name: 'Mine' }));
    expect(first.recovery?.target).toEqual({ kind: 'droneShip', name: 'ASOG', downrangeKm: null });
    expect(first.orbit?.firstStageDrop).toBeNull();
    // Once it's a design, the mission's own choices stand.
    const edited: MissionSpec = { ...m, ...first, recovery: m.recovery };
    const second = withVehicle(edited, (v) => v);
    expect(second.recovery).toBe(m.recovery);
    expect(second.orbit).toBeUndefined();
    // A booster that can't come back isn't recovered.
    expect(withVehicle(m, (v) => ({ ...v, boosterDescentDrag: null })).recovery).toBeNull();
  });

  it('brings the upper stage home only while it stays built to come back', () => {
    const home: UpperRecovery = {
      target: { kind: 'tower', name: 'OLP-2', lat: 26, lon: -97.16, height: 50 },
      landingEngines: 1,
      landingThrottle: 0.7,
      flipRateDeg: 30,
    };
    const m = mission({
      vehicle: vehicle({ upperDescentDrag: { points: [[0, 1.1]] }, upperLiftToDrag: [0.5, 0.15] }),
      upperRecovery: home,
    });
    expect(withVehicle(m, (v) => v).upperRecovery).toBe(home);
    expect(withVehicle(m, (v) => ({ ...v, upperDescentDrag: null })).upperRecovery).toBeNull();
  });

  it('keeps designs a mission flies, and survives storage that refuses', () => {
    const storage = memory();
    const m: MissionSpec = { ...mission(), ...withVehicle(mission(), (v) => v) };
    const kept = keep(NO_DESIGNS, m);
    expect(kept.vehicles).toEqual([m.vehicle]);
    expect(kept.payloads).toEqual([]);
    expect(keep(kept, m)).toBe(kept);
    saveDesigns(kept, storage);
    expect(loadDesigns(storage)).toEqual(kept);
    expect(remove(kept, m.vehicle.id)).toEqual(NO_DESIGNS);

    expect(() => saveDesigns(kept, memory(true))).not.toThrow();
    expect(loadDesigns(memory(true))).toEqual(NO_DESIGNS);
    expect(loadDesigns(null)).toEqual(NO_DESIGNS);
    storage.setItem('ascent.designs.v1', JSON.stringify({ vehicles: [{ name: 'no id' }, 3], payloads: 'x' }));
    expect(loadDesigns(storage)).toEqual(NO_DESIGNS);
    storage.setItem('ascent.designs.v1', 'not json');
    expect(loadDesigns(storage)).toEqual(NO_DESIGNS);
  });

  it('reads back a mission file, treating changed catalog entries as designs', () => {
    const asFlown = adopt(parseMission(JSON.stringify(mission())), catalog());
    expect(asFlown.vehicle.id).toBe('falcon9');
    // A payload's count and mass belong to the flight, not its design.
    expect(adopt(mission({ payload: payload({ count: 3, mass: 600 }) }), catalog()).payload.id).toBe(
      'starlink-v2-mini',
    );

    const changed = adopt(mission({ vehicle: vehicle({ boosterLiftToDrag: 0.3 }) }), catalog());
    expect(isDesign(changed.vehicle.id)).toBe(true);
    expect(changed.vehicle.name).toBe('Falcon 9 Block 5 (modified)');
    expect(adopt(mission({ vehicle: vehicle({ name: 'Mine' }) }), catalog()).vehicle.name).toBe('Mine');
    expect(isDesign(adopt(mission({ payload: payload({ name: 'Other' }) }), catalog()).payload.id)).toBe(true);

    expect(() => parseMission('nope')).toThrow('isn’t JSON');
    expect(() => parseMission('{"id": "x"}')).toThrow('isn’t a mission');
  });

  it('names files after the mission', () => {
    expect(fileName(mission({ name: 'Starlink 10-50 (modified)' }))).toBe('starlink-10-50-modified.json');
    expect(fileName(mission({ name: '***' }))).toBe('mission.json');
  });
});
