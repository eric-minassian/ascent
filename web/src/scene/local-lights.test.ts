import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { lightsOn } from './earth.ts';
import { ACROSS, ALONG, type Glow, readGlow, SCALE } from './exhaust-light.ts';
import { Floodlights } from './floodlights.ts';
import { LOCAL_LIGHTS, LocalLight, LocalLights, localUniforms } from './local-lights.ts';

const white = (candela: number) => new THREE.Vector3(candela, candela, candela);

describe('LocalLight', () => {
  it('falls off as the square of the distance, softened inside the source', () => {
    const light = new LocalLight();
    light.intensity.copy(white(1e6));
    light.size = 2;
    const at = (d: number) => light.luminous * light.reachAt(new THREE.Vector3(d, 0, 0));
    expect(at(100)).toBeCloseTo(1e6 / (100 ** 2 + 4), 6);
    expect(at(200) / at(100)).toBeCloseTo(0.25, 3);
    // At its middle it gives what it would at its own size off.
    expect(at(0)).toBeCloseTo(1e6 / 4, 6);
  });

  it('lights a surface by the cosine it meets it at, and not from behind', () => {
    const light = new LocalLight();
    light.intensity.copy(white(1e4));
    light.size = 0;
    light.position.set(0, 10, 0);
    const up = new THREE.Vector3(0, 1, 0);
    const below = light.reachAt(new THREE.Vector3(0, 0, 0), up);
    const aside = light.reachAt(new THREE.Vector3(10, 0, 0), up);
    expect(below).toBeCloseTo(1 / 100, 9);
    expect(aside).toBeCloseTo(Math.SQRT1_2 / 200, 9);
    expect(light.reachAt(new THREE.Vector3(0, 0, 0), up.clone().negate())).toBe(0);
  });

  it("keeps a spot's light inside its beam, fading at the edge as three.js does", () => {
    const light = new LocalLight({ angle: 0.3, penumbra: 0.4 });
    light.intensity.copy(white(1e6));
    light.axis.set(1, 0, 0);
    const off = (angle: number) =>
      light.reachAt(new THREE.Vector3(Math.cos(angle), Math.sin(angle), 0).multiplyScalar(100));
    expect(off(0)).toBeGreaterThan(0);
    expect(off(0.3 * 0.6 - 0.01)).toBeCloseTo(off(0), 9);
    expect(off(0.25)).toBeLessThan(off(0));
    expect(off(0.25)).toBeGreaterThan(0);
    expect(off(0.31)).toBe(0);
    // three.js's own spot takes the same half-angle and penumbra.
    const [spot] = light.lights;
    expect(spot).toBeInstanceOf(THREE.SpotLight);
    expect(spot instanceof THREE.SpotLight && spot.angle).toBe(0.3);
  });

  it('gives the three.js light unit-luminance colour and candela times the exposure', () => {
    const light = new LocalLight();
    light.intensity.set(3e5, 2e5, 1e5);
    light.position.set(1, 2, 3);
    light.apply(0.01);
    const [point] = light.lights;
    const c = point?.color ?? new THREE.Color();
    expect(0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b).toBeCloseTo(1, 6);
    expect(c.r / c.b).toBeCloseTo(3, 6);
    expect(point?.intensity).toBeCloseTo(light.luminous * 0.01, 6);
    expect(point?.position.toArray()).toEqual([1, 2, 3]);
  });

  it('shares a wide source round a ring about its axis, square to it', () => {
    const light = new LocalLight(null, 4);
    light.intensity.copy(white(4e6));
    light.position.set(10, 20, 30);
    light.axis.set(0, 1, 0);
    light.radius = 5;
    light.apply(1);
    expect(light.lights).toHaveLength(4);
    const middle = new THREE.Vector3();
    for (const l of light.lights) {
      expect(l.intensity).toBeCloseTo(1e6, 3);
      expect(l.position.y).toBeCloseTo(20, 9);
      expect(l.position.distanceTo(light.position)).toBeCloseTo(5, 9);
      middle.add(l.position);
    }
    expect(middle.multiplyScalar(1 / 4).distanceTo(light.position)).toBeCloseTo(0, 9);
  });
});

describe('LocalLights', () => {
  it("loads lights into a shader's frame, unlit ones left out", () => {
    const lights = new LocalLights();
    const spot = new LocalLight({ angle: 0.5, penumbra: 0.2 });
    spot.intensity.copy(white(5));
    spot.position.set(6_378_000, 100, 0);
    spot.axis.set(0, 1, 0);
    const off = new LocalLight();
    lights.add(spot, off);
    const u = localUniforms();
    // A frame turned a quarter about z and moved to the light's neighbourhood.
    const toFrame = new THREE.Matrix4()
      .makeRotationZ(Math.PI / 2)
      .multiply(new THREE.Matrix4().makeTranslation(-6_378_000, 0, 0));
    lights.load(u, toFrame);
    expect(u.localCount.value).toBe(1);
    const [position, axis, shape] = [u.localPosition.value[0], u.localAxis.value[0], u.localShape.value[0]];
    expect(position?.x).toBeCloseTo(-100, 6);
    expect(position?.y).toBeCloseTo(0, 6);
    expect(axis?.x).toBeCloseTo(-1, 9);
    expect(shape?.x).toBeCloseTo(Math.cos(0.5), 9);
    expect(shape?.y).toBeCloseTo(Math.cos(0.4), 9);
  });

  it('takes the brightest where there are more than a shader can', () => {
    const lights = new LocalLights();
    for (let i = 1; i <= LOCAL_LIGHTS + 3; i++) {
      const light = new LocalLight();
      light.intensity.copy(white(i));
      lights.add(light);
    }
    const u = localUniforms();
    lights.load(u, new THREE.Matrix4());
    expect(u.localCount.value).toBe(LOCAL_LIGHTS);
    expect(Math.min(...u.localIntensity.value.map((v) => v.x))).toBe(4);
  });
});

