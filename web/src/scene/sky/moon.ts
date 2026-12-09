// The Moon where the ephemeris puts it (crates/sim/src/ephemeris.rs), the same face always toward
// the Earth, lit by the Sun and by sunlight off the Earth. Its regolith scatters as Lommel–Seeliger
// describes, which is why the full Moon is a flat disc, with the lunar phase law's steep dimming
// away from full; the map (NASA's CGI Moon Kit, scripts/moon.py) is scaled to the Moon's
// geometric albedo.
import * as THREE from 'three';
import { R_EQ } from '../../sim/geo.ts';
import { disposeMaterial } from '../dispose.ts';

export const MOON_RADIUS = 1_737_400;
/** The Moon's geometric albedo (V). */
const MOON_ALBEDO = 0.12;
/** The map's mean linear luminance (scripts/moon.py), scaled to the albedo. */
const ALBEDO_SCALE = MOON_ALBEDO / 0.2987;
/** The Earth's Bond albedo, for earthshine. */
const EARTH_ALBEDO = 0.3;

/** The Moon's brightness at phase angle `alpha` (rad) relative to full (Allen's phase law, V). */
export function lunarPhase(alpha: number): number {
  const a = THREE.MathUtils.radToDeg(alpha);
  return 10 ** (-0.4 * (0.026 * a + 4e-9 * a ** 4));
}

/**
 * Illuminance from the Moon at the Earth, lux, above the air: the Moon at Earth-fixed `position`
 * (m), the Sun along unit `sun` at `illuminance` (lux). About 0.3 lux at full Moon.
 */
export function moonlight(
  position: THREE.Vector3,
  sun: THREE.Vector3,
  illuminance: THREE.Vector3,
  out: THREE.Vector3,
): THREE.Vector3 {
  const d = position.length();
  // Phase angle at the Moon between the Sun and the Earth.
  const alpha = Math.acos(Math.min(Math.max(-position.dot(sun) / d, -1), 1));
  return out.copy(illuminance).multiplyScalar(MOON_ALBEDO * (MOON_RADIUS / d) ** 2 * lunarPhase(alpha));
}

const VERTEX = /* glsl */ `
#include <common>
#include <logdepthbuf_pars_vertex>
varying vec2 vUv;
varying vec3 vNormal;
varying vec3 vWorld;
void main() {
  vUv = uv;
  vNormal = normalize(mat3(modelMatrix) * normal);
  vWorld = (modelMatrix * vec4(position, 1.0)).xyz;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  #include <logdepthbuf_vertex>
}`;

const FRAGMENT = /* glsl */ `
#include <common>
#include <logdepthbuf_pars_fragment>
uniform sampler2D map;
uniform vec3 sunDirection;
uniform vec3 sunIlluminance;
uniform vec3 earthDirection;
uniform vec3 earthshine;
uniform float exposure;
varying vec2 vUv;
varying vec3 vNormal;
varying vec3 vWorld;

// Radiance off regolith under illuminance e from direction l, seen from v.
vec3 regolith(vec3 albedo, vec3 n, vec3 l, vec3 v, vec3 e) {
  float mu0 = max(dot(n, l), 0.0);
  float mu = max(dot(n, v), 1e-3);
  // Allen's lunar phase law, as lunarPhase().
  float phase = degrees(acos(clamp(dot(l, v), -1.0, 1.0)));
  float law = pow(10.0, -0.4 * (0.026 * phase + 4e-9 * pow(phase, 4.0)));
  return albedo / PI * e * 2.0 * mu0 / (mu0 + mu) * law;
}

void main() {
  #include <logdepthbuf_fragment>
  vec3 albedo = texture2D(map, vUv).rgb * ${ALBEDO_SCALE.toFixed(5)};
  vec3 n = normalize(vNormal);
  vec3 v = normalize(cameraPosition - vWorld);
  vec3 c = regolith(albedo, n, sunDirection, v, sunIlluminance) + regolith(albedo, n, earthDirection, v, earthshine);
  gl_FragColor = vec4(min(c * exposure, vec3(6e4)), 1.0);
}`;

export class Moon {
  readonly mesh: THREE.Mesh;
  private readonly material: THREE.ShaderMaterial;
  private readonly texture: THREE.Texture;
  private readonly scratch = {
    x: new THREE.Vector3(),
    y: new THREE.Vector3(),
    z: new THREE.Vector3(),
    m: new THREE.Matrix4(),
  };
  private readonly light = {
    sunDirection: { value: new THREE.Vector3(1, 0, 0) },
    sunIlluminance: { value: new THREE.Vector3() },
    earthDirection: { value: new THREE.Vector3() },
    earthshine: { value: new THREE.Vector3() },
  };

  constructor(exposure: THREE.IUniform<number>) {
    this.texture = new THREE.TextureLoader().load('/textures/moon-4096.jpg');
    this.texture.colorSpace = THREE.SRGBColorSpace;
    this.texture.anisotropy = 4;
    // Poles on z and 0° longitude on +x, as the Earth's geometry has them.
    const geometry = new THREE.SphereGeometry(MOON_RADIUS, 128, 64).rotateX(Math.PI / 2);
    this.material = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      uniforms: { map: { value: this.texture }, ...this.light, exposure },
    });
    this.mesh = new THREE.Mesh(geometry, this.material);
    this.mesh.frustumCulled = false;
  }

  /**
   * Places the Moon at Earth-fixed `position` (m), its near side toward the Earth and its pole
   * toward `north` (Earth-fixed ecliptic pole), lit by the Sun along `sun` at `illuminance` (lux).
   */
  update(position: THREE.Vector3, north: THREE.Vector3, sun: THREE.Vector3, illuminance: THREE.Vector3): void {
    const { x, y, z, m } = this.scratch;
    this.mesh.position.copy(position);
    x.copy(position).negate().normalize();
    z.copy(north).addScaledVector(x, -north.dot(x)).normalize();
    y.crossVectors(z, x);
    this.mesh.quaternion.setFromRotationMatrix(m.makeBasis(x, y, z));
    const u = this.light;
    u.sunDirection.value.copy(sun);
    u.sunIlluminance.value.copy(illuminance);
    u.earthDirection.value.copy(x);
    // The Earth as a Lambert sphere of geometric albedo 2A/3, at the phase it shows the Moon.
    // Phase angle at the Earth between the Sun and the Moon: zero (a full Earth) at new Moon.
    const alpha = Math.acos(Math.min(Math.max(-x.dot(sun), -1), 1));
    const phase = (Math.sin(alpha) + (Math.PI - alpha) * Math.cos(alpha)) / Math.PI;
    const solid = (R_EQ / position.length()) ** 2;
    u.earthshine.value.copy(illuminance).multiplyScalar(((2 * EARTH_ALBEDO) / 3) * solid * phase);
  }

  dispose(): void {
    this.mesh.geometry.dispose();
    disposeMaterial(this.material);
    this.texture.dispose();
  }
}
