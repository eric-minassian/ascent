// The exhaust's own light on everything round it. A burning vehicle's plumes are drawn by themselves,
// unlit and side-on, into a small image from far enough off that the rays through it run parallel.
// The radiance summed over the image, each pixel's times the area it covers, is then their luminous
// intensity that way (I = ∫L dA, the glow seen through their own smoke as it is), and the image's
// luminance-weighted middle is where the light comes from. A point light there, as bright, lights
// the vehicle, the pad, the ground and the exhaust cloud.
import * as THREE from 'three';
import type { Plume } from './plume.ts';
import { type DepthUniforms, LAYER_GLOW } from './sky/pipeline.ts';

/** The image's pixels across the plumes and along them. */
export const ACROSS = 64;
export const ALONG = 256;
/**
 * Radiance is drawn scaled by this, so the brightest exhaust (some 10⁶ cd/m²) stays under the
 * march's clamp (3×10⁴) and inside a half float.
 */
export const SCALE = 0.01;
/** How many times the plumes' size off the camera stands: its rays then spread under a degree. */
const OFF = 60;
/** Margin round the plumes' extent, as a share of it. */
const MARGIN = 0.1;
/** Readings are averaged over about this long, s, which also smooths over the image's sampling. */
const SMOOTHING = 0.1;

const LUMINANCE = new THREE.Vector3(0.2126, 0.7152, 0.0722);

/** A depth texture with nothing in it, for the march to see nothing standing in front. */
const nothingInFront = new THREE.DataTexture(new Float32Array([1, 1, 1, 1]), 1, 1, THREE.RGBAFormat, THREE.FloatType);
nothingInFront.needsUpdate = true;

/** Radical inverse in base `b` of `i`, for the sub-pixel offsets (Halton). */
function halton(i: number, b: number): number {
  let f = 1;
  let r = 0;
  for (let n = i; n > 0; n = Math.floor(n / b)) {
    f /= b;
    r += f * (n % b);
  }
  return r;
}

/** How an image was framed. */
export interface Framing {
  /** The middle of the view and its width and height there, in the body's frame, m. */
  centre: THREE.Vector3;
  width: number;
  height: number;
  /** The sub-pixel offset it was drawn at. */
  jitter: [number, number];
}

/**
 * The light an image of the glow shows: intensity per channel (cd); where it comes from and how
 * far it's spread about there, m; and the radius of the ring about the body's axis that holds as
 * much of it as far out (the glow taken as round the axis, its spread across seen side-on twice), m.
 */
export interface Glow {
  intensity: THREE.Vector3;
  centre: THREE.Vector3;
  size: number;
  radius: number;
}

/**
 * Sums an image of the glow (RGBA half floats, rows from the bottom up, radiance times `SCALE`)
 * into the light it shows: each pixel's radiance times the area it covers of the plane through
 * the plumes, and the luminance-weighted middle and spread.
 */
export function readGlow(pixels: Uint16Array, { centre, width, height, jitter }: Framing, out: Glow): Glow {
  const half = (bits: number) => THREE.DataUtils.fromHalfFloat(bits);
  let red = 0;
  let green = 0;
  let blue = 0;
  let weight = 0;
  let mx = 0;
  let my = 0;
  let mxx = 0;
  let myy = 0;
  let axial = 0;
  for (let j = 0; j < ALONG; j++) {
    // The view was moved right and down by the jitter.
    const y = ((j + 0.5 - jitter[1]) / ALONG - 0.5) * height;
    for (let i = 0; i < ACROSS; i++) {
      const k = (j * ACROSS + i) * 4;
      const r = half(pixels[k] ?? 0);
      const g = half(pixels[k + 1] ?? 0);
      const b = half(pixels[k + 2] ?? 0);
      const l = LUMINANCE.x * r + LUMINANCE.y * g + LUMINANCE.z * b;
      if (!(l > 0)) continue;
      const x = ((i + 0.5 + jitter[0]) / ACROSS - 0.5) * width;
      red += r;
      green += g;
      blue += b;
      weight += l;
      mx += l * x;
      my += l * y;
      mxx += l * x * x;
      myy += l * y * y;
      axial += l * (centre.x + x) ** 2;
    }
  }
  const footprint = (width / ACROSS) * (height / ALONG);
  out.intensity.set(red, green, blue).multiplyScalar(footprint / SCALE);
  out.centre.copy(centre);
  out.size = 0;
  out.radius = 0;
  if (weight > 0) {
    out.radius = Math.sqrt((2 * axial) / weight);
    const ex = mx / weight;
    const ey = my / weight;
    out.centre.x += ex;
    out.centre.y += ey;
    out.size = Math.sqrt(Math.max(mxx / weight - ex * ex, 0) + Math.max(myy / weight - ey * ey, 0));
  }
  return out;
}