describe('lightsOn', () => {
  it('has lights off by day, on by night, and coming on through dusk', () => {
    const sine = (deg: number) => Math.sin(THREE.MathUtils.degToRad(deg));
    expect(lightsOn(sine(30))).toBe(0);
    expect(lightsOn(sine(-10))).toBe(1);
    expect(lightsOn(sine(-2))).toBeGreaterThan(lightsOn(sine(1)));
    expect(lightsOn(sine(-2))).toBeLessThan(1);
  });
});

describe('readGlow', () => {
  const image = (radiance: (x: number, y: number) => [number, number, number]) => {
    const pixels = new Uint16Array(ACROSS * ALONG * 4);
    for (let j = 0; j < ALONG; j++) {
      for (let i = 0; i < ACROSS; i++) {
        const k = (j * ACROSS + i) * 4;
        const rgb = radiance(i, j);
        for (let c = 0; c < 3; c++) pixels[k + c] = THREE.DataUtils.toHalfFloat((rgb[c] ?? 0) * SCALE);
      }
    }
    return pixels;
  };
  const glow = (): Glow => ({ intensity: new THREE.Vector3(), centre: new THREE.Vector3(), size: 0, radius: 0 });
  const framing = { centre: new THREE.Vector3(0, -40, 0), width: 12, height: 80, jitter: [0, 0] as [number, number] };

  it('is the radiance over the image times the area each pixel covers', () => {
    // A patch 6 m by 20 m glowing at 10⁵ cd/m² is 1.2×10⁷ cd seen square on.
    // The middle half across (6 m) and the second quarter up (20 m) of a view 12 m by 80 m.
    const patch = image((i, j) =>
      i >= ACROSS / 4 && i < (3 * ACROSS) / 4 && j >= ALONG / 4 && j < ALONG / 2 ? [1e5, 8e4, 5e4] : [0, 0, 0],
    );
    const out = readGlow(patch, framing, glow());
    expect(out.intensity.x).toBeCloseTo(1e5 * 6 * 20, -4);
    expect(out.intensity.z / out.intensity.x).toBeCloseTo(0.5, 2);
    // Its middle, in the body's frame: centred across, 10 m below the middle of the view.
    expect(out.centre.x).toBeCloseTo(0, 6);
    expect(out.centre.y).toBeCloseTo(-40 - 10, 6);
    // A uniform rectangle's spread about its middle: √((w² + h²)/12).
    expect(out.size).toBeCloseTo(Math.sqrt((6 ** 2 + 20 ** 2) / 12), 2);
    // Round the axis, as wide across as it shows side-on: a ring as far out as its spread across, √2 over.
    expect(out.radius).toBeCloseTo(Math.sqrt((2 * 6 ** 2) / 12), 2);
  });

  it('places the light where the brightest of it is', () => {
    const [low, high, middle] = [ALONG / 8, (7 * ALONG) / 8, ACROSS / 2];
    const two = image((i, j) =>
      i === middle && j === low ? [3e5, 3e5, 3e5] : i === middle && j === high ? [1e5, 1e5, 1e5] : [0, 0, 0],
    );
    const out = readGlow(two, framing, glow());
    const row = (j: number) => -40 + ((j + 0.5) / ALONG - 0.5) * 80;
    expect(out.centre.y).toBeCloseTo(0.75 * row(low) + 0.25 * row(high), 3);
  });

  it('follows the view the jitter moved', () => {
    const spot = image((i, j) => (i === ACROSS / 2 && j === ALONG / 2 ? [1e5, 1e5, 1e5] : [0, 0, 0]));
    const still = readGlow(spot, framing, glow()).centre.clone();
    const moved = readGlow(spot, { ...framing, jitter: [0.5, 0.25] }, glow()).centre;
    expect(moved.x - still.x).toBeCloseTo(0.5 * (12 / ACROSS), 6);
    expect(moved.y - still.y).toBeCloseTo(-0.25 * (80 / ALONG), 6);
  });

  it('is dark where nothing glows', () => {
    const out = readGlow(
      image(() => [0, 0, 0]),
      framing,
      glow(),
    );
    expect(out.intensity.length()).toBe(0);
    expect(out.size).toBe(0);
  });
});

describe('Floodlights', () => {
  it('light a stack at around a thousand lux at night and leave the country round dark', () => {
    const floods = new Floodlights(60);
    const lights = new LocalLights();
    lights.add(...floods.lights);
    floods.update(new THREE.Vector3(1, 1, 1), 1, 1, new THREE.Vector3(0, 30, 2_000));
    // The stack's side, square to each bank.
    const middle = lights.illuminanceAt(new THREE.Vector3(0, 30, 0));
    expect(middle).toBeGreaterThan(1_000);
    expect(middle).toBeLessThan(5_000);
    expect(lights.illuminanceAt(new THREE.Vector3(0, 0, 3_000), new THREE.Vector3(0, 1, 0))).toBe(0);
    floods.update(new THREE.Vector3(1, 1, 1), 0, 1, new THREE.Vector3(0, 30, 2_000));
    expect(lights.illuminanceAt(new THREE.Vector3(0, 30, 0))).toBe(0);
  });
});
