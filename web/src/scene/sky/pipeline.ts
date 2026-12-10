// How a frame becomes an image, as a camera would take it: the scene in physical units (cd/m²)
// into a high-dynamic-range target, the air's scattering and absorption between the camera and
// every pixel, the lens's glare, an exposure metered off the frame and eased toward like a camera's
// automatic exposure, and a filmic tone curve to the screen. Trails, orbits and markers go on top
// afterwards, untouched by light or exposure.
//
// Everything is drawn already multiplied by the exposure: the Sun's disc at 1.6e9 cd/m² and a
// moonless night sky at 1e-4 don't both fit the half floats of the targets, but their exposed
// values do.
import * as THREE from 'three';
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js';
import { R_EQ } from '../../sim/geo.ts';
import { AIR_GLSL, type Air, stretch } from './air.ts';

/**
 * Layers: solid geometry; the Moon and the stars, beyond everything; nearby light of its own (the
 * exhaust), drawn after the air and dimmed by it as a whole; and the overlay.
 */
export const LAYER_WORLD = 0;
export const LAYER_SKY = 1;
export const LAYER_GLOW = 2;
export const LAYER_OVERLAY = 3;

/** The scene's depth (logarithmic) and the target's size, for what draws on the glow layer. */
export interface DepthUniforms {
  sceneDepth: THREE.IUniform<THREE.Texture | null>;
  logDepthFar: THREE.IUniform<number>;
  resolution: THREE.IUniform<THREE.Vector2>;
}

/** Fraction of the light the lens scatters into its glare. */
const GLARE = 0.04;
/**
 * The share of the frame's height a pixel of the coarsest glare level covers, which sets how far
 * the glare reaches: the number of levels follows the internal resolution so that the reach (an
 * angle, like a lens's) stays the same at any.
 */
const GLARE_REACH = 0.08;
/** The share of a glare level's light each level twice as wide carries. */
const GLARE_FALLOFF = 0.5;
export const METER_SIZE = 48;
/** Reflected-light meter calibration (ISO 2720) and the ISO the exposure value is quoted at. */
const METER_K = 12.5;
const ISO = 100;
/** How fast the exposure follows the scene, s. */
const ADAPTATION = 0.5;
/**
 * Luminance below which the meter takes a pixel for unlit, cd/m²: where a camera's meter stops
 * reading, EV −3 at ISO 100 (L = K·2^EV/ISO), brighter than a night sky even under a full Moon.
 * It's fixed in the scene's light rather than the exposure's, so the meter settles on the same
 * exposure for a view wherever it starts from: a floor that moved with the exposure counted a night
 * sky from a long exposure and not from a short one, and a night launch came out either way.
 */
const METER_FLOOR = (METER_K * 2 ** -3) / ISO;
/** Below this share of the frame lit, the meter has nothing to read and opens up this many stops. */
const METER_MIN_LIT = 0.002;
const METER_STEP = 6;
/**
 * In sunlight or under the pad's floods, a camera filming a launch exposes for the vehicle: the
 * brightest share of the metered frame sits no more than this many stops over the grey the average
 * puts at middle grey, where the tone curve still shows the colour of lit steel or paint. Without
 * it a frame of dim high-altitude sky, or of night round a floodlit pad, opens the exposure until
 * the vehicle in it burns out. Lit by nothing but its own exhaust, the plume is the brightest
 * thing in view and burns out on real cameras too.
 */
export const HIGHLIGHT_STOPS = 4.5;
const HIGHLIGHT_SHARE = 0.02;
/** The meter's histogram of log₂ luminance, for finding that share: quarter stops over its range. */
const HISTOGRAM_BINS = 192;
/** Frames after a cut the meter may take to settle on the new view. */
const SNAP_FRAMES = 6;
const EV_RANGE: [number, number] = [-8, 20];
/**
 * The internal resolution as a fraction of the canvas's, lowered while frames take longer than
 * the slow mark and raised again once they're faster than the fast one (s), so a weak or
 * software-rendering GPU still plays the flight back smoothly.
 */
const SCALE_RANGE: [number, number] = [0.25, 1];
const SLOW_FRAME = 1 / 30;
const FAST_FRAME = 1 / 50;
/** The largest half float, near enough, and the most a pixel takes from the air and surfaces, which
 * leaves room for the exhaust drawn over it. */
const HALF_MAX = 65_000;
export const CEILING = 3e4;
/** Airglow seen at the zenith from below, cd/m² (about half the natural night sky's V ≈ 21.8 mag/arcsec²), and its colour (mostly oxygen's 557.7 nm line, linear sRGB of unit luminance). */
const AIRGLOW_ZENITH = 1.2e-4;
const AIRGLOW_COLOR = [0.35, 1, 0.45].map((c) => c / 0.822);
const AIRGLOW_LAYER: [number, number] = [90_000, 100_000];

/** The sky-view table: texels across azimuth and from zenith to nadir, and steps along each ray. */
const SKY_VIEW: [number, number] = [192, 160];
const SKY_VIEW_STEPS = 32;
/** Most steps along the way to something nearer than the ground or the sky. */
const NEAR_STEPS = 24;

