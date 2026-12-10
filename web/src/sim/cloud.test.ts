import { describe, expect, it } from 'vitest';
import { CLOUD_FIELDS, CloudTrack, emptyFrame } from './cloud.ts';

const STRIDE = CLOUD_FIELDS.length;

/** A lump's row: head at (x, 0, z), tail 10 m below it, radius r, condensate c. */
function row(x: number, z: number, r: number, c: number, column = 0): number[] {
  return [x, 0, z, x, 0, z - 10, r, c, 0, 0, 0, 300, column];
}

function track(samples: number[][][], times: number[]): CloudTrack {
  const lumps = samples[0]?.length ?? 0;
  return new CloudTrack(
    {
      lumps,
      fields: [...CLOUD_FIELDS],
      times,
      jet: [
        { t: 0, reach: 10, end: [0, 0, 0] },
        { t: 2, reach: 200, end: [0, 0, 100] },
        { t: 4, reach: 350, end: [100, 0, 300] },
      ],
    },
    Float32Array.from(samples.flat(2)),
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

  it('follows the jet down to the ground or the column between firings, and nowhere else', () => {
    const end = [0, 0, 0];
    expect(t.jetAt(1, end)).toBeCloseTo(105);
    expect(end).toEqual([0, 0, 50]);
    expect(t.jetAt(3, end)).toBeCloseTo(275);
    expect(end).toEqual([50, 0, 200]);
    expect(t.jetAt(4)).toBeCloseTo(350);
    expect(t.jetAt(-1)).toBe(0);
    expect(t.jetAt(5)).toBe(0);
  });

  it('rejects a record laid out differently', () => {
    const info = { lumps: 1, fields: ['headX'], times: [0], jet: [] };
    expect(() => new CloudTrack(info, new Float32Array(1))).toThrow();
  });
});
