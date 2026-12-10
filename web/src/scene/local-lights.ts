// Lights near the ground: the pad's floodlights and the exhaust's own glow. Each lights the scene
// twice over by the same law, its luminous intensity in the beam over the square of the distance:
// through three.js lights for the standard materials, and through uniforms for the scene's own
// shaders (the Earth's surface and the exhaust cloud), which take positions in their own frames.
import * as THREE from 'three';

/** Most local lights a shader takes in. */
export const LOCAL_LIGHTS = 8;

const LUMINANCE = new THREE.Vector3(0.2126, 0.7152, 0.0722);

/**
 * One light: where it is, how bright, and into what cone it shines. A wide source (a plume, wider
 * than the vehicle it hangs from) can shine on the standard materials as a ring of points about
 * its axis, so that up close it lights the sides of what stands over it, as a point on the axis
 * never can; from afar the ring is the point.
 */
export class LocalLight {
  /** Earth-fixed position, m. */
  readonly position = new THREE.Vector3();
  /** Luminous intensity along the beam per channel, cd, before the camera's exposure. */
  readonly intensity = new THREE.Vector3();
  /** Earth-fixed unit vector the beam points along (a spot's), or a ring's axis. */
  readonly axis = new THREE.Vector3(0, 0, -1);
  /** The ring's radius, m. */
  radius = 0;
  /** Cosines of the beam's half-angle and of where its edge starts to fade; a point shines all round. */
  cosOuter = -2;
  cosInner = -1;
  /** The source's size, m: nearer than this, the light it gives stops climbing as 1/d². */
  size = 1;
  /** The three.js lights it shines through: a spot, a point, or a ring of points. */
  readonly lights: (THREE.PointLight | THREE.SpotLight)[];
  private readonly scratch = { across: new THREE.Vector3(), other: new THREE.Vector3() };

  /** A spot with this half-angle and penumbra (as three.js has them), or else points: `ring` of them. */
  constructor(spot: { angle: number; penumbra: number } | null = null, ring = 1) {
    if (spot) {
      this.lights = [new THREE.SpotLight(0xffffff, 0, 0, spot.angle, spot.penumbra, 2)];
      // three.js fades a spot's edge between these two cosines (smoothstep, as the shaders do).
      this.cosOuter = Math.cos(spot.angle);
      this.cosInner = Math.cos(spot.angle * (1 - spot.penumbra));
    } else {
      this.lights = Array.from({ length: ring }, () => new THREE.PointLight(0xffffff, 0, 0, 2));
    }
  }

  get luminous(): number {
    return this.intensity.dot(LUMINANCE);
  }

  /**
   * Illuminance at `point` per candela of the light's intensity, m⁻²: the beam's falloff over the
   * square of the distance, and on a surface facing `normal` (Earth-fixed unit vector) its cosine
   * of incidence too; square to the light where there's no normal.
   */
  reachAt(point: THREE.Vector3, normal: THREE.Vector3 | null = null): number {
    if (this.luminous <= 0) return 0;
    const dx = point.x - this.position.x;
    const dy = point.y - this.position.y;
    const dz = point.z - this.position.z;
    const d2 = dx * dx + dy * dy + dz * dz;
    const d = Math.sqrt(d2);
    if (d === 0) return 1 / (this.size * this.size);
    const cos = (dx * this.axis.x + dy * this.axis.y + dz * this.axis.z) / d;
    const incidence = normal ? Math.max(-(dx * normal.x + dy * normal.y + dz * normal.z) / d, 0) : 1;
    return (THREE.MathUtils.smoothstep(cos, this.cosOuter, this.cosInner) * incidence) / (d2 + this.size * this.size);
  }

  /**
   * Sets the three.js lights to match, in the scene's units: unit-luminance colour, and candela
   * times the exposure, shared round the ring.
   */
  apply(exposure: number): void {
    const lux = this.luminous;
    const n = this.lights.length;
    const { across, other } = this.scratch;
    // Two directions square to the axis and each other, for the ring.
    across.set(1, 0, 0);
    if (Math.abs(this.axis.x) > 0.9) across.set(0, 1, 0);
    across.cross(this.axis).normalize();
    other.crossVectors(this.axis, across);
    this.lights.forEach((l, k) => {
      l.intensity = (lux * exposure) / n;
      if (lux > 0) l.color.setRGB(this.intensity.x / lux, this.intensity.y / lux, this.intensity.z / lux);
      const turn = (2 * Math.PI * k) / n;
      l.position
        .copy(this.position)
        .addScaledVector(across, n > 1 ? this.radius * Math.cos(turn) : 0)
        .addScaledVector(other, n > 1 ? this.radius * Math.sin(turn) : 0);
      if (l instanceof THREE.SpotLight) l.target.position.copy(this.position).add(this.axis);
    });
  }
}

