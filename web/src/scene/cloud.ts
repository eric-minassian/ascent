// The exhaust cloud as the simulator leaves it (crates/sim/src/cloud.rs): the ground cloud of
// steam, the deluge's spray and the exhaust raised at the pad, and the column trailing up through
// the lower atmosphere behind the vehicle. Each lump of either is a capsule holding its share of a
// parcel's condensate, drops, alumina and soot.
//
// The ground cloud is splatted into a grid each frame, each lump spreading what it holds over a
// smooth profile so that the grid holds exactly what the lumps do, and raymarched through:
// sunlight scattered and shadowed by the cloud itself, and diffusing through it as two-stream
// theory has it, skylight from above and the ground's light from below, the lamps and exhaust close
// by, and soot glowing at its temperature. Turbulence too fine for the simulation erodes its edges into billows that ride
// with the lumps and grow as they do. The column, a chain of slices often only metres wide but
// kilometres long, is drawn slice by slice in closed form: a Gaussian tube's optical depth along a
// ray and toward the Sun.
import * as THREE from 'three';
import {
  type CloudFrame,
  type CloudTrack,
  emptyFrame,
  emptyProfile,
  JET_STRIDE,
  type JetProfile,
} from '../sim/cloud.ts';
import { LOCAL_LIGHTS_GLSL, type LocalLights, localUniforms } from './local-lights.ts';
import {
  ALUMINA_ALBEDO,
  BLACKBODY_GLSL,
  glslVec,
  HENYEY_GREENSTEIN_GLSL,
  SOOT_ABSORPTION,
  SOOT_ASYMMETRY,
  SOOT_SCATTERING,
  SOOT_SPECTRUM,
} from './plume.ts';
import type { Air } from './sky/air.ts';
import { type DepthUniforms, LAYER_GLOW } from './sky/pipeline.ts';

/**
 * Alumina's extinction in the cooled cloud per kg, m²/kg: solid droplets of 3 µm Sauter mean
 * diameter at 3,950 kg/m³ with Q_ext ≈ 2 take out 3Q/(2ρD).
 */
const ALUMINA_EXTINCTION = (3 * 2) / (2 * 3_950 * 3e-6);
/** The ground's albedo around a pad: concrete, scrub and sand. */
const GROUND_ALBEDO = 0.15;
/** Lumps with less optical depth than this through their middle aren't drawn. */
const FAINTEST = 0.002;
/** The ground cloud's grid, voxels east, up and south. */
const GRID = { x: 128, y: 64, z: 128 };
/** Sides of the tileable noise volume, texels. */
const NOISE = 64;
/**
 * The lump profile (1 − x²)² averages 1/3 over a disc and 8/35 over a ball, so a capsule of
 * radius r and length L spread with it peaks at what it holds over πr²(L/3 + 32r/105).
 */
const PROFILE_DISC = 1 / 3;
const PROFILE_BALL = 32 / 105;

const LUMA_GLSL = 'const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);';

/** Shared GLSL: the droplets' phase function and how light gets through a thick cloud. */
const LIGHTING_GLSL = /* glsl */ `
#define PI 3.141592653589793
${HENYEY_GREENSTEIN_GLSL}
// Droplets a few microns across scatter mostly forward (g ≈ 0.85 in the visible), with a weak
// backward lobe standing in for the glory that a single Henyey–Greenstein misses.
float droplets(float mu) {
  return mix(henyeyGreenstein(mu, 0.9), henyeyGreenstein(mu, -0.4), 0.07);
}

// Light diffusing through optical depth tau of conservative scatterers: two-stream theory gives
// 1/(1 + ¾(1 − g)τ) (Bohren 1987), not the exponential that direct light falls off by.
vec3 diffused(vec3 tau) {
  return 1.0 / (1.0 + 0.1125 * tau);
}

// Sunlight a point scatters toward the eye, per unit of the Sun's illuminance, with optical depth
// tau toward the Sun: the direct beam scattered once, and the light that has diffused in from the
// sunlit side, scattered many times over and so near isotropic. Deep in a cloud lit from one side
// that comes to the radiance of a white surface facing the Sun, E/π; it only builds up where the
// medium around is thick enough to scatter it back (thick is its optical depth across the point).
vec3 scatteredSun(float mu, vec3 tau, float thick) {
  float many = 1.0 - exp(-thick);
  return droplets(mu) * exp(-tau) + many * diffused(tau) / PI;
}
`;

const NOISE_VERTEX = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = position.xy * 0.5 + 0.5;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}`;

// Tileable noise for the billows: red is Worley noise roughened by Perlin noise, for the cauliflower
// a cloud's edge is; green, blue and alpha are Worley octaves twice, four and eight times as fine.
const NOISE_FRAGMENT = /* glsl */ `
precision highp float;
uniform float layer;
varying vec2 vUv;
out vec4 color;

vec3 hash(vec3 c) {
  c = vec3(dot(c, vec3(127.1, 311.7, 74.7)), dot(c, vec3(269.5, 183.3, 246.1)), dot(c, vec3(113.5, 271.9, 124.6)));
  return fract(sin(c) * 43758.5453);
}

float corner(vec3 i, vec3 f, vec3 c, float period) {
  return dot(hash(mod(i + c, period)) * 2.0 - 1.0, f - c);
}

float perlin(vec3 p, float period) {
  vec3 i = floor(p);
  vec3 f = p - i;
  vec3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(
    mix(mix(corner(i, f, vec3(0, 0, 0), period), corner(i, f, vec3(1, 0, 0), period), u.x),
        mix(corner(i, f, vec3(0, 1, 0), period), corner(i, f, vec3(1, 1, 0), period), u.x), u.y),
    mix(mix(corner(i, f, vec3(0, 0, 1), period), corner(i, f, vec3(1, 0, 1), period), u.x),
        mix(corner(i, f, vec3(0, 1, 1), period), corner(i, f, vec3(1, 1, 1), period), u.x), u.y),
    u.z);
}

// 1 at each cell's point, falling to 0 a cell away.
float worley(vec3 p, float period) {
  vec3 i = floor(p);
  vec3 f = p - i;
  float d = 1.0;
  for (int x = -1; x <= 1; x++)
    for (int y = -1; y <= 1; y++)
      for (int z = -1; z <= 1; z++) {
        vec3 o = vec3(float(x), float(y), float(z));
        vec3 r = o + hash(mod(i + o, period)) - f;
        d = min(d, dot(r, r));
      }
  return 1.0 - sqrt(d);
}

float worleys(vec3 p, float f) {
  return worley(p * f, f) * 0.625 + worley(p * f * 2.0, f * 2.0) * 0.25 + worley(p * f * 4.0, f * 4.0) * 0.125;
}

