// Bell nozzles sized from each engine's own nozzle, and where their plumes hang from.
import * as THREE from 'three';
import type { Exhaust } from '../sim/types.ts';
import type { SkirtGlow } from './skirt.ts';

/** A stage's nozzle skirts and the exhaust (an index into the run's) whose wall record lights them. */
export interface SkirtSlot {
  glow: SkirtGlow;
  exhaust: number;
}

/** Nozzles, seen from inside as well as out. */
export const bellMetal = new THREE.MeshStandardMaterial({
  color: 0x5d5f63,
  roughness: 0.45,
  metalness: 0.85,
  side: THREE.DoubleSide,
});

/** A nozzle's size: exit radius (m) and exit-to-throat area ratio. */
export interface Bell {
  exitRadius: number;
  expansion: number;
}

/** The bell an engine's exhaust leaves, or one sized to the stage for a part without one. */
export function bellOf(exhaust: Exhaust | undefined, stageRadius: number): Bell {
  return exhaust
    ? { exitRadius: exhaust.exitDiameter / 2, expansion: exhaust.expansion }
    : { exitRadius: stageRadius * 0.3, expansion: 16 };
}

export function throatRadius(bell: Bell): number {
  return bell.exitRadius / Math.sqrt(Math.max(bell.expansion, 1.5));
}

/** The bell's length from throat to exit: an 80% bell, the length of a 15° cone of the same expansion. */
function bellLength(bell: Bell): number {
  return (0.8 * (bell.exitRadius - throatRadius(bell))) / Math.tan((15 * Math.PI) / 180);
}

/** From the exit plane to the top of the chamber, m. */
export function nozzleHeight(bell: Bell): number {
  return bellLength(bell) + throatRadius(bell) * 3;
}

/** The wall's radius `above` metres over the exit plane (the chamber's above the throat). */
export function bellRadiusAt(bell: Bell, above: number): number {
  const length = bellLength(bell);
  const rt = throatRadius(bell);
  if (above >= length) return rt * Math.sqrt(3);
  const f = 1 - Math.max(above, 0) / length;
  return rt + (bell.exitRadius - rt) * Math.sqrt(f);
}

/**
 * A bell nozzle with its exit plane at y = 0 and the throat and chamber above: an 80% bell (the
 * length of a 15° cone of the same expansion, as Rao's contours are), its wall opening from the
 * throat as a parabola to an exit angle of about 10°, under a chamber of three times the throat's
 * area; the simulator's skirt model (crates/sim/src/skirt.rs) works on the same contour. With a
 * `skirt`, the wall below where it hangs is that. Returns it and its height.
 */
export function nozzle(bell: Bell, skirt: SkirtGlow | null): { mesh: THREE.Object3D; height: number } {
  const re = bell.exitRadius;
  const rt = throatRadius(bell);
  const length = bellLength(bell);
  const rc = rt * Math.sqrt(3);
  const at = (f: number) => new THREE.Vector2(rt + (re - rt) * Math.sqrt(f), length * (1 - f));
  // Where a radiatively cooled skirt hangs from the cooled nozzle above, as a share of the length.
  const top = skirt ? ((Math.sqrt(skirt.view.stations[0] ?? 1) - 1) / (Math.sqrt(bell.expansion) - 1)) ** 2 : 1;
  const points: THREE.Vector2[] = [];
  const steps = 16;
  for (let i = steps; i >= 0; i--) {
    const f = (top * i) / steps;
    points.push(at(f));
  }
  points.push(new THREE.Vector2(rc, length + rt * 1.2));
  points.push(new THREE.Vector2(rc, length + rt * 3));
  const cooled = new THREE.Mesh(new THREE.LatheGeometry(points, 32), bellMetal);
  if (!skirt) return { mesh: cooled, height: nozzleHeight(bell) };
  const group = new THREE.Group();
  group.add(cooled);
  const wall: THREE.Vector2[] = [];
  const skirtSteps = 24;
  for (let i = skirtSteps; i >= 0; i--) wall.push(at(top + ((1 - top) * i) / skirtSteps));
  group.add(new THREE.Mesh(new THREE.LatheGeometry(wall, 48), skirt.material));
  return { mesh: group, height: nozzleHeight(bell) };
}

export function exitAt(parent: THREE.Object3D, x: number, y: number, z: number): THREE.Object3D {
  const anchor = new THREE.Object3D();
  anchor.position.set(x, y, z);
  parent.add(anchor);
  return anchor;
}

/** What a stage's engines fire: the main ones, the vacuum engines beside them, or a strap-on's. */
export type PlumeSource = 'core' | 'vacuum' | 'strapOn';

/**
 * Where a plume hangs (a nozzle's exit plane, in its stage's frame) and how many nozzles it draws
 * with `lit` of its source's engines burning: one, a cluster merged into one jet, or none.
 */
export interface NozzleExit {
  anchor: THREE.Object3D;
  source: PlumeSource;
  /** Index into the run's exhausts. */
  exhaust: number;
  nozzles: (lit: number) => number;
}
