// The naked-eye stars of the Yale Bright Star Catalogue (scripts/stars.py), where they stand on the
// day of the flight and as bright as they are: each delivers its illuminance at the top of the air,
// spread over the few pixels a lens images a point onto, so the exposure decides which show.
import * as THREE from 'three';
import type { Air } from './air.ts';

/** Illuminance of a magnitude-0 star, lux (Allen's Astrophysical Quantities). */
const ZERO_MAGNITUDE_LUX = 2.54e-6;
/** Far enough to stand behind everything else, near enough for the depth buffer. */
const DISTANCE = 1e11;
/** The lens's blur of a point, as a Gaussian of this many pixels' standard deviation. */
const BLUR_PX = 0.7;

const VERTEX = /* glsl */ `
#include <common>
#include <logdepthbuf_pars_vertex>
attribute vec3 starColor;
uniform float pixelSolidAngle;
uniform float exposure;
varying vec3 vRadiance;
void main() {
  // The peak radiance of a star's blurred image: its illuminance over the blur's area.
  vRadiance = min(starColor / (2.0 * PI * ${BLUR_PX} * ${BLUR_PX} * pixelSolidAngle) * exposure, vec3(6e4));
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  gl_PointSize = ${(BLUR_PX * 6).toFixed(1)};
  #include <logdepthbuf_vertex>
}`;

const FRAGMENT = /* glsl */ `
#include <logdepthbuf_pars_fragment>
varying vec3 vRadiance;
void main() {
  #include <logdepthbuf_fragment>
  vec2 p = (gl_PointCoord - 0.5) * ${(BLUR_PX * 6).toFixed(1)};
  gl_FragColor = vec4(vRadiance * exp(-dot(p, p) / (2.0 * ${BLUR_PX} * ${BLUR_PX})), 1.0);
}`;

/** IAU 1976 precession from J2000 to the mean equator and equinox at `years` past J2000. */
export function precession(years: number, out = new THREE.Matrix4()): THREE.Matrix4 {
  const t = years / 100;
  const arcsec = (x: number) => (x / 3600) * (Math.PI / 180);
  const zeta = arcsec(2306.2181 * t + 0.30188 * t * t + 0.017998 * t * t * t);
  const z = arcsec(2306.2181 * t + 1.09468 * t * t + 0.018203 * t * t * t);
  const theta = arcsec(2004.3109 * t - 0.42665 * t * t - 0.041833 * t * t * t);
  return out
    .makeRotationZ(z)
    .multiply(new THREE.Matrix4().makeRotationY(-theta))
    .multiply(new THREE.Matrix4().makeRotationZ(zeta));
}

export class Stars {
  readonly points: THREE.Points;
  private readonly geometry = new THREE.BufferGeometry();
  private readonly material: THREE.ShaderMaterial;
  private catalogue: Float32Array | null = null;
  private air: Air | null = null;
  /** Inertial (mean of date) to Earth-fixed, before the Earth's rotation. */
  private readonly precess = new THREE.Matrix4();
  private readonly pixelSolidAngle = { value: 1e-6 };

  constructor(exposure: THREE.IUniform<number>) {
    this.material = new THREE.ShaderMaterial({
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      uniforms: { pixelSolidAngle: this.pixelSolidAngle, exposure },
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      transparent: true,
    });
    this.points = new THREE.Points(this.geometry, this.material);
    this.points.frustumCulled = false;
    this.points.matrixAutoUpdate = false;
    this.points.visible = false;
    void this.load();
  }

  /** The catalogue; without it the sky simply has no stars. */
  private async load(): Promise<void> {
    try {
      const response = await fetch('/data/stars.bin');
      if (!response.ok) return;
      this.catalogue = new Float32Array(await response.arrayBuffer());
      this.build();
    } catch {
      // Offline or blocked: no stars.
    }
  }

  /** Colours from this air's blackbody table, and the epoch (years past J2000) for precession. */
  setAir(air: Air, years: number): void {
    this.air = air;
    precession(years, this.precess);
    this.build();
  }

  private build(): void {
    const data = this.catalogue;
    const air = this.air;
    if (!data || !air) return;
    const n = data.length / 5;
    const positions = new Float32Array(n * 3);
    const colors = new Float32Array(n * 3);
    const c = new THREE.Vector3();
    for (let i = 0; i < n; i++) {
      const k = i * 5;
      positions[i * 3] = (data[k] ?? 0) * DISTANCE;
      positions[i * 3 + 1] = (data[k + 1] ?? 0) * DISTANCE;
      positions[i * 3 + 2] = (data[k + 2] ?? 0) * DISTANCE;
      const magnitude = data[k + 3] ?? 6;
      const bv = data[k + 4] ?? Number.NaN;
      // Colour index to temperature (Ballesteros 2012); stars without one taken as the Sun's colour.
      const index = Number.isFinite(bv) ? Math.min(Math.max(bv, -0.4), 2.0) : 0.65;
      const kelvin = 4600 * (1 / (0.92 * index + 1.7) + 1 / (0.92 * index + 0.62));
      air.blackbody(kelvin, c);
      const luminance = 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z;
      c.multiplyScalar((ZERO_MAGNITUDE_LUX * 10 ** (-0.4 * magnitude)) / luminance);
      colors.set([c.x, c.y, c.z], i * 3);
    }
    this.geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    this.geometry.setAttribute('starColor', new THREE.BufferAttribute(colors, 3));
    this.points.visible = true;
  }

  /** Turns the sky with the Earth (rotation angle theta) and sizes the stars' images for the camera. */
  update(theta: number, camera: THREE.PerspectiveCamera, heightPx: number): void {
    this.points.matrix.makeRotationZ(-theta).multiply(this.precess);
    this.points.matrixWorldNeedsUpdate = true;
    const pixel = (2 * Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2)) / Math.max(heightPx, 1);
    this.pixelSolidAngle.value = pixel * pixel;
  }

  dispose(): void {
    this.geometry.dispose();
    this.material.dispose();
  }
}
