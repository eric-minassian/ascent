import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { slopeVariance } from '../earth.ts';
import { lunarPhase, MOON_RADIUS, moonlight } from './moon.ts';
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
