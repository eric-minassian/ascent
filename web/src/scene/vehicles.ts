// Vehicle models built from the simulator's parts list: stages, fairings, strap-ons, satellites and
// capsules stacked along +y (the vehicle's long axis), on bell nozzles sized from each engine's own
// nozzle, with the exhaust plume each fires.
import * as THREE from 'three';
import type { BodyInfo, Exhaust, Part } from '../sim/types.ts';
import { engineLayout } from './layout.ts';
import { Plume } from './plume.ts';
import { SkirtGlow } from './skirt.ts';
import type { DepthUniforms } from './sky/pipeline.ts';

const white = new THREE.MeshStandardMaterial({ color: 0xf2f2f0, roughness: 0.55, metalness: 0.05 });
const soot = new THREE.MeshStandardMaterial({ color: 0x2a2a2c, roughness: 0.7, metalness: 0.2 });
const black = new THREE.MeshStandardMaterial({ color: 0x141416, roughness: 0.6, metalness: 0.1 });
const metal = new THREE.MeshStandardMaterial({ color: 0x8b8d92, roughness: 0.35, metalness: 0.8 });
/** Nozzles, seen from inside as well as out. */
const bellMetal = new THREE.MeshStandardMaterial({
  color: 0x5d5f63,
  roughness: 0.45,
  metalness: 0.85,
  side: THREE.DoubleSide,
});
const panel = new THREE.MeshStandardMaterial({ color: 0x1d2b4a, roughness: 0.35, metalness: 0.6 });
const satBody = new THREE.MeshStandardMaterial({ color: 0xc9ccd1, roughness: 0.4, metalness: 0.6 });
const whiteTwoSided = new THREE.MeshStandardMaterial({
  color: 0xf2f2f0,
  roughness: 0.55,
  metalness: 0.05,
  side: THREE.DoubleSide,
});

function ogive(radius: number, length: number, phiLength = Math.PI * 2): THREE.BufferGeometry {
  // Tangent ogive with a short cylindrical base, as payload fairings are.
  const points: THREE.Vector2[] = [];
  const cyl = length * 0.35;
  const nose = length - cyl;
  const rho = (radius * radius + nose * nose) / (2 * radius);
  points.push(new THREE.Vector2(0.0001, 0));
  points.push(new THREE.Vector2(radius, 0));
  points.push(new THREE.Vector2(radius, cyl));
  const steps = 24;
  for (let i = 1; i <= steps; i++) {
    const y = (nose * i) / steps;
    const r = Math.sqrt(Math.max(0, rho * rho - y * y)) + radius - rho;
    points.push(new THREE.Vector2(Math.max(r, 0.0001), cyl + y));
  }
  return new THREE.LatheGeometry(points, 48, 0, phiLength);
}

/** A nozzle's size: exit radius (m) and exit-to-throat area ratio. */
interface Bell {
  exitRadius: number;
  expansion: number;
}

/** The bell an engine's exhaust leaves, or one sized to the stage for a part without one. */
function bellOf(exhaust: Exhaust | undefined, stageRadius: number): Bell {
  return exhaust
    ? { exitRadius: exhaust.exitDiameter / 2, expansion: exhaust.expansion }
    : { exitRadius: stageRadius * 0.3, expansion: 16 };
}

/**
 * A bell nozzle with its exit plane at y = 0 and the throat and chamber above: an 80% bell (the
 * length of a 15° cone of the same expansion, as Rao's contours are), its wall opening from the
 * throat as a parabola to an exit angle of about 10°, under a chamber of three times the throat's
 * area; the simulator's skirt model (crates/sim/src/skirt.rs) works on the same contour. With a
 * `skirt`, the wall below where it hangs is that. Returns it and its height.
 */
function nozzle(bell: Bell, skirt: SkirtGlow | null): { mesh: THREE.Object3D; height: number } {
  const re = bell.exitRadius;
  const rt = throatRadius(bell);
  const length = (0.8 * (re - rt)) / Math.tan((15 * Math.PI) / 180);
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
  if (!skirt) return { mesh: cooled, height: length + rt * 3 };
  const group = new THREE.Group();
  group.add(cooled);
  const wall: THREE.Vector2[] = [];
  const skirtSteps = 24;
  for (let i = skirtSteps; i >= 0; i--) wall.push(at(top + ((1 - top) * i) / skirtSteps));
  group.add(new THREE.Mesh(new THREE.LatheGeometry(wall, 48), skirt.material));
  return { mesh: group, height: length + rt * 3 };
}

