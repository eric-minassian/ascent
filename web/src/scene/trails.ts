// Flight paths in the Earth-fixed frame: the whole path faint, the flown part bright and ending
// exactly at the body, plus the osculating orbit of the body being followed.
import * as THREE from 'three';
import { eciToEcef, MU } from '../sim/geo.ts';
import type { Track, Vec3 } from '../sim/track.ts';
import { disposeMaterial } from './dispose.ts';

export class Trail {
  readonly group = new THREE.Group();
  private readonly full: THREE.Line;
  private readonly flown: THREE.Line;
  private readonly samples: Float32Array;
  private readonly flownPositions: THREE.BufferAttribute;
  private readonly flownArray: Float32Array;
  private readonly times: Float64Array;
  private patched = -1;

  constructor(track: Track, theta0: number, omega: number, color: THREE.ColorRepresentation) {
    const n = track.length;
    this.samples = new Float32Array(n * 3);
    this.times = new Float64Array(n);
    const x = track.column('x');
    const p: Vec3 = [0, 0, 0];
    for (let i = 0; i < n; i++) {
      const t = track.at(i, 0);
      this.times[i] = t;
      p[0] = track.at(i, x);
      p[1] = track.at(i, x + 1);
      p[2] = track.at(i, x + 2);
      eciToEcef(p, theta0 + omega * t);
      this.samples.set(p, i * 3);
    }
    const fullGeometry = new THREE.BufferGeometry();
    fullGeometry.setAttribute('position', new THREE.BufferAttribute(this.samples, 3));
    this.full = new THREE.Line(
      fullGeometry,
      new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.22, depthWrite: false }),
    );
    // One slot more than the samples, for the segment from the last sample to the body itself.
    const flownGeometry = new THREE.BufferGeometry();
    this.flownArray = new Float32Array((n + 1) * 3);
    this.flownArray.set(this.samples);
    this.flownPositions = new THREE.BufferAttribute(this.flownArray, 3);
    this.flownPositions.setUsage(THREE.DynamicDrawUsage);
    flownGeometry.setAttribute('position', this.flownPositions);
    this.flown = new THREE.Line(
      flownGeometry,
      new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.85, depthWrite: false }),
    );
    for (const line of [this.full, this.flown]) line.frustumCulled = false;
    this.group.add(this.full, this.flown);
  }

  /** Shows the path flown up to `t`, ending at the body's current Earth-fixed position. */
  update(t: number, position: Vec3, showFuture: boolean): void {
    this.full.visible = showFuture;
    const n = this.times.length;
    let i = 0;
    let hi = n;
    while (i < hi) {
      const mid = (i + hi) >> 1;
      if ((this.times[mid] ?? 0) <= t) i = mid + 1;
      else hi = mid;
    }
    // `i` samples lie at or before t; the next slot holds the body's own position.
    const array = this.flownArray;
    if (this.patched >= 0 && this.patched < n)
      array.set(this.samples.subarray(this.patched * 3, this.patched * 3 + 3), this.patched * 3);
    array[i * 3] = position[0];
    array[i * 3 + 1] = position[1];
    array[i * 3 + 2] = position[2];
    this.patched = i;
    this.flownPositions.needsUpdate = true;
    this.flown.geometry.setDrawRange(0, i + 1);
  }

  dispose(): void {
    this.full.geometry.dispose();
    this.flown.geometry.dispose();
    disposeMaterial(this.full.material);
    disposeMaterial(this.flown.material);
  }
}

const RING_POINTS = 360;

/** The two-body orbit through an inertial state, drawn in the Earth-fixed frame. */
export class OrbitRing {
  readonly line: THREE.LineLoop;
  private readonly positions: THREE.BufferAttribute;
  private readonly array = new Float32Array(RING_POINTS * 3);

  constructor(color: THREE.ColorRepresentation) {
    const geometry = new THREE.BufferGeometry();
    this.positions = new THREE.BufferAttribute(this.array, 3);
    this.positions.setUsage(THREE.DynamicDrawUsage);
    geometry.setAttribute('position', this.positions);
    this.line = new THREE.LineLoop(
      geometry,
      new THREE.LineDashedMaterial({
        color,
        transparent: true,
        opacity: 0.55,
        depthWrite: false,
        dashSize: 6e4,
        gapSize: 4e4,
      }),
    );
    this.line.frustumCulled = false;
    this.line.visible = false;
  }

  /** Redraws for inertial state (r, v) at Earth rotation angle theta; hides itself for escape or tiny orbits. */
  update(r: Vec3, v: Vec3, theta: number): void {
    const h: Vec3 = [r[1] * v[2] - r[2] * v[1], r[2] * v[0] - r[0] * v[2], r[0] * v[1] - r[1] * v[0]];
    const hn = Math.hypot(...h);
    const rn = Math.hypot(...r);
    const v2 = v[0] ** 2 + v[1] ** 2 + v[2] ** 2;
    const rv = r[0] * v[0] + r[1] * v[1] + r[2] * v[2];
    // Eccentricity vector: ((v² − μ/r) r − (r·v) v) / μ
    const k = v2 - MU / rn;
    const ev: Vec3 = [(k * r[0] - rv * v[0]) / MU, (k * r[1] - rv * v[1]) / MU, (k * r[2] - rv * v[2]) / MU];
    const e = Math.hypot(...ev);
    if (hn < 1 || e >= 0.98) {
      this.line.visible = false;
      return;
    }
    // Perifocal axes: P toward perigee (or the current position for a circle), Q 90° ahead.
    const P: Vec3 = e > 1e-6 ? [ev[0] / e, ev[1] / e, ev[2] / e] : [r[0] / rn, r[1] / rn, r[2] / rn];
    const W: Vec3 = [h[0] / hn, h[1] / hn, h[2] / hn];
    const Q: Vec3 = [W[1] * P[2] - W[2] * P[1], W[2] * P[0] - W[0] * P[2], W[0] * P[1] - W[1] * P[0]];
    const p = (hn * hn) / MU;
    const array = this.array;
    const c = Math.cos(theta);
    const s = Math.sin(theta);
    for (let i = 0; i < RING_POINTS; i++) {
      const nu = (i / RING_POINTS) * Math.PI * 2;
      const radius = p / (1 + e * Math.cos(nu));
      const a = radius * Math.cos(nu);
      const b = radius * Math.sin(nu);
      const x = a * P[0] + b * Q[0];
      const y = a * P[1] + b * Q[1];
      array[i * 3] = c * x + s * y;
      array[i * 3 + 1] = -s * x + c * y;
      array[i * 3 + 2] = a * P[2] + b * Q[2];
    }
    this.positions.needsUpdate = true;
    this.line.computeLineDistances();
    this.line.visible = true;
  }

  dispose(): void {
    this.line.geometry.dispose();
    disposeMaterial(this.line.material);
  }
}
