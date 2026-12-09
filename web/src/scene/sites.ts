// Ground objects: the launch pad with its tower, and the drone ship or landing zone.
import * as THREE from 'three';
import { geodeticToEcef } from '../sim/geo.ts';
import type { Vec3 } from '../sim/track.ts';

const concrete = new THREE.MeshStandardMaterial({ color: 0x9a9890, roughness: 0.95 });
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

/** A pad apron with a service tower beside the vehicle (which stands at the origin). */
export function createPad(vehicleRadius: number, vehicleLength: number): THREE.Group {
  const g = new THREE.Group();
  // Stands a little proud of the ground so the two surfaces don't fight over depth.
  const apron = new THREE.Mesh(new THREE.BoxGeometry(140, 4, 140), concrete);
  apron.position.y = -1.75;
  g.add(apron);
  // The flame trench the exhaust is turned into, beside the vehicle.
  const trench = new THREE.Mesh(new THREE.BoxGeometry(vehicleRadius * 3, 0.2, 40), hull);
  trench.position.set(0, 0.3, -20);
  g.add(trench);
  const towerHeight = vehicleLength * 1.1;
  const tower = new THREE.Mesh(new THREE.BoxGeometry(7, towerHeight, 7), steel);
  tower.position.set(vehicleRadius + 12, towerHeight / 2, 0);
  g.add(tower);
  // The crew/umbilical arm reaching across to the upper part of the stack.
  const arm = new THREE.Mesh(new THREE.BoxGeometry(10, 2, 2.5), steel);
  arm.position.set(vehicleRadius + 4.5, towerHeight * 0.82, 0);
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
