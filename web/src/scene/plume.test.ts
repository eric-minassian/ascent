import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { emptyProfile, JET_STRIDE, type JetProfile } from '../sim/cloud.ts';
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
    jet: null,
    padFrame: new THREE.Quaternion(),
    ground: 0,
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

  /**
   * The stack's jet out to `reach` m: 4 stations, b = 0.2·x + `b0` m wide, slowing from 3 km/s,
   * trailing `drift` m east per metre behind the exits. The plume's parent and the pad are both
   * unturned, so the exits point down and the jet runs down from them.
   */
  function simulated(reach: number, column: boolean, b0 = 1, drift = 0): JetProfile {
    const jet = emptyProfile(4);
    jet.reach = reach;
    jet.column = column;
    jet.flow = 2_500;
    jet.count = 4;
    for (let i = 0; i < 4; i++) {
      const x = reach ** (i / 3);
      const row = [x, b0 + 0.2 * x, 3_000 / (1 + x / 10), 1 / (1 + x / 10), 300, 2, drift * x, 0, -x];
      jet.stations.set(row, i * JET_STRIDE);
    }
    return jet;
  }

  it('draws the jet out as far as the simulator follows it', () => {
    const { plume, uniforms } = mounted(exhaust());
    const drawn = (jet: JetProfile | null) => {
      plume.update({ ...input(9, 0), jet }, air, new THREE.PerspectiveCamera());
      return Number(uniforms.boxLength?.value) * Number(uniforms.exitRadius?.value);
    };
    expect(drawn(null)).toBeLessThan(400);
    expect(drawn(simulated(400, false))).toBeGreaterThan(400);
    // Where the column carries on from it, it ends right there.
    expect(drawn(simulated(400, true))).toBeCloseTo(400, 6);
  });

  it('bounds the plume by the jet it draws, the simulated one only past the core', () => {
    const { plume, uniforms } = mounted(exhaust());
    const camera = new THREE.PerspectiveCamera();
    // High up the simulated jet is already wide at the exits, where the nozzle's own is drawn.
    plume.update({ ...input(9, 0), jet: simulated(1_000, true, 20) }, air, camera);
    const cone = uniform(uniforms, 'envelope', THREE.Vector2);
    const exitRadius = 0.46 * 3;
    const length = Number(uniforms.boxLength?.value);
    const top = (20 + 0.2 * 1_000) / exitRadius;
    // Out to 2.5 half-density radii at the end, and no wider than that asks for.
    expect(cone.x + cone.y * length).toBeGreaterThanOrEqual(2.5 * Math.sqrt(Math.LN2 / 2) * top * 0.99);
    expect(cone.y).toBeLessThan(1);
  });

  it('reads the simulated jet in its own exit radii, slowing against its speed at the exits', () => {
    const { plume, uniforms } = mounted(exhaust());
    plume.update({ ...input(9, 0), jet: simulated(1_000, true) }, air, new THREE.PerspectiveCamera());
    const exitRadius = 0.46 * 3;
    const far = uniform(uniforms, 'far', THREE.Vector4);
    expect(far.x).toBeCloseTo(1 / exitRadius, 6);
    expect(far.y).toBeCloseTo(1_000 / exitRadius, 3);
    expect(far.z).toBe(1);
    expect(far.w).toBe(1);
    const shape: unknown = uniforms.farShape?.value;
    const stations = Array.isArray(shape) ? shape.filter((v) => v instanceof THREE.Vector4) : [];
    expect(stations).toHaveLength(16);
    const end = stations.at(-1);
    expect(end?.x).toBeCloseTo((1 + 0.2 * 1_000) / exitRadius, 3);
    expect(end?.y).toBeCloseTo(1.1 / 101, 6);
    expect(end?.z).toBeCloseTo(1 / 101, 6);
    // Each of the shader's stations sits as far along in log x as its place in the record.
    const middle = stations[5];
    const k = (5 / 15) * 3;
    const x = 1_000 ** (k / 3);
    expect(middle?.x).toBeCloseTo((1 + 0.2 * x) / exitRadius, 6);
  });

  it('trails the simulated jet off the axis as it runs, and bounds it there', () => {
    const { plume, uniforms } = mounted(exhaust());
    plume.update({ ...input(9, 0), jet: simulated(1_000, true, 1, 0.1) }, air, new THREE.PerspectiveCamera());
    const exitRadius = 0.46 * 3;
    const value: unknown = uniforms.farCentre?.value;
    const centres = Array.isArray(value) ? value.filter((v) => v instanceof THREE.Vector2) : [];
    expect(centres).toHaveLength(16);
    // East is the plume's y while it runs down.
    const x = 1_000 ** (5 / 15);
    expect(centres[5]?.x).toBeCloseTo((0.1 * x) / exitRadius, 4);
    expect(centres[5]?.y).toBeCloseTo(0, 6);
    expect(centres.at(-1)?.x).toBeCloseTo(100 / exitRadius, 3);
    // The cone holds 2.5 half-density radii about the centre at the end.
    const cone = uniform(uniforms, 'envelope', THREE.Vector2);
    const length = Number(uniforms.boxLength?.value);
    const half = (Math.sqrt(Math.LN2 / 2) * (1 + 0.2 * 1_000)) / exitRadius;
    expect(cone.x + cone.y * length).toBeGreaterThanOrEqual((2.5 * half + 100 / exitRadius) * 0.99);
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

  it('stops at the ground, and glows no farther than it', () => {
    // On the equator at 0° longitude, standing up (+x), 20 m over a deck 3 m up.
    const plume = new Plume(exhaust(), 'kerolox', depth);
    const nozzle = new THREE.Object3D();
    nozzle.position.set(6_378_137 + 23, 0, 0);
    nozzle.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), new THREE.Vector3(1, 0, 0));
    nozzle.add(plume.mesh);
    if (!(plume.mesh.material instanceof THREE.ShaderMaterial)) throw new Error('plume material');
    const uniforms = plume.mesh.material.uniforms;
    plume.update({ ...input(9, 23), ground: 3 }, air, new THREE.PerspectiveCamera());
    const exitRadius = 0.46 * 3;
    const ground = uniform(uniforms, 'groundPlane', THREE.Vector4);
    // Up is upstream, against the plume's x, and the exits stand 20 m over the deck.
    expect(ground.x).toBeCloseTo(-1, 6);
    expect(ground.w).toBeCloseTo(20 / exitRadius, 6);
    expect(plume.glowLength).toBeCloseTo(20, 6);
    plume.update({ ...input(9, 2_023), ground: 3 }, air, new THREE.PerspectiveCamera());
    expect(plume.glowLength).toBeGreaterThan(20);
    expect(plume.glowLength).toBeLessThan(2_000);
  });

  it('is measured for its light alone from another camera, then drawn as it was', () => {
    const { plume, uniforms } = mounted(exhaust());
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(0, -10 * 0.46, 0);
    camera.updateMatrixWorld();
    plume.update(input(1, 0), air, camera);
    const vectors = ['seen', 'sunlight', 'skylight', 'cameraPlume'].map((name) =>
      uniform(uniforms, name, THREE.Vector3),
    );
    const drawn = vectors.map((v) => v.clone());
    const side = new THREE.PerspectiveCamera();
    side.position.set(100, -20, 0);
    side.updateMatrixWorld();
    plume.beginMeasure(side, 0.01);
    expect(vectors[0]?.toArray()).toEqual([0.01, 0.01, 0.01]);
    expect(vectors[1]?.length()).toBe(0);
    expect(vectors[2]?.length()).toBe(0);
    expect(vectors[3]?.distanceTo(drawn[3] ?? vectors[3])).toBeGreaterThan(1);
    plume.endMeasure();
    vectors.forEach((v, i) => expect(v.distanceTo(drawn[i] ?? v)).toBeCloseTo(0, 9));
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
