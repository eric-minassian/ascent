import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { slopeVariance } from '../earth.ts';
import { lunarPhase, MOON_RADIUS, moonlight } from './moon.ts';
import { HIGHLIGHT_STOPS, METER_SIZE, meterReading } from './pipeline.ts';
import { precession } from './stars.ts';

describe('precession', () => {
  it('turns the pole by θ = 2004.31″ a century (IAU 1976)', () => {
    const pole = new THREE.Vector3(0, 0, 1).applyMatrix4(precession(25));
    const arcsec = THREE.MathUtils.radToDeg(pole.angleTo(new THREE.Vector3(0, 0, 1))) * 3600;
    expect(arcsec).toBeCloseTo(2004.3109 * 0.25 - 0.42665 * 0.0625, 1);
  });

  it('moves the equinox along the equator by ζ + z', () => {
    const equinox = new THREE.Vector3(1, 0, 0).applyMatrix4(precession(25));
    const ra = THREE.MathUtils.radToDeg(Math.atan2(equinox.y, equinox.x)) * 3600;
    expect(ra).toBeCloseTo(2306.2181 * 0.5 + (0.30188 + 1.09468) * 0.0625, 0);
  });
});

describe('moonlight', () => {
  const sun = new THREE.Vector3(1, 0, 0);
  const illuminance = new THREE.Vector3(128_000, 128_000, 128_000);

  it('is about 0.3 lux from a full Moon at its mean distance', () => {
    const full = moonlight(new THREE.Vector3(-384_400_000, 0, 0), sun, illuminance, new THREE.Vector3());
    expect(full.x).toBeGreaterThan(0.25);
    expect(full.x).toBeLessThan(0.35);
  });

  it('falls to about a tenth at quarter Moon and to almost nothing at new Moon', () => {
    expect(lunarPhase(Math.PI / 2)).toBeCloseTo(0.091, 2);
    expect(lunarPhase(Math.PI)).toBeLessThan(1e-3);
  });

  it('subtends the Moon’s half-degree', () => {
    expect(THREE.MathUtils.radToDeg(2 * Math.atan(MOON_RADIUS / 384_400_000))).toBeCloseTo(0.518, 2);
  });
});

describe('sea surface', () => {
  it('roughens with the wind as Cox and Munk measured', () => {
    expect(slopeVariance(0)).toBeCloseTo(0.003, 6);
    expect(slopeVariance(10)).toBeCloseTo(0.0542, 6);
  });
});

/** The meter's cells, each lit through and drawn at `log2(cell)` log₂ luminance. */
function meterFrame(log2: (i: number, j: number) => number | null): Uint8Array {
  const p = new Uint8Array(METER_SIZE * METER_SIZE * 4);
  for (let j = 0; j < METER_SIZE; j++) {
    for (let i = 0; i < METER_SIZE; i++) {
      const l = log2(i, j);
      if (l === null) continue;
      const v = ((l + 24) / 48) * 255;
      const k = (j * METER_SIZE + i) * 4;
      p[k] = Math.floor(v);
      p[k + 1] = Math.round((v - Math.floor(v)) * 255);
      p[k + 2] = 255;
    }
  }
  return p;
}

describe('the exposure meter', () => {
  // Drawn at exposure 1, a luminance of 2^l cd/m² is middle grey at EV log2(2^l · 100 / 12.5).
  const evFor = (l: number) => l + Math.log2(100 / 12.5);

  it('puts an even frame at middle grey, by day or night', () => {
    const even = meterFrame(() => 3);
    expect(meterReading(even, 1, 0)).toBeCloseTo(evFor(3), 2);
    expect(meterReading(even, 1, 1)).toBeCloseTo(evFor(3), 2);
  });

  it('in sunlight keeps a bright vehicle against faint sky from burning out', () => {
    // Faint high-altitude sky, with a sunlit vehicle twelve stops brighter across the middle.
    const middle = (i: number, j: number) => Math.abs(i - 23.5) < 6 && Math.abs(j - 23.5) < 6;
    const frame = meterFrame((i, j) => (middle(i, j) ? 6 : -6));
    const averaged = meterReading(frame, 1, 0);
    const held = meterReading(frame, 1, 1);
    expect(evFor(6) - averaged).toBeGreaterThan(HIGHLIGHT_STOPS + 2);
    expect(evFor(6) - held).toBeCloseTo(HIGHLIGHT_STOPS, 0);
  });

  it('opens up to look again when nothing in the frame is lit', () => {
    expect(
      meterReading(
        meterFrame(() => null),
        1 / 1.2,
        1,
      ),
    ).toBe(-6);
  });
});
