// Ground objects: the launch pad with its tower, and the drone ship or landing zone (Starbase's
// pad and catch tower are in starbase.ts).
import * as THREE from 'three';
import { geodeticToEcef } from '../sim/geo.ts';
import type { Vec3 } from '../sim/track.ts';
import type { Pad } from '../sim/types.ts';

export const concrete = new THREE.MeshStandardMaterial({ color: 0x9a9890, roughness: 0.95 });
const steel = new THREE.MeshStandardMaterial({ color: 0x6b6f76, roughness: 0.6, metalness: 0.4 });
const deck = new THREE.MeshStandardMaterial({ color: 0x4b4d50, roughness: 0.8, metalness: 0.3 });
const hull = new THREE.MeshStandardMaterial({ color: 0x23252a, roughness: 0.7, metalness: 0.3 });
const marking = new THREE.MeshStandardMaterial({ color: 0xf2f2f0, roughness: 0.8 });

/** Places `object` on the surface with x east, y up and z south. */
export function placeOnSurface(object: THREE.Object3D, latDeg: number, lonDeg: number, alt: number): void {
  const p: Vec3 = geodeticToEcef(latDeg, lonDeg, alt);
  object.position.set(p[0], p[1], p[2]);
  const lat = THREE.MathUtils.degToRad(latDeg);
  const lon = THREE.MathUtils.degToRad(lonDeg);
  const up = new THREE.Vector3(Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat));
  const east = new THREE.Vector3(-Math.sin(lon), Math.cos(lon), 0);
  const south = new THREE.Vector3().crossVectors(east, up);
  object.quaternion.setFromRotationMatrix(new THREE.Matrix4().makeBasis(east, up, south));
}

/** Azimuth (deg from north) to a point on a pad, x east and z south. */
export function toward(deg: number, distance: number): THREE.Vector3 {
  const a = THREE.MathUtils.degToRad(deg);
  return new THREE.Vector3(Math.sin(a) * distance, 0, -Math.cos(a) * distance);
}

/**
 * A pad apron with its flame trench, the vehicle standing at the origin: the opening under the
 * engines and the trench from it to each exit, as `pad` lays them out; a plain deck without one.
 * `reach` is the least half-width of the apron, m.
 */
export function apron(pad: Pad | undefined, reach = 70): THREE.Group {
  const g = new THREE.Group();
  const exits = pad?.exits ?? [];
  const half = Math.max(reach, ...exits.map((e) => e.distance + e.width));
  // Stands a little proud of the ground so the two surfaces don't fight over depth.
  const slab = new THREE.Mesh(new THREE.BoxGeometry(2 * half, 4, 2 * half), concrete);
  slab.position.y = -1.75;
  g.add(slab);
  if (pad?.opening) {
    const opening = new THREE.Mesh(new THREE.BoxGeometry(pad.opening, 0.2, pad.opening), hull);
    opening.position.y = 0.3;
    g.add(opening);
    for (const e of exits) {
      const trench = new THREE.Mesh(new THREE.BoxGeometry(e.width, 0.2, e.distance), hull);
      trench.position.copy(toward(e.azimuthDeg, e.distance / 2)).setY(0.3);
      trench.rotation.y = Math.PI - THREE.MathUtils.degToRad(e.azimuthDeg);
      g.add(trench);
    }
  }
  return g;
}

/** The side of the pad (deg from north) farthest from where its trench takes the exhaust, for a tower. */
export function towerSide(pad: Pad | undefined): number {
  const exits = pad?.exits ?? [];
  const clearance = (deg: number) =>
    Math.min(180, ...exits.map((e) => Math.abs(((deg - e.azimuthDeg + 540) % 360) - 180)));
  return [0, 45, 90, 135, 180, 225, 270, 315].reduce((best, deg) => (clearance(deg) > clearance(best) ? deg : best));
}

/**
 * A pad apron with its flame trench (see `apron`) and a service tower beside the vehicle, which
 * stands at the origin.
 */
export function createPad(vehicleRadius: number, vehicleLength: number, pad?: Pad): THREE.Group {
  const g = apron(pad);
  const side = towerSide(pad);
  const turn = Math.PI / 2 - THREE.MathUtils.degToRad(side);
  const towerHeight = vehicleLength * 1.1;
  const tower = new THREE.Mesh(new THREE.BoxGeometry(7, towerHeight, 7), steel);
  tower.position.copy(toward(side, vehicleRadius + 12)).setY(towerHeight / 2);
  tower.rotation.y = turn;
  g.add(tower);
  // The crew/umbilical arm reaching across to the upper part of the stack.
  const arm = new THREE.Mesh(new THREE.BoxGeometry(10, 2, 2.5), steel);
  arm.position.copy(toward(side, vehicleRadius + 4.5)).setY(towerHeight * 0.82);
  arm.rotation.y = turn;
  g.add(arm);
  return g;
}

/** An autonomous drone ship: a barge with blast walls and a landing circle. */
export function createDroneShip(): THREE.Group {
  const g = new THREE.Group();
  const barge = new THREE.Mesh(new THREE.BoxGeometry(52, 6, 91), hull);
  barge.position.y = -3;
  g.add(barge);
  const top = new THREE.Mesh(new THREE.BoxGeometry(52, 0.4, 91), deck);
  top.position.y = 0.2;
  g.add(top);
  const ring = new THREE.Mesh(new THREE.RingGeometry(13, 14.5, 64).rotateX(-Math.PI / 2), marking);
  ring.position.y = 0.45;
  g.add(ring);
  for (const z of [-44, 44]) {
    const wall = new THREE.Mesh(new THREE.BoxGeometry(52, 7, 1.5), hull);
    wall.position.set(0, 3.5, z);
    g.add(wall);
  }
  return g;
}

/** A landing zone: a concrete circle with its marking. */
export function createLandingZone(): THREE.Group {
  const g = new THREE.Group();
  // Proud of the ground, as the pad's apron is, so the two surfaces don't fight over depth.
  const slab = new THREE.Mesh(new THREE.CylinderGeometry(45, 45, 2, 64), concrete);
  slab.position.y = -0.75;
  g.add(slab);
  const ring = new THREE.Mesh(new THREE.RingGeometry(26, 28, 64).rotateX(-Math.PI / 2), marking);
  ring.position.y = 0.3;
  g.add(ring);
  return g;
}