void main() {
  vec3 p = vec3(vUv, layer);
  float rough = perlin(p * 4.0, 4.0) * 0.5 + perlin(p * 8.0, 8.0) * 0.25 + perlin(p * 16.0, 16.0) * 0.125;
  float billows = worleys(p, 4.0) + 0.35 * rough;
  color = vec4(
    clamp((billows - 0.3) / 0.6, 0.0, 1.0),
    clamp((worleys(p, 8.0) - 0.3) / 0.6, 0.0, 1.0),
    clamp((worleys(p, 16.0) - 0.3) / 0.6, 0.0, 1.0),
    clamp((worleys(p, 32.0) - 0.3) / 0.6, 0.0, 1.0)
  );
}`;

const SPLAT_VERTEX = /* glsl */ `
uniform vec3 boxMin;
uniform vec3 boxSize;
uniform float layerY;
uniform float halfVoxel;
attribute vec4 iHead;
attribute vec4 iTail;
attribute vec4 iMatter;
attribute vec3 iSeed;
flat varying vec3 vHead;
flat varying vec3 vTail;
flat varying float vRadius;
flat varying float vFlat;
flat varying vec4 vMatter;
flat varying vec3 vSeed;

void main() {
  vHead = iHead.xyz;
  vTail = iTail.xyz;
  vRadius = iHead.w;
  vFlat = iTail.w;
  vMatter = iMatter;
  vSeed = iSeed;
  vec3 extent = vec3(iHead.w, iHead.w / iTail.w, iHead.w);
  vec3 lo = min(iHead.xyz, iTail.xyz) - extent;
  vec3 hi = max(iHead.xyz, iTail.xyz) + extent;
  // Only lumps that reach this layer draw into it, over their footprint.
  if (layerY < lo.y - halfVoxel || layerY > hi.y + halfVoxel) {
    gl_Position = vec4(0.0, 0.0, 2.0, 1.0);
    return;
  }
  vec2 xz = mix(lo.xz, hi.xz, position.xy);
  gl_Position = vec4((xz - boxMin.xz) / boxSize.xz * 2.0 - 1.0, 0.0, 1.0);
}`;

const SPLAT_FRAGMENT = /* glsl */ `
precision highp float;
uniform vec3 boxMin;
uniform vec3 boxSize;
uniform vec2 gridSize;
uniform float layerY;
flat varying vec3 vHead;
flat varying vec3 vTail;
flat varying float vRadius;
flat varying float vFlat;
flat varying vec4 vMatter;
flat varying vec3 vSeed;
layout(location = 0) out vec4 matter;
layout(location = 1) out vec4 shape;

void main() {
  vec3 p = vec3(
    boxMin.x + gl_FragCoord.x / gridSize.x * boxSize.x,
    layerY,
    boxMin.z + gl_FragCoord.y / gridSize.y * boxSize.z
  );
  // A lump squashed upright by vFlat is a round capsule stretched back by it.
  vec3 squash = vec3(1.0, vFlat, 1.0);
  vec3 d = (p - vHead) * squash;
  vec3 ab = (vTail - vHead) * squash;
  float l2 = dot(ab, ab);
  float h = l2 > 0.0 ? clamp(dot(d, ab) / l2, 0.0, 1.0) : 0.0;
  float x = length(d - ab * h) / vRadius;
  if (x >= 1.0) discard;
  float f = (1.0 - x * x) * (1.0 - x * x);
  // Scattering, grey absorption, soot's absorption and soot's absorption times its temperature.
  matter = vec4(vMatter.xyz, vMatter.z * vMatter.w) * f;
  // Where in its own lump each point is, in its radii, for the billows to ride with it.
  vec3 q = (p - 0.5 * (vHead + vTail)) * squash / vRadius + vSeed;
  shape = vec4(q * f, f);
}`;

const MARCH_VERTEX = /* glsl */ `
varying vec3 vView;
void main() {
  vec4 view = modelViewMatrix * vec4(position, 1.0);
  vView = view.xyz;
  gl_Position = projectionMatrix * view;
}`;

const MARCH_FRAGMENT = /* glsl */ `
precision highp float;
precision highp sampler3D;
uniform sampler2D sceneDepth;
uniform float logDepthFar;
uniform vec2 resolution;
uniform sampler3D matterGrid;
uniform sampler3D shapeGrid;
uniform sampler3D noise;
uniform mat3 viewToLocal;
uniform vec3 cameraLocal;
uniform vec3 boxMin;
uniform vec3 boxSize;
uniform vec3 voxel;
uniform vec3 sunLocal;
uniform vec3 sunlight;
uniform vec3 skylight;
uniform vec3 groundlight;
uniform vec3 seen;
uniform float time;
varying vec3 vView;

#define STEPS 80
// How hard the billows bite into a lump's thinner edge.
#define EROSION 2.0
const vec3 SOOT_SPECTRUM = vec3(${glslVec(SOOT_SPECTRUM)});
const float SOOT_SCATTERING = ${SOOT_SCATTERING.toFixed(2)};
const float SOOT_ASYMMETRY = ${SOOT_ASYMMETRY.toFixed(2)};
${LUMA_GLSL}
${LIGHTING_GLSL}
${BLACKBODY_GLSL}
${LOCAL_LIGHTS_GLSL}

vec3 gridCoord(vec3 p) {
  return ((p - boxMin) / boxSize).xzy;
}

bool inBox(vec3 p) {
  vec3 u = (p - boxMin) / boxSize;
  return all(greaterThanEqual(u, vec3(0.0))) && all(lessThanEqual(u, vec3(1.0)));
}

// Extinction at p as the lumps lay it down, before the billows.
vec3 extinctionAt(vec3 p) {
  vec4 m = texture(matterGrid, gridCoord(p));
  return vec3(m.x + m.y) + m.z * (1.0 + SOOT_SCATTERING) * SOOT_SPECTRUM;
}

// Optical depth toward the Sun, in steps doubling from a voxel or so.
vec3 sunDepth(vec3 p, float step) {
  vec3 tau = vec3(0.0);
  float along = 0.0;
  for (int i = 0; i < 6; i++) {
    vec3 q = p + sunLocal * (along + 0.5 * step);
    if (!inBox(q)) break;
    tau += extinctionAt(q) * step;
    along += step;
    step *= 2.0;
  }
  return tau;
}

// How much of the air between p and the box's side along dir the cloud takes, roughly: two
// samples, near and far.
float depthToward(vec3 p, vec3 dir, float step) {
  float tau = 0.0;
  vec3 near = p + dir * 1.5 * step;
  if (inBox(near)) tau += dot(extinctionAt(near), LUMA) * 3.0 * step;
  vec3 far = p + dir * 6.0 * step;
  if (inBox(far)) tau += dot(extinctionAt(far), LUMA) * 6.0 * step;
  return tau;
}

// The same toward a light at the given distance, no farther than the light: from one sample
// halfway, since there may be several lights to look toward from every step.
float depthTo(vec3 p, vec3 dir, float distance, float step) {
  float reach = min(distance, 8.0 * step);
  vec3 mid = p + dir * 0.5 * reach;
  return inBox(mid) ? dot(extinctionAt(mid), LUMA) * reach : 0.0;
}

// 0 where the billows leave the lump be, 1 where they'd eat it away; they turn over slowly.
float billows(vec3 q) {
  vec3 turn = vec3(0.0, -0.004, 0.0) * time;
  float low = texture(noise, q * 0.35 + turn).r;
  vec3 fine = texture(noise, q * 1.1 + 3.0 * turn).gba;
  return clamp(1.0 - (0.75 * low + 0.25 * dot(fine, vec3(0.625, 0.25, 0.125))), 0.0, 1.0);
}

