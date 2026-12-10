import { describe, expect, it } from 'vitest';
import { engineLayout } from './layout.ts';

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
