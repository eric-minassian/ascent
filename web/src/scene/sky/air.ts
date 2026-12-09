// The flight's air as the renderer sees it: textures of the tables the simulator computed
// (crates/sim/src/optics.rs), the GLSL that reads them, and the same reads on the CPU for the
// sunlight on the vehicles. Radiance is in cd/m² and illuminance in lux throughout, as linear sRGB.
//
// The planet is a sphere of the equatorial radius in a frame stretched along the polar axis by
// 1/(1 − f); that turns the WGS84 ellipsoid into the sphere and keeps which side of the horizon
// every direction falls on.
import * as THREE from 'three';
import { FLATTENING, R_EQ } from '../../sim/geo.ts';
import type { SkyData, SkyLayout } from '../../sim/types.ts';

export const POLAR_STRETCH = 1 / (1 - FLATTENING);
/** Standard sea-level pressure, Pa: the pressure tables are relative to it. */
const SEA_LEVEL_PRESSURE = 101_325;

/** Into the stretched frame, in place. */
export function stretch(v: THREE.Vector3): THREE.Vector3 {
  v.z *= POLAR_STRETCH;
  return v;
}

const f = (x: number) => x.toFixed(6);

export const AIR_GLSL = /* glsl */ `
uniform sampler2D transmittanceTable;
uniform sampler2D multipleScatteringTable;
uniform sampler2D irradianceTable;
uniform sampler2D densityTable;
uniform vec3 rayleighScattering;
uniform vec3 mieScattering;
uniform float mieG;
uniform vec3 sunDirection;
uniform vec3 sunIlluminance;
uniform float sunAngularRadius;

#ifndef PI
#define PI 3.141592653589793
#endif

vec3 stretched(vec3 v) { return vec3(v.xy, v.z * POLAR_STRETCH); }

float texelCoord(float x, float size) { return 0.5 / size + x * (1.0 - 1.0 / size); }

// Bilinear by hand: float textures aren't filterable on every device.
vec3 sampleTable(sampler2D table, vec2 uv, vec2 size) {
  vec2 p = clamp(uv * size - 0.5, vec2(0.0), size - 1.0);
  ivec2 i = ivec2(min(floor(p), size - 2.0));
  vec2 t = p - vec2(i);
  vec3 a = texelFetch(table, i, 0).rgb;
  vec3 b = texelFetch(table, i + ivec2(1, 0), 0).rgb;
  vec3 c = texelFetch(table, i + ivec2(0, 1), 0).rgb;
  vec3 d = texelFetch(table, i + ivec2(1, 1), 0).rgb;
  return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
}

float distanceToTop(float r, float mu) {
  return max(0.0, -r * mu + sqrt(max(r * r * (mu * mu - 1.0) + RT * RT, 0.0)));
}

bool hitsGround(float r, float mu) {
  return mu < 0.0 && r * r * (mu * mu - 1.0) + RB * RB >= 0.0;
}

float distanceToGround(float r, float mu) {
  return max(0.0, -r * mu - sqrt(max(r * r * (mu * mu - 1.0) + RB * RB, 0.0)));
}

vec3 transmittanceToTop(float r, float mu) {
  float H = sqrt(RT * RT - RB * RB);
  float rho = sqrt(max((r - RB) * (r + RB), 0.0));
  float d = distanceToTop(r, mu);
  float dMin = RT - r;
  float dMax = rho + H;
  vec2 uv = vec2(texelCoord((d - dMin) / (dMax - dMin), TRANSMITTANCE_W), texelCoord(rho / H, TRANSMITTANCE_H));
  return sampleTable(transmittanceTable, uv, vec2(TRANSMITTANCE_W, TRANSMITTANCE_H));
}

// Sunlight reaching a point, per unit illuminance above the air: zero in the Earth's shadow,
// fading across the penumbra as the Sun's disc sets.
vec3 sunTransmittance(float r, float muS) {
  float sinH = RB / r;
  float cosH = -sqrt(max(1.0 - sinH * sinH, 0.0));
  float edge = sinH * sunAngularRadius;
  return transmittanceToTop(r, muS) * smoothstep(-edge, edge, muS - cosH);
}

// Transmittance from (r, mu) to the point d along the ray, from the ratio of the table's values.
vec3 transmittanceAlong(float r, float mu, float d, bool ground) {
  float rD = clamp(sqrt(d * d + 2.0 * r * mu * d + r * r), RB, RT);
  float muD = clamp((r * mu + d) / rD, -1.0, 1.0);
  vec3 t = ground
    ? transmittanceToTop(rD, -muD) / max(transmittanceToTop(r, -mu), vec3(1e-20))
    : transmittanceToTop(r, mu) / max(transmittanceToTop(rD, muD), vec3(1e-20));
  return min(t, vec3(1.0));
}

vec3 multipleScattering(float r, float muS) {
  vec2 uv = vec2(texelCoord(muS * 0.5 + 0.5, MULTIPLE_N), texelCoord(clamp((r - RB) / ATMOSPHERE_TOP, 0.0, 1.0), MULTIPLE_N));
  return sampleTable(multipleScatteringTable, uv, vec2(MULTIPLE_N));
}

// Skylight on a horizontal surface, per unit Sun illuminance.
vec3 skyIrradiance(float r, float muS) {
  vec2 uv = vec2(texelCoord(muS * 0.5 + 0.5, IRRADIANCE_W), texelCoord(clamp((r - RB) / ATMOSPHERE_TOP, 0.0, 1.0), IRRADIANCE_H));
  return sampleTable(irradianceTable, uv, vec2(IRRADIANCE_W, IRRADIANCE_H));
}

float airDensity(float h) {
  float x = clamp(h / ATMOSPHERE_TOP, 0.0, 1.0) * (DENSITY_N - 1.0);
  float i = min(floor(x), DENSITY_N - 2.0);
  float a = texelFetch(densityTable, ivec2(int(i), 0), 0).r;
  float b = texelFetch(densityTable, ivec2(int(i) + 1, 0), 0).r;
  return exp(mix(a, b, x - i));
}

float rayleighPhase(float nu) {
  return 3.0 / (16.0 * PI) * (1.0 + nu * nu);
}

float miePhase(float nu) {
  float g2 = mieG * mieG;
  return 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2) * (1.0 + nu * nu) / pow(1.0 + g2 - 2.0 * mieG * nu, 1.5);
}

// Light the air scatters toward the viewer along a ray from radius r with view cosine mu over
// distance d, per unit Sun illuminance; the Sun at cosine muS from the zenith and nu from the view.
// Steps grow with the square of the distance from a viewer inside the air, where the air thins
// along the ray; from outside they're even.
vec3 inscattered(float r, float mu, float muS, float nu, float d, bool ground, bool inside, int steps) {
  vec3 light = vec3(0.0);
  float pr = rayleighPhase(nu);
  float pm = miePhase(nu);
  float n = float(steps);
  for (int i = 0; i < 48; i++) {
    if (i >= steps) break;
    float u0 = float(i) / n;
    float u1 = float(i + 1) / n;
    float a = inside ? d * u0 * u0 : d * u0;
    float b = inside ? d * u1 * u1 : d * u1;
    float t = 0.5 * (a + b);
    float rT = sqrt(t * t + 2.0 * r * mu * t + r * r);
    float muST = clamp((r * muS + t * nu) / rT, -1.0, 1.0);
    float h = rT - RB;
    vec3 sun = sunTransmittance(rT, muST);
    vec3 ms = multipleScattering(rT, muST);
    vec3 scatter = rayleighScattering * airDensity(h) * (sun * pr + ms)
      + mieScattering * exp(-max(h, 0.0) / AEROSOL_SCALE_HEIGHT) * (sun * pm + ms);
    light += transmittanceAlong(r, mu, t, ground) * scatter * (b - a);
  }
  return light;
}
`;