// What the billows leave of a lump whose profile is at cover (1 at its core), given n: eaten away
// in proportion to n, and harder toward the edge, then scaled by what they'd leave on average so
// the cloud keeps all it holds.
float erode(float cover, float n) {
  float ratio = EROSION * (1.0 - cover) / max(cover, 1e-3);
  float kept = max(0.0, 1.0 - ratio * n);
  float mean = ratio <= 1.0 ? 1.0 - 0.5 * ratio : 0.5 / ratio;
  return min(kept / mean, 4.0);
}

void main() {
  vec3 viewDir = normalize(vView);
  vec3 d = normalize(viewToLocal * viewDir);
  vec3 o = cameraLocal;
  vec3 safe = vec3(abs(d.x) < 1e-9 ? 1e-9 : d.x, abs(d.y) < 1e-9 ? 1e-9 : d.y, abs(d.z) < 1e-9 ? 1e-9 : d.z);
  vec3 ta = (boxMin - o) / safe;
  vec3 tb = (boxMin + boxSize - o) / safe;
  vec3 tn = min(ta, tb);
  vec3 tf = max(ta, tb);
  float t0 = max(max(tn.x, tn.y), max(tn.z, 0.0));
  float t1 = min(min(tf.x, tf.y), tf.z);
  // Behind whatever stands in front, from the scene's logarithmic depth.
  float depth = texture2D(sceneDepth, gl_FragCoord.xy / resolution).r;
  if (depth < 1.0) t1 = min(t1, (exp2(depth * logDepthFar) - 1.0) / max(-viewDir.z, 1e-6));
  if (t0 >= t1) discard;

  float fine = min(voxel.x, min(voxel.y, voxel.z));
  float coarse = max(voxel.x, max(voxel.y, voxel.z));
  float len = max((t1 - t0) / float(STEPS), 0.4 * fine);
  float mu = dot(d, sunLocal);
  // Interleaved gradient noise staggers where each pixel samples, trading banding for grain.
  float jitter = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  vec3 transmittance = vec3(1.0);
  vec3 light = vec3(0.0);
  float t = t0 + len * jitter;
  for (int i = 0; i < STEPS; i++) {
    if (t >= t1) break;
    vec3 p = o + d * t;
    vec3 uvw = gridCoord(p);
    vec4 m = texture(matterGrid, uvw);
    if (m.x + m.y + m.z > 1e-7) {
      vec4 s = texture(shapeGrid, uvw);
      float e = erode(min(s.w, 1.0), billows(s.xyz / max(s.w, 1e-4)));
      vec3 extinction = (vec3(m.x + m.y) + m.z * (1.0 + SOOT_SCATTERING) * SOOT_SPECTRUM) * e;
      if (e > 0.0) {
        vec3 tauSun = sunDepth(p, coarse);
        float tauUp = depthToward(p, vec3(0.0, 1.0, 0.0), coarse);
        float tauDown = dot(extinctionAt(vec3(p.x, 0.5 * (p.y + boxMin.y), p.z)), LUMA) * max(p.y - boxMin.y, 0.0);
        vec3 sun = sunlight * scatteredSun(mu, tauSun, dot(tauSun, LUMA) + tauUp + tauDown);
        // Skylight from the upper half of the sphere around, the ground's light from the lower,
        // each diffusing in through the cloud between.
        vec3 ambient = 0.5 * skylight * diffused(vec3(tauUp)) + 0.5 * groundlight * diffused(vec3(tauDown));
        // Lamps and exhaust close by, as the Sun is, each through the cloud between it and here.
        vec3 near = vec3(0.0);
        vec3 nearSoot = vec3(0.0);
        for (int j = 0; j < LOCAL_LIGHTS; j++) {
          if (j >= localCount) break;
          vec3 l;
          float distance;
          vec3 lux = localLight(j, p, l, distance) * seen;
          float tau = depthTo(p, l, distance, coarse);
          float cosLight = dot(d, l);
          near += lux * scatteredSun(cosLight, vec3(tau), tau + tauUp + tauDown);
          nearSoot += lux * henyeyGreenstein(cosLight, SOOT_ASYMMETRY) * exp(-tau);
        }
        vec3 source = m.x * e * (sun + ambient + near);
        if (m.z > 1e-9) {
          // Soot scatters a little too, once: what it scatters again it mostly absorbs.
          vec3 soot = m.z * e * SOOT_SPECTRUM;
          source += soot * blackbody(m.w / m.z) * seen;
          source += soot * SOOT_SCATTERING * (sunlight * henyeyGreenstein(mu, SOOT_ASYMMETRY) * exp(-tauSun) + ambient + nearSoot);
        }
        vec3 through = exp(-extinction * len);
        vec3 held = vec3(
          extinction.r > 1e-7 ? (1.0 - through.r) / extinction.r : len,
          extinction.g > 1e-7 ? (1.0 - through.g) / extinction.g : len,
          extinction.b > 1e-7 ? (1.0 - through.b) / extinction.b : len
        );
        light += transmittance * source * held;
        transmittance *= through;
        if (dot(transmittance, LUMA) < 0.003) break;
      }
    }
    t += len;
  }
  float alpha = 1.0 - clamp(dot(transmittance, LUMA), 0.0, 1.0);
  light = min(light, vec3(3e4));
  if (any(isnan(light))) light = vec3(0.0);
  gl_FragColor = vec4(light, alpha);
}`;

const COLUMN_VERTEX = /* glsl */ `
attribute vec4 iA;
attribute vec4 iB;
attribute vec4 iCarriedA;
attribute vec4 iCarriedB;
attribute vec3 iSun;
attribute vec3 iAmbient;
attribute vec3 iSeen;
attribute vec2 iLabels;
flat varying vec4 vA;
flat varying vec4 vB;
flat varying vec4 vCarriedA;
flat varying vec4 vCarriedB;
flat varying vec3 vSun;
flat varying vec3 vAmbient;
flat varying vec3 vSeen;
flat varying vec2 vLabels;
flat varying vec3 vAxis;
flat varying vec3 vAcross;
flat varying vec3 vUp;
flat varying vec2 vSize;
varying vec3 vView;

