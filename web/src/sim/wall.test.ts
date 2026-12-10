import { describe, expect, it } from 'vitest';
import { WallRecord } from './wall.ts';

/** Rows of [t, exhaust, ...two stations]. */
const record = (rows: number[][]) => new WallRecord(new Float32Array(rows.flat()), 2);

describe('WallRecord', () => {
  it('interpolates between rows of the same skirt', () => {
    const wall = record([
      [10, 1, 300, 300],
      [10.25, 1, 500, 400],
      [10.5, 1, 700, 500],
    ]);
    const out = new Float32Array(2);
    expect(wall.at(10.375, out)).toBe(1);
    expect([...out]).toEqual([600, 450]);
  });

  it('reads nothing outside its rows', () => {
    const wall = record([
      [10, 1, 300, 300],
      [11, 1, 900, 800],
    ]);
    const out = new Float32Array(2);
    expect(wall.at(9.9, out)).toBe(-1);
    expect(wall.at(11.1, out)).toBe(-1);
  });

  it('holds a skirt up to the row where another stage takes over', () => {
    const wall = record([
      [0, 0, 1000, 900],
      [1, 2, 300, 300],
      [2, 2, 600, 500],
    ]);
    const out = new Float32Array(2);
    expect(wall.at(0.5, out)).toBe(0);
    expect([...out]).toEqual([1000, 900]);
    expect(wall.at(1.5, out)).toBe(2);
    expect([...out]).toEqual([450, 400]);
  });
});
