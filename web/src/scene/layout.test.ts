import { describe, expect, it } from 'vitest';
import { engineLayout, litSeats, ringedLayout } from './layout.ts';

/** The closest two nozzles come, centre to centre. */
function closest(points: [number, number][]): number {
  let best = Infinity;
  for (let i = 0; i < points.length; i++)
    for (let j = i + 1; j < points.length; j++) {
      const [a, b] = [points[i]!, points[j]!];
      best = Math.min(best, Math.hypot(a[0] - b[0], a[1] - b[1]));
    }
  return best;
}

describe('engineLayout', () => {
  it('keeps nine engines as a ring of eight round one', () => {
    const points = engineLayout(9, 1.83, 0.46);
    expect(points).toHaveLength(9);
    expect(points.at(-1)).toEqual([0, 0]);
    const ring = points.slice(0, 8).map((p) => Math.hypot(...p));
    for (const r of ring) expect(r).toBeCloseTo(ring[0]!, 9);
  });

  it('packs a large cluster in rings under the base without overlapping', () => {
    const exit = 0.65;
    const points = engineLayout(33, 4.5, exit);
    expect(points).toHaveLength(33);
    expect(closest(points)).toBeGreaterThanOrEqual(2 * exit - 1e-9);
    for (const p of points) expect(Math.hypot(...p) + exit).toBeLessThanOrEqual(4.5 + 1e-9);
  });

  it('spills a cluster too big for its base past the rim, still apart', () => {
    const exit = 0.9;
    const points = engineLayout(30, 1.5, exit);
    expect(points).toHaveLength(30);
    expect(closest(points)).toBeGreaterThanOrEqual(2 * exit - 1e-9);
  });
});

describe('ringedLayout', () => {
  it("seats Super Heavy's 33 as rings of 3, 10 and 20 that never overlap", () => {
    const exit = 0.65;
    const seats = ringedLayout([3, 10, 20], exit);
    expect(seats).toHaveLength(33);
    expect(seats.filter((s) => s.ring === 0)).toHaveLength(3);
    expect(seats.filter((s) => s.ring === 1)).toHaveLength(10);
    expect(seats.filter((s) => s.ring === 2)).toHaveLength(20);
    expect(closest(seats.map((s) => [s.x, s.z]))).toBeGreaterThanOrEqual(2 * exit - 1e-9);
    // Each ring lies on one circle, farther out than the one inside it.
    const radii = [0, 1, 2].map((ring) => seats.filter((s) => s.ring === ring).map((s) => Math.hypot(s.x, s.z)));
    for (const ring of radii) for (const r of ring) expect(r).toBeCloseTo(ring[0]!, 9);
    expect(radii[1]![0]!).toBeGreaterThan(radii[0]![0]!);
    expect(radii[2]![0]!).toBeGreaterThan(radii[1]![0]!);
  });
});

describe('litSeats', () => {
  const rings = [3, 10, 20];
  const lit = (n: number) => litSeats(rings, n);
  const count = (seats: boolean[]) => seats.filter(Boolean).length;

  it('lights exactly as many as burn, the middle first', () => {
    for (const n of [0, 3, 5, 13, 32, 33]) expect(count(lit(n))).toBe(n);
    expect(lit(3).slice(0, 3)).toEqual([true, true, true]);
    expect(count(lit(13).slice(0, 13))).toBe(13);
  });

  it('spreads a partly lit ring evenly: hot staging’s two are opposite', () => {
    const inner = lit(5).slice(3, 13);
    const on = inner.flatMap((b, i) => (b ? [i] : []));
    expect(on).toHaveLength(2);
    expect(Math.abs(on[1]! - on[0]!)).toBe(5);
    const seats = ringedLayout(rings, 0.65);
    let [x, z] = [0, 0];
    lit(5).forEach((burning, i) => {
      if (burning) [x, z] = [x + seats[i]!.x, z + seats[i]!.z];
    });
    expect(Math.hypot(x, z)).toBeLessThan(1e-9);
  });
});
