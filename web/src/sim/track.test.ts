import { describe, expect, it } from 'vitest';
import { MU } from './geo.ts';
import { Track, type Vec3 } from './track.ts';

const FIELDS = ['t', 'x', 'y', 'z', 'vx', 'vy', 'vz', 'ax', 'ay', 'az', 'engines'];

/** A circular orbit in the equatorial plane, sampled every `step` seconds. */
function circularTrack(step: number, samples: number): { track: Track; radius: number; n: number } {
  const radius = 6_778_137;
  const n = Math.sqrt(MU / radius ** 3);
  const data: number[] = [];
  for (let i = 0; i < samples; i++) {
    const t = i * step;
    const a = n * t;
    const v = n * radius;
    data.push(
      t,
      radius * Math.cos(a),
      radius * Math.sin(a),
      0,
      -v * Math.sin(a),
      v * Math.cos(a),
      0,
      0,
      1,
      0,
      i < 3 ? 9 : 1,
    );
  }
  return { track: new Track(new Float64Array(data), FIELDS), radius, n };
}

describe('Track', () => {
  it('interpolates an orbit between samples 20 s apart to well under a metre', () => {
    const { track, radius, n } = circularTrack(20, 10);
    const pos: Vec3 = [0, 0, 0];
    const vel: Vec3 = [0, 0, 0];
    for (const t of [3.3, 10, 47.9, 171]) {
      track.state(t, pos, vel);
      expect(Math.hypot(pos[0] - radius * Math.cos(n * t), pos[1] - radius * Math.sin(n * t))).toBeLessThan(0.5);
      expect(Math.hypot(...vel) - n * radius).toBeLessThan(0.01);
    }
  });

  it('clamps outside its span and finds samples in any order of lookups', () => {
    const { track } = circularTrack(5, 6);
    expect(track.start).toBe(0);
    expect(track.end).toBe(25);
    expect(track.index(-4)).toBe(0);
    expect(track.index(99)).toBe(4);
    expect(track.index(12)).toBe(2);
    expect(track.index(7)).toBe(1);
    expect(track.index(13)).toBe(2);
    expect(track.covers(25)).toBe(true);
    expect(track.covers(25.1)).toBe(false);
  });

  it('reads stepwise fields without interpolating them', () => {
    const { track } = circularTrack(5, 6);
    expect(track.step('engines', 9.9)).toBe(9);
    expect(track.step('engines', 15)).toBe(1);
    expect(track.value('engines', 12.5)).toBe(5);
  });
});
