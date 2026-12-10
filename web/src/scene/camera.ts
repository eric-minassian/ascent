// Camera modes: chase (orbit around the followed body in its local horizon frame), ground (a
// tracking camera at a viewing site near the pad) and Earth (orbit around the planet).
import * as THREE from 'three';
import { FLATTENING, R_EQ } from '../sim/geo.ts';
import type { CameraMode } from '../state/store.ts';

const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));

/** The least height the chase camera keeps above the surface, m: a person's eye level. */
const CLEARANCE = 2;
const R_POLAR = R_EQ * (1 - FLATTENING);

/** Height of Earth-fixed `p` above the ellipsoid along its radius, m (near the surface the radial and normal heights differ by under a metre). */
function heightAboveSurface(p: THREE.Vector3): number {
  const r = p.length();
  const sin = p.z / r;
  const cos = Math.sqrt(1 - sin * sin);
  return r - (R_EQ * R_POLAR) / Math.hypot(R_POLAR * cos, R_EQ * sin);
}

export interface CameraTarget {
  /** Earth-fixed position, m. */
  position: THREE.Vector3;
  /** Body length, m, to frame it. */
  size: number;
}

export class CameraRig {
  readonly camera: THREE.PerspectiveCamera;
  mode: CameraMode = 'follow';
  /** Chase camera: bearing from north and elevation above the local horizon, rad; distance in body lengths. */
  private chase = { azimuth: -2.4, elevation: 0.12, distance: 2.6 };
  private earth = { azimuth: 0, elevation: 0.5, distance: 3.2 * R_EQ };
  private groundZoom = 1;
  /** Where the ground observer stands, Earth-fixed. */
  observer = new THREE.Vector3();
  private carry = new THREE.Vector3();
  private lastTarget = new THREE.Vector3();
  private pointers = new Map<number, { x: number; y: number }>();
  private pinch = 0;
  private readonly element: HTMLElement;
  private readonly cleanup: () => void;
  private readonly scratch = {
    up: new THREE.Vector3(),
    east: new THREE.Vector3(),
    north: new THREE.Vector3(),
    v: new THREE.Vector3(),
  };

  constructor(element: HTMLElement) {
    this.element = element;
    this.camera = new THREE.PerspectiveCamera(45, 1, 0.5, 1e12);
    const down = (e: PointerEvent) => {
      element.setPointerCapture(e.pointerId);
      this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      this.pinch = this.pinchDistance();
    };
    const move = (e: PointerEvent) => {
      const last = this.pointers.get(e.pointerId);
      if (!last) return;
      const dx = e.clientX - last.x;
      const dy = e.clientY - last.y;
      this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (this.pointers.size >= 2) {
        const d = this.pinchDistance();
        if (this.pinch > 0 && d > 0) this.zoom(this.pinch / d);
        this.pinch = d;
        return;
      }
      this.rotate(dx, dy);
    };
    const up = (e: PointerEvent) => {
      this.pointers.delete(e.pointerId);
      this.pinch = this.pinchDistance();
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      this.zoom(Math.exp(clamp(e.deltaY, -200, 200) * 0.0015));
    };
    element.addEventListener('pointerdown', down);
    element.addEventListener('pointermove', move);
    element.addEventListener('pointerup', up);
    element.addEventListener('pointercancel', up);
    element.addEventListener('wheel', wheel, { passive: false });
    this.cleanup = () => {
      element.removeEventListener('pointerdown', down);
      element.removeEventListener('pointermove', move);
      element.removeEventListener('pointerup', up);
      element.removeEventListener('pointercancel', up);
      element.removeEventListener('wheel', wheel);
    };
  }

  private pinchDistance(): number {
    const [a, b] = [...this.pointers.values()];
    return a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0;
  }

  private rotate(dx: number, dy: number): void {
    const k = 0.005;
    if (this.mode === 'follow') {
      this.chase.azimuth -= dx * k;
      this.chase.elevation = clamp(this.chase.elevation + dy * k, -1.5, 1.5);
    } else if (this.mode === 'earth') {
      const slow = clamp((this.earth.distance - R_EQ) / (2 * R_EQ), 0.05, 1);
      this.earth.azimuth -= dx * k * slow;
      this.earth.elevation = clamp(this.earth.elevation + dy * k * slow, -1.5, 1.5);
    }
  }

