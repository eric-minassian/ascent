// Vehicle models built from the simulator's parts list: stages, fairings, strap-ons, satellites and
// capsules stacked along +y (the vehicle's long axis), with an exhaust plume that grows as the air
// thins and glows as hot as its propellant burns.
import * as THREE from 'three';
import type { BodyInfo, Part, Propellant } from '../sim/types.ts';
import type { Air } from './sky/air.ts';
import { LAYER_GLOW } from './sky/pipeline.ts';

/**
 * What makes each propellant's exhaust visible near the nozzle: the temperature of the emitter and
 * its emissivity across the visible. Alumina droplets from a solid motor's aluminised grain glow
 * almost as a grey body; kerosene's soot glows strongly as it afterburns; methane burns nearly free
 * of soot; and hydrogen's water vapour hardly emits in the visible at all.
 */
const EXHAUST: Record<Propellant, { kelvin: number; emissivity: number }> = {
  solid: { kelvin: 2_400, emissivity: 0.6 },
  kerolox: { kelvin: 1_900, emissivity: 0.4 },
  methalox: { kelvin: 2_000, emissivity: 0.03 },
  hydrolox: { kelvin: 2_500, emissivity: 0.003 },
};

/** Exhaust radiance near the nozzle for each propellant, cd/m², linear sRGB. */
export type ExhaustRadiance = Record<Propellant, THREE.Vector3>;

export function exhaustRadiance(air: Air): ExhaustRadiance {
  const glow = (p: Propellant) =>
    air.blackbody(EXHAUST[p].kelvin, new THREE.Vector3()).multiplyScalar(EXHAUST[p].emissivity);
  return { solid: glow('solid'), kerolox: glow('kerolox'), methalox: glow('methalox'), hydrolox: glow('hydrolox') };
}

/** Largest exposed radiance a plume face may add (two faces overlap; the target holds 6e4). */
const PLUME_CEILING = 2.5e4;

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

function engineBell(radius: number, length: number): THREE.Mesh {
  const m = new THREE.Mesh(new THREE.CylinderGeometry(radius * 0.35, radius, length, 24, 1, true), metal);
  m.position.y = -length / 2;
  return m;
}

/** Engine positions on the base of a stage of radius `r`: a ring with one in the middle. */
function engineLayout(n: number, r: number): [number, number][] {
  if (n <= 1) return [[0, 0]];
  const ring = n <= 4 ? n : n - 1;
  const radius = n <= 4 ? r * 0.42 : r * 0.64;
  const out: [number, number][] = [];
  for (let i = 0; i < ring; i++) {
    const a = (i / ring) * Math.PI * 2;
    out.push([Math.cos(a) * radius, Math.sin(a) * radius]);
  }
  if (ring < n) out.push([0, 0]);
  return out;
}

interface StageOptions {
  /** A first stage (sooty, with its engine cluster) rather than an upper stage with one vacuum bell. */
  booster: boolean;
  /** Landing legs and grid fins, for a booster flown back. */
  recoverable: boolean;
}

function stageMesh(part: Part, options: StageOptions, legs: THREE.Object3D[]): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  const body = new THREE.Mesh(new THREE.CylinderGeometry(r, r, part.length, 40), white);
  body.position.y = part.length / 2;
  g.add(body);
  if (options.booster) {
    const bandLength = Math.min(6.5, part.length * 0.14);
    const band = new THREE.Mesh(new THREE.CylinderGeometry(r * 1.002, r * 1.002, bandLength, 40), black);
    band.position.y = part.length - bandLength / 2;
    g.add(band);
    const sooty = new THREE.Mesh(new THREE.CylinderGeometry(r * 1.001, r * 1.001, part.length * 0.12, 40), soot);
    sooty.position.y = part.length * 0.06;
    g.add(sooty);
    const n = Math.max(1, part.engines);
    const bell = Math.min(r * 0.3, (r * 2.2) / Math.max(3, Math.sqrt(n) * 3));
    for (const [x, z] of engineLayout(n, r)) {
      const e = engineBell(bell, bell * 2.2);
      e.position.x = x;
      e.position.z = z;
      g.add(e);
    }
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
  } else {
    const bell = engineBell(r * 0.5, part.diameter * 0.9);
    g.add(bell);
  }
  return g;
}