function throatRadius(bell: Bell): number {
  return bell.exitRadius / Math.sqrt(Math.max(bell.expansion, 1.5));
}

/** Where a nozzle's exit plane is, in its stage's frame; the plume hangs from it. */
interface NozzleExit {
  anchor: THREE.Object3D;
  /** Of the stage's nozzles, which this is (−1 for a whole cluster fired as one). */
  index: number;
}

/** Past this many nozzles their jets merge within a few metres: one plume of their combined exit. */
const MERGED = 5;

/**
 * A stage's nozzles under its base, each with its exit plane at its height below; `exits` (for the
 * stage that's firing) collects where the plumes hang from.
 */
function engines(
  g: THREE.Group,
  part: Part,
  exhaust: Exhaust | undefined,
  exits: NozzleExit[] | null,
  skirts: SkirtSlot[],
): void {
  const r = part.diameter / 2;
  const bell = bellOf(exhaust, r);
  const n = Math.max(1, part.engines) * (exhaust?.chambers ?? 1);
  const layout = engineLayout(n, r, bell.exitRadius);
  const skirt = exhaust?.skirt && part.exhaust !== null ? new SkirtGlow(exhaust.skirt, throatRadius(bell)) : null;
  if (skirt && part.exhaust !== null) skirts.push({ glow: skirt, exhaust: part.exhaust });
  let height = 0;
  layout.forEach(([x, z], index) => {
    const { mesh, height: h } = nozzle(bell, skirt);
    mesh.position.set(x, -h, z);
    g.add(mesh);
    height = h;
    if (exits && n < MERGED) exits.push({ anchor: exitAt(g, x, -h, z), index });
  });
  if (exits && n >= MERGED) exits.push({ anchor: exitAt(g, 0, -height, 0), index: -1 });
}

function exitAt(parent: THREE.Object3D, x: number, y: number, z: number): THREE.Object3D {
  const anchor = new THREE.Object3D();
  anchor.position.set(x, y, z);
  parent.add(anchor);
  return anchor;
}

interface StageOptions {
  /** A first stage (sooty, with its engine cluster) rather than an upper stage. */
  booster: boolean;
  /** Landing legs and grid fins, for a booster flown back. */
  recoverable: boolean;
  /** The black interstage at a first stage's top; a side booster has its nose cone there. */
  interstage: boolean;
  exhaust: Exhaust | undefined;
  /** Where the plumes go, for the stage that's firing. */
  exits: NozzleExit[] | null;
  /** Collects the stage's radiatively cooled skirts. */
  skirts: SkirtSlot[];
}

function stageMesh(part: Part, options: StageOptions, legs: THREE.Object3D[]): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  const body = new THREE.Mesh(new THREE.CylinderGeometry(r, r, part.length, 40), white);
  body.position.y = part.length / 2;
  g.add(body);
  if (options.booster) {
    const bandLength = options.interstage ? Math.min(6.5, part.length * 0.14) : 0;
    if (options.interstage) {
      const band = new THREE.Mesh(new THREE.CylinderGeometry(r * 1.002, r * 1.002, bandLength, 40), black);
      band.position.y = part.length - bandLength / 2;
      g.add(band);
    }
    const sooty = new THREE.Mesh(new THREE.CylinderGeometry(r * 1.001, r * 1.001, part.length * 0.12, 40), soot);
    sooty.position.y = part.length * 0.06;
    g.add(sooty);
    if (options.recoverable) {
      for (let i = 0; i < 4; i++) {
        const a = (i / 4) * Math.PI * 2 + Math.PI / 4;
        // Grid fins near the top, folded flat until the stage separates.
        const fin = new THREE.Mesh(new THREE.BoxGeometry(r * 0.9, r * 0.7, 0.15), black);
        fin.position.set(Math.cos(a) * (r + r * 0.45), part.length - bandLength - 0.8, Math.sin(a) * (r + r * 0.45));
        fin.rotation.y = -a + Math.PI / 2;
        g.add(fin);
        // Legs hinge at the base; `setLegs` swings them out for landing.
        const hinge = new THREE.Group();
        hinge.position.set(Math.cos(a) * r, 1.0, Math.sin(a) * r);
        hinge.rotation.y = -a;
        const legLength = part.length * 0.2;
        const leg = new THREE.Mesh(new THREE.BoxGeometry(0.5, legLength, 0.9), black);
        leg.position.y = legLength / 2;
        hinge.add(leg);
        g.add(hinge);
        legs.push(hinge);
      }
    }
  }
  engines(g, part, options.exhaust, options.exits, options.skirts);
  return g;
}