  private zoom(factor: number): void {
    if (this.mode === 'follow') this.chase.distance = clamp(this.chase.distance * factor, 0.35, 2e6);
    else if (this.mode === 'earth')
      this.earth.distance = clamp(R_EQ + (this.earth.distance - R_EQ) * factor, R_EQ * 1.02, R_EQ * 40);
    else this.groundZoom = clamp(this.groundZoom / factor, 0.2, 40);
  }

  /** Switches mode; the Earth view starts above the followed body. */
  setMode(mode: CameraMode, target: CameraTarget): void {
    if (mode === this.mode) return;
    if (mode === 'earth') {
      const p = target.position;
      this.earth.azimuth = Math.atan2(p.y, p.x);
      this.earth.elevation = Math.atan2(p.z, Math.hypot(p.x, p.y));
    }
    this.mode = mode;
  }

  /** Eases from the current target to a nearby new one; a jump across the planet cuts instead. */
  retarget(previous: THREE.Vector3, next: THREE.Vector3): void {
    if (previous.distanceTo(next) > 20_000) {
      this.carry.set(0, 0, 0);
      return;
    }
    this.carry.add(previous).sub(next);
  }

  resize(width: number, height: number): void {
    this.camera.aspect = width / Math.max(1, height);
    this.camera.updateProjectionMatrix();
  }

  update(dt: number, target: CameraTarget): void {
    const { up, east, north, v } = this.scratch;
    const camera = this.camera;
    this.carry.multiplyScalar(Math.exp(-dt * 4));
    if (this.carry.lengthSq() < 1e-4) this.carry.set(0, 0, 0);
    const focus = v.copy(target.position).add(this.carry);
    this.lastTarget.copy(focus);
    if (this.mode === 'follow') {
      up.copy(focus).normalize();
      east.set(-up.y, up.x, 0);
      if (east.lengthSq() < 1e-12) east.set(1, 0, 0);
      east.normalize();
      north.crossVectors(up, east);
      const d = this.chase.distance * Math.max(target.size, 4);
      // Near the ground the orbit flattens to skim the surface instead of passing under it: the
      // angle a drag set below that is given up, so dragging back up moves the view at once.
      const lowest = Math.asin(clamp((CLEARANCE - heightAboveSurface(focus)) / d, -1, 1));
      this.chase.elevation = Math.max(this.chase.elevation, lowest);
      const { azimuth, elevation } = this.chase;
      camera.position
        .copy(focus)
        .addScaledVector(north, d * Math.cos(elevation) * Math.cos(azimuth))
        .addScaledVector(east, d * Math.cos(elevation) * Math.sin(azimuth))
        .addScaledVector(up, d * Math.sin(elevation));
      camera.up.copy(up);
      camera.fov = 45;
      camera.lookAt(focus);
    } else if (this.mode === 'ground') {
      camera.position.copy(this.observer);
      camera.up.copy(this.observer).normalize();
      camera.lookAt(focus);
      // A tracking camera: zooms to keep the vehicle a steady size in frame, within lens limits.
      const range = camera.position.distanceTo(focus);
      const fov = 2 * Math.atan((target.size * 2.5) / this.groundZoom / Math.max(range, 1)) * THREE.MathUtils.RAD2DEG;
      camera.fov = clamp(fov, 0.3, 70);
    } else {
      const { azimuth, elevation, distance } = this.earth;
      camera.position.set(
        distance * Math.cos(elevation) * Math.cos(azimuth),
        distance * Math.cos(elevation) * Math.sin(azimuth),
        distance * Math.sin(elevation),
      );
      camera.up.set(0, 0, 1);
      camera.fov = 45;
      camera.lookAt(0, 0, 0);
    }
    camera.updateProjectionMatrix();
  }

  /** Distance from the camera to the last focus point, m. */
  get range(): number {
    return this.camera.position.distanceTo(this.lastTarget);
  }

  dispose(): void {
    this.cleanup();
    this.element.style.cursor = '';
  }
}
