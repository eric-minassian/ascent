// The Earth's surface (the WGS84 ellipsoid in the Earth-fixed frame, z through the North Pole) as
// light leaves it: sunlight and moonlight through the air plus the sky's light, reflected by the
// land's albedo; the sea's Fresnel reflection of the sky and its sunglint off wind-driven waves; and
// the cities' lights on the night side, and the light of lamps and exhaust close by. Radiance in
// cd/m², pre-multiplied by the camera's exposure.
import * as THREE from 'three';
import { FLATTENING, geodeticToEcef, R_EQ } from '../sim/geo.ts';
import type { Vec3 } from '../sim/track.ts';
import { LOCAL_LIGHTS_GLSL, type LocalLights, localUniforms } from './local-lights.ts';
import { AIR_GLSL, type Air, stretch } from './sky/air.ts';

/**
 * Reflectance from the day imagery. The imagery is rendered for display, its bright deserts pushed
 * almost to white; a shoulder fitted to MODIS visible albedos undoes that. Texture luminance to
 * albedo: rain forest 0.038 → 0.046 (measured ≈ 0.05), grassland 0.13 → 0.12 (≈ 0.09–0.12), Sahara
 * 0.88 → 0.31 (≈ 0.3), while neutral near-white texels (ice sheets) keep 0.9 of theirs.
 */
export const EARTH_REFLECTANCE_GLSL = /* glsl */ `
vec3 earthReflectance(vec3 texel) {
  float l = dot(texel, vec3(0.2126, 0.7152, 0.0722));
  float albedo = 1.3 * l / (1.0 + 3.06 * l);
  float ice = smoothstep(0.8, 0.97, min(texel.r, min(texel.g, texel.b)));
  albedo = mix(albedo, 0.9 * l, ice);
  return texel * (albedo / max(l, 1e-6));
}
`;

/** Luminance of the brightest city cores, cd/m²: VIIRS's ~300 nW/cm²/sr across its band. */
const CITY_LUMINANCE = 0.75;
/** Street lighting's colour temperature, K. */
const CITY_KELVIN = 2_700;
/** The night imagery's floor (dark land), below which there are no lights. */
const NIGHT_FLOOR = 0.015;
/**
 * The Sun's sine of elevation over which lights come on at dusk: from 2° up, when street lights
 * start to, to −6°, the end of civil twilight, when all are on.
 */
export const DUSK = [0.035, -0.105] as const;

/** How far lights are on, from 0 by day to 1 by night, for the Sun at this sine of elevation. */
export function lightsOn(sunSine: number): number {
  return 1 - THREE.MathUtils.smoothstep(sunSine, DUSK[1], DUSK[0]);
}
/** Wind over the sea when the flight's sounding has none, m/s (the global mean over the oceans). */
export const DEFAULT_SEA_WIND = 7;

const VERTEX = /* glsl */ `
#include <common>
#include <logdepthbuf_pars_vertex>
varying vec2 vUv;
varying vec3 vNormal;
varying vec3 vWorld;
varying vec3 vLocal;
void main() {
  vUv = uv;
  vNormal = normalize(mat3(modelMatrix) * normal);
  vWorld = (modelMatrix * vec4(position, 1.0)).xyz;
  // From the mesh's own origin, in float precision only where it's near, for the lights nearby.
  vLocal = mat3(modelMatrix) * position;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  #include <logdepthbuf_vertex>
}`;

