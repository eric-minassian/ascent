import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { Exhaust } from '../sim/types.ts';
import { airTemperature, expandedJet, Plume, type PlumeAir, type PlumeInput } from './plume.ts';
import { LAYER_GLOW } from './sky/pipeline.ts';

/** A jet table whose rows are easy to read back: row i at ln(pc/pa) = i/2. */
function exhaust(overrides: Partial<Exhaust> = {}): Exhaust {
  return {
    exitDiameter: 0.92,
    expansion: 16,
    chambers: 1,
    thrustVac: 981_000,
    chamberPressure: 12e6,
    exitPressureRatio: 1 / 150,
    exitTemperature: 1_800,
    chamberTemperature: 3_650,
    gamma: 1.2,
    jetStep: 0.5,
    jet: Array.from({ length: 61 }, (_, i) => [0.01 * i, 1 + 0.5 * i, 2 + i, 10 + i]),
    skirt: null,
    ...overrides,
  };
}

const air: PlumeAir = {
  pressureAt: (altitude) => 101_325 * Math.exp(-altitude / 7_000),
  blackbodyTable: new THREE.DataTexture(),
  layout: { blackbodyRange: [500, 50_000], blackbodySamples: 256 },
};

const depth = {
  sceneDepth: { value: null },
  logDepthFar: { value: 1 },
  resolution: { value: new THREE.Vector2(1, 1) },
};

function input(nozzles: number, altitude: number): PlumeInput {
  return {
    nozzles,
    level: 1,
    altitude,
    reach: 0,
    seen: new THREE.Vector3(1e-4, 1e-4, 1e-4),
    sunlight: new THREE.Vector3(1e5, 1e5, 1e5),
    skylight: new THREE.Vector3(1e4, 1e4, 1e4),
    sun: new THREE.Vector3(1, 0, 0),
  };
}

function uniform<T>(uniforms: Record<string, THREE.IUniform>, name: string, type: new () => T): T {
  const value: unknown = uniforms[name]?.value;
  if (!(value instanceof type)) throw new Error(`no ${name}`);
  return value;
}

function mounted(e: Exhaust): { plume: Plume; uniforms: Record<string, THREE.IUniform> } {
  const plume = new Plume(e, 'kerolox', depth);
  new THREE.Object3D().add(plume.mesh);
  if (!(plume.mesh.material instanceof THREE.ShaderMaterial)) throw new Error('plume material');
  return { plume, uniforms: plume.mesh.material.uniforms };
}

describe('air temperature', () => {
  it('follows the US Standard Atmosphere 1976', () => {
    expect(airTemperature(0)).toBeCloseTo(288.15, 2);
    expect(airTemperature(15_000)).toBeCloseTo(216.65, 2);
    expect(airTemperature(50_000)).toBeCloseTo(270.65, 2);
    expect(airTemperature(80_000)).toBeCloseTo(198.64, 1);
  });
});

describe('expanded jet', () => {
  it('reads the table at ln(chamber / ambient), in exit radii', () => {
    const jet = expandedJet(exhaust({ exitPressureRatio: 1 }), Math.exp(1.25), 1);
    expect(jet.radius).toBeCloseTo(2.25, 6);
    expect(jet.cell).toBeCloseTo(2 * 4.5, 6);
    expect(jet.core).toBeCloseTo(2 * 12.5, 6);
    expect(jet.first).toBeCloseTo(jet.cell / 2, 6);
  });

  it('reaches the isentropic Mach number at the ambient pressure', () => {
    // γ = 1.2 into a hundredth of the chamber's pressure: M = √(10 (100^(1/6) − 1)).
    expect(expandedJet(exhaust(), 100, 1).mach).toBeCloseTo(3.3974, 3);
  });

  it('measures the mismatch either way round', () => {
    const e = exhaust({ exitPressureRatio: 0.01 });
    expect(expandedJet(e, 100, 0.5).mismatch).toBeCloseTo(2, 6);
    expect(expandedJet(e, 100, 3).mismatch).toBeCloseTo(3, 6);
  });

  it('keeps most of a strongly underexpanded jet inside Simons’s half-density cone', () => {
    // Past the table's last row: the jet into vacuum.
    const jet = expandedJet(exhaust(), 1e20, 1e-20);
    const lip = 0.6;
    const halfDensity = ((2 * lip) / Math.PI) * Math.acos(0.5 ** 0.1);
    expect(Math.atan(jet.tan)).toBeCloseTo(halfDensity, 2);
    expect(Math.atan(jet.tan)).toBeLessThan(lip / 3);
  });

  it('mixes with air below about 50 km and not in near vacuum', () => {
    expect(expandedJet(exhaust(), 12e6, 1_000).air).toBe(1);
    expect(expandedJet(exhaust(), 12e6, 0.01).air).toBe(0);
  });
});

describe('plume', () => {
  it('hides when nothing fires', () => {
    const { plume } = mounted(exhaust());
    expect(plume.update(input(0, 0), air, new THREE.PerspectiveCamera())).toBe(false);
    expect(plume.mesh.visible).toBe(false);
    expect(plume.mesh.layers.isEnabled(LAYER_GLOW)).toBe(true);
  });

  it('draws the jet out as far as the simulator follows it', () => {
    const { plume, uniforms } = mounted(exhaust());
    const drawn = (reach: number) => {
      plume.update({ ...input(9, 0), reach }, air, new THREE.PerspectiveCamera());
      return Number(uniforms.boxLength?.value) * Number(uniforms.exitRadius?.value);
    };
    expect(drawn(0)).toBeLessThan(400);
    expect(drawn(400)).toBeGreaterThan(400);
  });

  it('draws a cluster as one jet of the nozzles’ combined exit', () => {
    const { plume, uniforms } = mounted(exhaust());
    expect(plume.update(input(9, 0), air, new THREE.PerspectiveCamera())).toBe(true);
    expect(uniforms.exitRadius?.value).toBeCloseTo(0.46 * 3, 6);
  });

  it('afterburns in thick air and not in thin', () => {
    const { plume, uniforms } = mounted(exhaust());
    const camera = new THREE.PerspectiveCamera();
    plume.update(input(1, 0), air, camera);
    expect(uniform(uniforms, 'mixing', THREE.Vector4).y).toBe(1);
    plume.update(input(1, 60_000), air, camera);
    expect(uniform(uniforms, 'mixing', THREE.Vector4).y).toBe(0);
  });

  it('puts the camera in the plume’s frame, x downstream in exit radii', () => {
    const { plume, uniforms } = mounted(exhaust());
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(0, -10 * 0.46, 0);
    camera.updateMatrixWorld();
    plume.update(input(1, 0), air, camera);
    const at = uniform(uniforms, 'cameraPlume', THREE.Vector3);
    expect(at.x).toBeCloseTo(10, 6);
    expect(Math.hypot(at.y, at.z)).toBeCloseTo(0, 6);
  });
});
