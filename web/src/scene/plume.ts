// Rocket exhaust drawn as the gas it is. The simulator's nozzle model (crates/sim/src/nozzle.rs)
// gives each engine's jet against the air it fires into: how far the boundary turns at the lip,
// how wide the jet settles, how long its shock cells and supersonic core run. This raymarches that
// jet as a participating medium: the exhaust's density and temperature through the expansion, the
// shock diamonds, the mixing and afterburning with the air, and what in it emits, absorbs and
// scatters light: soot, alumina, water vapour, flame radicals, and the ice that freezes out of it
// as it expands into near vacuum and catches the sunlight. Past the supersonic core, where the
// simulator follows the stack's exhaust as a turbulent jet in the air streaming past
// (crates/sim/src/cloud/jet.rs), its width, slowing, mixing, temperature and condensate are the
// simulated jet's, and so is its course as it trails off the axis along the vehicle's path.
import * as THREE from 'three';
import { JET_STRIDE, type JetProfile } from '../sim/cloud.ts';
import { FLATTENING } from '../sim/geo.ts';
import type { Exhaust, Propellant, SkyLayout } from '../sim/types.ts';
import type { Air } from './sky/air.ts';
import { type DepthUniforms, LAYER_GLOW } from './sky/pipeline.ts';

/** What one propellant's exhaust is made of, as far as light is concerned. */
interface Mixture {
  /** Mean molar mass of the gas, kg/mol. */
  molarMass: number;
  /** Condensed share of the exhaust's mass at the exit. */
  condensed: number;
  /** Soot's absorption at 550 nm per kg of exhaust, m²/kg; it goes as 1/λ across the visible. */
  soot: number;
  /** Alumina droplets' extinction per kg of exhaust, m²/kg, and their single-scattering albedo. */
  alumina: number;
  albedo: number;
  /** Extinction per kg of exhaust once its water has frozen out, m²/kg. */
  ice: number;
  /** CH and C₂ radicals' glow where the gas burns, cd/m² per metre per kg/m³ of exhaust. */
  radicals: number;
  /** Temperature of the afterburning sheath at sea level and at 20 km, K. */
  afterburning: [number, number];
}

/**
 * Soot's absorption at 550 nm per kg of soot, m²/kg: E(m) ≈ 0.26 and 1.8 g/cm³ (Dalzell &
 * Sarofim) make κ = 6πE(m)/(ρλ). It goes as 1/λ: these are the red, green and blue primaries'
 * dominant wavelengths against 550 nm.
 */
export const SOOT_ABSORPTION = 4_950;
export const SOOT_SPECTRUM = [0.9, 1.0, 1.18] as const;
/**
 * Soot's scattering per unit of its absorption, and its asymmetry: fresh soot's single-scattering
 * albedo is near 0.17 in the visible, scattering forward as aggregates do (Bond & Bergstrom 2006).
 */
export const SOOT_SCATTERING = 0.2;
export const SOOT_ASYMMETRY = 0.4;
/** Alumina droplets' single-scattering albedo in the visible. */
export const ALUMINA_ALBEDO = 0.97;

/** A GLSL vec3's arguments. */
export const glslVec = (v: readonly number[]) => v.map((x) => x.toFixed(4)).join(', ');

// Soot: its yield Y is 0.2% for kerosene engines and some thirty times less for methane. Alumina: 18%
// aluminium burns to 34% of the exhaust as droplets of about 3 µm (Sauter mean), Q_ext ≈ 2, with an
// albedo near 0.97 in the visible. Ice: a few per cent of the water freezes out, nucleating fast
// in the expansion into grains under 0.1 µm that scatter as λ⁻², some 600 m²/kg of ice at 550 nm.
// Afterburning temperatures are the sheath's in plume models fitted to flight data (Simmons,
// "Rocket Exhaust Plume Phenomenology", 2000).
const MIXTURES: Record<Propellant, Mixture> = {
  kerolox: {
    molarMass: 0.0225,
    condensed: 0,
    soot: SOOT_ABSORPTION * 0.002,
    alumina: 0,
    albedo: 0,
    ice: 9,
    radicals: 1.5e6,
    afterburning: [2_370, 2_000],
  },
  methalox: {
    molarMass: 0.0205,
    condensed: 0,
    soot: (SOOT_ABSORPTION * 0.002) / 33,
    alumina: 0,
    albedo: 0,
    ice: 13.5,
    radicals: 1.5e6,
    afterburning: [2_350, 1_810],
  },
  hydrolox: {
    molarMass: 0.0128,
    condensed: 0,
    soot: 0,
    alumina: 0,
    albedo: 0,
    ice: 27,
    radicals: 0,
    afterburning: [2_220, 1_760],
  },
  solid: {
    molarMass: 0.028,
    condensed: 0.34,
    soot: 0,
    alumina: 113,
    albedo: ALUMINA_ALBEDO,
    ice: 3,
    radicals: 0,
    afterburning: [2_340, 1_950],
  },
  // Nitrogen tetroxide and UDMH at O/F 2.6 (the simulator's ground cloud has the arithmetic): no
  // soot to speak of, a third of the exhaust water. Less is left to burn in the air than methane's
  // exhaust leaves, so its sheath is taken as somewhat cooler (an estimate).
  storable: {
    molarMass: 0.0249,
    condensed: 0,
    soot: 0,
    alumina: 0,
    albedo: 0,
    ice: 8,
    radicals: 1.5e6,
    afterburning: [2_300, 1_700],
  },
};