/**
 * Strap-ons round the core (or one on its own); `exits` collects where their plumes hang. A solid
 * is a tube on one nozzle; a liquid booster is a first stage of its own under a nose cone, its
 * engine cluster under it and, built to fly back, its legs (into `legs`) and grid fins.
 */
function sideBoosters(
  part: Part,
  coreRadius: number | null,
  exhaust: Exhaust | undefined,
  exits: NozzleExit[] | null,
  recoverable: boolean,
  skirts: SkirtSlot[],
  legs: THREE.Object3D[],
): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  for (let i = 0; i < part.count; i++) {
    const a = (i / part.count) * Math.PI * 2;
    const b = new THREE.Group();
    if (part.engines > 1) {
      // Falcon Heavy's are Falcon 9 first stages under an ogive about 1.5 diameters long.
      const noseLength = Math.min(part.diameter * 1.5, part.length * 0.2);
      const body = { ...part, length: part.length - noseLength, count: 1 };
      b.add(stageMesh(body, { booster: true, recoverable, interstage: false, exhaust, exits, skirts }, legs));
      const nose = new THREE.Mesh(ogive(r, noseLength), white);
      nose.position.y = body.length;
      b.add(nose);
    } else {
      const tube = new THREE.Mesh(new THREE.CylinderGeometry(r, r, part.length * 0.9, 24), white);
      tube.position.y = part.length * 0.45;
      const nose = new THREE.Mesh(new THREE.ConeGeometry(r, part.length * 0.1, 24), white);
      nose.position.y = part.length * 0.95;
      b.add(tube, nose);
      const { mesh, height } = nozzle(bellOf(exhaust, r * 0.8), null);
      mesh.position.y = -height;
      b.add(mesh);
      if (exits) exits.push({ anchor: exitAt(b, 0, -height, 0), index: i });
    }
    // A detached booster flies on its own, centred on its own axis.
    if (coreRadius !== null) b.position.set(Math.cos(a) * (coreRadius + r), 0, Math.sin(a) * (coreRadius + r));
    g.add(b);
  }
  return g;
}

function payloadStack(part: Part): THREE.Group {
  const g = new THREE.Group();
  const w = part.diameter;
  const layers = Math.max(1, Math.round(part.length / 0.35));
  const h = part.length / layers;
  for (let i = 0; i < layers; i++) {
    const slab = new THREE.Mesh(new THREE.BoxGeometry(w, h * 0.92, w * 0.66), i % 2 ? satBody : metal);
    slab.position.y = h * (i + 0.5);
    g.add(slab);
  }
  return g;
}

function satellite(part: Part): THREE.Group {
  const g = new THREE.Group();
  const body = new THREE.Mesh(new THREE.BoxGeometry(part.diameter, 0.3, part.length), satBody);
  g.add(body);
  // A solar array to each side, about as large as the satellite is long.
  for (const s of [-1, 1]) {
    const arr = new THREE.Mesh(new THREE.BoxGeometry(part.diameter * 3.2, 0.04, part.length * 0.9), panel);
    arr.position.x = s * (part.diameter * 0.5 + part.diameter * 1.6 + 0.3);
    g.add(arr);
  }
  return g;
}

/**
 * A crew or cargo capsule on its trunk, base at y = 0, in Dragon's proportions: the trunk takes
 * the lower 45% (solar cells round half of it, four fins at its foot), the capsule's sidewall
 * narrows to 55% of its base over the next 38%, and the nose cone caps it.
 */