function floatTexture(data: Float32Array, width: number, height: number, format: THREE.PixelFormat) {
  const texture = new THREE.DataTexture(data, width, height, format, THREE.FloatType);
  texture.minFilter = THREE.NearestFilter;
  texture.magFilter = THREE.NearestFilter;
  texture.needsUpdate = true;
  return texture;
}

type AirUniforms = {
  transmittanceTable: THREE.IUniform<THREE.DataTexture>;
  multipleScatteringTable: THREE.IUniform<THREE.DataTexture>;
  irradianceTable: THREE.IUniform<THREE.DataTexture>;
  densityTable: THREE.IUniform<THREE.DataTexture>;
  rayleighScattering: THREE.IUniform<THREE.Vector3>;
  mieScattering: THREE.IUniform<THREE.Vector3>;
  mieG: THREE.IUniform<number>;
  /** Stretched-frame unit vector. */
  sunDirection: THREE.IUniform<THREE.Vector3>;
  /** Above the air, lux. */
  sunIlluminance: THREE.IUniform<THREE.Vector3>;
  sunAngularRadius: THREE.IUniform<number>;
};

/** The air's textures and the uniforms and defines that go with `AIR_GLSL`. */
export class Air {
  readonly layout: SkyLayout;
  private readonly data: SkyData;
  readonly textures: THREE.DataTexture[];
  /** Blackbody luminance by temperature, log-even over `blackbodyRange`, for hot gas and soot. */
  readonly blackbodyTable: THREE.DataTexture;
  readonly uniforms: AirUniforms;
  readonly defines: Record<string, string>;
  private readonly scratch = {
    a: new THREE.Vector3(),
    b: new THREE.Vector3(),
    dir: new THREE.Vector3(),
    t: new THREE.Vector3(),
  };