const GAS_CONSTANT = 8.314_462;
const SEA_LEVEL = 101_325;
/** ln of the pressure at 20 km over sea level's, where the afterburning temperatures are given. */
const LN_P20 = Math.log(5_475 / SEA_LEVEL);
/** Alumina leaves the nozzle about at its melting point, K, and cools radiatively over some 30 exit diameters. */
const PARTICLE_EXIT = 2_350;
const PARTICLE_COOLING = 60;
/** Water vapour's weak visible bands, m²/kg of exhaust at 3,000 K, rising as T⁸. */
const WATER_GLOW = 0.04;
/** Axis density of a Gaussian jet against the top hat it grew from. */
const GAUSSIAN_AXIS = 0.69;
/** Shear-layer growth: the jet's edge thickens by this much per unit length downstream. */
const SPREAD = 0.1;
/** Sides of the bounding cone. */
const SIDES = 24;
/** Largest plume drawn, exit radii, but for the simulated jet run out to the column. */
const LONGEST = 3_000;
/** Stations of the simulated jet the shader reads, evenly spaced in log x. */
const FAR = 16;
/** A Gaussian's half-density radius against the top hat (Morton's) of the same fluxes, √(ln2 / 2). */
const GAUSSIAN_HALF = Math.sqrt(Math.LN2 / 2);

/** US Standard Atmosphere 1976 temperature by geopotential height, km and K (to the mesopause; the thermosphere's heat is moot). */
const LAYERS: [number, number][] = [
  [0, 288.15],
  [11, 216.65],
  [20, 216.65],
  [32, 228.65],
  [47, 270.65],
  [51, 270.65],
  [71, 214.65],
  [84.852, 186.946],
];
/** The standard's Earth radius for geopotential height, km. */
const GEOPOTENTIAL_RADIUS = 6_356.766;

export function airTemperature(altitude: number): number {
  const z = altitude / 1_000;
  const h = (GEOPOTENTIAL_RADIUS * z) / (GEOPOTENTIAL_RADIUS + z);
  let [h0, t0] = [0, 288.15];
  for (const [h1, t1] of LAYERS) {
    if (h < h1) return t0 + ((t1 - t0) * Math.max(h - h0, 0)) / (h1 - h0);
    [h0, t0] = [h1, t1];
  }
  return t0;
}

const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.min(Math.max((x - a) / (b - a), 0), 1);
  return t * t * (3 - 2 * t);
};

/** The jet's state for one frame, in exit radii where it's a length. */
export interface Jet {
  /** Settled radius and the tangent of the boundary's initial turn. */
  radius: number;
  tan: number;
  cell: number;
  core: number;
  /** Exit and ambient pressures' mismatch (≥ 1), and where the first shocks cross the axis. */
  mismatch: number;
  first: number;
  /** Mach number once at ambient pressure. */
  mach: number;
  /** How much of a medium the air is to mix with: 0 in vacuum, 1 below about 50 km. */
  air: number;
}

/** The jet at this chamber and ambient pressure (Pa), read from the simulator's table. */
export function expandedJet(e: Exhaust, chamber: number, ambient: number): Jet {
  const g = e.gamma;
  const ratio = chamber / Math.max(ambient, 1e-30);
  const row = Math.min(Math.max(Math.log(ratio) / e.jetStep, 0), e.jet.length - 1);
  const i = Math.min(Math.floor(row), e.jet.length - 2);
  const f = row - i;
  const a = e.jet[i] ?? [0, 1, 1, 1];
  const b = e.jet[i + 1] ?? a;
  const at = (k: number) => (a[k] ?? 0) + ((b[k] ?? 0) - (a[k] ?? 0)) * f;
  const lip = at(0);
  const radius = at(1);
  // Strongly underexpanded, most of the mass stays well inside the limiting turn (Simons 1972:
  // density ∝ cos^(2/(γ−1))(π/2 · θ/θ_lim), half the axis's at this angle).
  const halfDensity = ((2 * lip) / Math.PI) * Math.acos(0.5 ** ((g - 1) / 2));
  const turn = lip > 0 ? lip + (halfDensity - lip) * smoothstep(Math.log(1.5), Math.log(8), Math.log(radius)) : lip;
  const exit = chamber * e.exitPressureRatio;
  const mach = Math.sqrt((2 / (g - 1)) * Math.max(ratio ** ((g - 1) / g) - 1, 0));
  const cell = Math.max(at(2), 0.05) * 2;
  return {
    radius,
    tan: Math.tan(Math.min(Math.max(turn, -1.2), 1.2)),
    cell,
    core: at(3) * 2,
    mismatch: ambient > 0 ? Math.max(exit / ambient, ambient / exit) : 1,
    first: cell / 2,
    mach,
    air: smoothstep(Math.log(0.1), Math.log(100), Math.log(Math.max(ambient, 1e-30))),
  };
}

/** Blackbody luminance by temperature from the air's table (`Air.blackbodyTable`), cd/m². */
export const BLACKBODY_GLSL = /* glsl */ `
uniform sampler2D blackbodyTable;
uniform vec3 blackbodyLayout;

vec3 blackbody(float kelvin) {
  if (kelvin < blackbodyLayout.x) return vec3(0.0);
  float n = blackbodyLayout.z;
  float x = clamp(log(kelvin / blackbodyLayout.x) / log(blackbodyLayout.y / blackbodyLayout.x), 0.0, 1.0) * (n - 1.0);
  int i = int(min(floor(x), n - 2.0));
  float t = x - float(i);
  return mix(texelFetch(blackbodyTable, ivec2(i, 0), 0).rgb, texelFetch(blackbodyTable, ivec2(i + 1, 0), 0).rgb, t);
}
`;

/** The Henyey–Greenstein phase function, per steradian. */
export const HENYEY_GREENSTEIN_GLSL = /* glsl */ `
float henyeyGreenstein(float cosTheta, float g) {
  float k = 1.0 + g * g - 2.0 * g * cosTheta;
  return (1.0 - g * g) / (4.0 * PI * k * sqrt(k));
}
`;

const VERTEX = /* glsl */ `
uniform float exitRadius;
uniform float boxLength;
uniform vec2 envelope;
varying vec3 vView;

void main() {
  // The unit cylinder from y = 0 down to −1 becomes the cone r = a + b·x, x downstream to the end.
  float t = -position.y;
  float r = (envelope.x + envelope.y * boxLength * t) * exitRadius * ${(1 / Math.cos(Math.PI / SIDES)).toFixed(6)};
  vec4 view = modelViewMatrix * vec4(position.x * r, -t * boxLength * exitRadius, position.z * r, 1.0);
  vView = view.xyz;
  gl_Position = projectionMatrix * view;
}`;