// The sky-view table holds the light the air scatters toward the camera from every direction,
// to the ground or out to space (Hillaire 2020): rows from the zenith to the nadir with the
// horizon in the middle, packed toward it where the sky changes fastest, and columns from the
// Sun's azimuth round to the opposite one. Drawn once a frame, it lights the sky and the ground
// at a fraction of the cost of marching every pixel.
const SKY_VIEW_GLSL = /* glsl */ `
const vec2 SKY_VIEW_SIZE = vec2(${SKY_VIEW[0].toFixed(1)}, ${SKY_VIEW[1].toFixed(1)});

// Zenith angle of the horizon from radius r.
float horizonZenith(float r) {
  return PI - asin(clamp(RB / r, 0.0, 1.0));
}

vec2 skyViewUv(float r, float mu, float cosAzimuth) {
  float h = horizonZenith(r);
  float theta = acos(clamp(mu, -1.0, 1.0));
  float v = theta < h
    ? 0.5 * (1.0 - sqrt(max(1.0 - theta / h, 0.0)))
    : 0.5 + 0.5 * sqrt(max((theta - h) / (PI - h), 0.0));
  float u = sqrt(clamp(0.5 - 0.5 * cosAzimuth, 0.0, 1.0));
  return 0.5 / SKY_VIEW_SIZE + vec2(u, v) * (1.0 - 1.0 / SKY_VIEW_SIZE);
}
`;

const VERTEX = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = uv;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}`;

const SKY = /* glsl */ `
${AIR_GLSL}
${SKY_VIEW_GLSL}
uniform float cameraRadius;
uniform vec3 cameraUp;
varying vec2 vUv;

void main() {
  vec2 uv = (vUv - 0.5 / SKY_VIEW_SIZE) / (1.0 - 1.0 / SKY_VIEW_SIZE);
  float r = cameraRadius;
  float h = horizonZenith(r);
  float theta;
  if (uv.y < 0.5) {
    float c = 1.0 - 2.0 * uv.y;
    theta = h * (1.0 - c * c);
  } else {
    float c = 2.0 * uv.y - 1.0;
    theta = h + c * c * (PI - h);
  }
  float mu = cos(theta);
  float cosAzimuth = 1.0 - 2.0 * uv.x * uv.x;
  float muS = dot(cameraUp, sunDirection);
  float nu = mu * muS + sqrt(max(1.0 - mu * mu, 0.0)) * sqrt(max(1.0 - muS * muS, 0.0)) * cosAzimuth;
  bool inside = r < RT;
  if (!inside) {
    float disc = r * r * (mu * mu - 1.0) + RT * RT;
    if (mu >= 0.0 || disc < 0.0) {
      gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
      return;
    }
    float start = -r * mu - sqrt(disc);
    muS = (r * muS + start * nu) / RT;
    mu = (r * mu + start) / RT;
    r = RT;
  }
  bool ground = hitsGround(r, mu);
  float d = ground ? distanceToGround(r, mu) : distanceToTop(r, mu);
  gl_FragColor = vec4(inscattered(r, mu, muS, nu, d, ground, inside, ${SKY_VIEW_STEPS}), 1.0);
}`;

const COMPOSITE = /* glsl */ `
${AIR_GLSL}
${SKY_VIEW_GLSL}
uniform sampler2D skyView;
uniform sampler2D sceneColor;
uniform sampler2D sceneDepth;
uniform mat4 inverseProjection;
uniform mat3 cameraRotation;
uniform float cameraRadius;
uniform vec3 cameraUp;
uniform float logDepthFar;
uniform vec3 sunWorld;
uniform int steps;
uniform float exposure;
varying vec2 vUv;

#define AIRGLOW_BOTTOM (RB + ${AIRGLOW_LAYER[0].toFixed(1)})
#define AIRGLOW_TOP (RB + ${AIRGLOW_LAYER[1].toFixed(1)})
const vec3 AIRGLOW = vec3(${AIRGLOW_COLOR.map((c) => (c * AIRGLOW_ZENITH).toExponential(4)).join(', ')});

// How far a ray from radius r at view cosine mu runs inside a sphere of this radius before d.
float chord(float r, float mu, float radius, float d) {
  float disc = r * r * (mu * mu - 1.0) + radius * radius;
  if (disc <= 0.0) return 0.0;
  float s = sqrt(disc);
  return max(0.0, min(-r * mu + s, d) - max(-r * mu - s, 0.0));
}

// The upper air's own faint light, from a layer about 10 km thick near 95 km: dim overhead, many
// times brighter seen edge-on, which from orbit is a thin band along the night-side limb.
vec3 airglow(float r, float mu, float d, bool ground) {
  float path = chord(r, mu, AIRGLOW_TOP, d) - chord(r, mu, AIRGLOW_BOTTOM, d);
  if (path <= 0.0) return vec3(0.0);
  // Where the ray reaches the layer: up through it from below, or down into it from above.
  float below = r * r * (mu * mu - 1.0) + AIRGLOW_BOTTOM * AIRGLOW_BOTTOM;
  float above = r * r * (mu * mu - 1.0) + AIRGLOW_TOP * AIRGLOW_TOP;
  float at = r < AIRGLOW_BOTTOM ? -r * mu + sqrt(max(below, 0.0)) : max(-r * mu - sqrt(max(above, 0.0)), 0.0);
  return AIRGLOW * (path / (AIRGLOW_TOP - AIRGLOW_BOTTOM)) * transmittanceAlong(r, mu, min(at, d), ground);
}