const FRAGMENT = /* glsl */ `
#include <common>
#include <logdepthbuf_pars_fragment>
${AIR_GLSL}
${EARTH_REFLECTANCE_GLSL}
${LOCAL_LIGHTS_GLSL}
uniform sampler2D dayMap;
uniform sampler2D nightMap;
uniform sampler2D waterMap;
uniform vec3 sunWorld;
uniform vec3 moonWorld;
uniform vec3 moonDirection;
uniform vec3 moonIlluminance;
uniform float slopeVariance;
uniform vec3 cityLight;
uniform float exposure;
uniform vec3 cameraLocal;
varying vec2 vUv;
varying vec3 vNormal;
varying vec3 vWorld;
varying vec3 vLocal;

// Water's reflectance at incidence cosine c (Schlick, n = 1.33).
float fresnelWater(float c) {
  return 0.02 + 0.98 * pow(1.0 - clamp(c, 0.0, 1.0), 5.0);
}

// Radiance of the light from direction l glinting off a sea whose facets tilt with Cox and Munk's
// Gaussian slope distribution, per unit illuminance.
float glint(vec3 n, vec3 v, vec3 l) {
  float nl = dot(n, l);
  float nv = dot(n, v);
  if (nl <= 0.0 || nv <= 0.0) return 0.0;
  vec3 h = normalize(l + v);
  // Facets tilted this far are vanishingly rare; past them, 0 × ∞ at grazing angles is a NaN.
  float c2 = max(dot(n, h) * dot(n, h), 1e-4);
  float tan2 = (1.0 - c2) / c2;
  if (tan2 > 40.0 * slopeVariance) return 0.0;
  float slopes = exp(-tan2 / slopeVariance) / (PI * slopeVariance);
  return fresnelWater(dot(v, h)) * slopes / (4.0 * max(nv, 0.01) * c2 * c2);
}

void main() {
  #include <logdepthbuf_fragment>
  vec3 n = normalize(vNormal);
  // From the mesh's own origin, as the lights are: across the water to a low camera, the view's
  // grazing angle is too fine for Earth-fixed float positions.
  vec3 v = normalize(cameraLocal - vLocal);
  vec3 up = normalize(stretched(vWorld));
  float muS = dot(up, sunDirection);
  vec3 sun = sunIlluminance * sunTransmittance(RB, muS);
  vec3 sky = sunIlluminance * skyIrradiance(RB, muS);
  vec3 moon = moonIlluminance * sunTransmittance(RB, dot(up, moonDirection));
  vec3 albedo = earthReflectance(texture2D(dayMap, vUv).rgb);
  // Lamps and exhaust close by, and their glints off the sea.
  vec3 local = vec3(0.0);
  vec3 localGlint = vec3(0.0);
  for (int i = 0; i < LOCAL_LIGHTS; i++) {
    if (i >= localCount) break;
    vec3 l;
    float distance;
    vec3 e = localLight(i, vLocal, l, distance);
    local += e * max(dot(n, l), 0.0);
    localGlint += e * glint(n, v, l);
  }
  vec3 diffuse = albedo / PI * (sun * max(dot(n, sunWorld), 0.0) + moon * max(dot(n, moonWorld), 0.0) + sky + local);
  vec3 c = diffuse;
  float water = texture2D(waterMap, vUv).r;
  if (water > 0.0) {
    // What leaves the water from below, the sky's light reflected (as its mean radiance) and the
    // glints of the Sun and the Moon.
    float f = fresnelWater(dot(n, v));
    vec3 sea = diffuse * (1.0 - f) + f * sky / PI + sun * glint(n, v, sunWorld) + moon * glint(n, v, moonWorld) + localGlint;
    c = mix(diffuse, sea, water);
  }
  float lights = max(dot(texture2D(nightMap, vUv).rgb, vec3(0.2126, 0.7152, 0.0722)) - ${NIGHT_FLOOR}, 0.0) / ${(1 - NIGHT_FLOOR).toFixed(3)};
  c += cityLight * lights * (1.0 - smoothstep(${DUSK[1]}, ${DUSK[0]}, dot(up, sunDirection)));
  gl_FragColor = vec4(min(c * exposure, vec3(6e4)), 1.0);
}`;

function textureSize(renderer: THREE.WebGLRenderer): number {
  return renderer.capabilities.maxTextureSize >= 8192 && window.devicePixelRatio * window.innerWidth >= 1600
    ? 8192
    : 4096;
}