function capsule(part: Part): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  const trunkLength = part.length * 0.45;
  const bodyLength = part.length * 0.38;
  const noseLength = part.length - trunkLength - bodyLength;
  const top = r * 0.55;
  const trunkRadius = r * 0.925;
  const trunk = new THREE.Mesh(new THREE.CylinderGeometry(trunkRadius, trunkRadius, trunkLength, 40), white);
  trunk.position.y = trunkLength / 2;
  const cells = new THREE.Mesh(
    new THREE.CylinderGeometry(trunkRadius * 1.01, trunkRadius * 1.01, trunkLength * 0.7, 40, 1, true, 0, Math.PI),
    panel,
  );
  cells.position.y = trunkLength * 0.55;
  g.add(trunk, cells);
  for (let i = 0; i < 4; i++) {
    const a = (i / 4) * Math.PI * 2 + Math.PI / 4;
    const fin = new THREE.Mesh(new THREE.BoxGeometry(r * 0.35, trunkLength * 0.3, 0.08), white);
    fin.position.set(
      Math.cos(a) * (trunkRadius + r * 0.17),
      trunkLength * 0.15,
      Math.sin(a) * (trunkRadius + r * 0.17),
    );
    fin.rotation.y = -a;
    g.add(fin);
  }
  const shield = new THREE.Mesh(new THREE.CylinderGeometry(r, r, 0.15, 48), black);
  shield.position.y = trunkLength + 0.075;
  const body = new THREE.Mesh(new THREE.CylinderGeometry(top, r, bodyLength, 48), white);
  body.position.y = trunkLength + bodyLength / 2;
  const nose = new THREE.Mesh(
    new THREE.SphereGeometry(top, 32, 12, 0, Math.PI * 2, 0, Math.PI / 2).scale(1, noseLength / top, 1),
    white,
  );
  nose.position.y = trunkLength + bodyLength;
  g.add(shield, body, nose);
  return g;
}

/** A plume and what feeds it: the core's engines (one nozzle of them, or the cluster) or a strap-on. */
export interface PlumeSlot {
  plume: Plume;
  source: 'core' | 'strapOn';
  /** Which of the core's nozzles, or −1 for a cluster as one. */
  index: number;
  /** Nozzles on each engine. */
  chambers: number;
  /** Engines on the part it hangs from: a strap-on's whole cluster feeds its plume. */
  engines: number;
}

/** A stage's nozzle skirts and the exhaust (an index into the run's) whose wall record lights them. */
export interface SkirtSlot {
  glow: SkirtGlow;
  exhaust: number;
}

export interface VehicleModel {
  group: THREE.Group;
  plumes: PlumeSlot[];
  skirts: SkirtSlot[];
  /** Hinges of the landing legs, if any. */
  legs: THREE.Object3D[];
  /** Length along the long axis (for camera distance). */
  length: number;
  radius: number;
}

/**
 * Builds the model for a body's parts at one point in its flight. `booster` marks a body that is a
 * first stage (or strap-on) on its own; `recoverable` adds legs and grid fins to it, and
 * `strapOnsReturn` to the strap-ons on a stack. Its plumes are those of the lowest stage (the one
 * that fires) and of any strap-ons, drawn against the scene's `depth`.
 */