function sideBoosters(part: Part, coreRadius: number | null): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  for (let i = 0; i < part.count; i++) {
    const a = (i / part.count) * Math.PI * 2;
    const b = new THREE.Group();
    const tube = new THREE.Mesh(new THREE.CylinderGeometry(r, r, part.length * 0.9, 24), white);
    tube.position.y = part.length * 0.45;
    const nose = new THREE.Mesh(new THREE.ConeGeometry(r, part.length * 0.1, 24), white);
    nose.position.y = part.length * 0.95;
    b.add(tube, nose, engineBell(r * 0.8, 1.5));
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

/**
 * A unit exhaust plume hanging below the nozzles (from y = 0 down to y = −1, radius 1 at the
 * nozzles), brightest at the top and fading out downstream as it cools and mixes; additive blending
 * turns the fade into transparency. At sea level the air pinches it into a column that narrows
 * downstream; its morph target is the near-vacuum shape, fanning out to several times the vehicle's
 * width.
 */
const plumeGeometry = (() => {
  const g = new THREE.CylinderGeometry(1, 0.55, 1, 32, 12, true).translate(0, -0.5, 0);
  const position = g.getAttribute('position');
  const colors = new Float32Array(position.count * 3);
  const vacuum = new Float32Array(position.count * 3);
  for (let i = 0; i < position.count; i++) {
    const f = -position.getY(i);
    colors.fill((1 - f) ** 1.6, i * 3, i * 3 + 3);
    const spread = (1 + 5 * f ** 0.6) / (1 - 0.45 * f);
    vacuum.set([position.getX(i) * spread, position.getY(i), position.getZ(i) * spread], i * 3);
  }
  g.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  g.morphAttributes.position = [new THREE.BufferAttribute(vacuum, 3)];
  return g;
})();

function plumeMaterial(): THREE.MeshBasicMaterial {
  return new THREE.MeshBasicMaterial({
    vertexColors: true,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    side: THREE.DoubleSide,
    fog: false,
  });
}

export interface Plume {
  mesh: THREE.Mesh;
  radius: number;
  propellant: Propellant;
  material: THREE.MeshBasicMaterial;
}

export interface VehicleModel {
  group: THREE.Group;
  /** One plume under the core and one under each attached strap-on, sized to its radius. */
  plumes: Plume[];
  /** Hinges of the landing legs, if any. */
  legs: THREE.Object3D[];
  /** Length along the long axis (for camera distance). */
  length: number;
  radius: number;
}

/**
 * Builds the model for a body's parts at one point in its flight. `booster` marks a body that is a
 * first stage on its own; `recoverable` adds legs and grid fins to it.
 */
export function buildModel(parts: Part[], booster: boolean, recoverable: boolean): VehicleModel {
  const group = new THREE.Group();
  const legs: THREE.Object3D[] = [];
  let y = 0;
  const core = parts.filter((p) => p.kind === 'stage');
  const coreRadius = core[0] ? core[0].diameter / 2 : null;
  let radius = coreRadius ?? 1;
  let stageIndex = 0;
  // Nozzles of strap-ons on the core: x, z, radius and what they burn.
  const strapOns: [number, number, number, Propellant][] = [];
  // The core's engines are the lowest stage's (or a lone strap-on's).
  let corePropellant: Propellant = core[0]?.propellant ?? 'kerolox';
  for (const part of parts) {
    switch (part.kind) {
      case 'sideBoosters': {
        const g = sideBoosters(part, coreRadius);
        group.add(g);
        if (coreRadius !== null)
          for (const b of g.children)
            strapOns.push([b.position.x, b.position.z, part.diameter / 2, part.propellant ?? 'solid']);
        if (coreRadius === null) {
          y = part.length;
          radius = part.diameter / 2;
          corePropellant = part.propellant ?? 'solid';
        }
        break;
      }
      case 'stage': {
        // In a full stack the first stage is the booster; a lone stage is whatever the body is.
        const isBooster = core.length > 1 ? stageIndex === 0 : booster;
        const m = stageMesh(part, { booster: isBooster, recoverable: isBooster && recoverable }, legs);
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
  // Stand the model on its lowest point (the engine bells hang below the stage's base).
  const bounds = new THREE.Box3().setFromObject(group);
  if (Number.isFinite(bounds.min.y)) for (const child of group.children) child.position.y -= bounds.min.y;
  y -= Math.min(0, bounds.min.y);
  // Paint and metal throw and take shadows; the exhaust is light, not matter in the way.
  group.traverse((o) => {
    if (o instanceof THREE.Mesh) o.castShadow = o.receiveShadow = true;
  });
  const materials = new Map<Propellant, THREE.MeshBasicMaterial>();
  const nozzles: [number, number, number, Propellant][] = [[0, 0, coreRadius ?? radius, corePropellant], ...strapOns];
  const plumes = nozzles.map(([x, z, r, propellant]) => {
    let material = materials.get(propellant);
    if (!material) {
      material = plumeMaterial();
      materials.set(propellant, material);
    }
    const mesh = new THREE.Mesh(plumeGeometry, material);
    mesh.position.set(x, 0, z);
    mesh.morphTargetInfluences = [0];
    mesh.visible = false;
    mesh.layers.set(LAYER_GLOW);
    group.add(mesh);
    return { mesh, radius: r, propellant, material };
  });
  return { group, plumes, legs, length: Math.max(y, 1), radius };
}

/** Swings the landing legs out: 0 folded up against the body, 1 down and out at 30° from the axis. */
export function setLegs(model: VehicleModel, deployed: number): void {
  for (const hinge of model.legs) hinge.rotation.z = -deployed * (Math.PI * (150 / 180));
}

/**
 * Sets the plumes for the current thrust, shared evenly between the core and any strap-ons:
 * longer with thrust, and fanning out as ambient pressure falls (an under-expanded nozzle in
 * near-vacuum makes a huge, faint plume). Their glow is `radiance` for what they burn, times
 * `seen` (the camera's exposure and the air's transmittance on the way to it, per channel).
 * Returns whether any plume shows.
 */
export function updatePlume(
  model: VehicleModel,
  thrust: number,
  altitude: number,
  radiance: ExhaustRadiance | null,
  seen: THREE.Vector3,
): boolean {
  const thin = Math.min(1, Math.max(0, (altitude - 5_000) / 60_000));
  const each = thrust / model.plumes.length;
  const length = (6 + Math.sqrt(each / 1e5) * 5) * (1 + thin * 3);
  for (const { mesh, radius, propellant, material } of model.plumes) {
    mesh.visible = thrust > 0 && radiance !== null;
    mesh.scale.set(radius * 0.9, length, radius * 0.9);
    if (mesh.morphTargetInfluences) mesh.morphTargetInfluences[0] = thin;
    const glow = radiance?.[propellant];
    if (!glow) continue;
    // With no air to afterburn in, the expanding exhaust cools and fades fast past the nozzle.
    const k = 1 - thin * 0.85;
    const r = glow.x * seen.x * k;
    const g = glow.y * seen.y * k;
    const b = glow.z * seen.z * k;
    const peak = Math.max(r, g, b);
    const scale = peak > PLUME_CEILING ? PLUME_CEILING / peak : 1;
    material.color.setRGB(r * scale, g * scale, b * scale);
  }
  return thrust > 0 && radiance !== null;
}

export function shapeAt(body: BodyInfo, t: number): number {
  let index = 0;
  body.shapes.forEach((s, i) => {
    if (t >= s.from) index = i;
  });
  return index;
}
