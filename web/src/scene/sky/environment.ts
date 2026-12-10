// The light arriving at the followed vehicle from everywhere but the Sun: the sky's scattered
// sunlight and the sunlit ground or ocean below, seen through the air between. Rendered into a cube
// around the vehicle and prefiltered for three's image-based lighting, so the vehicle's paint picks
// up skylight and earthshine and its metal reflects them.
import * as THREE from 'three';
import { EARTH_REFLECTANCE_GLSL } from '../earth.ts';
import { AIR_GLSL, type Air } from './air.ts';
import { CEILING } from './pipeline.ts';

const SIZE = 64;
/** Re-render when the vehicle has moved this far, or this long has passed, m and s. */
const MOVE = 2_000;
const INTERVAL = 0.5;
const MIN_INTERVAL = 0.1;
/** Re-render once the camera's exposure has moved this many stops from the one the cube holds. */
const RESCALE = 2;

const VERTEX = /* glsl */ `
varying vec3 vDir;
void main() {
  vDir = position;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;

const FRAGMENT = /* glsl */ `
${AIR_GLSL}
${EARTH_REFLECTANCE_GLSL}
uniform sampler2D dayMap;
uniform vec3 origin;
uniform vec3 sunWorld;
uniform float exposure;
varying vec3 vDir;

void main() {
  vec3 dir = normalize(vDir);
  vec3 p = stretched(origin);
  float r = length(p);
  vec3 up = p / r;
  vec3 s = normalize(stretched(dir));
  float mu = dot(up, s);
  float muS = dot(up, sunDirection);
  float nu = dot(s, sunDirection);
  float start = 0.0;
  bool inside = r < RT;
  if (!inside) {
    float disc = r * r * (mu * mu - 1.0) + RT * RT;
    if (mu >= 0.0 || disc < 0.0) {
      gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
      return;
    }
    start = -r * mu - sqrt(disc);
    muS = (r * muS + start * nu) / RT;
    mu = (r * mu + start) / RT;
    r = RT;
  }
  bool ground = hitsGround(r, mu);
  float d = ground ? distanceToGround(r, mu) : distanceToTop(r, mu);
  vec3 color = inscattered(r, mu, muS, nu, d, ground, inside, 16) * sunIlluminance;
  if (ground) {
    // The ground where the ray lands, lit by the Sun and the sky: diffuse only.
    vec3 hit = p + (start + d) * s;
    vec3 world = vec3(hit.xy, hit.z / POLAR_STRETCH);
    vec3 normal = normalize(vec3(world.xy, world.z * POLAR_STRETCH * POLAR_STRETCH));
    vec2 uv = vec2(atan(normal.y, normal.x) / (2.0 * PI) + 0.5, asin(clamp(normal.z, -1.0, 1.0)) / PI + 0.5);
    vec3 albedo = earthReflectance(texture2D(dayMap, uv).rgb);
    float muG = dot(normalize(hit), sunDirection);
    vec3 light = sunTransmittance(RB, muG) * max(dot(normal, sunWorld), 0.0) + skyIrradiance(RB, muG);
    color += albedo / PI * light * sunIlluminance * transmittanceAlong(r, mu, d, true);
  }
  gl_FragColor = vec4(min(color * exposure, vec3(${CEILING.toFixed(1)})), 1.0);
}`;

export class Environment {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly cube = new THREE.WebGLCubeRenderTarget(SIZE, { type: THREE.HalfFloatType });
  private readonly camera = new THREE.CubeCamera(1, 10, this.cube);
  private readonly pmrem: THREE.PMREMGenerator;
  private material: THREE.ShaderMaterial | null = null;
  private readonly mesh: THREE.Mesh;
  private target: THREE.WebGLCubeRenderTarget | null = null;
  // The cube holds its light pre-exposed, as every other target does: the sky around a low Sun
  // passes 10⁵ cd/m², beyond a half float, and the prefiltering spread that infinity over every
  // surface turned toward it.
  private readonly view = {
    origin: { value: new THREE.Vector3() },
    sunWorld: { value: new THREE.Vector3(1, 0, 0) },
    exposure: { value: 1 },
  };
  private readonly last = new THREE.Vector3(Number.POSITIVE_INFINITY, 0, 0);
  private age = Number.POSITIVE_INFINITY;
  private readonly dayMap: THREE.Texture;

  constructor(renderer: THREE.WebGLRenderer, dayMap: THREE.Texture) {
    this.renderer = renderer;
    this.dayMap = dayMap;
    this.pmrem = new THREE.PMREMGenerator(renderer);
    this.mesh = new THREE.Mesh(new THREE.SphereGeometry(5, 32, 16));
    this.mesh.visible = false;
    this.scene.add(this.mesh, this.camera);
  }

  setAir(air: Air | null): void {
    this.material?.dispose();
    this.material = null;
    this.mesh.visible = false;
    this.age = Number.POSITIVE_INFINITY;
    if (!air) return;
    this.material = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      defines: air.defines,
      uniforms: {
        ...air.uniforms,
        dayMap: { value: this.dayMap },
        ...this.view,
      },
      side: THREE.BackSide,
      depthTest: false,
      depthWrite: false,
    });
    this.mesh.material = this.material;
    this.mesh.visible = true;
  }

  /**
   * The prefiltered light at Earth-fixed `position`, redrawn once the vehicle has moved, time has
   * passed or the camera's exposure has moved far; null until the air is known.
   */
  update(dt: number, position: THREE.Vector3, sunWorld: THREE.Vector3, exposure: number): THREE.Texture | null {
    const material = this.material;
    if (!material) return null;
    this.age += dt;
    const moved = this.last.distanceTo(position);
    const rescale = Math.abs(Math.log2(exposure / this.view.exposure.value)) > RESCALE;
    if (this.target && this.age < INTERVAL && ((moved < MOVE && !rescale) || this.age < MIN_INTERVAL))
      return this.target.texture;
    this.age = 0;
    this.last.copy(position);
    this.view.origin.value.copy(position);
    this.view.sunWorld.value.copy(sunWorld);
    this.view.exposure.value = exposure;
    this.camera.update(this.renderer, this.scene);
    this.target = this.pmrem.fromCubemap(this.cube.texture, this.target);
    return this.target.texture;
  }

  /** The exposure the cube's light is held at, to divide back out of the camera's. */
  get exposure(): number {
    return this.view.exposure.value;
  }

  dispose(): void {
    this.material?.dispose();
    this.mesh.geometry.dispose();
    this.cube.dispose();
    this.target?.dispose();
    this.pmrem.dispose();
  }
}