  constructor(sky: SkyData) {
    this.data = sky;
    const l = sky.layout;
    this.layout = l;
    const [tw, th] = l.transmittance;
    const [iw, ih] = l.irradiance;
    const n = l.multipleScattering;
    const transmittance = floatTexture(sky.transmittance, tw, th, THREE.RGBAFormat);
    const multiple = floatTexture(sky.multipleScattering, n, n, THREE.RGBAFormat);
    const irradiance = floatTexture(sky.irradiance, iw, ih, THREE.RGBAFormat);
    const density = floatTexture(Float32Array.from(sky.density), l.densitySamples, 1, THREE.RedFormat);
    this.blackbodyTable = floatTexture(sky.blackbody, l.blackbodySamples, 1, THREE.RGBAFormat);
    this.textures = [transmittance, multiple, irradiance, density, this.blackbodyTable];
    const c = sky.coefficients;
    this.uniforms = {
      transmittanceTable: { value: transmittance },
      multipleScatteringTable: { value: multiple },
      irradianceTable: { value: irradiance },
      densityTable: { value: density },
      rayleighScattering: { value: new THREE.Vector3(c[0], c[1], c[2]) },
      mieScattering: { value: new THREE.Vector3(c[3], c[4], c[5]) },
      mieG: { value: l.aerosolAsymmetry },
      sunDirection: { value: new THREE.Vector3(1, 0, 0) },
      sunIlluminance: { value: new THREE.Vector3(...l.sunAt1Au) },
      sunAngularRadius: { value: l.sunRadius },
    };
    this.defines = {
      RB: f(R_EQ),
      ATMOSPHERE_TOP: f(l.top),
      RT: f(R_EQ + l.top),
      POLAR_STRETCH: f(POLAR_STRETCH),
      TRANSMITTANCE_W: f(tw),
      TRANSMITTANCE_H: f(th),
      MULTIPLE_N: f(n),
      IRRADIANCE_W: f(iw),
      IRRADIANCE_H: f(ih),
      DENSITY_N: f(l.densitySamples),
      AEROSOL_SCALE_HEIGHT: f(l.aerosolScaleHeight),
    };
  }

