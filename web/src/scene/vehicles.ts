// Vehicle models built from the simulator's parts list: stages, fairings, strap-ons, satellites and
// capsules stacked along +y (the vehicle's long axis), on bell nozzles sized from each engine's own
// nozzle, with the exhaust plume each fires.
import * as THREE from 'three';
import type { BodyInfo, Exhaust, Part } from '../sim/types.ts';
import { bellOf, exitAt, nozzle, type NozzleExit, type PlumeSource, type SkirtSlot } from './nozzles.ts';
import { Plume } from './plume.ts';
import type { DepthUniforms } from './sky/pipeline.ts';
import { engineBay, type FrostSlot, steelStage } from './starship.ts';

export type { SkirtSlot } from './nozzles.ts';

const white = new THREE.MeshStandardMaterial({ color: 0xf2f2f0, roughness: 0.55, metalness: 0.05 });
const soot = new THREE.MeshStandardMaterial({ color: 0x2a2a2c, roughness: 0.7, metalness: 0.2 });
const black = new THREE.MeshStandardMaterial({ color: 0x141416, roughness: 0.6, metalness: 0.1 });
const metal = new THREE.MeshStandardMaterial({ color: 0x8b8d92, roughness: 0.35, metalness: 0.8 });
const panel = new THREE.MeshStandardMaterial({ color: 0x1d2b4a, roughness: 0.35, metalness: 0.6 });
const satBody = new THREE.MeshStandardMaterial({ color: 0xc9ccd1, roughness: 0.4, metalness: 0.6 });
const whiteTwoSided = new THREE.MeshStandardMaterial({
  color: 0xf2f2f0,
  roughness: 0.55,
  metalness: 0.05,
  side: THREE.DoubleSide,
});
// Carbon-fibre composite under a clear coat: the resin-rich surface reflects about 4% diffusely,
// and the coat (n ≈ 1.5) adds its own sharper specular layer over the satin weave.
const carbon = new THREE.MeshPhysicalMaterial({
  color: 0x1c1c1e,
  roughness: 0.5,
  metalness: 0,
  clearcoat: 0.6,
  clearcoatRoughness: 0.2,
});
const carbonTwoSided = carbon.clone();
carbonTwoSided.side = THREE.DoubleSide;

/** A painted or composite hull's skin; bare steel has its own builder. */
const skin = (part: Part, twoSided = false) =>
  part.look.finish === 'carbon' ? (twoSided ? carbonTwoSided : carbon) : twoSided ? whiteTwoSided : white;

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

interface StageOptions {
  /** A first stage (sooty, with its engine cluster) rather than an upper stage. */
  booster: boolean;
  /** Landing legs and grid fins, for a booster flown back. */
  recoverable: boolean;
  /** The black interstage at a first stage's top; a side booster has its nose cone there. */
  interstage: boolean;
  exhausts: Exhaust[];
  /** Where the plumes go, for the stage that's firing. */
  exits: NozzleExit[] | null;
  /** Collects the stage's radiatively cooled skirts. */
  skirts: SkirtSlot[];
}