const FRAGMENT = /* glsl */ `
precision highp float;
uniform sampler2D sceneDepth;
uniform float logDepthFar;
uniform vec2 resolution;
uniform mat3 viewToPlume;
uniform vec3 cameraPlume;
uniform float exitRadius;
uniform float boxLength;
uniform vec2 envelope;
uniform vec4 jet;
uniform vec2 shock;
uniform vec4 gas;
uniform vec4 mixing;
uniform float exitDensity;
uniform vec4 matter;
uniform vec2 particles;
uniform float radicals;
uniform vec3 sunPlume;
uniform vec3 sunlight;
uniform vec3 skylight;
uniform vec3 seen;
uniform vec4 far;
uniform vec4 groundPlane;
uniform vec4 farShape[${FAR}];
uniform float farCondensate[${FAR}];
uniform vec2 farCentre[${FAR}];
varying vec3 vView;

#define PI 3.141592653589793
#define STEPS 64
#define FAR ${FAR}
const vec3 SOOT_SPECTRUM = vec3(${glslVec(SOOT_SPECTRUM)});
// Ice grains about as small as the wavelength scatter as λ⁻².
const vec3 ICE_SPECTRUM = vec3(0.81, 1.0, 1.40);
// CH at 431 nm and C₂'s Swan head at 516 nm, 2:1 in power, clipped into sRGB, unit luminance.
const vec3 RADICAL_COLOR = vec3(0.0, 1.0, 3.94);
const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);

${BLACKBODY_GLSL}

// Axis density of the profile exp(−ln2·sⁿ) that carries a top hat's mass through the exit disc.
float profileNorm(float n) { return 1.03 - 0.337 * pow(2.0 / n, 1.7); }

// Radius of the inviscid jet: from the lip it turns by the lip angle and settles at the ambient
// pressure's radius (in vacuum, a straight cone).
float inviscid(float x) {
  float settle = jet.x - 1.0;
  if (abs(settle) < 1e-3) return 1.0 + x * jet.y;
  return jet.x - settle * exp(-x * abs(jet.y) / abs(settle));
}

// The simulated jet x exit radii behind the exits (stations at far.x to far.y, evenly in log x): its
// top-hat radius in exit radii, its speed past the vehicle over the exit's, the exhaust's share and
// the temperature (K); its condensate's extinction per kilogram of exhaust (m²/kg); and its centre
// across, in exit radii, as it trails off the axis into the air streaming past.
vec4 farAt(float x, out float condensate, out vec2 centre) {
  float i = clamp(log(max(x, far.x) / far.x) / log(far.y / far.x), 0.0, 1.0) * float(FAR - 1);
  int k = int(min(floor(i), float(FAR - 2)));
  float f = i - float(k);
  condensate = mix(farCondensate[k], farCondensate[k + 1], f);
  centre = mix(farCentre[k], farCentre[k + 1], f);
  return mix(farShape[k], farShape[k + 1], f);
}

// How far the simulated jet has taken over from the nozzle's: once past its supersonic core.
float farWeight(float x) {
  return far.z > 0.0 ? smoothstep(jet.w, 3.0 * jet.w, x) : 0.0;
}

// Half-density radius and the profile's exponent: the nozzle's jet with its shear layers' spread
// and their thickening edge, and past its core the simulated jet's Gaussian of its top hat b.
vec2 widthAt(float x, float rInviscid, float b, float w) {
  float rb = rInviscid + ${SPREAD.toFixed(3)} * mixing.x * max(x - 0.7 * jet.w, 0.0);
  float edge = ${SPREAD.toFixed(3)} * mixing.x * x + 0.7 * max(rInviscid - 1.0, 0.0) + 1e-3;
  float n = clamp(2.9 * rb / edge, 2.0, 8.0);
  return mix(vec2(rb, n), vec2(max(rInviscid, ${GAUSSIAN_HALF.toFixed(6)} * b), 2.0), w);
}

// Where the ray crosses the bounding cone r = a + b·x for 0 ≤ x ≤ L; empty when x > y.
vec2 coneSpan(vec3 o, vec3 d) {
  float L = boxLength;
  float t0 = 0.0;
  float t1 = 1e30;
  if (abs(d.x) > 1e-9) {
    float ta = -o.x / d.x;
    float tb = (L - o.x) / d.x;
    t0 = max(t0, min(ta, tb));
    t1 = min(t1, max(ta, tb));
  } else if (o.x < 0.0 || o.x > L) {
    return vec2(1.0, 0.0);
  }
  float a = envelope.x;
  float b = envelope.y;
  float ro = a + b * o.x;
  float A = dot(d.yz, d.yz) - b * b * d.x * d.x;
  float B = 2.0 * (dot(o.yz, d.yz) - b * d.x * ro);
  float C = dot(o.yz, o.yz) - ro * ro;
  if (abs(A) < 1e-9) {
    if (abs(B) < 1e-12) return C > 0.0 ? vec2(1.0, 0.0) : vec2(t0, t1);
    float t = -C / B;
    if (B > 0.0) t1 = min(t1, t); else t0 = max(t0, t);
    return vec2(t0, t1);
  }
  float disc = B * B - 4.0 * A * C;
  if (disc < 0.0) return A > 0.0 ? vec2(1.0, 0.0) : vec2(t0, t1);
  float q = sqrt(disc);
  float r1 = (-B - sign(A) * q) / (2.0 * A);
  float r2 = (-B + sign(A) * q) / (2.0 * A);
  if (A > 0.0) return vec2(max(t0, r1), min(t1, r2));
  // Steeper than the cone: inside before r1 or after r2, and only one of those is the real
  // nappe (the other lies upstream of the nozzle).
  vec2 before = vec2(t0, min(t1, r1));
  vec2 after = vec2(max(t0, r2), t1);
  if (before.x < before.y && a + b * (o.x + d.x * 0.5 * (before.x + before.y)) > 0.0) return before;
  return after;
}

${HENYEY_GREENSTEIN_GLSL}

// The plume at p (exit radii, in its frame): its extinction (per metre) and the light it adds
// along a ray, per metre.
void sampleAt(vec3 p, float phase, float sootPhase, out vec3 extinction, out vec3 source) {
  float gamma = gas.x;
  float exitT = gas.y;
  float chamberT = gas.z;
  float ambientT = gas.w;
  float air = mixing.x;
  float afterburn = mixing.y;
  float afterburnT = mixing.z;
  float machDiskPressure = mixing.w;
  float g1 = (gamma + 1.0) / (gamma - 1.0);
  vec3 sunPerp = vec3(0.0, sunPlume.yz);
  float sunPerp2 = max(dot(sunPerp, sunPerp), 1e-4);
  float x = max(p.x, 0.0);
  float rInviscid = inviscid(x);
  float condensate = 0.0;
  vec2 centre = vec2(0.0);
  float w = farWeight(x);
  vec4 sim = vec4(0.0);
  if (far.z > 0.0) sim = farAt(x, condensate, centre);
  vec2 across = p.yz - centre;
  float r = length(across);
  // The edge thickens with the shear layer (in vacuum, with the expansion itself): a top hat at
  // the lip becomes a Gaussian downstream.
  vec2 width = widthAt(x, rInviscid, sim.x, w);
  float rb = width.x;
  float n = width.y;
  float s = r / rb;
  float shape = exp(-0.693147 * pow(s, n));
  // Past the core the jet slows as it takes in air, so the exhaust thins as 1/x, not 1/x²; the
  // simulated jet slows as the simulator found it to.
  float slowing = max(mix(min(1.0, jet.w / max(x, 1e-3)), sim.y, w), 1e-4);
  float axis = profileNorm(n) / (rb * rb) / slowing;
  float c = axis * shape;
  // The exhaust's share of the gas here. The simulated jet's top hat holds its mean share; the
  // Gaussian of the same fluxes has profileNorm·(b/rb)² of it (twice) on its axis.
  float peak = profileNorm(n) * sim.x * sim.x / (rb * rb);
  float farShare = min(sim.z * peak * shape, 1.0);
  float share = mix(mix(1.0, shape * slowing, air), farShare, w);
  // The jet gas's own temperature through the expansion (isentropic, from its density).
  float jetDensity = profileNorm(n) / (rInviscid * rInviscid);
  float jetT = exitT * pow(jetDensity, gamma - 1.0);

  // Shock diamonds: every cell length from the first crossing, each weaker than the last.
  if (shock.x > 1.05 && x < jet.w) {
    float u = (x - shock.y) / jet.z;
    float k = floor(u + 0.15);
    if (k >= 0.0) {
      float dx = (u - k) * jet.z;
      float along = dx < 0.0 ? exp(-pow(dx / (0.04 * jet.z), 2.0)) : exp(-dx / (0.25 * jet.z));
      float across = exp(-pow(r / (0.45 * rInviscid), 2.0));
      float w = along * across * (1.0 - x / jet.w);
      float P = 1.0 + (shock.x - 1.0) * exp2(-k);
      // Rankine–Hugoniot across the crossing shocks; once they're too strong to reflect
      // regularly, a Mach disc: a normal shock that brings the gas nearly to rest, and back to
      // nearly its chamber temperature.
      float disc = smoothstep(1.8, 3.0, P);
      float rise = P * (g1 + P) / (1.0 + g1 * P);
      float Pn = mix(P, machDiskPressure, disc);
      float squeeze = (1.0 + g1 * Pn) / (g1 + Pn);
      float shocked = min(mix(jetT * rise, 0.95 * chamberT, disc), 0.97 * chamberT);
      jetT = mix(jetT, max(shocked, jetT), w);
      c *= mix(1.0, squeeze, w);
    }
  }

  // Mixing conserves total enthalpy: the jet's kinetic energy turns back into heat as it slows.
  // The simulated jet is as much warmer than the air as it holds exhaust.
  float T = share * chamberT + (1.0 - share) * ambientT - (chamberT - jetT) * share * share;
  if (w > 0.0) T = mix(T, ambientT + (sim.w - ambientT) * farShare / max(sim.z, 1e-6), w);
  // Afterburning where the fuel-rich exhaust meets the air, fading downstream as it's spent.
  float burning = afterburn * 4.0 * share * (1.0 - share) / (1.0 + pow(x / (3.0 * jet.w), 2.0));
  T = max(T, ambientT + (afterburnT - ambientT) * burning);
  float particleT = max(ambientT + (${PARTICLE_EXIT.toFixed(1)} - ambientT) * exp(-x / ${PARTICLE_COOLING.toFixed(1)}), T);

  // Where the column takes over the jet ends there; elsewhere it fades out.
  float fade = far.w > 0.0 ? 1.0 : 1.0 - smoothstep(0.7 * boxLength, boxLength, x);
  float rho = exitDensity * c * fade;
  vec3 soot = matter.x * rho * SOOT_SPECTRUM;
  float alumina = matter.y * rho;
  float frozen = 1.0 - smoothstep(190.0, 240.0, T);
  // What freezes out in the expansion, and past the core what the simulation finds condensed in
  // the jet's mixtures with the air.
  vec3 ice = mix(matter.w * frozen * ICE_SPECTRUM, vec3(condensate), w) * rho;
  float water = ${WATER_GLOW.toFixed(3)} * rho * pow(T / 3000.0, 8.0);
  extinction = soot * ${(1 + SOOT_SCATTERING).toFixed(2)} + vec3(alumina + water) + ice;
  vec3 scattering = vec3(alumina * matter.z) + ice;

  // A thick cloud of droplets glows brighter than single scattering shows, as light emitted deep
  // inside scatters its way out: toward the diffusion limit 2√(1−ω)/(1+√(1−ω)).
  float column = (alumina + ice.g) * rb * exitRadius;
  float emissivity = mix(1.0 - matter.z, particles.x, 1.0 - exp(-column));
  vec3 emission = (soot + vec3(water)) * blackbody(T) + alumina * emissivity * blackbody(particleT);
  // The radicals glow where the gas is hot enough to be burning.
  emission += radicals * rho * smoothstep(1700.0, 3200.0, T) * RADICAL_COLOR;

  // Sunlight, shaded by the plume between here and the Sun, and skylight.
  vec3 pp = vec3(0.0, across);
  float edgeRadius = 1.5 * rb;
  float toward = dot(pp, sunPerp);
  // How much of the ray toward the Sun lies within the jet: to its edge from inside, across it
  // from outside on its shaded side, none from outside on its sunlit side.
  float disc = toward * toward - sunPerp2 * (dot(pp, pp) - edgeRadius * edgeRadius);
  float root = sqrt(max(disc, 0.0));
  float toEdge = disc > 0.0 ? (max(root - toward, 0.0) - max(-root - toward, 0.0)) / sunPerp2 : 0.0;
  vec3 tauSun = extinction * 0.5 * min(toEdge, 4.0 * rb) * exitRadius;
  vec3 sunPath = exp(-tauSun);
  // In thick smoke, light scattered many times diffuses in far deeper than the direct beam
  // reaches: a slab's two-stream transmission 1/(1 + ¾(1−g)τ) (Bohren 1987), g ≈ 0.6, spread
  // evenly over the sphere, as the ground cloud lights its own.
  float many = 1.0 - exp(-column);
  vec3 sunIn = phase * sunPath + many / (1.0 + 0.3 * tauSun) / PI;
  vec3 scattered = scattering * (sunlight * sunIn + skylight / (1.0 + 0.15 * column));
  scattered += soot * ${SOOT_SCATTERING.toFixed(2)} * (sunlight * sootPhase * sunPath + skylight);
  source = emission * seen + scattered;
}

void main() {
  vec3 viewDir = normalize(vView);
  vec3 d = normalize(viewToPlume * viewDir);
  vec3 o = cameraPlume;
  vec2 span = coneSpan(o, d);
  // None of it below the ground, which a jet that reaches it spreads along instead.
  float rise = dot(groundPlane.xyz, d);
  float above = dot(groundPlane.xyz, o) + groundPlane.w;
  if (abs(rise) > 1e-6) {
    float crossing = -above / rise;
    if (rise < 0.0) span.y = min(span.y, crossing);
    else span.x = max(span.x, crossing);
  } else if (above < 0.0) {
    discard;
  }
  // Behind whatever stands in front, from the scene's logarithmic depth.
  float depth = texture2D(sceneDepth, gl_FragCoord.xy / resolution).r;
  if (depth < 1.0) {
    float sceneDistance = (exp2(depth * logDepthFar) - 1.0) / max(-viewDir.z, 1e-6);
    span.y = min(span.y, sceneDistance / exitRadius);
  }
  if (span.x >= span.y) discard;

  float cosSun = dot(d, sunPlume);
  float phase = mix(henyeyGreenstein(cosSun, 0.75), henyeyGreenstein(cosSun, 0.6), particles.y);
  float sootPhase = henyeyGreenstein(cosSun, ${SOOT_ASYMMETRY.toFixed(2)});

  // Interleaved gradient noise staggers where each pixel samples, trading banding for grain.
  float jitter = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  vec3 transmittance = vec3(1.0);
  vec3 light = vec3(0.0);
  float t = span.x;
  float thick = 0.0;
  for (int i = 0; i < STEPS; i++) {
    if (t >= span.y) break;
    // Steps scale with the jet's width (everything in it does), and stride over the empty air
    // outside it.
    vec3 p = o + d * t;
    float x = max(p.x, 0.0);
    float condensate = 0.0;
    vec2 centre = vec2(0.0);
    float w = farWeight(x);
    vec4 sim = vec4(0.0);
    if (far.z > 0.0) sim = farAt(x, condensate, centre);
    float rb = widthAt(x, inviscid(x), sim.x, w).x;
    float len = clamp(max(0.3 * rb, 0.7 * (length(p.yz - centre) - 2.2 * rb)), 0.02, boxLength * 0.125);
    // Where the last sample found smoke, no more than an optical depth or so at a time, so the
    // march doesn't stride over a dense trail's sunlit skin.
    if (thick > 0.0) len = min(len, max(1.0 / thick, 0.02));
    len = min(len, span.y - t);
    vec3 extinction;
    vec3 source;
    sampleAt(o + d * (t + len * (i == 0 ? jitter : 0.5)), phase, sootPhase, extinction, source);
    float densest = max(extinction.r, max(extinction.g, extinction.b)) * exitRadius;
    if (densest * len > 2.0 && len > 0.04) {
      // It stepped deep into smoke: step just an optical depth in instead, where the light is.
      len = max(1.0 / densest, 0.02);
      sampleAt(o + d * (t + 0.5 * len), phase, sootPhase, extinction, source);
      densest = max(extinction.r, max(extinction.g, extinction.b)) * exitRadius;
    }
    thick = densest;

    float metres = len * exitRadius;
    vec3 through = exp(-extinction * metres);
    vec3 held = vec3(
      extinction.r > 1e-7 ? (1.0 - through.r) / extinction.r : metres,
      extinction.g > 1e-7 ? (1.0 - through.g) / extinction.g : metres,
      extinction.b > 1e-7 ? (1.0 - through.b) / extinction.b : metres
    );
    light += transmittance * source * held;
    transmittance *= through;
    t += len;
    if (dot(transmittance, LUMA) < 0.003) break;
  }
  float alpha = 1.0 - clamp(dot(transmittance, LUMA), 0.0, 1.0);
  light = min(light, vec3(${(3e4).toFixed(1)}));
  if (any(isnan(light))) light = vec3(0.0);
  gl_FragColor = vec4(light, alpha);
}`;

