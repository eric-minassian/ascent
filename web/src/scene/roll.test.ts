import { describe, expect, it } from 'vitest';
import { Track, type Vec3 } from '../sim/track.ts';
import { Bellies } from './roll.ts';

const FIELDS = ['t', 'x', 'y', 'z', 'vx', 'vy', 'vz', 'thrust', 'ax', 'ay', 'az'];

interface Sample {
  t: number;
  r?: Vec3;
  v: Vec3;
  axis: Vec3;
  thrust?: number;
}

function track(samples: Sample[]): Track {
  const data = samples.flatMap((s) => [s.t, ...(s.r ?? [6_500_000, 0, 0]), ...s.v, s.thrust ?? 0, ...s.axis]);
  return new Track(Float64Array.from(data), FIELDS);
}

const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (v: Vec3): Vec3 => {
  const n = Math.hypot(...v);
  return [v[0] / n, v[1] / n, v[2] / n];
};

describe('Bellies', () => {
  // Coming in nose first 60° off the flow, which runs along −x (straight down) and +y.
  const v: Vec3 = [-3_000, 6_000, 0];
  const along = unit(v);
  const lift: Vec3 = unit([6_000, 3_000, 0]);
  const axis = unit([
    along[0] * Math.cos(Math.PI / 3) + lift[0] * Math.sin(Math.PI / 3),
    along[1] * Math.cos(Math.PI / 3) + lift[1] * Math.sin(Math.PI / 3),
    0,
  ]);
  const out: Vec3 = [0, 0, 0];

  it('turns a flapped stage belly into the flow across its axis', () => {
    const bellies = new Bellies(track([{ t: 0, v, axis }]), 0, true, [0, 0, 1]);
    const belly = bellies.at(0, axis, out);
    const across = unit([v[0] - dot(v, axis) * axis[0], v[1] - dot(v, axis) * axis[1], v[2] - dot(v, axis) * axis[2]]);
    expect(dot(belly, across)).toBeCloseTo(1, 9);
  });

  it('keeps the roll it had while it burns, and a stage without flaps never turns', () => {
    for (const bellies of [
      new Bellies(track([{ t: 0, v, axis, thrust: 1e6 }]), 0, true, [0, 0, 1]),
      new Bellies(track([{ t: 0, v, axis }]), 0, false, [0, 0, 1]),
    ])
      expect(bellies.at(0, axis, out)).toEqual([0, 0, 1]);
  });

  it('holds the last roll once the flow runs along the axis, square to the axis as it turns', () => {
    const upright: Vec3 = unit([1, 0.2, 0.1]);
    const bellies = new Bellies(
      track([
        { t: 0, v, axis },
        // Falling straight down its axis: no flow across it.
        { t: 1, v: [-50, 0, 0], axis: [1, 0, 0] },
        { t: 2, v: [-5, 0, 0], axis: upright },
      ]),
      0,
      true,
      [0, 0, 1],
    );
    // Carried round as the nose pitches up: no roll about the axis on the way.
    const entry: Vec3 = [...bellies.at(0, axis, out)];
    expect(dot(bellies.at(1, [1, 0, 0], out), [0, 0, 1])).toBeCloseTo(0, 9);
    expect(dot(out, entry)).toBeCloseTo(dot(axis, [1, 0, 0]), 9);
    let last: Vec3 = [...out];
    for (const [t, a] of [
      [1.5, unit([1, 0.1, 0.05])],
      [2, upright],
    ] as [number, Vec3][]) {
      const belly = bellies.at(t, a, out);
      expect(Math.hypot(...belly)).toBeCloseTo(1, 9);
      expect(dot(belly, a)).toBeCloseTo(0, 9);
      expect(dot(belly, last)).toBeGreaterThan(0.95);
      last = [...belly];
    }
  });

  it('takes the Earth’s turning out of the flow', () => {
    // Standing still over the turning Earth, the air moves with the ground: no flow at all.
    const omega = 7.292_115e-5;
    const r: Vec3 = [6_378_137, 0, 0];
    const still = new Bellies(track([{ t: 0, r, v: [0, omega * r[0], 0], axis: [0, 0, 1] }]), omega, true, [1, 0, 0]);
    expect(still.at(0, [0, 0, 1], out)).toEqual([1, 0, 0]);
  });
});