void main() {
  vA = iA;
  vB = iB;
  vCarriedA = iCarriedA;
  vCarriedB = iCarriedB;
  vSun = iSun;
  vAmbient = iAmbient;
  vSeen = iSeen;
  vLabels = iLabels;
  vec3 ab = iB.xyz - iA.xyz;
  float length = max(sqrt(dot(ab, ab)), 1e-3);
  vec3 e = length > 1e-3 ? ab / length : vec3(0.0, 1.0, 0.0);
  vec3 u = normalize(cross(e, abs(e.y) < 0.9 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0)));
  vAxis = e;
  vAcross = u;
  vUp = cross(e, u);
  // The tube's Gaussian is under 1% past 1.6 radii.
  float halfWidth = 1.6 * max(iA.w, iB.w);
  vSize = vec2(length, halfWidth);
  vec3 local = iA.xyz + e * position.x * length + (u * position.y + vUp * position.z) * halfWidth;
  vec4 view = modelViewMatrix * vec4(local, 1.0);
  vView = view.xyz;
  gl_Position = projectionMatrix * view;
}`;

const COLUMN_FRAGMENT = /* glsl */ `
precision highp float;
precision highp sampler3D;
uniform sampler2D sceneDepth;
uniform float logDepthFar;
uniform vec2 resolution;
uniform sampler3D noise;
uniform mat3 viewToLocal;
uniform vec3 cameraLocal;
uniform vec3 sunLocal;
flat varying vec4 vA;
flat varying vec4 vB;
flat varying vec4 vCarriedA;
flat varying vec4 vCarriedB;
flat varying vec3 vSun;
flat varying vec3 vAmbient;
flat varying vec3 vSeen;
flat varying vec2 vLabels;
flat varying vec3 vAxis;
flat varying vec3 vAcross;
flat varying vec3 vUp;
flat varying vec2 vSize;
varying vec3 vView;

const vec3 SOOT_SPECTRUM = vec3(${glslVec(SOOT_SPECTRUM)});
const float SOOT_SCATTERING = ${SOOT_SCATTERING.toFixed(2)};
const float SOOT_ASYMMETRY = ${SOOT_ASYMMETRY.toFixed(2)};
${LUMA_GLSL}
${LIGHTING_GLSL}
${BLACKBODY_GLSL}

// Abramowitz & Stegun 7.1.26, good to 1.5e-7.
float erf(float x) {
  float s = sign(x);
  x = abs(x);
  float t = 1.0 / (1.0 + 0.3275911 * x);
  float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-x * x);
  return s * y;
}

// ∫ exp(−r²/2σ²) ds from s0 to s1 along o + s·d, r the distance from the tube's axis (x), in the
// tube's frame: a Gaussian in s about the ray's closest approach.
float gaussianPath(vec3 o, vec3 d, float sigma, float s0, float s1) {
  float k = 0.5 / (sigma * sigma);
  float A = dot(d.yz, d.yz);
  float C = dot(o.yz, o.yz);
  if (A < 1e-6) return exp(-C * k) * (s1 - s0);
  float B = 2.0 * dot(o.yz, d.yz);
  float centre = -B / (2.0 * A);
  float nearest = max(C - B * B / (4.0 * A), 0.0);
  float q = sqrt(A * k);
  return exp(-nearest * k) * 0.886226925 / q * (erf(q * (s1 - centre)) - erf(q * (s0 - centre)));
}