  /** Points the Sun along an Earth-fixed unit vector, at `au` from the Earth. */
  setSun(direction: THREE.Vector3, au: number): void {
    stretch(this.uniforms.sunDirection.value.copy(direction)).normalize();
    const e = this.layout.sunAt1Au;
    this.uniforms.sunIlluminance.value.set(e[0], e[1], e[2]).divideScalar(au * au);
  }

  get sunDirection(): THREE.Vector3 {
    return this.uniforms.sunDirection.value;
  }

  get sunIlluminance(): THREE.Vector3 {
    return this.uniforms.sunIlluminance.value;
  }

  private sample(table: Float32Array, w: number, h: number, u: number, v: number, out: THREE.Vector3) {
    const x = Math.min(Math.max(u * w - 0.5, 0), w - 1);
    const y = Math.min(Math.max(v * h - 0.5, 0), h - 1);
    const i = Math.min(Math.floor(x), w - 2);
    const j = Math.min(Math.floor(y), h - 2);
    const fx = x - i;
    const fy = y - j;
    const at = (a: number, b: number, c: number) => table[(b * w + a) * 4 + c] ?? 0;
    const channel = (c: number) =>
      (at(i, j, c) * (1 - fx) + at(i + 1, j, c) * fx) * (1 - fy) +
      (at(i, j + 1, c) * (1 - fx) + at(i + 1, j + 1, c) * fx) * fy;
    return out.set(channel(0), channel(1), channel(2));
  }

  /** Transmittance from radius r (clamped into the air) at view cosine mu to the top of the air. */
  private transmittanceToTop(r: number, mu: number, out: THREE.Vector3): THREE.Vector3 {
    const rb = R_EQ;
    const rt = R_EQ + this.layout.top;
    const rr = Math.min(Math.max(r, rb), rt);
    const [w, h] = this.layout.transmittance;
    const top = Math.sqrt(rt * rt - rb * rb);
    const rho = Math.sqrt(Math.max((rr - rb) * (rr + rb), 0));
    const d = Math.max(0, -rr * mu + Math.sqrt(Math.max(rr * rr * (mu * mu - 1) + rt * rt, 0)));
    const dMin = rt - rr;
    const dMax = rho + top;
    const tex = (x: number, size: number) => 0.5 / size + x * (1 - 1 / size);
    return this.sample(this.data.transmittance, w, h, tex((d - dMin) / (dMax - dMin), w), tex(rho / top, h), out);
  }

  /**
   * Sunlight reaching a point at Earth-fixed `position`, lux: the Sun's illuminance through the
   * air on the way, fading across the penumbra and gone in the Earth's shadow.
   */
  sunlightAt(position: THREE.Vector3, out: THREE.Vector3): THREE.Vector3 {
    return this.transmittedAt(position, this.sunDirection, out).multiply(this.sunIlluminance);
  }

  /**
   * The fraction of light from a body along `direction` (stretched-frame unit vector) that reaches
   * Earth-fixed `position` through the air, with the penumbra of a disc the Sun's size setting.
   */
  transmittedAt(position: THREE.Vector3, direction: THREE.Vector3, out: THREE.Vector3): THREE.Vector3 {
    const p = stretch(out.copy(position));
    const r = Math.max(p.length(), R_EQ);
    const mu = p.dot(direction) / p.length();
    const rt = R_EQ + this.layout.top;
    const sinH = R_EQ / r;
    const cosH = -Math.sqrt(Math.max(1 - sinH * sinH, 0));
    const edge = sinH * this.layout.sunRadius;
    const x = Math.min(Math.max((mu - cosH + edge) / (2 * edge), 0), 1);
    const visible = x * x * (3 - 2 * x);
    if (visible === 0) return out.set(0, 0, 0);
    if (r < rt) this.transmittanceToTop(r, mu, out);
    else if (mu >= 0 || r * r * (mu * mu - 1) + rt * rt < 0) out.set(1, 1, 1);
    else {
      // From above the air a grazing ray crosses it symmetrically about its lowest point.
      this.transmittanceToTop(r * Math.sqrt(1 - mu * mu), 0, out);
      out.multiply(out);
    }
    return out.multiplyScalar(visible);
  }