/** The simulated jet x exit radii behind the exits: its top-hat radius and how far off the axis its centre is, exit radii. */
interface FarJet {
  width(x: number): number;
  offset(x: number): number;
}

/**
 * The cone (r = a + b·x, exit radii) holding the plume out to 2.5 half-density radii about its
 * centre; `far` is the simulated jet, where there is one.
 */
function envelope(jet: Jet, length: number, out: THREE.Vector2, far: FarJet | null): THREE.Vector2 {
  const a = 2.5;
  let b = 0.02;
  const settle = jet.radius - 1;
  for (let i = 1; i <= 48; i++) {
    const x = length * (i / 48) ** 2;
    const inviscid =
      Math.abs(settle) < 1e-3
        ? 1 + x * jet.tan
        : jet.radius - settle * Math.exp((-x * Math.abs(jet.tan)) / Math.abs(settle));
    let half = inviscid + SPREAD * jet.air * Math.max(x - 0.7 * jet.core, 0);
    // Past the core, as the shader blends in the simulated jet; all along, about its centre.
    if (far) {
      const w = smoothstep(jet.core, 3 * jet.core, x);
      half += (Math.max(inviscid, GAUSSIAN_HALF * far.width(x)) - half) * w;
    }
    b = Math.max(b, (2.5 * half + (far?.offset(x) ?? 0) - a) / x);
  }
  return out.set(a, b);
}