/** Measures one body's exhaust glow, kept in the body's frame so it rides with the body. */
export class ExhaustMeter {
  /** Luminous intensity per channel, cd; zero until measured. */
  readonly intensity = new THREE.Vector3();
  /** Where the light comes from in the body's frame, m, and how far it's spread about there. */
  readonly centre = new THREE.Vector3();
  size = 0;
  /** The radius of the ring about the axis it shines from, m (see `Glow`). */
  radius = 0;
  private readonly target = new THREE.WebGLRenderTarget(ACROSS, ALONG, {
    type: THREE.HalfFloatType,
    format: THREE.RGBAFormat,
    minFilter: THREE.NearestFilter,
    magFilter: THREE.NearestFilter,
    depthBuffer: false,
  });
  private readonly camera = new THREE.PerspectiveCamera();
  private readonly pixels = new Uint16Array(ACROSS * ALONG * 4);
  private reading = false;
  private measured = false;
  /** When the last reading was taken, ms. */
  private taken = 0;
  private disposed = false;
  private count = 0;
  /** Bumped by `reset`, so a reading from before one is dropped. */
  private generation = 0;
  private readonly scratch = {
    lo: new THREE.Vector3(),
    hi: new THREE.Vector3(),
    exit: new THREE.Vector3(),
    end: new THREE.Vector3(),
    axis: new THREE.Vector3(),
    up: new THREE.Vector3(),
    origin: new THREE.Vector3(),
    quaternion: new THREE.Quaternion(),
    color: new THREE.Color(),
    where: new THREE.Vector3(),
  };
  private readonly glow: Glow = { intensity: new THREE.Vector3(), centre: new THREE.Vector3(), size: 0, radius: 0 };

  constructor() {
    this.camera.layers.set(LAYER_GLOW);
  }

  /** Forgets the last reading: the engines have gone out. */
  reset(): void {
    this.jumped();
    this.intensity.set(0, 0, 0);
  }

  /** The moment has jumped: the next reading stands on its own, and any still out is dropped. */
  jumped(): void {
    this.measured = false;
    this.generation++;
  }