/** Landing legs hinged at the base, folded up against it; `setLegs` swings them out for landing. */
function landingLegs(g: THREE.Group, part: Part, legs: THREE.Object3D[]): void {
  const r = part.diameter / 2;
  const count = part.look.legs ?? 4;
  for (let i = 0; i < count; i++) {
    const a = (i / count) * Math.PI * 2 + Math.PI / 4;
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

function stageMesh(part: Part, options: StageOptions, legs: THREE.Object3D[]): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  const body = new THREE.Mesh(new THREE.CylinderGeometry(r, r, part.length, 40), skin(part));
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
      const fins = part.look.gridFins ?? 4;
      for (let i = 0; i < fins; i++) {
        const a = (i / fins) * Math.PI * 2 + Math.PI / 4;
        // Grid fins near the top, folded flat until the stage separates.
        const fin = new THREE.Mesh(new THREE.BoxGeometry(r * 0.9, r * 0.7, 0.15), black);
        fin.position.set(Math.cos(a) * (r + r * 0.45), part.length - bandLength - 0.8, Math.sin(a) * (r + r * 0.45));
        fin.rotation.y = -a + Math.PI / 2;
        g.add(fin);
      }
      landingLegs(g, part, legs);
    }
  }
  engineBay(g, part, options.exhausts, 0, options.exits, options.skirts);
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
  exhausts: Exhaust[],
  exits: NozzleExit[] | null,
  recoverable: boolean,
  skirts: SkirtSlot[],
  legs: THREE.Object3D[],
): THREE.Group {
  const exhaust = part.exhaust === null ? undefined : exhausts[part.exhaust];
  const g = new THREE.Group();
  const r = part.diameter / 2;
  for (let i = 0; i < part.count; i++) {
    const a = (i / part.count) * Math.PI * 2;
    const b = new THREE.Group();
    if (part.engines > 1) {
      // Falcon Heavy's are Falcon 9 first stages under an ogive about 1.5 diameters long.
      const noseLength = Math.min(part.diameter * 1.5, part.length * 0.2);
      const body = { ...part, length: part.length - noseLength, count: 1 };
      b.add(stageMesh(body, { booster: true, recoverable, interstage: false, exhausts, exits, skirts }, legs));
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
      if (exits && part.exhaust !== null)
        exits.push({ anchor: exitAt(b, 0, -height, 0), source: 'core', exhaust: part.exhaust, nozzles: () => 1 });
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

/** A plume and what feeds it: the core's engines, its vacuum engines, or a strap-on. */
export interface PlumeSlot {
  plume: Plume;
  source: PlumeSource;
  /** Nozzles it draws when `lit` of its source's engines burn (a strap-on's whenever it does). */
  nozzles: (lit: number) => number;
}

export interface VehicleModel {
  group: THREE.Group;
  plumes: PlumeSlot[];
  skirts: SkirtSlot[];
  /** Materials made for this model alone (the rest are shared). */
  materials: THREE.Material[];
  /** Frost on its stages' tanks, set from the propellant aboard. */
  frost: FrostSlot[];
  /** Hinges of the landing legs, if any. */
  legs: THREE.Object3D[];
  /** Length along the long axis (for camera distance). */
  length: number;
  radius: number;
}

/** What a body is, beyond its parts, that shows on its model. */
export interface ModelOptions {
  /** A first stage (or strap-on, or spent middle stage) on its own. */
  booster: boolean;
  /** The vehicle's first stage, by name: grid fins and the hot-staging ring are its alone. */
  firstStage: string;
  /** Flown back: legs and grid fins. */
  recoverable: boolean;
  /** The strap-ons on a stack fly back. */
  strapOnsReturn: boolean;
  /** The first stage flies back: Super Heavy's grid fins, which never fold, show on the stack too. */
  firstStageReturns: boolean;
  /** The first stage hot-stages, through the vented ring on its top. */
  hotStage: boolean;
}

/**
 * Builds the model for a body's parts at one point in its flight. Its plumes are those of the
 * lowest stage (the one that fires) and of any strap-ons, drawn against the scene's `depth`.
 */
export function buildModel(
  parts: Part[],
  exhausts: Exhaust[],
  depth: DepthUniforms,
  options: ModelOptions,
): VehicleModel {
  const { booster, recoverable, strapOnsReturn } = options;
  const group = new THREE.Group();
  const legs: THREE.Object3D[] = [];
  const skirts: SkirtSlot[] = [];
  const materials: THREE.Material[] = [];
  const frost: FrostSlot[] = [];
  let y = 0;
  const core = parts.filter((p) => p.kind === 'stage');
  const coreRadius = core[0] ? core[0].diameter / 2 : null;
  let radius = coreRadius ?? 1;
  let stageIndex = 0;
  const slots: { exit: NozzleExit; part: Part; strapOn: boolean }[] = [];
  const take = (exits: NozzleExit[], strapOn: boolean, part: Part) => {
    for (const exit of exits) slots.push({ exit, part, strapOn });
  };
  for (const part of parts) {
    switch (part.kind) {
      case 'sideBoosters': {
        // Attached, they fire alongside the core; dropped, one flies alone as its own core.
        const exits: NozzleExit[] = [];
        group.add(sideBoosters(part, coreRadius, exhausts, exits, strapOnsReturn, skirts, legs));
        take(exits, coreRadius !== null, part);
        if (coreRadius === null) {
          y = part.length;
          radius = part.diameter / 2;
        }
        break;
      }
      case 'stage': {
        // In a stack every stage with another on top is a booster to it, interstage and all; a
        // lone stage is whatever the body is.
        const isBooster = core.length > 1 ? stageIndex < core.length - 1 : booster;
        const first = isBooster && part.label === options.firstStage;
        const exits: NozzleExit[] = [];
        const firing = stageIndex === 0 ? exits : null;
        const m =
          part.look.finish === 'stainless'
            ? steelStage(part, {
                booster: isBooster,
                finned: first && (recoverable || (core.length > 1 && options.firstStageReturns)),
                hotStage: first && options.hotStage,
                exhausts,
                exits: firing,
                skirts,
                materials,
                frost,
              })
            : stageMesh(
                part,
                {
                  booster: isBooster,
                  recoverable: first && recoverable,
                  interstage: true,
                  exhausts,
                  exits: firing,
                  skirts,
                },
                legs,
              );
        if (part.look.finish === 'stainless' && first && recoverable && (part.look.legs ?? 4) > 0)
          landingLegs(m, part, legs);
        take(exits, false, part);
        m.position.y = y;
        group.add(m);
        y += part.length;
        stageIndex++;
        break;
      }
      case 'fairing': {
        const m = new THREE.Mesh(ogive(part.diameter / 2, part.length), skin(part));
        m.position.y = y;
        group.add(m);
        y += part.length;
        break;
      }
      case 'fairingHalf': {
        const m = new THREE.Mesh(ogive(part.diameter / 2, part.length, Math.PI), skin(part, true));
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
    if (o instanceof THREE.Mesh) {
      o.castShadow = o.userData.castsNoShadow !== true;
      o.receiveShadow = true;
    }
  });
  const plumes: PlumeSlot[] = [];
  for (const { exit, part, strapOn } of slots) {
    const exhaust = exhausts[exit.exhaust];
    if (!exhaust) continue;
    const plume = new Plume(exhaust, part.propellant ?? (strapOn ? 'solid' : 'kerolox'), depth);
    exit.anchor.add(plume.mesh);
    // An attached strap-on fires all its engines whenever it fires.
    const all = Math.max(1, part.engines);
    plumes.push(
      strapOn
        ? { plume, source: 'strapOn', nozzles: () => exit.nozzles(all) }
        : { plume, source: exit.source, nozzles: exit.nozzles },
    );
  }
  return { group, plumes, skirts, materials, frost, legs, length: Math.max(y, 1), radius };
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
  for (const material of model.materials) material.dispose();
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