export function buildModel(
  parts: Part[],
  exhausts: Exhaust[],
  depth: DepthUniforms,
  booster: boolean,
  recoverable: boolean,
  strapOnsReturn: boolean,
): VehicleModel {
  const group = new THREE.Group();
  const legs: THREE.Object3D[] = [];
  const skirts: SkirtSlot[] = [];
  let y = 0;
  const core = parts.filter((p) => p.kind === 'stage');
  const coreRadius = core[0] ? core[0].diameter / 2 : null;
  let radius = coreRadius ?? 1;
  let stageIndex = 0;
  const exhaustOf = (part: Part) => (part.exhaust === null ? undefined : exhausts[part.exhaust]);
  const slots: { exit: NozzleExit; source: 'core' | 'strapOn'; part: Part }[] = [];
  const take = (exits: NozzleExit[], source: 'core' | 'strapOn', part: Part) => {
    for (const exit of exits) slots.push({ exit, source, part });
  };
  for (const part of parts) {
    switch (part.kind) {
      case 'sideBoosters': {
        // Attached, they fire alongside the core; dropped, one flies alone as its own core.
        const exits: NozzleExit[] = [];
        group.add(sideBoosters(part, coreRadius, exhaustOf(part), exits, strapOnsReturn, skirts, legs));
        take(exits, coreRadius === null ? 'core' : 'strapOn', part);
        if (coreRadius === null) {
          y = part.length;
          radius = part.diameter / 2;
        }
        break;
      }
      case 'stage': {
        // In a full stack the first stage is the booster; a lone stage is whatever the body is.
        const isBooster = core.length > 1 ? stageIndex === 0 : booster;
        const exits: NozzleExit[] = [];
        const m = stageMesh(
          part,
          {
            booster: isBooster,
            recoverable: isBooster && recoverable,
            interstage: true,
            exhaust: exhaustOf(part),
            exits: stageIndex === 0 ? exits : null,
            skirts,
          },
          legs,
        );
        take(exits, 'core', part);
        m.position.y = y;
        group.add(m);
        y += part.length;
        stageIndex++;
        break;
      }
      case 'fairing': {
        const m = new THREE.Mesh(ogive(part.diameter / 2, part.length), white);
        m.position.y = y;
        group.add(m);
        y += part.length;
        break;
      }
      case 'fairingHalf': {
        const m = new THREE.Mesh(ogive(part.diameter / 2, part.length, Math.PI), whiteTwoSided);
        m.position.y = -part.length / 2;
        group.add(m);
        y = part.length / 2;
        radius = part.diameter / 2;
        break;
      }
      case 'payload': {
        const m = payloadStack(part);
        m.position.y = y;
        group.add(m);
        y += part.length;
        break;
      }
      case 'satellite': {
        group.add(satellite(part));
        y = part.length;
        radius = part.diameter;
        break;
      }
      case 'capsule': {
        const m = capsule(part);
        m.position.y = y;
        group.add(m);
        y += part.length;
        if (coreRadius === null) radius = part.diameter / 2;
        break;
      }
    }
  }
  // Stand the model on its lowest point (the nozzles hang below the stage's base).
  const bounds = new THREE.Box3().setFromObject(group);
  if (Number.isFinite(bounds.min.y)) for (const child of group.children) child.position.y -= bounds.min.y;
  y -= Math.min(0, bounds.min.y);
  // Paint and metal throw and take shadows; the exhaust is light, not matter in the way.
  group.traverse((o) => {
    if (o instanceof THREE.Mesh) o.castShadow = o.receiveShadow = true;
  });
  const plumes: PlumeSlot[] = [];
  for (const { exit, source, part } of slots) {
    const exhaust = exhaustOf(part);
    if (!exhaust) continue;
    const plume = new Plume(exhaust, part.propellant ?? (source === 'strapOn' ? 'solid' : 'kerolox'), depth);
    exit.anchor.add(plume.mesh);
    plumes.push({ plume, source, index: exit.index, chambers: exhaust.chambers, engines: Math.max(1, part.engines) });
  }
  return { group, plumes, skirts, legs, length: Math.max(y, 1), radius };
}

/** Frees a model's buffers and its plumes' materials. */
export function disposeModel(model: VehicleModel): void {
  // The plumes share one geometry.
  const plumes = new Set<THREE.Object3D>(model.plumes.map((p) => p.plume.mesh));
  model.group.traverse((o) => {
    if (o instanceof THREE.Mesh && o.geometry instanceof THREE.BufferGeometry && !plumes.has(o)) o.geometry.dispose();
  });
  for (const { plume } of model.plumes) plume.dispose();
  for (const { glow } of model.skirts) glow.dispose();
}

/** Swings the landing legs out: 0 folded up against the body, 1 down and out at 30° from the axis. */
export function setLegs(model: VehicleModel, deployed: number): void {
  for (const hinge of model.legs) hinge.rotation.z = -deployed * (Math.PI * (150 / 180));
}

export function shapeAt(body: BodyInfo, t: number): number {
  let index = 0;
  body.shapes.forEach((s, i) => {
    if (t >= s.from) index = i;
  });
  return index;
}