// The Sun's disc, cd/m²: its illuminance spread over the disc, darker toward the limb (linear
// limb darkening with u = 0.6 across the visible).
vec3 sunDisc(vec3 dir) {
  float cosAngle = dot(dir, sunWorld);
  float angle = acos(clamp(cosAngle, -1.0, 1.0));
  float edge = fwidth(angle);
  float inside = 1.0 - smoothstep(sunAngularRadius - edge, sunAngularRadius + edge, angle);
  if (inside <= 0.0) return vec3(0.0);
  float x = clamp(angle / sunAngularRadius, 0.0, 1.0);
  float mu = sqrt(1.0 - x * x);
  float u = 0.6;
  float solidAngle = PI * sunAngularRadius * sunAngularRadius;
  return sunIlluminance / (solidAngle * (1.0 - u / 3.0)) * (1.0 - u * (1.0 - mu)) * inside;
}

void main() {
  vec3 color = texture2D(sceneColor, vUv).rgb;
  float depth = texture2D(sceneDepth, vUv).r;
  // Through the near plane: with the far plane at 1e12 m its w underflows in single precision.
  vec4 view = inverseProjection * vec4(vUv * 2.0 - 1.0, -1.0, 1.0);
  vec3 viewDir = normalize(view.xyz / view.w);
  vec3 dir = normalize(cameraRotation * viewDir);
  bool empty = depth >= 1.0;
  float distanceWorld = (exp2(depth * logDepthFar) - 1.0) / max(-viewDir.z, 1e-6);

  vec3 s = stretched(dir);
  float stretchLength = length(s);
  s /= stretchLength;
  float r = cameraRadius;
  float mu = dot(cameraUp, s);
  float muS = dot(cameraUp, sunDirection);
  float nu = dot(s, sunDirection);
  float sines = sqrt(max(1.0 - mu * mu, 0.0)) * sqrt(max(1.0 - muS * muS, 0.0));
  float cosAzimuth = sines > 1e-5 ? clamp((nu - mu * muS) / sines, -1.0, 1.0) : 1.0;
  vec2 table = skyViewUv(r, mu, cosAzimuth);
  float start = 0.0;
  bool inside = r < RT;
  if (!inside) {
    float disc = r * r * (mu * mu - 1.0) + RT * RT;
    if (mu >= 0.0 || disc < 0.0) {
      // The ray misses the air.
      gl_FragColor = vec4(min(color + (empty ? sunDisc(dir) * exposure : vec3(0.0)), vec3(${CEILING.toFixed(1)})), 1.0);
      return;
    }
    // Start where the ray enters the air.
    start = -r * mu - sqrt(disc);
    float rEnter = RT;
    muS = (r * muS + start * nu) / rEnter;
    mu = (r * mu + start) / rEnter;
    r = rEnter;
  }
  bool ground = hitsGround(r, mu);
  float dAir = ground ? distanceToGround(r, mu) : distanceToTop(r, mu);
  float dScene = empty ? 1e30 : distanceWorld * stretchLength - start;
  if (dScene <= 0.0) {
    gl_FragColor = vec4(color, 1.0);
    return;
  }
  // The sky, the ground and anything as far (the Moon, the stars) take the table's light; nearer
  // things, the air marched up to them.
  bool far = dScene >= dAir - max(200.0, 0.01 * dAir);
  float d = far ? dAir : dScene;
  vec3 light = far
    ? texture2D(skyView, table).rgb
    : inscattered(r, mu, muS, nu, d, ground, inside, int(clamp(ceil(d / 2000.0), 4.0, float(steps))));
  vec3 transmittance = transmittanceAlong(r, mu, d, ground);
  color = color * transmittance + light * sunIlluminance * exposure;
  // Airglow edge-on is ~70 times its zenith brightness; skip it when the exposure can't show that.
  if (exposure * ${(AIRGLOW_ZENITH * 70).toExponential(2)} > 1e-4) color += airglow(r, mu, d, ground) * exposure;
  if (empty && !ground) color += sunDisc(dir) * transmittance * exposure;
  // One bad pixel would spread through the glare and the meter to the whole frame.
  if (any(isnan(color)) || any(isinf(color))) color = vec3(0.0);
  gl_FragColor = vec4(min(color, vec3(${CEILING.toFixed(1)})), 1.0);
}`;

const COPY = /* glsl */ `
uniform sampler2D source;
varying vec2 vUv;
void main() { gl_FragColor = vec4(texture2D(source, vUv).rgb, 1.0); }`;

// Exhaust layers added over a bright sky can pass the largest half float, which the target stores
// as infinity, and filtering an infinity can return NaN: both stand for more light than it holds.
const FINITE_GLSL = /* glsl */ `
vec3 finite(vec3 c) {
  return mix(min(c, vec3(${HALF_MAX.toFixed(1)})), vec3(${HALF_MAX.toFixed(1)}), vec3(isnan(c)));
}`;

// Premultiplied light and coverage from the half-resolution glow, laid over what's there. A cubic
// B-spline (four bilinear taps, Sigg & Hadwiger 2005) brings it up: bilinear leaves the edge of an
// optically thick cloud stepped at the half-resolution pixels. Mixing taps would turn a flame's
// infinity into NaN, so each is made finite first.
const OVER = /* glsl */ `
${FINITE_GLSL}
uniform sampler2D source;
uniform vec2 size;
varying vec2 vUv;
vec4 bspline(float v) {
  vec4 n = vec4(1.0, 2.0, 3.0, 4.0) - v;
  vec4 s = n * n * n;
  float x = s.x;
  float y = s.y - 4.0 * s.x;
  float z = s.z - 4.0 * s.y + 6.0 * s.x;
  return vec4(x, y, z, 6.0 - x - y - z) / 6.0;
}
vec4 tap(vec2 at) {
  vec4 c = texture2D(source, at);
  return vec4(finite(c.rgb), c.a);
}
void main() {
  vec2 p = vUv * size - 0.5;
  vec2 f = fract(p);
  p -= f;
  vec4 wx = bspline(f.x);
  vec4 wy = bspline(f.y);
  vec4 c = p.xxyy + vec2(-0.5, 1.5).xyxy;
  vec4 s = vec4(wx.xz + wx.yw, wy.xz + wy.yw);
  vec4 at = (c + vec4(wx.yw, wy.yw) / s) / size.xxyy;
  vec4 a = tap(at.xz);
  vec4 b = tap(at.yz);
  vec4 d = tap(at.xw);
  vec4 e = tap(at.yw);
  float sx = s.x / (s.x + s.y);
  float sy = s.z / (s.z + s.w);
  gl_FragColor = mix(mix(e, d, sx), mix(b, a, sx), sy);
}`;

// Halves the frame with thirteen bilinear taps over a 6×6 footprint (Jimenez 2014): a box would
// leave the Sun's disc flickering as it crosses texels and its glare square.
const DOWNSAMPLE = /* glsl */ `
${FINITE_GLSL}
uniform sampler2D source;
uniform vec2 texel;
varying vec2 vUv;
vec3 tap(float x, float y) {
  return finite(texture2D(source, vUv + texel * vec2(x, y)).rgb);
}
void main() {
  vec3 c = tap(0.0, 0.0) * 0.125;
  c += (tap(-2.0, 2.0) + tap(2.0, 2.0) + tap(-2.0, -2.0) + tap(2.0, -2.0)) * 0.03125;
  c += (tap(0.0, 2.0) + tap(-2.0, 0.0) + tap(2.0, 0.0) + tap(0.0, -2.0)) * 0.0625;
  c += (tap(-1.0, 1.0) + tap(1.0, 1.0) + tap(-1.0, -1.0) + tap(1.0, -1.0)) * 0.125;
  gl_FragColor = vec4(c, 1.0);
}`;

// A tent filter over the coarser level, weakened and added to the finer one: each level spreads
// twice as wide with half the light, the glare of a lens falling off as the cube of the angle.
const UPSAMPLE = /* glsl */ `
${FINITE_GLSL}
uniform sampler2D source;
uniform sampler2D finer;
uniform vec2 texel;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(source, vUv).rgb * 4.0;
  c += (texture2D(source, vUv + texel * vec2(-1.0, 0.0)).rgb + texture2D(source, vUv + texel * vec2(1.0, 0.0)).rgb
    + texture2D(source, vUv + texel * vec2(0.0, -1.0)).rgb + texture2D(source, vUv + texel * vec2(0.0, 1.0)).rgb) * 2.0;
  c += texture2D(source, vUv + texel * vec2(-1.0, -1.0)).rgb + texture2D(source, vUv + texel * vec2(1.0, -1.0)).rgb
    + texture2D(source, vUv + texel * vec2(-1.0, 1.0)).rgb + texture2D(source, vUv + texel * vec2(1.0, 1.0)).rgb;
  gl_FragColor = vec4(finite(texture2D(finer, vUv).rgb + c * (${GLARE_FALLOFF.toFixed(3)} / 16.0)), 1.0);
}`;

// Mean log luminance over the lit part of a block of the frame, packed into two bytes, and the
// share of the block that is lit in the third. Unlit is below anything the frame can show (empty
// space): averaged in, it would expose a sunlit Earth or vehicle against it far too bright.
const METER = /* glsl */ `
${FINITE_GLSL}
uniform sampler2D source;
uniform vec2 block;
uniform float threshold;
varying vec2 vUv;
void main() {
  float sum = 0.0;
  float lit = 0.0;
  for (int i = 0; i < 4; i++) {
    for (int j = 0; j < 4; j++) {
      vec2 uv = vUv + (vec2(float(i), float(j)) / 4.0 - 0.375) * block;
      float y = dot(finite(texture2D(source, uv).rgb), vec3(0.2126, 0.7152, 0.0722));
      if (y > threshold) {
        sum += log2(y);
        lit += 1.0;
      }
    }
  }
  float v = clamp((sum / max(lit, 1.0) + 24.0) / 48.0, 0.0, 1.0) * 255.0;
  gl_FragColor = vec4(floor(v) / 255.0, fract(v), lit / 16.0, 1.0);
}`;

const OUTPUT = /* glsl */ `
${FINITE_GLSL}
uniform sampler2D source;
uniform sampler2D glare;
uniform float glareAmount;
uniform float glareTotal;
varying vec2 vUv;
void main() {
  vec3 c = mix(finite(texture2D(source, vUv).rgb), texture2D(glare, vUv).rgb / glareTotal, glareAmount);
  gl_FragColor = vec4(c, 1.0);
  #include <tonemapping_fragment>
  #include <colorspace_fragment>
}`;

/**
 * The exposure value a centre-weighted meter reads off the lit part of a frame drawn at `exposure`,
 * from the meter's pixels (`METER_SIZE`² cells, each the log₂ luminance of its lit samples in two
 * bytes and the share of them lit in a third). With the subject lit (`lit` 1) the brightest share of
 * the frame is held within `HIGHLIGHT_STOPS` of middle grey. `histogram` is scratch space.
 */
export function meterReading(
  p: Uint8Array,
  exposure: number,
  lit: number,
  histogram = new Float64Array(HISTOGRAM_BINS),
): number {
  let sum = 0;
  let weights = 0;
  let total = 0;
  histogram.fill(0);
  for (let j = 0; j < METER_SIZE; j++) {
    for (let i = 0; i < METER_SIZE; i++) {
      const k = (j * METER_SIZE + i) * 4;
      const v = ((p[k] ?? 0) + (p[k + 1] ?? 0) / 255) / 255;
      const share = Math.round(((p[k + 2] ?? 0) / 255) * 16) / 16;
      const x = (i + 0.5) / METER_SIZE - 0.5;
      const y = (j + 0.5) / METER_SIZE - 0.5;
      const w = Math.exp(-(x * x + y * y) / (2 * 0.3 * 0.3));
      sum += (v * 48 - 24) * w * share;
      weights += w * share;
      total += w;
      const bin = Math.min(Math.floor(v * HISTOGRAM_BINS), HISTOGRAM_BINS - 1);
      histogram[bin] = (histogram[bin] ?? 0) + w * share;
    }
  }
  // Too dark at this exposure to read: open up and look again, as a camera hunts in the dark.
  if (weights < METER_MIN_LIT * total) return Math.max(-Math.log2(1.2 * exposure) - METER_STEP, EV_RANGE[0]);
  // The exposure value that puts a log₂ luminance, as drawn, at middle grey.
  const evFor = (logDrawn: number) => Math.log2(((2 ** logDrawn / exposure) * ISO) / METER_K);
  // The log₂ luminance (as drawn) the brightest share of the lit weight reaches.
  let brightest = -24;
  let above = 0;
  for (let b = HISTOGRAM_BINS - 1; b >= 0; b--) {
    above += histogram[b] ?? 0;
    if (above >= weights * HIGHLIGHT_SHARE) {
      brightest = ((b + 0.5) / HISTOGRAM_BINS) * 48 - 24;
      break;
    }
  }
  const ev = evFor(sum / weights);
  const held = ev + lit * Math.max(evFor(brightest) - HIGHLIGHT_STOPS - ev, 0);
  return Math.min(Math.max(held, EV_RANGE[0]), EV_RANGE[1]);
}

function hdrTarget(width: number, height: number, options: THREE.RenderTargetOptions = {}): THREE.WebGLRenderTarget {
  return new THREE.WebGLRenderTarget(width, height, {
    type: THREE.HalfFloatType,
    format: THREE.RGBAFormat,
    minFilter: THREE.LinearFilter,
    magFilter: THREE.LinearFilter,
    depthBuffer: false,
    ...options,
  });
}

export class Pipeline {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly quad = new FullScreenQuad();
  private sceneTarget: THREE.WebGLRenderTarget;
  private litTarget: THREE.WebGLRenderTarget;
  /** The glow layer at half the resolution: the exhaust is soft, and marching it is the costliest pass. */
  private readonly glowTarget = hdrTarget(1, 1);
  /** The frame halved again and again, and each level plus the spread of those below it. */
  private bloom: THREE.WebGLRenderTarget[] = [];
  private spread: THREE.WebGLRenderTarget[] = [];
  private readonly meterTarget = new THREE.WebGLRenderTarget(METER_SIZE, METER_SIZE, { depthBuffer: false });
  private readonly meterPixels = new Uint8Array(METER_SIZE * METER_SIZE * 4);
  private metering = false;
  private composite: THREE.ShaderMaterial | null = null;
  private sky: THREE.ShaderMaterial | null = null;
  private readonly skyTarget = hdrTarget(SKY_VIEW[0], SKY_VIEW[1]);
  private readonly compositeUniforms = {
    sceneColor: { value: null as THREE.Texture | null },
    sceneDepth: { value: null as THREE.Texture | null },
    inverseProjection: { value: new THREE.Matrix4() },
    cameraRotation: { value: new THREE.Matrix3() },
    cameraRadius: { value: R_EQ },
    cameraUp: { value: new THREE.Vector3(1, 0, 0) },
    logDepthFar: { value: 1 },
    sunWorld: { value: new THREE.Vector3(1, 0, 0) },
    steps: { value: NEAR_STEPS },
    exposure: { value: 1 },
    skyView: { value: null as THREE.Texture | null },
  };
  private readonly copyUniforms = { source: { value: null as THREE.Texture | null } };
  private readonly copy = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: COPY,
    uniforms: this.copyUniforms,
  });
  private readonly overUniforms = {
    source: { value: null as THREE.Texture | null },
    size: { value: new THREE.Vector2(1, 1) },
  };
  private readonly over = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: OVER,
    uniforms: this.overUniforms,
    transparent: true,
    depthTest: false,
    depthWrite: false,
    blending: THREE.CustomBlending,
    blendEquation: THREE.AddEquation,
    blendSrc: THREE.OneFactor,
    blendDst: THREE.OneMinusSrcAlphaFactor,
  });
  private readonly downUniforms = {
    source: { value: null as THREE.Texture | null },
    texel: { value: new THREE.Vector2() },
  };
  private readonly down = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: DOWNSAMPLE,
    uniforms: this.downUniforms,
  });
  private readonly upUniforms = {
    source: { value: null as THREE.Texture | null },
    finer: { value: null as THREE.Texture | null },
    texel: { value: new THREE.Vector2() },
  };
  private readonly up = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: UPSAMPLE,
    uniforms: this.upUniforms,
  });
  private readonly meterUniforms = {
    source: { value: null as THREE.Texture | null },
    block: { value: new THREE.Vector2(1 / METER_SIZE, 1 / METER_SIZE) },
    /** The floor as the frame being metered holds it, pre-exposed. */
    threshold: { value: 0 },
  };
  private readonly meter = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: METER,
    uniforms: this.meterUniforms,
  });
  private readonly outputUniforms = {
    source: { value: null as THREE.Texture | null },
    glare: { value: null as THREE.Texture | null },
    glareAmount: { value: GLARE },
    glareTotal: { value: 1 },
  };
  private readonly output = new THREE.ShaderMaterial({
    vertexShader: VERTEX,
    fragmentShader: OUTPUT,
    uniforms: this.outputUniforms,
    toneMapped: true,
  });
  private readonly depthOnly = new THREE.MeshBasicMaterial({ colorWrite: false });
  /** The scene's depth for whatever draws on the glow layer, kept current each frame. */
  readonly depth: DepthUniforms = {
    sceneDepth: { value: null },
    logDepthFar: { value: 1 },
    resolution: { value: new THREE.Vector2(1, 1) },
  };
  /** Exposure value at ISO 100 the camera is set to, and the one the meter last read. */
  private ev = 12;
  private meteredEv: number | null = null;
  /** The exposure the frame being metered was drawn at. */
  private meteredExposure = 1;
  /**
   * How brightly what the camera follows is lit, 0 to 1: how far the meter holds the frame's
   * highlights back.
   */
  lit = 0;
  private readonly histogram = new Float64Array(HISTOGRAM_BINS);
  private snap = true;
  /** Frames drawn, the first one drawn after the last cut, and the one the meter last read. */
  private frame = 0;
  private cutFrame = 0;
  private meteredFrame = -1;
  private readonly cameraStretched = new THREE.Vector3();
  /** The internal resolution, the canvas's and the fraction of it drawn. */
  private width = 0;
  private height = 0;
  private canvasWidth = 1;
  private canvasHeight = 1;
  private scale = 1;
  /** Seconds a frame takes, smoothed; when the last one began; since the scale last changed. */
  private frameTime = 1 / 60;
  private lastFrame = 0;
  private sinceScaled = 0;

  constructor(renderer: THREE.WebGLRenderer) {
    this.renderer = renderer;
    this.sceneTarget = this.makeSceneTarget(1, 1);
    this.litTarget = hdrTarget(1, 1);
    renderer.toneMapping = THREE.AgXToneMapping;
    // A frame renders the scene three times; the shadows need drawing once.
    renderer.shadowMap.autoUpdate = false;
  }

  private makeSceneTarget(width: number, height: number): THREE.WebGLRenderTarget {
    const depthTexture = new THREE.DepthTexture(width, height, THREE.FloatType);
    return hdrTarget(width, height, {
      depthBuffer: true,
      depthTexture,
      // Multisampling goes first when the GPU can't keep up.
      samples: this.scale >= 1 ? Math.min(4, this.renderer.capabilities.maxSamples) : 0,
    });
  }

  /** The canvas's drawing-buffer size. */
  resize(width: number, height: number): void {
    this.canvasWidth = width;
    this.canvasHeight = height;
    this.allocate();
  }

  /** The height of the frame as drawn, before scaling up to the canvas, px. */
  get renderHeight(): number {
    return this.height;
  }

  private allocate(): void {
    const width = Math.max(1, Math.round(this.canvasWidth * this.scale));
    const height = Math.max(1, Math.round(this.canvasHeight * this.scale));
    if (width === this.width && height === this.height) return;
    this.width = width;
    this.height = height;
    this.sceneTarget.dispose();
    this.sceneTarget.depthTexture?.dispose();
    this.sceneTarget = this.makeSceneTarget(width, height);
    this.litTarget.setSize(width, height);
    this.glowTarget.setSize(Math.ceil(width / 2), Math.ceil(height / 2));
    for (const t of [...this.bloom, ...this.spread]) t.dispose();
    this.bloom = [];
    this.spread = [];
    let w = width;
    let h = height;
    const levels = Math.min(Math.max(Math.round(Math.log2(height * GLARE_REACH)), 1), 8);
    this.outputUniforms.glareTotal.value = (1 - GLARE_FALLOFF ** levels) / (1 - GLARE_FALLOFF);
    for (let i = 0; i < levels; i++) {
      w = Math.max(1, Math.floor(w / 2));
      h = Math.max(1, Math.floor(h / 2));
      this.bloom.push(hdrTarget(w, h));
      this.spread.push(hdrTarget(w, h));
    }
  }

  /** Light the frames with this air, or none (before the first flight's tables arrive). */
  setAir(air: Air | null): void {
    this.composite?.dispose();
    this.composite = null;
    this.sky?.dispose();
    this.sky = null;
    this.cut();
    if (!air) return;
    this.sky = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: SKY,
      defines: air.defines,
      uniforms: { ...air.uniforms, ...this.compositeUniforms },
    });
    this.composite = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: COMPOSITE,
      defines: air.defines,
      uniforms: { ...air.uniforms, ...this.compositeUniforms },
    });
  }

  /**
   * The exposure as a multiplier on luminance (cd/m²): 1 / (1.2 · 2^EV100). Everything drawn into
   * the scene is multiplied by it.
   */
  get exposure(): number {
    return 1 / (1.2 * 2 ** this.ev);
  }

  /** Draws a frame; `glow` says whether anything on the glow layer is showing. */
  render(
    dt: number,
    scene: THREE.Scene,
    camera: THREE.PerspectiveCamera,
    sunWorld: THREE.Vector3,
    glow: boolean,
  ): void {
    const r = this.renderer;
    this.adapt(performance.now());
    this.frame++;
    const autoClear = r.autoClear;
    r.autoClear = true;

    camera.layers.set(LAYER_WORLD);
    camera.layers.enable(LAYER_SKY);
    r.shadowMap.needsUpdate = true;
    r.setRenderTarget(this.sceneTarget);
    r.setClearColor(0x000000, 1);
    r.render(scene, camera);

    // The air between the camera and everything in view.
    const composite = this.composite;
    if (composite) {
      const u = this.compositeUniforms;
      u.sceneColor.value = this.sceneTarget.texture;
      u.sceneDepth.value = this.sceneTarget.depthTexture;
      u.inverseProjection.value.copy(camera.projectionMatrixInverse);
      u.cameraRotation.value.setFromMatrix4(camera.matrixWorld);
      const p = stretch(this.cameraStretched.copy(camera.position));
      u.cameraRadius.value = p.length();
      u.cameraUp.value.copy(p).normalize();
      u.logDepthFar.value = Math.log2(camera.far + 1);
      u.sunWorld.value.copy(sunWorld);
      u.exposure.value = this.exposure;
      u.skyView.value = this.skyTarget.texture;
      if (this.sky) {
        this.quad.material = this.sky;
        r.setRenderTarget(this.skyTarget);
        this.quad.render(r);
      }
      this.quad.material = composite;
    } else {
      this.copyUniforms.source.value = this.sceneTarget.texture;
      this.quad.material = this.copy;
    }
    r.setRenderTarget(this.litTarget);
    this.quad.render(r);

    // The exhaust, over the air; it marches only up to whatever stands in front of it.
    if (glow) {
      const d = this.depth;
      const g = this.glowTarget;
      d.sceneDepth.value = this.sceneTarget.depthTexture;
      d.logDepthFar.value = Math.log2(camera.far + 1);
      d.resolution.value.set(g.width, g.height);
      r.setRenderTarget(g);
      r.setClearColor(0x000000, 0);
      r.clear();
      camera.layers.set(LAYER_GLOW);
      r.render(scene, camera);
      r.setClearColor(0x000000, 1);
      r.setRenderTarget(this.litTarget);
      r.autoClear = false;
      this.overUniforms.source.value = g.texture;
      this.overUniforms.size.value.set(g.width, g.height);
      this.quad.material = this.over;
      this.quad.render(r);
      r.autoClear = true;
    }

    this.renderGlare();
    this.meterExposure(dt);

    r.setRenderTarget(null);
    r.toneMappingExposure = 1;
    this.outputUniforms.source.value = this.litTarget.texture;
    this.outputUniforms.glare.value = this.spread[0]?.texture ?? this.litTarget.texture;
    this.quad.material = this.output;
    this.quad.render(r);

    // The overlay, hidden where the world stands in front of it.
    const override = scene.overrideMaterial;
    r.autoClear = false;
    r.clearDepth();
    camera.layers.set(LAYER_WORLD);
    scene.overrideMaterial = this.depthOnly;
    r.render(scene, camera);
    scene.overrideMaterial = override;
    camera.layers.set(LAYER_OVERLAY);
    r.render(scene, camera);
    camera.layers.set(LAYER_WORLD);
    r.autoClear = autoClear;
  }

  private renderGlare(): void {
    const r = this.renderer;
    let source: THREE.Texture = this.litTarget.texture;
    let w = this.width;
    let h = this.height;
    this.quad.material = this.down;
    for (const target of this.bloom) {
      this.downUniforms.source.value = source;
      this.downUniforms.texel.value.set(1 / w, 1 / h);
      r.setRenderTarget(target);
      this.quad.render(r);
      source = target.texture;
      w = target.width;
      h = target.height;
    }
    // Back up the chain, each level adding the wider spread of the ones below.
    const last = this.bloom.length - 1;
    const bottom = this.bloom[last];
    const bottomSpread = this.spread[last];
    if (!bottom || !bottomSpread) return;
    this.copyUniforms.source.value = bottom.texture;
    this.quad.material = this.copy;
    r.setRenderTarget(bottomSpread);
    this.quad.render(r);
    this.quad.material = this.up;
    for (let i = last - 1; i >= 0; i--) {
      const coarse = this.spread[i + 1];
      const level = this.bloom[i];
      const target = this.spread[i];
      if (!coarse || !level || !target) continue;
      this.upUniforms.source.value = coarse.texture;
      this.upUniforms.finer.value = level.texture;
      this.upUniforms.texel.value.set(1 / coarse.width, 1 / coarse.height);
      r.setRenderTarget(target);
      this.quad.render(r);
    }
  }

  private meterExposure(dt: number): void {
    const r = this.renderer;
    // After a cut the frame is read at once: an asynchronous read can take many frames to come
    // back on a slow GPU, and the new view would sit at the old one's exposure until it did.
    const snap = this.snap;
    if (!snap && this.metering) {
      this.ease(dt);
      return;
    }
    this.meterUniforms.source.value = this.litTarget.texture;
    this.meterUniforms.threshold.value = METER_FLOOR * this.exposure;
    this.quad.material = this.meter;
    r.setRenderTarget(this.meterTarget);
    this.quad.render(r);
    if (!snap) {
      void this.readBack(this.exposure, this.frame);
      this.ease(dt);
      return;
    }
    r.readRenderTargetPixels(this.meterTarget, 0, 0, METER_SIZE, METER_SIZE, this.meterPixels);
    const reading = this.take(this.exposure, this.frame);
    // A frame far from its proper exposure can clip; draw another at the new reading to check it.
    this.snap = Math.abs(reading - this.ev) > 1 && this.frame - this.cutFrame < SNAP_FRAMES;
    this.ev = reading;
  }

  /** Eases the camera toward the meter's last reading as an eye adapts. */
  private ease(dt: number): void {
    const target = this.meteredEv;
    if (target !== null) this.ev += (target - this.ev) * (1 - Math.exp(-dt / ADAPTATION));
  }

  /** Reads the meter's frame back without stalling, then takes its reading. */
  private async readBack(exposure: number, frame: number): Promise<void> {
    this.metering = true;
    try {
      await this.renderer.readRenderTargetPixelsAsync(this.meterTarget, 0, 0, METER_SIZE, METER_SIZE, this.meterPixels);
      // A read made since (at a cut) is newer.
      if (frame > this.meteredFrame) this.take(exposure, frame);
    } catch {
      // A lost context: keep the last reading.
    } finally {
      this.metering = false;
    }
  }

  /** Takes the reading off the pixels read back from the meter, for a frame drawn at `exposure`. */
  private take(exposure: number, frame: number): number {
    this.meteredExposure = exposure;
    this.meteredFrame = frame;
    const ev = this.readMeter();
    this.meteredEv = ev;
    return ev;
  }

  /** The exposure value a centre-weighted meter reads off the lit part of the last frame. */
  private readMeter(): number {
    return meterReading(this.meterPixels, this.meteredExposure, this.lit, this.histogram);
  }

  /** Meter the next frame afresh instead of easing toward it (a cut to a new view). */
  cut(): void {
    this.snap = true;
    this.cutFrame = this.frame + 1;
  }

  /** Follows the frame rate with the internal resolution. */
  private adapt(now: number): void {
    const interval = this.lastFrame ? (now - this.lastFrame) / 1000 : 0;
    this.lastFrame = now;
    // A pause (a hidden tab, the page busy) says nothing about the GPU.
    if (interval <= 0 || interval > 2) return;
    this.frameTime += (interval - this.frameTime) * (1 - Math.exp(-interval / 0.5));
    this.sinceScaled += interval;
    if (this.sinceScaled < 1) return;
    const [lo, hi] = SCALE_RANGE;
    let scale = this.scale;
    if (this.frameTime > SLOW_FRAME)
      scale = Math.max(lo, scale * Math.min(0.9, Math.max(0.5, Math.sqrt(SLOW_FRAME / this.frameTime))));
    else if (this.frameTime < FAST_FRAME) scale = Math.min(hi, scale * 1.15);
    if (scale === this.scale) return;
    const multisampled = this.scale >= 1;
    this.scale = scale;
    this.sinceScaled = 0;
    // Multisampling is fixed when the target is made: remake it when that changes.
    if (multisampled !== scale >= 1) this.width = 0;
    this.allocate();
  }

  dispose(): void {
    this.sceneTarget.dispose();
    this.sceneTarget.depthTexture?.dispose();
    this.litTarget.dispose();
    this.glowTarget.dispose();
    this.skyTarget.dispose();
    for (const t of [...this.bloom, ...this.spread]) t.dispose();
    this.meterTarget.dispose();
    for (const m of [
      this.composite,
      this.sky,
      this.copy,
      this.over,
      this.down,
      this.up,
      this.meter,
      this.output,
      this.depthOnly,
    ])
      m?.dispose();
    this.quad.dispose();
  }
}
