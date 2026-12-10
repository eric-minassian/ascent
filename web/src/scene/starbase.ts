// Starbase's Orbital Launch Pad 2: the launch mount over its flame trench, and the integration
// tower beside it, whose two arms ("chopsticks") ride a carriage up and down its face and swing
// shut round a stage coming home to catch it. The vehicle stands at the origin, x east, z south.
import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { Pad } from '../sim/types.ts';
import { apron, concrete, toward, towerSide } from './sites.ts';

/** The tower: about 146 m of square steel lattice, stacked in prefabricated sections. */
const TOWER_HEIGHT = 146;
const TOWER_WIDTH = 12;
const SECTION = 9;
/** From the mount's centre to the tower's, m: the arms reach across from there. */
const TOWER_DISTANCE = 24;
/** The arms: pivots this far either side of the tower's centreline, this long, wide and deep. */
const ARM_PIVOT = 6;
const ARM_LENGTH = 28;
const ARM_WIDTH = 2;
const ARM_DEPTH = 3;
/** How far each arm swings out from closed, rad. */
const ARM_OPEN = (48 * Math.PI) / 180;
/** The carriage the arms hang from, out from the tower's face. */
const CARRIAGE_DEPTH = 2;
/** The mount's ring round the booster's skirt, its clamps, and its height over the deck, m. */
const MOUNT_INNER = 5.1;
const MOUNT_OUTER = 8.5;
const MOUNT_HEIGHT = 1.1;
const CLAMPS = 20;

const towerSteel = new THREE.MeshStandardMaterial({ color: 0x74777b, roughness: 0.62, metalness: 0.55 });
const armSteel = new THREE.MeshStandardMaterial({ color: 0x9da0a4, roughness: 0.5, metalness: 0.5 });
const darkSteel = new THREE.MeshStandardMaterial({ color: 0x3a3c3f, roughness: 0.65, metalness: 0.6 });

/** A box from a to b (centre line), `w` by `h` across. */
function member(a: THREE.Vector3, b: THREE.Vector3, w: number, h = w): THREE.BufferGeometry {
  const d = new THREE.Vector3().subVectors(b, a);
  const geometry = new THREE.BoxGeometry(w, h, d.length());
  const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), d.clone().normalize());
  return geometry.applyQuaternion(q).translate((a.x + b.x) / 2, (a.y + b.y) / 2, (a.z + b.z) / 2);
}

function merged(parts: THREE.BufferGeometry[]): THREE.BufferGeometry {
  const geometry = mergeGeometries(parts);
  for (const p of parts) p.dispose();
  return geometry;
}

/** The lattice: corner legs, girts at every section and X-bracing on every face, centred on the origin. */
function lattice(): THREE.BufferGeometry {
  const parts: THREE.BufferGeometry[] = [];
  const h = TOWER_WIDTH / 2;
  const corners = [
    [-h, -h],
    [h, -h],
    [h, h],
    [-h, h],
  ] as const;
  const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
  for (const [x, z] of corners) parts.push(member(v(x, 0, z), v(x, TOWER_HEIGHT, z), 1.1));
  const sections = Math.round(TOWER_HEIGHT / SECTION);
  const step = TOWER_HEIGHT / sections;
  for (let s = 0; s <= sections; s++) {
    const y = s * step;
    for (let c = 0; c < 4; c++) {
      const [x0, z0] = corners[c] ?? corners[0];
      const [x1, z1] = corners[(c + 1) % 4] ?? corners[0];
      parts.push(member(v(x0, y, z0), v(x1, y, z1), 0.6));
      if (s < sections) {
        parts.push(member(v(x0, y, z0), v(x1, y + step, z1), 0.4));
        parts.push(member(v(x1, y, z1), v(x0, y + step, z0), 0.4));
      }
    }
  }
  // The lightning mast on top.
  parts.push(member(v(0, TOWER_HEIGHT, 0), v(0, TOWER_HEIGHT + 14, 0), 0.35));
  parts.push(member(v(-h, TOWER_HEIGHT, 0), v(h, TOWER_HEIGHT, 0), 0.8));
  parts.push(member(v(0, TOWER_HEIGHT, -h), v(0, TOWER_HEIGHT, h), 0.8));
  return merged(parts);
}

/**
 * One arm, its pivot at the origin reaching out along +z: a box truss of four chords braced on its
 * sides, with the rail along its inner top edge (toward −x × `side`) that a stage's catch fittings
 * come to rest on.
 */