  /** Transmittance of the air along the straight path between Earth-fixed points `a` and `b`. */
  transmittanceBetween(a: THREE.Vector3, b: THREE.Vector3, out: THREE.Vector3): THREE.Vector3 {
    const { dir, t } = this.scratch;
    const p = stretch(this.scratch.a.copy(a));
    const q = stretch(this.scratch.b.copy(b));
    // From the lower end toward the higher.
    const [lo, hi] = p.lengthSq() <= q.lengthSq() ? [p, q] : [q, p];
    const rt = R_EQ + this.layout.top;
    const r = lo.length();
    const d = dir.copy(hi).sub(lo).length();
    if (r >= rt || d < 1) return out.set(1, 1, 1);
    dir.divideScalar(d);
    const mu = lo.dot(dir) / r;
    const rHi = hi.length();
    const muHi = hi.dot(dir) / rHi;
    const floor = (v: THREE.Vector3) => v.set(Math.max(v.x, 1e-20), Math.max(v.y, 1e-20), Math.max(v.z, 1e-20));
    if (mu >= 0) {
      // Rising all the way: what reaches the top from the low end, less what the high end adds.
      this.transmittanceToTop(r, mu, out);
      if (rHi < rt) out.divide(floor(this.transmittanceToTop(rHi, muHi, t)));
    } else {
      // Dipping first: the same ratio along the path turned round.
      this.transmittanceToTop(Math.min(rHi, rt), -muHi, out).divide(floor(this.transmittanceToTop(r, -mu, t)));
    }
    return out.min(t.set(1, 1, 1));
  }

  /** Skylight on a horizontal surface at Earth-fixed `position`, lux. */
  skylightAt(position: THREE.Vector3, out: THREE.Vector3): THREE.Vector3 {
    const p = stretch(out.copy(position));
    const r = p.length();
    const muS = p.dot(this.sunDirection) / r;
    const [w, h] = this.layout.irradiance;
    const tex = (x: number, size: number) => 0.5 / size + x * (1 - 1 / size);
    const alt = Math.min(Math.max((r - R_EQ) / this.layout.top, 0), 1);
    this.sample(this.data.irradiance, w, h, tex(muS * 0.5 + 0.5, w), tex(alt, h), out);
    return out.multiply(this.sunIlluminance);
  }

  /** The air's pressure at `altitude` m, Pa; above the tables, falling on with their top scale height. */
  pressureAt(altitude: number): number {
    const p = this.data.pressure;
    const n = this.layout.densitySamples;
    const step = this.layout.top / (n - 1);
    const x = Math.max(altitude, 0) / step;
    const i = Math.min(Math.floor(x), n - 2);
    const a = p[i] ?? 0;
    const b = p[i + 1] ?? a;
    return SEA_LEVEL_PRESSURE * Math.exp(a + (b - a) * (x - i));
  }

  /** The colour and luminance of a blackbody, cd/m², linear sRGB. */
  blackbody(kelvin: number, out: THREE.Vector3): THREE.Vector3 {
    const [lo, hi] = this.layout.blackbodyRange;
    const n = this.layout.blackbodySamples;
    const x = Math.min(Math.max(Math.log(kelvin / lo) / Math.log(hi / lo), 0), 1) * (n - 1);
    const i = Math.min(Math.floor(x), n - 2);
    const t = x - i;
    const b = this.data.blackbody;
    const at = (k: number, c: number) => b[k * 4 + c] ?? 0;
    return out.set(
      at(i, 0) * (1 - t) + at(i + 1, 0) * t,
      at(i, 1) * (1 - t) + at(i + 1, 1) * t,
      at(i, 2) * (1 - t) + at(i + 1, 2) * t,
    );
  }

  dispose(): void {
    for (const t of this.textures) t.dispose();
  }
}