void main() {
  vec3 viewDir = normalize(vView);
  vec3 world = normalize(viewToLocal * viewDir);
  // The ray in the slice's frame: x along it from its first end, y and z across.
  vec3 w = cameraLocal - vA.xyz;
  vec3 o = vec3(dot(w, vAxis), dot(w, vAcross), dot(w, vUp));
  vec3 d = vec3(dot(world, vAxis), dot(world, vAcross), dot(world, vUp));
  vec3 safe = vec3(abs(d.x) < 1e-9 ? 1e-9 : d.x, abs(d.y) < 1e-9 ? 1e-9 : d.y, abs(d.z) < 1e-9 ? 1e-9 : d.z);
  vec3 lo = vec3(0.0, -vSize.y, -vSize.y);
  vec3 hi = vec3(vSize.x, vSize.y, vSize.y);
  vec3 ta = (lo - o) / safe;
  vec3 tb = (hi - o) / safe;
  vec3 tn = min(ta, tb);
  vec3 tf = max(ta, tb);
  float s0 = max(max(tn.x, tn.y), max(tn.z, 0.0));
  float s1 = min(min(tf.x, tf.y), tf.z);
  float depth = texture2D(sceneDepth, gl_FragCoord.xy / resolution).r;
  if (depth < 1.0) s1 = min(s1, (exp2(depth * logDepthFar) - 1.0) / max(-viewDir.z, 1e-6));
  if (s0 >= s1) discard;

  // The slice's makings where the ray passes nearest its axis.
  float A = dot(d.yz, d.yz);
  float nearest = A > 1e-9 ? clamp(-dot(o.yz, d.yz) / A, s0, s1) : 0.5 * (s0 + s1);
  vec3 c = o + d * nearest;
  float f = clamp(c.x / vSize.x, 0.0, 1.0);
  float radius = mix(vA.w, vB.w, f);
  float sigma = 0.5 * radius;
  vec4 carried = mix(vCarriedA, vCarriedB, f);
  // Lumpier along its length than a smooth tube, the lumps riding with the slices, a few to each.
  vec3 q = vec3(mix(vLabels.x, vLabels.y, f) * 0.08, c.y / radius * 0.4, c.z / radius * 0.4);
  float lumps = 0.5 + texture(noise, q).r;
  // A Gaussian holding λ per unit length peaks at 2λ/(πr²) with σ = r/2.
  float peak = lumps * 2.0 / (PI * radius * radius);
  vec3 soot = carried.z * peak * SOOT_SPECTRUM;
  vec3 extinction = vec3(carried.x + carried.y) * peak + soot * (1.0 + SOOT_SCATTERING);
  vec3 tau = extinction * gaussianPath(o, d, sigma, s0, s1);
  if (max(tau.r, max(tau.g, tau.b)) < 1e-5) discard;

  vec3 sun = vec3(dot(sunLocal, vAxis), dot(sunLocal, vAcross), dot(sunLocal, vUp));
  vec3 tauSun = extinction * gaussianPath(c, sun, sigma, 0.0, max(vSize.x, 6.0 * sigma));
  float mu = dot(world, sunLocal);
  vec3 scattering = vec3(carried.x * peak);
  vec3 lit = vSun * scatteredSun(mu, tauSun, dot(tauSun + tau, LUMA)) + vAmbient;
  vec3 sootLit = SOOT_SCATTERING * (vSun * henyeyGreenstein(mu, SOOT_ASYMMETRY) * exp(-tauSun) + vAmbient);
  vec3 source = (scattering * lit + soot * (blackbody(carried.w) + sootLit)) / max(extinction, vec3(1e-12));
  vec3 light = source * (1.0 - exp(-tau)) * vSeen;
  float alpha = 1.0 - clamp(dot(exp(-tau), LUMA), 0.0, 1.0);
  light = min(light, vec3(3e4));
  if (any(isnan(light))) light = vec3(0.0);
  gl_FragColor = vec4(light, alpha);
}`;

/** Additive blending for splatting, premultiplied "over" for drawing. */
const ADD = {
  blending: THREE.CustomBlending,
  blendEquation: THREE.AddEquation,
  blendSrc: THREE.OneFactor,
  blendDst: THREE.OneFactor,
} as const;
const OVER = {
  blending: THREE.CustomBlending,
  blendEquation: THREE.AddEquation,
  blendSrc: THREE.OneFactor,
  blendDst: THREE.OneMinusSrcAlphaFactor,
} as const;

/** A per-instance attribute and the array it draws from. */
interface Channel {
  attribute: THREE.InstancedBufferAttribute;
  data: Float32Array;
}

function channel(geometry: THREE.InstancedBufferGeometry, name: string, capacity: number, size: number): Channel {
  const data = new Float32Array(capacity * size);
  const attribute = new THREE.InstancedBufferAttribute(data, size).setUsage(THREE.DynamicDrawUsage);
  geometry.setAttribute(name, attribute);
  return { attribute, data };
}

/** `base`'s shape, drawn once per instance. */
function instancedCopy(base: THREE.BufferGeometry): THREE.InstancedBufferGeometry {
  const geometry = new THREE.InstancedBufferGeometry();
  geometry.index = base.index;
  geometry.setAttribute('position', base.getAttribute('position'));
  geometry.instanceCount = 0;
  return geometry;
}

/** The lumps to splat: room for `capacity`. */
function splatInstances(quad: THREE.BufferGeometry, capacity: number) {
  const geometry = instancedCopy(quad);
  return {
    geometry,
    channels: {
      head: channel(geometry, 'iHead', capacity, 4),
      tail: channel(geometry, 'iTail', capacity, 4),
      matter: channel(geometry, 'iMatter', capacity, 4),
      seed: channel(geometry, 'iSeed', capacity, 3),
    },
  };
}

/** The column's slices: room for `capacity`. */
function columnInstances(slab: THREE.BufferGeometry, capacity: number) {
  const geometry = instancedCopy(slab);
  geometry.boundingSphere = new THREE.Sphere();
  return {
    geometry,
    channels: {
      a: channel(geometry, 'iA', capacity, 4),
      b: channel(geometry, 'iB', capacity, 4),
      carriedA: channel(geometry, 'iCarriedA', capacity, 4),
      carriedB: channel(geometry, 'iCarriedB', capacity, 4),
      sun: channel(geometry, 'iSun', capacity, 3),
      ambient: channel(geometry, 'iAmbient', capacity, 3),
      seen: channel(geometry, 'iSeen', capacity, 3),
      labels: channel(geometry, 'iLabels', capacity, 2),
    },
  };
}

type SplatChannels = ReturnType<typeof splatInstances>['channels'];
type ColumnChannels = ReturnType<typeof columnInstances>['channels'];

/** What drives the cloud this frame. */
export interface CloudInput {
  /** Seconds from liftoff. */
  time: number;
  camera: THREE.Camera;
  air: Air;
  /** Earth-fixed unit vector to the Sun. */
  sun: THREE.Vector3;
  exposure: number;
  /** The lamps and exhaust close by. */
  lights: LocalLights;
}

/** A lump's light-bearing makings: scattering, grey absorption and soot's absorption, m². */
function crossSections(frame: CloudFrame, i: number, out: [number, number, number]) {
  const alumina = (frame.alumina[i] ?? 0) * ALUMINA_EXTINCTION;
  out[0] = (frame.condensate[i] ?? 0) + (frame.spray[i] ?? 0) + alumina * ALUMINA_ALBEDO;
  out[1] = alumina * (1 - ALUMINA_ALBEDO);
  out[2] = (frame.soot[i] ?? 0) * SOOT_ABSORPTION;
  return out;
}

/**
 * The column's first slice where the jet gives out: a Gaussian tube of the jet's top-hat radius
 * there has the jet's own profile, and holds per metre what passes in a second over the metres it
 * moves past the vehicle in that second. Fills `out` as a slice's carried values; its radius, m.
 */
function jetEnd(jet: JetProfile, out: [number, number, number, number]): number {
  const last = (jet.count - 1) * JET_STRIDE;
  const at = (k: number) => jet.stations[last + k] ?? 0;
  const perMetre = jet.flow / Math.max(at(2), 1);
  const alumina = perMetre * jet.alumina * ALUMINA_EXTINCTION;
  out[0] = perMetre * at(5) + alumina * ALUMINA_ALBEDO;
  out[1] = alumina * (1 - ALUMINA_ALBEDO);
  out[2] = perMetre * jet.soot * SOOT_ABSORPTION;
  out[3] = at(4);
  return at(1);
}

/** The pad's east-north-up metres as the cloud group's x east, y up, z south. */
function local(v: Float32Array, i: number, out: THREE.Vector3): THREE.Vector3 {
  return out.set(v[i * 3] ?? 0, v[i * 3 + 2] ?? 0, -(v[i * 3 + 1] ?? 0));
}

/** The exhaust cloud of a run, drawn on the glow layer around the pad it rose from. */
export class ExhaustCloud {
  /** Placed on the pad (x east, y up, z south). */
  readonly group = new THREE.Group();
  private readonly renderer: THREE.WebGLRenderer;
  private track: CloudTrack | null = null;
  private frame: CloudFrame = emptyFrame(0);
  /** The moment the grid holds the ground cloud at, so a still frame isn't splatted again. */
  private splatted = Number.NaN;
  private readonly noise: THREE.WebGL3DRenderTarget;
  private readonly grid: THREE.WebGL3DRenderTarget;
  /** Quad corners for splatting and the unit box a column slice is drawn on. */
  private readonly quad = new THREE.BufferGeometry();
  private readonly slab = new THREE.BoxGeometry(1, 2, 2).translate(0.5, 0, 0);
  private readonly splatScene = new THREE.Scene();
  private readonly splatCamera = new THREE.OrthographicCamera();
  private readonly splat: THREE.Mesh<THREE.InstancedBufferGeometry, THREE.ShaderMaterial>;
  private splatChannels: SplatChannels;
  private readonly splatUniforms = {
    boxMin: { value: new THREE.Vector3() },
    boxSize: { value: new THREE.Vector3(1, 1, 1) },
    gridSize: { value: new THREE.Vector2(GRID.x, GRID.z) },
    layerY: { value: 0 },
    halfVoxel: { value: 0 },
  };
  private readonly ground: THREE.Mesh<THREE.BoxGeometry, THREE.ShaderMaterial>;
  private readonly column: THREE.Mesh<THREE.InstancedBufferGeometry, THREE.ShaderMaterial>;
  private columnChannels: ColumnChannels;
  private readonly marchUniforms;
  private readonly columnUniforms;
  private readonly scratch = {
    a: new THREE.Vector3(),
    b: new THREE.Vector3(),
    c: new THREE.Vector3(),
    world: new THREE.Vector3(),
    sun: new THREE.Vector3(),
    sky: new THREE.Vector3(),
    near: new THREE.Vector3(),
    below: new THREE.Vector3(),
    normal: new THREE.Vector3(),
    seen: new THREE.Vector3(),
    lo: new THREE.Vector3(),
    hi: new THREE.Vector3(),
    matrix: new THREE.Matrix4(),
    inverse: new THREE.Quaternion(),
    sections: [0, 0, 0] as [number, number, number],
    color: new THREE.Color(),
    extent: new THREE.Vector3(),
    jet: emptyProfile(0),
    box: new THREE.Box3(),
    sphere: new THREE.Sphere(),
    frustum: new THREE.Frustum(),
    projection: new THREE.Matrix4(),
  };

  constructor(renderer: THREE.WebGLRenderer, depth: DepthUniforms) {
    this.renderer = renderer;
    this.noise = new THREE.WebGL3DRenderTarget(NOISE, NOISE, NOISE, {
      depthBuffer: false,
      minFilter: THREE.LinearFilter,
      magFilter: THREE.LinearFilter,
    });
    const tiled = this.noise.texture;
    tiled.wrapS = tiled.wrapT = THREE.RepeatWrapping;
    if (tiled instanceof THREE.Data3DTexture) tiled.wrapR = THREE.RepeatWrapping;
    this.grid = new THREE.WebGL3DRenderTarget(GRID.x, GRID.z, GRID.y, {
      count: 2,
      type: THREE.HalfFloatType,
      depthBuffer: false,
      minFilter: THREE.LinearFilter,
      magFilter: THREE.LinearFilter,
    });
    // The second attachment is made as a plain texture; it is a 3D one like the first.
    const shape = new THREE.Data3DTexture(null, GRID.x, GRID.z, GRID.y);
    shape.type = THREE.HalfFloatType;
    shape.minFilter = shape.magFilter = THREE.LinearFilter;
    shape.generateMipmaps = false;
    shape.isRenderTargetTexture = true;
    shape.renderTarget = this.grid;
    this.grid.textures[1] = shape;

    this.quad.setAttribute('position', new THREE.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0], 3));
    this.quad.setIndex([0, 1, 2, 0, 2, 3]);
    const splat = splatInstances(this.quad, 0);
    this.splatChannels = splat.channels;
    this.splat = new THREE.Mesh(
      splat.geometry,
      new THREE.ShaderMaterial({
        glslVersion: THREE.GLSL3,
        vertexShader: SPLAT_VERTEX,
        fragmentShader: SPLAT_FRAGMENT,
        uniforms: this.splatUniforms,
        depthTest: false,
        depthWrite: false,
        ...ADD,
      }),
    );
    this.splat.frustumCulled = false;
    this.splatScene.add(this.splat);

    this.marchUniforms = {
      ...depth,
      matterGrid: { value: this.grid.textures[0] ?? null },
      shapeGrid: { value: this.grid.textures[1] ?? null },
      noise: { value: this.noise.texture },
      blackbodyTable: { value: null as THREE.Texture | null },
      blackbodyLayout: { value: new THREE.Vector3() },
      viewToLocal: { value: new THREE.Matrix3() },
      cameraLocal: { value: new THREE.Vector3() },
      boxMin: { value: new THREE.Vector3() },
      boxSize: { value: new THREE.Vector3(1, 1, 1) },
      voxel: { value: new THREE.Vector3(1, 1, 1) },
      sunLocal: { value: new THREE.Vector3(0, 1, 0) },
      sunlight: { value: new THREE.Vector3() },
      skylight: { value: new THREE.Vector3() },
      groundlight: { value: new THREE.Vector3() },
      seen: { value: new THREE.Vector3() },
      time: { value: 0 },
      ...localUniforms(),
    };
    this.ground = new THREE.Mesh(
      new THREE.BoxGeometry(1, 1, 1),
      new THREE.ShaderMaterial({
        vertexShader: MARCH_VERTEX,
        fragmentShader: MARCH_FRAGMENT,
        uniforms: this.marchUniforms,
        transparent: true,
        depthTest: false,
        depthWrite: false,
        side: THREE.BackSide,
        ...OVER,
      }),
    );
    this.ground.layers.set(LAYER_GLOW);
    this.ground.frustumCulled = false;
    this.ground.visible = false;

    this.columnUniforms = {
      ...depth,
      noise: { value: this.noise.texture },
      blackbodyTable: { value: null as THREE.Texture | null },
      blackbodyLayout: { value: new THREE.Vector3() },
      viewToLocal: this.marchUniforms.viewToLocal,
      cameraLocal: this.marchUniforms.cameraLocal,
      sunLocal: this.marchUniforms.sunLocal,
    };
    const slices = columnInstances(this.slab, 0);
    this.columnChannels = slices.channels;
    this.column = new THREE.Mesh(
      slices.geometry,
      new THREE.ShaderMaterial({
        vertexShader: COLUMN_VERTEX,
        fragmentShader: COLUMN_FRAGMENT,
        uniforms: this.columnUniforms,
        transparent: true,
        depthTest: false,
        depthWrite: false,
        side: THREE.BackSide,
        ...OVER,
      }),
    );
    this.column.layers.set(LAYER_GLOW);
    this.column.frustumCulled = false;
    this.column.visible = false;
    this.group.add(this.ground, this.column);
    this.makeNoise();
  }

  /** Renders the billows' noise into its volume, once. */
  private makeNoise(): void {
    const layer = { value: 0 };
    const material = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      vertexShader: NOISE_VERTEX,
      fragmentShader: NOISE_FRAGMENT,
      uniforms: { layer },
      depthTest: false,
      depthWrite: false,
    });
    const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), material);
    mesh.frustumCulled = false;
    const scene = new THREE.Scene().add(mesh);
    this.offscreen(() => {
      for (let k = 0; k < NOISE; k++) {
        layer.value = (k + 0.5) / NOISE;
        this.renderer.setRenderTarget(this.noise, k);
        this.renderer.render(scene, this.splatCamera);
      }
    });
    mesh.geometry.dispose();
    material.dispose();
  }

  /** Runs `draw` against render targets, leaving the renderer as it found it. */
  private offscreen(draw: () => void): void {
    const r = this.renderer;
    const target = r.getRenderTarget();
    const autoClear = r.autoClear;
    const color = r.getClearColor(this.scratch.color);
    const alpha = r.getClearAlpha();
    r.autoClear = false;
    try {
      draw();
    } finally {
      r.setRenderTarget(target);
      r.autoClear = autoClear;
      r.setClearColor(color, alpha);
    }
  }

  /** The run's cloud, or none. */
  setTrack(track: CloudTrack | null): void {
    this.track = track;
    this.splatted = Number.NaN;
    const lumps = track?.lumps ?? 0;
    this.frame = emptyFrame(lumps);
    this.scratch.jet = emptyProfile(track?.stations ?? 0);
    const splat = splatInstances(this.quad, lumps);
    this.splat.geometry.dispose();
    this.splat.geometry = splat.geometry;
    this.splatChannels = splat.channels;
    // A slice between each pair of neighbours in the column, and one past each end.
    const slices = columnInstances(this.slab, lumps + 2);
    this.column.geometry.dispose();
    this.column.geometry = slices.geometry;
    this.columnChannels = slices.channels;
    this.ground.visible = false;
    this.column.visible = false;
  }

  /** Sets the cloud for this frame; whether any of it shows. */
  update(input: CloudInput): boolean {
    const track = this.track;
    this.ground.visible = false;
    this.column.visible = false;
    if (!track || input.time < track.start) return false;
    const frame = track.at(input.time, this.frame);
    if (frame.count === 0) return false;

    const s = this.scratch;
    const { camera, air } = input;
    this.group.updateMatrixWorld();
    camera.updateMatrixWorld();
    const u = this.marchUniforms;
    this.group.worldToLocal(u.cameraLocal.value.copy(camera.position));
    u.viewToLocal.value.setFromMatrix4(s.matrix.copy(this.group.matrixWorld).invert().multiply(camera.matrixWorld));
    s.inverse.copy(this.group.quaternion).invert();
    u.sunLocal.value.copy(input.sun).applyQuaternion(s.inverse).normalize();
    u.time.value = input.time;
    input.lights.load(u, s.matrix.copy(this.group.matrixWorld).invert());
    for (const uniforms of [u, this.columnUniforms]) {
      uniforms.blackbodyTable.value = air.blackbodyTable;
      uniforms.blackbodyLayout.value.set(
        air.layout.blackbodyRange[0],
        air.layout.blackbodyRange[1],
        air.layout.blackbodySamples,
      );
    }
    const ground = this.updateGround(frame, input);
    const column = this.updateColumn(frame, input);
    return ground || column;
  }

  /** Whether a box in the group's frame is in view, and over a pixel or so across. */
  private inView(lo: THREE.Vector3, hi: THREE.Vector3, camera: THREE.Camera): boolean {
    const s = this.scratch;
    s.box.set(lo, hi).applyMatrix4(this.group.matrixWorld);
    s.frustum.setFromProjectionMatrix(
      s.projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse),
    );
    if (!s.frustum.intersectsBox(s.box)) return false;
    s.box.getBoundingSphere(s.sphere);
    const distance = Math.max(s.sphere.center.distanceTo(camera.position) - s.sphere.radius, 1e-3);
    const fov = camera instanceof THREE.PerspectiveCamera ? THREE.MathUtils.degToRad(camera.getEffectiveFOV()) : 1;
    return s.sphere.radius / distance > fov / 2_000;
  }

  /**
   * Sunlight, skylight, ground light and the light of lamps and exhaust close by (square to each)
   * at a point in the group's frame, and how it's seen.
   */
  private lightAt(point: THREE.Vector3, input: CloudInput) {
    const s = this.scratch;
    const world = this.group.localToWorld(s.world.copy(point));
    input.air.sunlightAt(world, s.sun);
    input.air.skylightAt(world, s.sky);
    input.air.transmittanceBetween(input.camera.position, world, s.seen).multiplyScalar(input.exposure);
    input.lights.irradianceAt(world, null, s.near);
    const up = Math.max(this.marchUniforms.sunLocal.value.y, 0);
    // The ground's radiance under it: diffuse, from the Sun, sky and lights close by that reach it.
    const below = this.group.localToWorld(s.below.set(point.x, 0, point.z));
    const normal = s.normal.set(0, 1, 0).applyQuaternion(this.group.quaternion);
    const ground = input.lights
      .irradianceAt(below, normal, s.c)
      .addScaledVector(s.sun, up)
      .add(s.sky)
      .multiplyScalar(GROUND_ALBEDO / Math.PI);
    return { sun: s.sun, sky: s.sky.multiplyScalar(1 / Math.PI), ground, near: s.near, seen: s.seen };
  }

  /** Splats the ground cloud's lumps into the grid and fits the raymarch's box around them. */
  private updateGround(frame: CloudFrame, input: CloudInput): boolean {
    const s = this.scratch;
    const { lo, hi, a, b } = s;
    lo.setScalar(Infinity);
    hi.setScalar(-Infinity);
    const chosen: number[] = [];
    for (let i = 0; i < frame.count; i++) {
      const r = frame.radius[i] ?? 0;
      if (frame.column[i] || r <= 0) continue;
      const [sc, ab, so] = crossSections(frame, i, s.sections);
      if ((sc + ab + so) / (Math.PI * r * r) < FAINTEST) continue;
      chosen.push(i);
      local(frame.head, i, a);
      local(frame.tail, i, b);
      const extent = s.extent.set(r, r / (frame.flat[i] ?? 1), r);
      lo.min(s.c.copy(a).min(b).sub(extent));
      hi.max(s.c.copy(a).max(b).add(extent));
    }
    if (chosen.length === 0) return false;
    const size = hi.sub(lo);
    lo.addScaledVector(size, -0.02);
    size.multiplyScalar(1.04);
    // Nothing below the ground.
    const below = Math.max(-5 - lo.y, 0);
    lo.y += below;
    size.y -= below;
    if (!this.inView(lo, s.c.copy(lo).add(size), input.camera)) return false;
    const voxel = this.marchUniforms.voxel.value.set(size.x / GRID.x, size.y / GRID.y, size.z / GRID.z);
    const coarse = Math.max(voxel.x, voxel.y, voxel.z);

    // The grid holds the cloud at a moment: splat it again only when the moment changes.
    if (this.splatted !== input.time) {
      this.splatted = input.time;
      const channels = this.splatChannels;
      const head = channels.head.data;
      const tail = channels.tail.data;
      const matter = channels.matter.data;
      const seed = channels.seed.data;
      chosen.forEach((i, k) => {
        local(frame.head, i, a);
        local(frame.tail, i, b);
        // Lumps under a voxel across or up are spread over a voxel or so, holding what they did.
        const across = frame.radius[i] ?? 0;
        const r = Math.max(across, 0.75 * coarse);
        const squash = r / Math.max(across / (frame.flat[i] ?? 1), 0.75 * voxel.y);
        // Its profile's volume: a round capsule's, stretched back upright, over the squash.
        const along = Math.hypot(b.x - a.x, (b.y - a.y) * squash, b.z - a.z);
        const spread = (Math.PI * r * r * (along * PROFILE_DISC + r * PROFILE_BALL)) / squash;
        const [sc, ab, so] = crossSections(frame, i, s.sections);
        head.set([a.x, a.y, a.z, r], k * 4);
        tail.set([b.x, b.y, b.z, squash], k * 4);
        matter.set([sc / spread, ab / spread, so / spread, frame.temperature[i] ?? 0], k * 4);
        // Each lump's billows are its own.
        const n = frame.index[i] ?? 0;
        seed.set([fract(n * 0.618_034) * 7, fract(n * 0.414_214) * 7, fract(n * 0.732_051) * 7], k * 3);
      });
      for (const c of Object.values(channels)) c.attribute.needsUpdate = true;
      this.splat.geometry.instanceCount = chosen.length;
      const su = this.splatUniforms;
      su.boxMin.value.copy(lo);
      su.boxSize.value.copy(size);
      su.halfVoxel.value = 0.5 * voxel.y;
      this.offscreen(() => {
        const r = this.renderer;
        r.setClearColor(0x000000, 0);
        for (let layer = 0; layer < GRID.y; layer++) {
          su.layerY.value = lo.y + ((layer + 0.5) / GRID.y) * size.y;
          r.setRenderTarget(this.grid, layer);
          r.clear(true, false, false);
          r.render(this.splatScene, this.splatCamera);
        }
      });
    }

    const u = this.marchUniforms;
    u.boxMin.value.copy(lo);
    u.boxSize.value.copy(size);
    const centre = s.c.copy(lo).addScaledVector(size, 0.5);
    this.ground.position.copy(centre);
    this.ground.scale.copy(size);
    const light = this.lightAt(centre, input);
    u.seen.value.copy(light.seen);
    u.sunlight.value.copy(light.sun).multiply(light.seen);
    u.skylight.value.copy(light.sky).multiply(light.seen);
    u.groundlight.value.copy(light.ground).multiply(light.seen);
    this.ground.visible = true;
    return true;
  }

  /**
   * The column as a chain of slices through its lumps' middles, in the order they were released,
   * each carrying what its lumps hold per metre of the chain.
   */
  private updateColumn(frame: CloudFrame, input: CloudInput): boolean {
    const s = this.scratch;
    const slices: number[] = [];
    for (let i = 0; i < frame.count; i++) if (frame.column[i] && (frame.radius[i] ?? 0) > 0) slices.push(i);
    // While the stack still feeds it, the column runs on to where its jet gives out now. Slices
    // released since the last sample would only be growing in there, so the newest grown one
    // stretches to meet the jet instead.
    const grown = slices.filter((i) => (frame.grown[i] ?? 1) >= 1);
    const jet = s.jet;
    const bridged = grown.length > 0 && !!this.track?.jetProfile(input.time, jet) && jet.column && jet.count > 0;
    const chain = bridged ? grown : slices;
    const n = chain.length;
    if (n === 0) return false;
    const middle = (i: number, out: THREE.Vector3) => {
      local(frame.head, i, out);
      return out.add(local(frame.tail, i, s.c)).multiplyScalar(0.5);
    };
    const length = (i: number) => Math.max(local(frame.head, i, s.a).distanceTo(local(frame.tail, i, s.b)), 1);
    // Points along the chain: each lump's middle, with its tail before the first and its head after
    // the last; and what each carries per metre, shared over the chain on either side of it.
    const points: THREE.Vector3[] = [local(frame.tail, chain[0] ?? 0, new THREE.Vector3())];
    for (const i of chain) points.push(middle(i, new THREE.Vector3()));
    points.push(local(frame.head, chain[n - 1] ?? 0, new THREE.Vector3()));
    const [east, north, up] = jet.end;
    if (bridged) points.push(new THREE.Vector3(east, up, -(north ?? 0)));
    const tip: [number, number, number, number] = [0, 0, 0, 0];
    const tipRadius = bridged ? jetEnd(jet, tip) : 0;
    let widest = tipRadius;
    for (const i of chain) widest = Math.max(widest, frame.radius[i] ?? 0);
    s.lo.setScalar(Infinity);
    s.hi.setScalar(-Infinity);
    for (const p of points) {
      s.lo.min(p);
      s.hi.max(p);
    }
    if (!this.inView(s.lo.subScalar(1.6 * widest), s.hi.addScalar(1.6 * widest), input.camera)) return false;
    const carried = chain.map((i, k) => {
      const own = length(i);
      const before = k > 0 ? (points[k + 1]?.distanceTo(points[k] ?? s.a) ?? own) : 0.5 * own;
      const after = k < n - 1 ? (points[k + 2]?.distanceTo(points[k + 1] ?? s.a) ?? own) : 0.5 * own;
      const spacing = Math.max(0.5 * (before + after), 0.25 * own, 1);
      const [sc, ab, so] = crossSections(frame, i, s.sections);
      return [sc / spacing, ab / spacing, so / spacing, frame.temperature[i] ?? 0] as const;
    });
    const end = (k: number) => Math.min(Math.max(k - 1, 0), n - 1);
    // Each point's width and what it carries: its slice's, or at the jet's end, the jet's.
    const isTip = (k: number) => bridged && k === points.length - 1;
    const radiusAt = (k: number) => (isTip(k) ? tipRadius : (frame.radius[chain[end(k)] ?? 0] ?? 1));
    const carriedAt = (k: number) => (isTip(k) ? tip : carried[end(k)]);
    const ordinals = this.track?.slices;
    // The billows' place along the chain, in slices; on along the stretch to the jet as though
    // the slices to come were already there.
    const stretch = bridged ? (points.at(-1)?.distanceTo(points.at(-2) ?? s.a) ?? 0) / length(chain[n - 1] ?? 0) : 0;
    const label = (k: number) => {
      const own = ordinals?.[frame.index[chain[end(k)] ?? 0] ?? 0] ?? 0;
      return bridged && k === points.length - 1 ? own + 0.5 + stretch : own;
    };
    const faint = (k: number) => {
      const c = carriedAt(k);
      const r = radiusAt(k);
      // Optical depth through the middle of a Gaussian tube: λ√(2π)/(πr).
      return !c || ((c[0] + c[1] + c[2]) * Math.sqrt(2 * Math.PI)) / (Math.PI * r) < FAINTEST;
    };
    const camera = this.marchUniforms.cameraLocal.value;
    const order: { k: number; distance: number }[] = [];
    for (let k = 0; k + 1 < points.length; k++) {
      if (faint(k) && faint(k + 1)) continue;
      const mid = s.c
        .copy(points[k] ?? s.a)
        .add(points[k + 1] ?? s.a)
        .multiplyScalar(0.5);
      order.push({ k, distance: mid.distanceTo(camera) });
    }
    if (order.length === 0) return false;
    // Farthest first, for "over" to stack them right.
    order.sort((x, y) => y.distance - x.distance);
    const c = this.columnChannels;
    const sphere = this.column.geometry.boundingSphere ?? new THREE.Sphere();
    sphere.makeEmpty();
    order.forEach(({ k }, slot) => {
      for (const [attribute, at] of [
        [c.a, k],
        [c.b, k + 1],
      ] as const) {
        const point = points[at];
        attribute.data.set([point?.x ?? 0, point?.y ?? 0, point?.z ?? 0, radiusAt(at)], slot * 4);
        if (point) sphere.expandByPoint(point);
      }
      c.carriedA.data.set(carriedAt(k) ?? [0, 0, 0, 0], slot * 4);
      c.carriedB.data.set(carriedAt(k + 1) ?? [0, 0, 0, 0], slot * 4);
      c.labels.data.set([label(k), label(k + 1)], slot * 2);
      const mid = s.b
        .copy(points[k] ?? s.a)
        .add(points[k + 1] ?? s.a)
        .multiplyScalar(0.5);
      const light = this.lightAt(mid, input);
      c.sun.data.set([light.sun.x, light.sun.y, light.sun.z], slot * 3);
      // Skylight from above and the ground's light from below, each over half the sphere, and the
      // lights close by, scattered as though evenly over the sphere.
      const ambient = light.sky
        .add(light.ground)
        .multiplyScalar(0.5)
        .addScaledVector(light.near, 1 / (4 * Math.PI));
      c.ambient.data.set([ambient.x, ambient.y, ambient.z], slot * 3);
      c.seen.data.set([light.seen.x, light.seen.y, light.seen.z], slot * 3);
    });
    for (const slot of Object.values(c)) slot.attribute.needsUpdate = true;
    this.column.geometry.instanceCount = order.length;
    this.column.visible = true;
    return true;
  }

  dispose(): void {
    this.noise.dispose();
    this.grid.dispose();
    this.splat.geometry.dispose();
    this.splat.material.dispose();
    this.ground.geometry.dispose();
    this.ground.material.dispose();
    this.column.geometry.dispose();
    this.column.material.dispose();
    this.quad.dispose();
    this.slab.dispose();
  }
}

function fract(x: number): number {
  return x - Math.floor(x);
}
