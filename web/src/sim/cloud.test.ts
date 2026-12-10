import { describe, expect, it } from 'vitest';
import { CLOUD_FIELDS, CloudTrack, emptyFrame, emptyProfile, JET_FIELDS, JET_STRIDE } from './cloud.ts';
import type { JetSample } from './types.ts';

const STRIDE = CLOUD_FIELDS.length;

/** A lump's row: head at (x, 0, z), tail 10 m below it, radius r, condensate c. */
function row(x: number, z: number, r: number, c: number, column = 0): number[] {
  return [x, 0, z, x, 0, z - 10, r, c, 0, 0, 0, 300, column, 1];
}

const STATIONS = 3;

/** A firing's jet running `reach` m to `end`. */
function firing(t: number, reach: number, end: number[], column: boolean): JetSample {
  return { t, reach, end, column, flow: 1_000 + t, alumina: 0.3, soot: 0, coflow: 10 * t };
}

/** Stations from 1 m out to `reach`, their other fields `k` times their place. */
function stations(reach: number, k: number): number[] {
  if (reach <= 0) return Array.from({ length: STATIONS * JET_STRIDE }, () => 0);
  return Array.from({ length: STATIONS }, (_, i) => [
    reach ** (i / (STATIONS - 1)),
    ...Array.from({ length: JET_STRIDE - 1 }, () => k * i),
  ]).flat();
}

function track(samples: number[][][], times: number[]): CloudTrack {
  const lumps = samples[0]?.length ?? 0;
  return new CloudTrack(
    {
      lumps,
      fields: [...CLOUD_FIELDS],
      times,
      jet: [
        firing(0, 10, [0, 0, 0], false),
        firing(2, 200, [0, 0, 100], true),
        firing(4, 350, [100, 0, 300], true),
        firing(6, 0, [100, 0, 500], false),
      ],
      stations: STATIONS,
      jetFields: [...JET_FIELDS],
    },
    Float32Array.from(samples.flat(2)),
    Float32Array.from([...stations(10, 1), ...stations(200, 2), ...stations(350, 4), ...stations(0, 0)]),
  );
}

describe('CloudTrack', () => {
  const absent = Array.from({ length: STRIDE }, () => 0);
  const t = track(
    [
      [row(0, 100, 10, 50), absent],
      [row(20, 140, 30, 70), row(5, 50, 8, 40, 1)],
      [row(40, 180, 50, 90), row(15, 60, 12, 30, 1)],
    ],
    [0, 1, 3],
  );
  const frame = emptyFrame(t.lumps);

  it('numbers the slices of the column in the order they were released', () => {
    expect(Array.from(t.slices)).toEqual([-1, 0]);
  });

  it('has nothing before its first sample', () => {
    expect(t.at(-1, frame).count).toBe(0);
  });

  it('interpolates a lump between samples', () => {
    t.at(2, frame);
    expect(frame.count).toBe(2);
    expect(frame.index[0]).toBe(0);
    expect(frame.head[0]).toBeCloseTo(30);
    expect(frame.head[2]).toBeCloseTo(160);
    expect(frame.radius[0]).toBeCloseTo(40);
    expect(frame.condensate[0]).toBeCloseTo(80);
    expect(frame.column[1]).toBe(1);
    expect(frame.flat[0]).toBeCloseTo(1);
  });

  it('grows a newly released lump in from its first sample', () => {
    t.at(0.25, frame);
    expect(frame.count).toBe(2);
    expect(frame.index[1]).toBe(1);
    expect(frame.head[3]).toBeCloseTo(5);
    expect(frame.radius[1]).toBeCloseTo(2);
    expect(frame.condensate[1]).toBeCloseTo(10);
    expect(frame.grown[0]).toBe(1);
    expect(frame.grown[1]).toBeCloseTo(0.25);
  });

  it('holds the last sample after the record ends', () => {
    t.at(10, frame);
    expect(frame.radius[0]).toBeCloseTo(50);
    expect(frame.head[3]).toBeCloseTo(15);
  });

  it('follows the jet between firings, station by station, and nowhere else', () => {
    const jet = emptyProfile(t.stations);
    expect(t.jetProfile(1, jet)).toBe(true);
    expect(jet.reach).toBeCloseTo(105);
    expect(jet.end).toEqual([0, 0, 50]);
    expect(jet.flow).toBeCloseTo(1_001);
    expect(jet.coflow).toBeCloseTo(10);
    expect(jet.count).toBe(STATIONS);
    // The last station is at each one's end; the others' fields blend place by place.
    expect(jet.stations[(STATIONS - 1) * JET_STRIDE]).toBeCloseTo(105);
    expect(jet.stations[(STATIONS - 1) * JET_STRIDE + 1]).toBeCloseTo(3);
    t.jetProfile(3, jet);
    expect(jet.reach).toBeCloseTo(275);
    expect(jet.end).toEqual([50, 0, 200]);
    expect(jet.column).toBe(true);
    expect(t.jetProfile(-1, jet)).toBe(false);
    expect(t.jetProfile(7, jet)).toBe(false);
  });

  it('takes the nearer firing whole where the jet stops being followed', () => {
    const jet = emptyProfile(t.stations);
    t.jetProfile(4.5, jet);
    expect(jet.reach).toBeCloseTo(350);
    expect(jet.count).toBe(STATIONS);
    expect(jet.stations[JET_STRIDE + 1]).toBeCloseTo(4);
    t.jetProfile(5.5, jet);
    expect(jet.count).toBe(0);
    expect(jet.column).toBe(false);
  });

  it('rejects a record laid out differently', () => {
    const info = { lumps: 1, fields: ['headX'], times: [0], jet: [], stations: 0, jetFields: [...JET_FIELDS] };
    expect(() => new CloudTrack(info, new Float32Array(1), new Float32Array(0))).toThrow();
    const jetless = { ...info, fields: [...CLOUD_FIELDS], times: [], jetFields: ['x'] };
    expect(() => new CloudTrack(jetless, new Float32Array(0), new Float32Array(0))).toThrow();
  });
});