function arm(side: number): THREE.BufferGeometry {
  const parts: THREE.BufferGeometry[] = [];
  const w = ARM_WIDTH / 2;
  const d = ARM_DEPTH / 2;
  const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
  for (const x of [-w, w])
    for (const y of [-d, d]) parts.push(member(v(x, y, 0), v(x, y * (1 - 0.3), ARM_LENGTH), 0.45));
  const bays = 12;
  for (let i = 0; i < bays; i++) {
    const z0 = (i / bays) * ARM_LENGTH;
    const z1 = ((i + 1) / bays) * ARM_LENGTH;
    const taper = (z: number) => 1 - (0.3 * z) / ARM_LENGTH;
    for (const x of [-w, w]) {
      parts.push(member(v(x, -d * taper(z0), z0), v(x, d * taper(z0), z0), 0.3));
      parts.push(member(v(x, -d * taper(z0), z0), v(x, d * taper(z1), z1), 0.25));
    }
    parts.push(member(v(-w, d * taper(z0), z0), v(w, d * taper(z0), z0), 0.25));
    parts.push(member(v(-w, -d * taper(z0), z0), v(w, -d * taper(z0), z0), 0.25));
  }
  // The rail, and the root fitting at the pivot.
  parts.push(
    member(v(-side * (w - 0.2), d + 0.3, 1.5), v(-side * (w - 0.2), d * 0.7 + 0.3, ARM_LENGTH - 0.5), 0.6, 0.5),
  );
  parts.push(new THREE.BoxGeometry(ARM_WIDTH + 0.6, ARM_DEPTH + 0.6, 2.5).translate(0, 0, 0.8));
  return merged(parts);
}

/** A launch and catch tower and, at a launch site, the mount the stack stands on. */
export class LaunchTower {
  readonly group = new THREE.Group();
  private readonly carriage = new THREE.Group();
  private readonly arms: [THREE.Group, THREE.Group];

  /** `mount`: the launch mount and its pad round the origin, as `pad` lays out the trench. */
  constructor(pad: Pad | undefined, mount: boolean) {
    const g = this.group;
    const side = towerSide(pad);
    if (mount) g.add(apron(pad, 90));
    else {
      const slab = new THREE.Mesh(new THREE.BoxGeometry(60, 4, 60), concrete);
      slab.position.y = -1.75;
      g.add(slab);
    }
    if (mount) g.add(this.mount());

    // Everything of the tower's is built with the tower due north of the mount (−z), then turned.
    const tower = new THREE.Group();
    tower.rotation.y = -THREE.MathUtils.degToRad(side);
    const toward0 = toward(0, TOWER_DISTANCE);
    const frame = new THREE.Mesh(lattice(), towerSteel);
    frame.position.copy(toward0);
    const footing = new THREE.Mesh(new THREE.BoxGeometry(TOWER_WIDTH + 6, 3, TOWER_WIDTH + 6), concrete);
    footing.position.copy(toward0).setY(-0.5);
    tower.add(frame, footing);

    // The carriage on the tower's face toward the mount, and the arms pivoting from it.
    const face = -(TOWER_DISTANCE - TOWER_WIDTH / 2);
    const block = new THREE.Mesh(
      new THREE.BoxGeometry(2 * ARM_PIVOT + ARM_WIDTH + 1, ARM_DEPTH + 5, CARRIAGE_DEPTH),
      darkSteel,
    );
    block.position.set(0, 0, face + CARRIAGE_DEPTH / 2);
    this.carriage.add(block);
    const pivotZ = face + CARRIAGE_DEPTH;
    const make = (s: number) => {
      const hinge = new THREE.Group();
      hinge.position.set(s * ARM_PIVOT, 0, pivotZ);
      hinge.add(new THREE.Mesh(arm(s), armSteel));
      this.carriage.add(hinge);
      return hinge;
    };
    this.arms = [make(1), make(-1)];
    tower.add(this.carriage);
    g.add(tower);
    this.setArms(TOWER_HEIGHT * 0.6, 0);
  }

  /** The ring the booster's skirt sits in, with the clamps that hold it down until release. */
  private mount(): THREE.Group {
    const g = new THREE.Group();
    const ring = new THREE.LatheGeometry(
      [
        new THREE.Vector2(MOUNT_INNER, MOUNT_HEIGHT),
        new THREE.Vector2(MOUNT_INNER, 0),
        new THREE.Vector2(MOUNT_OUTER, 0),
        new THREE.Vector2(MOUNT_OUTER, MOUNT_HEIGHT),
        new THREE.Vector2(MOUNT_INNER, MOUNT_HEIGHT),
      ],
      96,
    );
    g.add(new THREE.Mesh(ring, darkSteel));
    const clamps: THREE.BufferGeometry[] = [];
    for (let i = 0; i < CLAMPS; i++) {
      const a = ((i + 0.5) / CLAMPS) * Math.PI * 2;
      clamps.push(new THREE.BoxGeometry(0.9, 1.4, 1.2).translate(0, MOUNT_HEIGHT + 0.7, MOUNT_INNER - 0.2).rotateY(a));
    }
    g.add(new THREE.Mesh(merged(clamps), towerSteel));
    return g;
  }

  /**
   * Sets the arms at `height` (m over the pad, where their rails take a stage's catch fittings) and
   * `closed` of the way shut round the vehicle at the origin, from 0 (swung wide) to 1.
   */
  setArms(height: number, closed: number): void {
    const top = Math.min(Math.max(height, ARM_DEPTH + 4), TOWER_HEIGHT - 6);
    this.carriage.position.y = top - ARM_DEPTH / 2 - 0.3;
    const open = ARM_OPEN * (1 - Math.min(Math.max(closed, 0), 1));
    this.arms[0].rotation.y = open;
    this.arms[1].rotation.y = -open;
  }
}