  /**
   * Draws the plumes hung under `body` (their uniforms already set for this frame) for their light
   * and starts reading it back; nothing while the last reading is still out.
   */
  measure(renderer: THREE.WebGLRenderer, body: THREE.Object3D, plumes: Plume[], depth: DepthUniforms): void {
    if (this.reading || this.disposed) return;
    const lit = plumes.filter((p) => p.mesh.visible && p.glowLength > 0);
    if (lit.length === 0) return;
    const s = this.scratch;
    body.updateWorldMatrix(true, true);

    // The plumes' extent in the body's frame (its stack along +y), from each exit to where it stops glowing.
    s.lo.setScalar(Infinity);
    s.hi.setScalar(-Infinity);
    for (const plume of lit) {
      const anchor = plume.mesh.parent;
      if (!anchor) continue;
      body.worldToLocal(anchor.getWorldPosition(s.exit));
      // Down the nozzle's −y, into the body's frame.
      anchor.getWorldQuaternion(s.quaternion);
      s.axis.set(0, -1, 0).applyQuaternion(s.quaternion);
      body.getWorldQuaternion(s.quaternion);
      s.axis.applyQuaternion(s.quaternion.invert());
      s.end.copy(s.exit).addScaledVector(s.axis, plume.glowLength);
      for (const p of [s.exit, s.end]) {
        s.lo.min(s.where.copy(p).subScalar(plume.glowRadius));
        s.hi.max(s.where.copy(p).addScalar(plume.glowRadius));
      }
    }
    if (!Number.isFinite(s.lo.x)) return;
    const size = s.hi.sub(s.lo);
    const width = Math.max(size.x, 1) * (1 + 2 * MARGIN);
    const height = Math.max(size.y, 1) * (1 + 2 * MARGIN);
    const centre = s.lo.addScaledVector(size, 0.5).clone();
    const distance = OFF * Math.max(width, height, size.z);

    // Side-on from the body's +z, the stack upright in the image.
    const c = this.camera;
    c.fov = THREE.MathUtils.radToDeg(2 * Math.atan(height / 2 / distance));
    c.aspect = width / height;
    c.near = distance / 10;
    c.far = distance * 10;
    const jitter: [number, number] = [halton(this.count + 1, 2) - 0.5, halton(this.count + 1, 3) - 0.5];
    this.count++;
    c.setViewOffset(ACROSS, ALONG, jitter[0], jitter[1], ACROSS, ALONG);
    body.localToWorld(c.position.copy(centre).setZ(centre.z + distance));
    body.localToWorld(s.origin.copy(centre));
    c.up.set(0, 1, 0).applyQuaternion(body.getWorldQuaternion(s.quaternion));
    c.lookAt(s.origin);
    c.updateMatrixWorld();

    const r = renderer;
    const target = r.getRenderTarget();
    const autoClear = r.autoClear;
    const color = r.getClearColor(s.color);
    const alpha = r.getClearAlpha();
    const sceneDepth = depth.sceneDepth.value;
    depth.sceneDepth.value = nothingInFront;
    for (const plume of lit) plume.beginMeasure(c, SCALE);
    try {
      r.setRenderTarget(this.target);
      r.setClearColor(0x000000, 0);
      r.clear(true, false, false);
      r.autoClear = false;
      r.render(body, c);
    } finally {
      for (const plume of lit) plume.endMeasure();
      depth.sceneDepth.value = sceneDepth;
      r.setRenderTarget(target);
      r.autoClear = autoClear;
      r.setClearColor(color, alpha);
    }
    void this.readBack(renderer, { centre, width, height, jitter });
  }

  private async readBack(renderer: THREE.WebGLRenderer, framing: Framing): Promise<void> {
    this.reading = true;
    const generation = this.generation;
    try {
      await renderer.readRenderTargetPixelsAsync(this.target, 0, 0, ACROSS, ALONG, this.pixels);
      if (!this.disposed && generation === this.generation) this.take(framing);
    } catch {
      // A lost context: keep the last reading.
    } finally {
      this.reading = false;
    }
  }

  /** Takes the light the image read back shows, easing the reading toward it. */
  private take(framing: Framing): void {
    const glow = readGlow(this.pixels, framing, this.glow);
    const now = performance.now();
    const ease = this.measured ? 1 - Math.exp(-Math.max(now - this.taken, 1) / 1_000 / SMOOTHING) : 1;
    this.taken = now;
    this.intensity.lerp(glow.intensity, ease);
    if (glow.intensity.dot(LUMINANCE) > 0) {
      this.centre.lerp(glow.centre, ease);
      this.size += (glow.size - this.size) * ease;
      this.radius += (glow.radius - this.radius) * ease;
    }
    this.measured = true;
  }

  dispose(): void {
    this.disposed = true;
    this.target.dispose();
  }
}