/** What a plume reads of the air: its pressure, and the blackbody table it glows by. */
export type PlumeAir = Pick<Air, 'pressureAt' | 'blackbodyTable'> & {
  layout: Pick<SkyLayout, 'blackbodyRange' | 'blackbodySamples'>;
};

/** What drives one plume this frame. */
export interface PlumeInput {
  /** Nozzles firing into it (a cluster draws as one jet of their combined exit area). */
  nozzles: number;
  /** Chamber pressure as a share of rated. */
  level: number;
  altitude: number;
  /** The stack's exhaust as the simulator follows it, where it does. */
  jet: JetProfile | null;
  /** Turns the pad's east, up and south, which the simulator places the jet in, into Earth-fixed axes. */
  padFrame: THREE.Quaternion;
  /** Height of the ground under it over the ellipsoid, m. */
  ground: number;
  /** Exposure times the air's transmittance between the camera and the plume, per channel. */
  seen: THREE.Vector3;
  /** Sunlight and skylight at the plume, lux. */
  sunlight: THREE.Vector3;
  skylight: THREE.Vector3;
  /** Earth-fixed unit vector to the Sun. */
  sun: THREE.Vector3;
}

const geometry = new THREE.CylinderGeometry(1, 1, 1, SIDES, 1, false).translate(0, -0.5, 0);
const DARK = new THREE.Vector3();