export class Earth {
  readonly group = new THREE.Group();
  readonly dayMap: THREE.Texture;
  private readonly nightMap: THREE.Texture;
  private readonly waterMap: THREE.Texture;
  private readonly geometry: THREE.BufferGeometry;
  private readonly globe: THREE.Mesh;
  private readonly patches: THREE.Mesh[] = [];
  private readonly exposure: THREE.IUniform<number>;
  private material: THREE.ShaderMaterial | null = null;
  private readonly lights = {
    sunWorld: { value: new THREE.Vector3(1, 0, 0) },
    moonWorld: { value: new THREE.Vector3(1, 0, 0) },
    moonDirection: { value: new THREE.Vector3(1, 0, 0) },
    moonIlluminance: { value: new THREE.Vector3() },
    slopeVariance: { value: slopeVariance(DEFAULT_SEA_WIND) },
  };
  private readonly local = { ...localUniforms(), cameraLocal: { value: new THREE.Vector3() } };
  private localLights: LocalLights | null = null;
  private readonly frame = { origin: new THREE.Vector3(), toMesh: new THREE.Matrix4() };
  private readonly hidden = new THREE.MeshBasicMaterial({ colorWrite: false });

  constructor(renderer: THREE.WebGLRenderer, exposure: THREE.IUniform<number>) {
    this.exposure = exposure;
    const loader = new THREE.TextureLoader();
    const size = textureSize(renderer);
    const anisotropy = renderer.capabilities.getMaxAnisotropy();
    const load = (url: string, srgb: boolean) => {
      const t = loader.load(url);
      t.anisotropy = anisotropy;
      if (srgb) t.colorSpace = THREE.SRGBColorSpace;
      return t;
    };
    this.dayMap = load(`/textures/earth-day-${size}.jpg`, true);
    this.nightMap = load(`/textures/earth-night-${size}.jpg`, true);
    this.waterMap = load(`/textures/earth-water-${size}.png`, false);

    // SphereGeometry has its poles on y and longitude −180° at −x; turned about x, its texture lines
    // up with the Earth-fixed frame (x through 0° longitude, z north). Then flatten to the ellipsoid.
    this.geometry = new THREE.SphereGeometry(R_EQ, 512, 256).rotateX(Math.PI / 2).scale(1, 1, 1 - FLATTENING);
    this.globe = new THREE.Mesh(this.geometry, this.hidden);
    this.globe.visible = false;
    this.takeLights(this.globe);
    this.group.add(this.globe);
  }

  /** The lamps and exhaust to light the surface by. */
  setLocalLights(lights: LocalLights | null): void {
    this.localLights = lights;
  }

  /**
   * Has a mesh load the camera and the local lights as it draws, relative to its own origin: its
   * vertices are relative to that, so near the pad they keep float precision against them.
   */
  private takeLights(mesh: THREE.Mesh): void {
    mesh.onBeforeRender = (_renderer, _scene, camera, _geometry, material) => {
      if (!(material instanceof THREE.ShaderMaterial)) return;
      const { origin, toMesh } = this.frame;
      mesh.getWorldPosition(origin);
      this.local.cameraLocal.value.setFromMatrixPosition(camera.matrixWorld).sub(origin);
      if (this.localLights) this.localLights.load(this.local, toMesh.makeTranslation(-origin.x, -origin.y, -origin.z));
      else this.local.localCount.value = 0;
      material.uniformsNeedUpdate = true;
    };
  }

  /** Shades the surface with this air's light; hidden until there is one. */
  setAir(air: Air | null): void {
    this.material?.dispose();
    this.material = null;
    if (air) {
      const city = air.blackbody(CITY_KELVIN, new THREE.Vector3());
      city.multiplyScalar(CITY_LUMINANCE / (0.2126 * city.x + 0.7152 * city.y + 0.0722 * city.z));
      this.material = new THREE.ShaderMaterial({
        vertexShader: VERTEX,
        fragmentShader: FRAGMENT,
        defines: air.defines,
        uniforms: {
          ...air.uniforms,
          dayMap: { value: this.dayMap },
          nightMap: { value: this.nightMap },
          waterMap: { value: this.waterMap },
          ...this.lights,
          ...this.local,
          cityLight: { value: city },
          exposure: this.exposure,
        },
      });
    }
    for (const mesh of [this.globe, ...this.patches]) {
      mesh.material = this.material ?? this.hidden;
      mesh.visible = this.material !== null;
    }
  }