/** Uniforms for `LOCAL_LIGHTS_GLSL`. */
export interface LocalUniforms {
  localPosition: THREE.IUniform<THREE.Vector3[]>;
  localAxis: THREE.IUniform<THREE.Vector3[]>;
  localIntensity: THREE.IUniform<THREE.Vector3[]>;
  /** Cosines of the beam's edge and where it starts to fade, and the source's size squared. */
  localShape: THREE.IUniform<THREE.Vector3[]>;
  localCount: THREE.IUniform<number>;
}

export function localUniforms(): LocalUniforms {
  const vectors = () => Array.from({ length: LOCAL_LIGHTS }, () => new THREE.Vector3());
  return {
    localPosition: { value: vectors() },
    localAxis: { value: vectors() },
    localIntensity: { value: vectors() },
    localShape: { value: vectors() },
    localCount: { value: 0 },
  };
}

/** The local lights in a shader: illuminance (lux, before exposure) from light `i` on a surface square to it at `p`, and the unit vector toward it. */
export const LOCAL_LIGHTS_GLSL = /* glsl */ `
#define LOCAL_LIGHTS ${LOCAL_LIGHTS}
uniform vec3 localPosition[LOCAL_LIGHTS];
uniform vec3 localAxis[LOCAL_LIGHTS];
uniform vec3 localIntensity[LOCAL_LIGHTS];
uniform vec3 localShape[LOCAL_LIGHTS];
uniform int localCount;

vec3 localLight(int i, vec3 p, out vec3 l, out float distance) {
  vec3 to = localPosition[i] - p;
  float d2 = dot(to, to);
  distance = sqrt(d2);
  l = distance > 0.0 ? to / distance : vec3(0.0, 1.0, 0.0);
  vec3 shape = localShape[i];
  float beam = smoothstep(shape.x, shape.y, dot(-l, localAxis[i]));
  return localIntensity[i] * beam / (d2 + shape.z);
}
`;

/** The local lights of a scene, kept in its Earth-fixed frame. */
export class LocalLights {
  /** Holds the three.js lights (and the spots' targets). */
  readonly group = new THREE.Group();
  private readonly all: LocalLight[] = [];
  private readonly scratch = { rotation: new THREE.Matrix3() };

  add(...lights: LocalLight[]): void {
    for (const light of lights) {
      this.all.push(light);
      for (const l of light.lights) {
        this.group.add(l);
        if (l instanceof THREE.SpotLight) this.group.add(l.target);
      }
    }
  }

  remove(...lights: LocalLight[]): void {
    for (const light of lights) {
      const i = this.all.indexOf(light);
      if (i < 0) continue;
      this.all.splice(i, 1);
      for (const l of light.lights) {
        this.group.remove(l);
        if (l instanceof THREE.SpotLight) this.group.remove(l.target);
        l.dispose();
      }
    }
  }

  /** Sets every three.js light to match its light at this exposure. */
  apply(exposure: number): void {
    for (const light of this.all) light.apply(exposure);
  }

  /** Illuminance at `point` (on a surface facing `normal`, or square to each light), lux. */
  illuminanceAt(point: THREE.Vector3, normal: THREE.Vector3 | null = null): number {
    let lux = 0;
    for (const light of this.all) lux += light.luminous * light.reachAt(point, normal);
    return lux;
  }

  /** The same per channel into `out`, lux. */
  irradianceAt(point: THREE.Vector3, normal: THREE.Vector3 | null, out: THREE.Vector3): THREE.Vector3 {
    out.set(0, 0, 0);
    for (const light of this.all) out.addScaledVector(light.intensity, light.reachAt(point, normal));
    return out;
  }

  /**
   * Loads the lights that shine into a shader's uniforms, in the frame `toFrame` takes Earth-fixed
   * points into (a rigid motion), brightest first where there are more than it takes.
   */
  load(u: LocalUniforms, toFrame: THREE.Matrix4): void {
    const lit = this.all.filter((l) => l.luminous > 0);
    if (lit.length > LOCAL_LIGHTS) lit.sort((a, b) => b.luminous - a.luminous);
    const rotation = this.scratch.rotation.setFromMatrix4(toFrame);
    const n = Math.min(lit.length, LOCAL_LIGHTS);
    for (let i = 0; i < n; i++) {
      const light = lit[i];
      const [position, axis, intensity, shape] = [
        u.localPosition.value[i],
        u.localAxis.value[i],
        u.localIntensity.value[i],
        u.localShape.value[i],
      ];
      if (!light || !position || !axis || !intensity || !shape) continue;
      position.copy(light.position).applyMatrix4(toFrame);
      axis.copy(light.axis).applyMatrix3(rotation).normalize();
      intensity.copy(light.intensity);
      shape.set(light.cosOuter, light.cosInner, light.size * light.size);
    }
    u.localCount.value = n;
  }

  dispose(): void {
    this.remove(...this.all.slice());
  }
}