/** One engine's (or one cluster's) exhaust, hung from the nozzle exit at its parent's origin, flowing down −y. */
export class Plume {
  readonly mesh: THREE.Mesh;
  private readonly material: THREE.ShaderMaterial;
  private readonly exhaust: Exhaust;
  private readonly mixture: Mixture;
  private readonly uniforms;
  /** The camera it's drawn for this frame, and what it's seen by there, kept while it's measured. */
  private viewer: THREE.Camera | null = null;
  private readonly viewed = { seen: new THREE.Vector3(), sunlight: new THREE.Vector3(), skylight: new THREE.Vector3() };
  /** How far downstream it glows, m, and how wide its cone is by then. */
  glowLength = 0;
  glowRadius = 0;
  private readonly scratch = {
    rotation: new THREE.Matrix4(),
    plume: new THREE.Matrix4(),
    camera: new THREE.Vector3(),
    quaternion: new THREE.Quaternion(),
    centre: new THREE.Vector3(),
    position: new THREE.Vector3(),
    scale: new THREE.Vector3(),
    up: new THREE.Vector3(),
    cone: new THREE.Vector2(),
  };

  constructor(exhaust: Exhaust, propellant: Propellant, depth: DepthUniforms) {
    this.exhaust = exhaust;
    this.mixture = MIXTURES[propellant];
    const m = this.mixture;
    const omega = m.albedo;
    const diffusion = omega > 0 ? (2 * Math.sqrt(1 - omega)) / (1 + Math.sqrt(1 - omega)) : 1;
    this.uniforms = {
      ...depth,
      blackbodyTable: { value: null as THREE.Texture | null },
      blackbodyLayout: { value: new THREE.Vector3() },
      viewToPlume: { value: new THREE.Matrix3() },
      cameraPlume: { value: new THREE.Vector3() },
      exitRadius: { value: 1 },
      boxLength: { value: 10 },
      envelope: { value: new THREE.Vector2(1.5, 0.5) },
      jet: { value: new THREE.Vector4() },
      shock: { value: new THREE.Vector2() },
      gas: { value: new THREE.Vector4() },
      mixing: { value: new THREE.Vector4() },
      exitDensity: { value: 0 },
      matter: { value: new THREE.Vector4(m.soot, m.alumina, m.albedo, m.ice) },
      particles: { value: new THREE.Vector2(diffusion, m.alumina > 0 ? 1 : 0) },
      radicals: { value: m.radicals },
      sunPlume: { value: new THREE.Vector3(0, 1, 0) },
      sunlight: { value: new THREE.Vector3() },
      skylight: { value: new THREE.Vector3() },
      seen: { value: new THREE.Vector3() },
      far: { value: new THREE.Vector4() },
      /** The ground as a plane in the plume's frame: its up, and how high over it the exits are, exit radii. */
      groundPlane: { value: new THREE.Vector4(0, 0, 0, 1) },
      farShape: { value: Array.from({ length: FAR }, () => new THREE.Vector4()) },
      farCondensate: { value: Array.from({ length: FAR }, () => 0) },
      farCentre: { value: Array.from({ length: FAR }, () => new THREE.Vector2()) },
    };
    this.material = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      uniforms: this.uniforms,
      transparent: true,
      depthTest: false,
      depthWrite: false,
      side: THREE.BackSide,
      blending: THREE.CustomBlending,
      blendEquation: THREE.AddEquation,
      blendSrc: THREE.OneFactor,
      blendDst: THREE.OneMinusSrcAlphaFactor,
    });
    this.mesh = new THREE.Mesh(geometry, this.material);
    this.mesh.layers.set(LAYER_GLOW);
    this.mesh.frustumCulled = false;
    this.mesh.visible = false;
  }

  /**
   * Sets the plume for this frame; false (and hidden) when nothing fires. `camera` is the
   * camera's world matrix after this frame's update.
   */
  update(input: PlumeInput, air: PlumeAir, camera: THREE.Camera): boolean {
    const { nozzles, level } = input;
    const e = this.exhaust;
    const m = this.mixture;
    const visible = nozzles > 0 && level > 0;
    this.mesh.visible = visible;
    if (!visible) return false;
    const u = this.uniforms;
    this.viewer = camera;
    const g = e.gamma;
    const exitRadius = (e.exitDiameter / 2) * Math.sqrt(nozzles);
    const chamber = e.chamberPressure * level;
    const ambient = air.pressureAt(input.altitude);
    const jet = expandedJet(e, chamber, ambient);
    const ambientT = airTemperature(input.altitude);
    const exitT = e.exitTemperature;
    const exitPressure = chamber * e.exitPressureRatio;
    // The gas's density at the exit, with the droplets it carries.
    const exitDensity = (exitPressure * m.molarMass) / (GAS_CONSTANT * exitT) / (1 - m.condensed);
    const lnP = Math.log(Math.max(ambient, 1e-30) / SEA_LEVEL);
    const afterburn = smoothstep(Math.log(0.003), Math.log(0.12), lnP);
    const [abSea, ab20] = m.afterburning;
    const afterburnT = abSea + (ab20 - abSea) * Math.min(Math.max(lnP / LN_P20, 0), 1.5);
    const jetT = e.chamberTemperature * Math.min(ambient / chamber, 1) ** ((g - 1) / g);
    const machDisk = 1 + ((2 * g) / (g + 1)) * (Math.max(jet.mach, 1) ** 2 - 1);

    // The plume's frame: x downstream (the nozzle's −y), y and z across, in exit radii.
    const s = this.scratch;
    const parent = this.mesh.parent;
    if (!parent) return (this.mesh.visible = false);
    parent.updateWorldMatrix(true, false);
    parent.matrixWorld.decompose(s.position, s.quaternion, s.scale);
    s.plume.makeRotationFromQuaternion(s.quaternion);
    // Rows: the plume's axes in world terms (x = −y_local, y = x_local, z = z_local).
    const k = (i: number) => s.plume.elements[i] ?? 0;
    const toPlume = s.rotation.set(-k(4), -k(5), -k(6), 0, k(0), k(1), k(2), 0, k(8), k(9), k(10), 0, 0, 0, 0, 1);

    // Low down, the jet's smoke runs on until it gives out and the column begins, where it ends,
    // or into the ground; elsewhere the fade at its end straddles where it gives out.
    const far = this.far(input.jet, exitRadius, input.padFrame, toPlume);
    const reach = far ? (input.jet?.reach ?? 0) / exitRadius : 0;
    const extent = this.extent(jet, exitRadius, exitDensity, jetT, afterburn, input.sunlight);
    const length = far && input.jet?.column ? reach : Math.max(extent, Math.min(reach / 0.85, LONGEST));
    u.exitRadius.value = exitRadius;
    u.boxLength.value = length;
    envelope(jet, length, u.envelope.value, far);
    // The ground under it: the ellipsoid's normal there, as high below the exits as they're up.
    const p = s.position;
    const up = s.up.set(p.x, p.y, p.z / (1 - FLATTENING) ** 2).normalize();
    const height = Math.max(input.altitude - input.ground, 0) / exitRadius;
    const upPlume = up.applyMatrix4(toPlume);
    u.groundPlane.value.set(upPlume.x, upPlume.y, upPlume.z, height);
    // What glows of it, unlit: its hot core and afterburning sheath, and alumina until it cools,
    // as far as the ground; and how wide its own jet (not the simulated one it runs into) is there.
    let glow = Math.min(this.extent(jet, exitRadius, exitDensity, jetT, afterburn, DARK), length);
    if (upPlume.x < 0) glow = Math.min(glow, height / -upPlume.x);
    const cone = envelope(jet, glow, s.cone, null);
    this.glowLength = glow * exitRadius;
    this.glowRadius = (cone.x + cone.y * glow) * exitRadius;
    u.jet.value.set(jet.radius, jet.tan, jet.cell, jet.core);
    u.shock.value.set(ambient > 1 ? jet.mismatch : 1, jet.first);
    u.gas.value.set(g, exitT, e.chamberTemperature, ambientT);
    u.mixing.value.set(jet.air, afterburn, afterburnT, machDisk);
    u.exitDensity.value = exitDensity;
    u.blackbodyTable.value = air.blackbodyTable;
    u.blackbodyLayout.value.set(
      air.layout.blackbodyRange[0],
      air.layout.blackbodyRange[1],
      air.layout.blackbodySamples,
    );
    u.seen.value.copy(input.seen);
    u.sunlight.value.copy(input.sunlight).multiply(input.seen);
    u.skylight.value
      .copy(input.skylight)
      .multiply(input.seen)
      .multiplyScalar(1 / Math.PI);

    u.sunPlume.value.copy(input.sun).applyMatrix4(toPlume).normalize();
    this.aim(camera);
    return true;
  }

  /** Points the march from `camera` (its world matrix current), in the frame `update` last set. */
  private aim(camera: THREE.Camera): void {
    const s = this.scratch;
    const u = this.uniforms;
    const relative = s.camera.setFromMatrixPosition(camera.matrixWorld).sub(s.position);
    u.cameraPlume.value.copy(relative).applyMatrix4(s.rotation).divideScalar(u.exitRadius.value);
    // View space to world is the camera's rotation; then into the plume's axes.
    u.viewToPlume.value.setFromMatrix4(s.plume.multiplyMatrices(s.rotation, camera.matrixWorld));
  }

  /**
   * Readies it to be drawn from `camera` for the light it gives off alone, its radiance scaled by
   * `scale` and nothing in front of it; until `endMeasure`.
   */
  beginMeasure(camera: THREE.Camera, scale: number): void {
    const u = this.uniforms;
    const v = this.viewed;
    v.seen.copy(u.seen.value);
    v.sunlight.copy(u.sunlight.value);
    v.skylight.copy(u.skylight.value);
    u.seen.value.setScalar(scale);
    u.sunlight.value.set(0, 0, 0);
    u.skylight.value.set(0, 0, 0);
    this.aim(camera);
  }

  /** Back to being drawn for the frame's camera. */
  endMeasure(): void {
    const u = this.uniforms;
    const v = this.viewed;
    u.seen.value.copy(v.seen);
    u.sunlight.value.copy(v.sunlight);
    u.skylight.value.copy(v.skylight);
    if (this.viewer) this.aim(this.viewer);
  }

  /**
   * Loads the simulated jet into the shader in this plume's exit radii, its speed against its
   * speed at the exits, on the stations the shader reads, and where it runs in this plume's frame;
   * null (and none loaded) where there's no jet to load. Every plume of the stack spreads its own
   * exhaust over the stack's one jet, which all of theirs have merged into by then.
   */
  private far(
    profile: JetProfile | null,
    exitRadius: number,
    padFrame: THREE.Quaternion,
    toPlume: THREE.Matrix4,
  ): FarJet | null {
    const u = this.uniforms;
    u.far.value.set(1, 2, 0, 0);
    const n = profile?.count ?? 0;
    if (!profile || n < 2) return null;
    const field = (i: number, k: number) => profile.stations[i * JET_STRIDE + k] ?? 0;
    const first = field(0, 0);
    const last = field(n - 1, 0);
    if (!(first > 0 && last > 1.001 * first)) return null;
    const exitSpeed = Math.max(field(0, 2), 1);
    const span = Math.log(last / first);
    const centre = this.scratch.centre;
    // The record's stations are spaced evenly in log distance along the jet; the shader's, in log
    // distance behind the exits down their axis.
    let i = 0;
    for (let j = 0; j < FAR; j++) {
      const x = first * Math.exp((span * j) / (FAR - 1));
      while (i < n - 2 && field(i + 1, 0) < x) i++;
      const [lo, hi] = [field(i, 0), field(i + 1, 0)];
      const f = hi > lo ? Math.min(Math.max(Math.log(x / lo) / Math.log(hi / lo), 0), 1) : 0;
      const at = (k: number) => field(i, k) + (field(i + 1, k) - field(i, k)) * f;
      u.farShape.value[j]?.set(at(1) / exitRadius, at(2) / exitSpeed, at(3), at(4));
      u.farCondensate.value[j] = at(5);
      // Where it is from the pad's east, north and up, turned into the plume's frame.
      centre.set(at(6), at(8), -at(7)).applyQuaternion(padFrame).applyMatrix4(toPlume).divideScalar(exitRadius);
      u.farCentre.value[j]?.set(centre.y, centre.z);
    }
    const x0 = first / exitRadius;
    u.far.value.set(x0, last / exitRadius, 1, profile.column ? 1 : 0);
    const lookup = (x: number, value: (j: number) => number) => {
      const j = Math.min(Math.max(Math.log(Math.max(x, x0) / x0) / span, 0), 1) * (FAR - 1);
      const k = Math.min(Math.floor(j), FAR - 2);
      return value(k) + (value(k + 1) - value(k)) * (j - k);
    };
    return {
      width: (x) => lookup(x, (j) => u.farShape.value[j]?.x ?? 0),
      offset: (x) => lookup(x, (j) => u.farCentre.value[j]?.length() ?? 0),
    };
  }

  /**
   * How far downstream there's anything to see, exit radii: the hot core and afterburning sheath
   * in air, the gas until expansion cools it past glowing, alumina until it cools, and in sunlight
   * the frozen exhaust until it's too thin to scatter.
   */
  private extent(
    jet: Jet,
    exitRadius: number,
    exitDensity: number,
    jetT: number,
    afterburn: number,
    sun: THREE.Vector3,
  ) {
    const e = this.exhaust;
    const m = this.mixture;
    const g = e.gamma;
    const spread = Math.max(jet.tan, 0.02);
    // The radius at which the expanding gas falls under 900 K (T ∝ ρ^(γ−1) on the axis).
    const radiusAt = (kelvin: number) =>
      Math.sqrt(GAUSSIAN_AXIS / Math.min(kelvin / e.exitTemperature, 1) ** (1 / (g - 1)));
    const cooled = radiusAt(900);
    let x = Math.min((Math.min(cooled, jet.radius) - 1) / spread, 50) + 4;
    if (jetT > 1_000 || afterburn > 0) x = Math.max(x, jet.core * (1 + 2 * afterburn));
    if (jet.mismatch > 1.8 && jet.first + jet.cell < jet.core) x = Math.max(x, jet.first + jet.cell);
    if (m.alumina > 0) x = Math.max(x, 150);
    if (sun.x + sun.y + sun.z > 0) {
      // Frozen once expanded to about 200 K; past that the optical depth across the plume falls as
      // 1/radius, to 0.002 at the widest worth drawing.
      const frozen = radiusAt(200);
      const widest = (2 * m.ice * exitDensity * exitRadius) / 0.002;
      if (jet.radius > frozen && widest > frozen) x = Math.max(x, (Math.min(widest, jet.radius) - 1) / spread);
    }
    return Math.min(Math.max(x, 6), LONGEST);
  }

  dispose(): void {
    this.material.dispose();
  }
}