  /**
   * Lights the surface: the Sun and the Moon along Earth-fixed unit vectors, the Moon's
   * illuminance above the air (lux), and the wind over the sea (m/s), which roughens it.
   */
  setLights(sun: THREE.Vector3, moon: THREE.Vector3, moonIlluminance: THREE.Vector3, wind: number): void {
    const u = this.lights;
    u.sunWorld.value.copy(sun);
    u.moonWorld.value.copy(moon);
    stretch(u.moonDirection.value.copy(moon)).normalize();
    u.moonIlluminance.value.copy(moonIlluminance);
    u.slopeVariance.value = slopeVariance(wind);
  }

  /** A high-resolution piece of the surface (see `surfacePatch`) that shares the globe's look. */
  addPatch(latDeg: number, lonDeg: number, radiusM: number): THREE.Mesh {
    const patch = new THREE.Mesh(surfacePatch(latDeg, lonDeg, radiusM), this.material ?? this.hidden);
    patch.visible = this.material !== null;
    this.takeLights(patch);
    const centre = geodeticToEcef(latDeg, lonDeg, 0);
    patch.position.set(centre[0], centre[1], centre[2]);
    this.group.add(patch);
    this.patches.push(patch);
    return patch;
  }

  clearPatches(): void {
    for (const p of this.patches) {
      p.geometry.dispose();
      this.group.remove(p);
    }
    this.patches.length = 0;
  }

  dispose(): void {
    this.clearPatches();
    this.geometry.dispose();
    this.material?.dispose();
    this.hidden.dispose();
    for (const t of [this.dayMap, this.nightMap, this.waterMap]) t.dispose();
  }
}

/** Mean square slope of the sea surface in wind of `speed` m/s (Cox and Munk 1954, clean surface). */
export function slopeVariance(speed: number): number {
  return 0.003 + 0.00512 * Math.max(speed, 0);
}

/**
 * The globe's facets cut up to ~100 m inside the ellipsoid, which shows when a vehicle stands on it.
 * A patch is a disc of the exact ellipsoid around a point (rings closer together near the middle),
 * with vertices relative to its centre so they keep float32 precision.
 */
function surfacePatch(latDeg: number, lonDeg: number, radiusM: number): THREE.BufferGeometry {
  const rings = 48;
  const segments = 96;
  const centre = geodeticToEcef(latDeg, lonDeg, 0);
  const lat0 = THREE.MathUtils.degToRad(latDeg);
  const lon0 = THREE.MathUtils.degToRad(lonDeg);
  const positions: number[] = [];
  const normals: number[] = [];
  const uvs: number[] = [];
  const p: Vec3 = [0, 0, 0];
  const push = (lat: number, lon: number) => {
    geodeticToEcef(THREE.MathUtils.radToDeg(lat), THREE.MathUtils.radToDeg(lon), 0, p);
    positions.push(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]);
    normals.push(Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat));
    const wrapped = ((((lon + Math.PI) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) - Math.PI;
    uvs.push((wrapped + Math.PI) / (2 * Math.PI), (lat + Math.PI / 2) / Math.PI);
  };
  push(lat0, lon0);
  for (let i = 1; i <= rings; i++) {
    // Geometric spacing from 20 m out to the edge.
    const d = (20 * (radiusM / 20) ** ((i - 1) / (rings - 1))) / R_EQ;
    for (let j = 0; j < segments; j++) {
      const bearing = (j / segments) * Math.PI * 2;
      const lat = Math.asin(Math.sin(lat0) * Math.cos(d) + Math.cos(lat0) * Math.sin(d) * Math.cos(bearing));
      const lon =
        lon0 +
        Math.atan2(Math.sin(bearing) * Math.sin(d) * Math.cos(lat0), Math.cos(d) - Math.sin(lat0) * Math.sin(lat));
      push(lat, lon);
    }
  }
  const index: number[] = [];
  for (let j = 0; j < segments; j++) index.push(0, 1 + ((j + 1) % segments), 1 + j);
  for (let i = 1; i < rings; i++) {
    const a = 1 + (i - 1) * segments;
    const b = 1 + i * segments;
    for (let j = 0; j < segments; j++) {
      const k = (j + 1) % segments;
      // Counter-clockwise seen from above: bearings run clockwise (north → east).
      index.push(a + j, a + k, b + k, a + j, b + k, b + j);
    }
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geometry.setIndex(index);
  return geometry;
}
