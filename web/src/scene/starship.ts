// Stages as they're built, from the parts the simulator records: an engine bay of bells sized from
// each engine's nozzle, and for a stage of bare stainless steel (Starship's) its hull rolled from
// rings, Super Heavy's grid fins and the vented ring it hot-stages through, and the ship's nose,
// flaps and the heat shield over its belly. A stage's belly faces +z: the side the flow meets
// coming home (see roll.ts).
import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { Exhaust, Part, Propellant } from '../sim/types.ts';
import { engineLayout, litSeats, ringedLayout } from './layout.ts';
import {
  bellOf,
  bellRadiusAt,
  exitAt,
  nozzle,
  nozzleHeight,
  type NozzleExit,
  type SkirtSlot,
  throatRadius,
} from './nozzles.ts';
import { SkirtGlow } from './skirt.ts';
import { heatShield, stainless } from './steel.ts';

/** Clusters seated in rings as they're built, innermost first: Super Heavy's 33 Raptors. */
const RINGS: Partial<Record<number, readonly number[]>> = { 33: [3, 10, 20] };
/** Past this many nozzles in one ring their jets merge within a few metres: one plume of their combined exit. */
const MERGED = 5;
/** Segments round a hull: enough that a 9 m cylinder's silhouette and reflections stay round up close. */
const AROUND = 128;

/**
 * What fills a stage's two tanks: the oxidiser's density (densified LOX, as Starship loads it,
 * kg/m³) and each fuel's, the mixture ratio by mass its engines burn them at, and whether the fuel
 * is cold enough to frost the wall (kerosene isn't).
 */
const OXIDISER_DENSITY = 1_200;
const FUELS: Record<Propellant, { ratio: number; density: number; cryogenic: boolean } | null> = {
  // Raptor's 3.6 (SpaceX), methane densified to about 440 kg/m³.
  methalox: { ratio: 3.6, density: 440, cryogenic: true },
  kerolox: { ratio: 2.56, density: 820, cryogenic: false },
  hydrolox: { ratio: 6, density: 71, cryogenic: true },
  solid: null,
  // Kept at room temperature: nothing frosts.
  storable: null,
};

/** A stage's frost, set from the share of its propellant still aboard. */
export interface FrostSlot {
  /** The stage's name, as its part is labelled. */
  stage: string;
  set: (full: number) => void;
}

/** The engine bay's dark floor and the hot-staging ring's vented interior. */
const dark = new THREE.MeshStandardMaterial({ color: 0x18181a, roughness: 0.85, metalness: 0.3 });
/** Grid fins: welded steel lattices, dulled by every entry. */
const finSteel = new THREE.MeshStandardMaterial({ color: 0x55575b, roughness: 0.5, metalness: 0.85 });

/** Where a stage's engine bay ends up: the plane the bells hang from and their reach. */
export interface Bay {
  /** Height of the plane the bells hang from, in the stage's frame. */
  top: number;
  /** The lowest exit and the shortest nozzle's height. */
  lowest: number;
  shortest: number;
  /** The farthest any bell reaches from the axis at height y. */
  reach: (y: number) => number;
}

/**
 * A stage's nozzles: its main engines, and any vacuum engines on a ring round them, each bell
 * hanging from the plane at `top` (0 hangs them under the stage's base). `exits` (for the stage
 * that fires) collects where the plumes hang and which engines each draws: a cluster too tight to
 * tell apart draws as one jet of their combined exit; a ringed cluster draws its inner rings engine
 * by engine, so the few that burn alone (Super Heavy's hot staging and landing) show where they
 * are, and merges once its outer ring lights.
 */
export function engineBay(
  g: THREE.Group,
  part: Part,
  exhausts: Exhaust[],
  top: number | 'inside',
  exits: NozzleExit[] | null,
  skirts: SkirtSlot[],
): Bay {
  const r = part.diameter / 2;
  const coreExhaust = part.exhaust === null ? undefined : exhausts[part.exhaust];
  const vacExhaust = part.vacuumExhaust === null ? undefined : exhausts[part.vacuumExhaust];
  const bell = bellOf(coreExhaust, r);
  const chambers = coreExhaust?.chambers ?? 1;
  const n = Math.max(1, part.engines) * chambers;
  const vacuum = vacExhaust && part.vacuumEngines > 0 ? part.vacuumEngines * vacExhaust.chambers : 0;
  const vacBell = vacExhaust ? bellOf(vacExhaust, r) : null;
  const height = nozzleHeight(bell);
  const vacHeight = vacBell && vacuum > 0 ? nozzleHeight(vacBell) : 0;
  const plane = top === 'inside' ? Math.max(height, vacHeight) : top;
  const seated: { x: number; z: number; bell: typeof bell; y: number }[] = [];

  const skirt =
    coreExhaust?.skirt && part.exhaust !== null ? new SkirtGlow(coreExhaust.skirt, throatRadius(bell)) : null;
  if (skirt && part.exhaust !== null) skirts.push({ glow: skirt, exhaust: part.exhaust });
  // Ringed as built, or a ring tight round the axis inside the vacuum engines' ring, or laid out
  // to fill the base.
  const rings = RINGS[n] ?? (vacuum > 0 ? [n] : null);
  const exitY = plane - height;
  const add = (x: number, z: number, nozzles: ((lit: number) => number) | null) => {
    const { mesh } = nozzle(bell, skirt);
    mesh.position.set(x, exitY, z);
    g.add(mesh);
    seated.push({ x, z, bell, y: exitY });
    if (exits && nozzles && part.exhaust !== null)
      exits.push({ anchor: exitAt(g, x, exitY, z), source: 'core', exhaust: part.exhaust, nozzles });
  };
  if (rings) {
    const seats = ringedLayout(rings, bell.exitRadius);
    const outer = rings.length - 1;
    // Engine by engine inside the outer ring (all of a lone ring small enough to tell apart).
    const single = rings.length === 1 ? (n < MERGED ? n : 0) : rings.slice(0, outer).reduce((a, b) => a + b, 0);
    seats.forEach((s, i) => {
      add(
        s.x,
        s.z,
        i < single ? (lit) => (lit * chambers <= single && litSeats(rings, lit * chambers)[i] ? 1 : 0) : null,
      );
    });
    if (exits && single < n && part.exhaust !== null) {
      const exhaust = part.exhaust;
      exits.push({
        anchor: exitAt(g, 0, exitY, 0),
        source: 'core',
        exhaust,
        nozzles: (lit) => (lit * chambers > single ? lit * chambers : 0),
      });
    }
  } else {
    const layout = engineLayout(n, r, bell.exitRadius);
    layout.forEach(([x, z], index) => add(x, z, n < MERGED ? (lit) => (index < lit * chambers ? 1 : 0) : null));
    if (exits && n >= MERGED && part.exhaust !== null)
      exits.push({
        anchor: exitAt(g, 0, exitY, 0),
        source: 'core',
        exhaust: part.exhaust,
        nozzles: (lit) => lit * chambers,
      });
  }

  if (vacExhaust && vacBell && vacuum > 0 && part.vacuumExhaust !== null) {
    const exhaust = part.vacuumExhaust;
    // Out by the hull, between the main engines (Starship's Raptor Vacuums).
    const radius = r - vacBell.exitRadius * 1.03 - 0.05;
    const vacSkirt = vacExhaust.skirt ? new SkirtGlow(vacExhaust.skirt, throatRadius(vacBell)) : null;
    if (vacSkirt) skirts.push({ glow: vacSkirt, exhaust });
    const y = plane - vacHeight;
    const ring = [vacuum];
    for (let i = 0; i < vacuum; i++) {
      const a = Math.PI / vacuum + (i / vacuum) * Math.PI * 2;
      const [x, z] = [Math.sin(a) * radius, Math.cos(a) * radius];
      const { mesh } = nozzle(vacBell, vacSkirt);
      mesh.position.set(x, y, z);
      g.add(mesh);
      seated.push({ x, z, bell: vacBell, y });
      if (exits)
        exits.push({
          anchor: exitAt(g, x, y, z),
          source: 'vacuum',
          exhaust,
          nozzles: (lit) => (litSeats(ring, lit * vacExhaust.chambers)[i] ? 1 : 0),
        });
    }
  }
  return {
    top: plane,
    lowest: Math.min(...seated.map((s) => s.y)),
    shortest: Math.min(height, vacHeight || height),
    reach: (y) => Math.max(...seated.map((s) => Math.hypot(s.x, s.z) + bellRadiusAt(s.bell, y - s.y))),
  };
}

/** A lathed surface of revolution from (radius, height) points, belly (+z) at phi = 0. */
function lathe(points: [number, number][], segments = AROUND): THREE.LatheGeometry {
  return new THREE.LatheGeometry(
    points.map(([x, y]) => new THREE.Vector2(Math.max(x, 1e-4), y)),
    segments,
  );
}

/**
 * A tangent ogive of base radius `radius` and length `length`, spherically blunted at the tip with
 * radius `blunt`: (radius, height) from its base up to the tip.
 */
export function bluntOgive(radius: number, length: number, blunt: number): [number, number][] {
  // Blunting takes the tip back; lengthen the ogive until what's left is `length` long.
  let full = length;
  let rho = 0;
  let x0 = 0;
  let apex = 0;
  for (let i = 0; i < 6; i++) {
    rho = (radius * radius + full * full) / (2 * radius);
    x0 = full - Math.sqrt((rho - blunt) ** 2 - (rho - radius) ** 2);
    apex = x0 - blunt;
    full = length + apex;
  }
  const yt = (blunt * (rho - radius)) / (rho - blunt);
  const xt = x0 - Math.sqrt(blunt * blunt - yt * yt);
  // x runs from the sharp ogive's tip; heights from the blunted nose's base.
  const height = (x: number) => full - x;
  const at = (x: number) => Math.sqrt(rho * rho - (full - x) ** 2) + radius - rho;
  const points: [number, number][] = [];
  const steps = 48;
  for (let i = 0; i <= steps; i++) {
    // Denser toward the tip, where it curves fastest.
    const x = full - (full - xt) * (1 - (1 - i / steps) ** 1.6);
    points.push([at(x), height(x)]);
  }
  const theta = Math.asin(Math.min(yt / blunt, 1));
  const arc = 16;
  for (let i = 1; i <= arc; i++) {
    const a = theta * (1 - i / arc);
    points.push([blunt * Math.sin(a), height(x0) + blunt * Math.cos(a)]);
  }
  return points;
}

/** The ship's proportions, as fractions of its diameter and length (Starship's 9 m by 52 m). */
function shipLayout(part: Part) {
  const d = part.diameter;
  const length = part.length;
  const nose = Math.min(1.95 * d, 0.4 * length);
  const noseBase = length - nose;
  return {
    nose,
    noseBase,
    blunt: 0.13 * d,
    // Two forward flaps up the nose's sides and two aft flaps at its foot, 17 m tip to tip.
    forward: [noseBase + 0.1 * nose, noseBase + 0.48 * nose] as const,
    forwardSpan: 0.27 * d,
    aft: [0.025 * length, 0.235 * length] as const,
    aftSpan: 0.445 * d,
  };
}

/** Super Heavy's proportions: its hot-staging ring and the grid fins under it. */
function boosterLayout(part: Part, hotStage: boolean) {
  const d = part.diameter;
  const ring = hotStage ? 0.3 * d : 0;
  const finChord = 0.11 * d;
  return {
    ring,
    finY: part.length - ring - 0.25 * d,
    finChord,
    finSpan: 0.42 * d,
    finWidth: 0.55 * d,
  };
}

/**
 * Where a tower's arms take a body of these parts, m up from its base: under the ship's forward
 * flaps, under a booster's grid fins; or most of the way up anything else.
 */
export function catchHeight(parts: Part[], hotStage: boolean): number {
  let base = 0;
  let found: number | null = null;
  for (const part of parts) {
    if (part.kind === 'stage' && part.look.finish === 'stainless') {
      if (part.look.nose && part.look.flaps) found = base + shipLayout(part).forward[0] - 1;
      else if (part.look.gridFins !== 0) {
        const b = boosterLayout(part, hotStage);
        found = base + b.finY - b.finChord / 2 - 1;
      }
    }
    if (part.kind !== 'sideBoosters') base += part.length;
  }
  return found ?? 0.8 * base;
}

export interface SteelOptions {
  /** A first stage: its bells hang below its skirt. */
  booster: boolean;
  /** Grid fins, for a booster flown back: Super Heavy's are fixed, out all the way up. */
  finned: boolean;
  /** The vented ring the upper stage's engines light into before it separates. */
  hotStage: boolean;
  exhausts: Exhaust[];
  exits: NozzleExit[] | null;
  skirts: SkirtSlot[];
  /** Collects the materials made for this stage, to free with its model. */
  materials: THREE.Material[];
  /** Collects the frost on its tanks. */
  frost: FrostSlot[];
}

/** A stage of bare stainless steel, base at y = 0 (the lowest exit), belly toward +z. */
export function steelStage(part: Part, o: SteelOptions): THREE.Group {
  const g = new THREE.Group();
  const r = part.diameter / 2;
  const length = part.length;
  const { material: steel, frost } = stainless();
  o.materials.push(steel);
  const bay = engineBay(g, part, o.exhausts, 'inside', o.exits, o.skirts);

  // The aft skirt: down over the upper half of a booster's bells, to the exits of an upper
  // stage's (which sit on the stage below), flared just enough to clear the outermost.
  const skirtBottom = o.booster ? bay.lowest + 0.5 * bay.shortest : bay.lowest + 0.02;
  const flare = Math.max(r, bay.reach(skirtBottom) + 0.06);
  const flareTop = flare > r ? skirtBottom + 0.5 + 6 * (flare - r) : skirtBottom;
  const wall = 0.04;
  const ship = part.look.nose ? shipLayout(part) : null;
  const booster = o.booster ? boosterLayout(part, o.hotStage) : null;
  const cylinderTop = ship ? ship.noseBase : length - (booster?.ring ?? 0);

  const outer: [number, number][] = [[flare, skirtBottom]];
  if (flare > r) outer.push([r, flareTop]);
  outer.push([r, cylinderTop]);
  if (ship)
    outer.push(
      ...bluntOgive(r, ship.nose, ship.blunt)
        .slice(1)
        .map(([x, y]): [number, number] => [x, y + ship.noseBase]),
    );
  else if (!booster?.ring) outer.push([0, cylinderTop]);
  const hull = [
    lathe(outer),
    // The skirt's inside, seen from below (its points run down, so it faces the axis), its lip,
    // and the floor the bells hang from.
    lathe(
      flare > r
        ? [
            [r - wall, Math.max(bay.top, flareTop + 0.1)],
            [r - wall, flareTop],
            [flare - wall, skirtBottom],
          ]
        : [
            [r - wall, Math.max(bay.top, skirtBottom + 0.1)],
            [r - wall, skirtBottom],
          ],
    ),
    lathe([
      [flare - wall, skirtBottom],
      [flare, skirtBottom],
    ]),
  ];
  for (const geometry of hull) g.add(new THREE.Mesh(geometry, steel));
  const floor = new THREE.Mesh(new THREE.CircleGeometry(r - wall, AROUND).rotateX(Math.PI / 2), dark);
  floor.position.y = bay.top;
  g.add(floor);

  if (booster) {
    if (booster.ring > 0) hotStagingRing(g, r, length - booster.ring, booster.ring, steel);
    // A raceway carries the cabling down the side.
    const raceway = new THREE.BoxGeometry(0.28, cylinderTop - flareTop - 1.5, 0.55).translate(
      r + 0.08,
      (cylinderTop + flareTop + 0.5) / 2,
      0,
    );
    g.add(new THREE.Mesh(raceway, steel));
    if (o.finned) gridFins(g, part, booster, r);
  }
  if (ship && part.look.flaps) flapsAndShield(g, part, ship, outer, skirtBottom, steel, o.materials);

  // The oxidiser tank over the engine bay and the fuel tank over it, filling the hull between the
  // aft skirt and the top in the ratio of their propellants' volumes. Frost coats each wall up to
  // the level of what's left in it, both draining together at the mixture ratio.
  const fuel = part.propellant ? FUELS[part.propellant] : null;
  if (fuel) {
    const bottom = Math.max(bay.top + 0.25 * part.diameter, flareTop + 0.5);
    const top = cylinderTop - 0.3;
    const dome = 0.4;
    const oxidiser = fuel.ratio / OXIDISER_DENSITY;
    const share = oxidiser / (oxidiser + 1 / fuel.density);
    const lower = (top - bottom - dome) * share;
    const upper = top - bottom - dome - lower;
    o.frost.push({
      stage: part.label,
      set: (full) => {
        const f = Math.min(Math.max(full, 0), 1);
        frost.set(
          bottom,
          bottom + f * lower,
          bottom + lower + dome,
          bottom + lower + dome + (fuel.cryogenic ? f * upper : 0),
        );
      },
    });
  }
  return g;
}

/**
 * The ring Super Heavy carries on top to hot-stage through: the ship's engines light against the
 * booster's forward dome and their exhaust leaves through the vents all round.
 */
function hotStagingRing(g: THREE.Group, r: number, y0: number, height: number, steel: THREE.Material): void {
  const band = 0.32;
  const inner = r - 0.45;
  const vents = 24;
  g.add(
    new THREE.Mesh(
      lathe([
        [r, y0],
        [r, y0 + band],
      ]),
      steel,
    ),
    new THREE.Mesh(
      lathe([
        [r, y0 + height - band],
        [r, y0 + height],
        [inner, y0 + height],
      ]),
      steel,
    ),
  );
  const posts: THREE.BufferGeometry[] = [];
  const width = ((2 * Math.PI * r) / vents) * 0.5;
  for (let i = 0; i < vents; i++) {
    const a = ((i + 0.5) / vents) * Math.PI * 2;
    posts.push(
      new THREE.BoxGeometry(width, height - 2 * band, 0.45).translate(0, y0 + height / 2, r - 0.225).rotateY(a),
    );
  }
  g.add(new THREE.Mesh(mergeGeometries(posts), steel));
  for (const p of posts) p.dispose();
  g.add(
    new THREE.Mesh(
      new THREE.CylinderGeometry(inner, inner, height, AROUND, 1, true).translate(0, y0 + height / 2, 0),
      dark,
    ),
  );
  // The booster's forward dome, under the ring.
  const dome: [number, number][] = [];
  for (let i = 0; i <= 12; i++) {
    const a = (i / 12) * (Math.PI / 2);
    dome.push([inner * Math.cos(a), y0 + 0.3 * inner * Math.sin(a)]);
  }
  g.add(new THREE.Mesh(lathe(dome, 64), steel));
}

/** Waffle-lattice grid fins round the booster's top, sticking straight out, faces along the axis. */
function gridFins(g: THREE.Group, part: Part, b: ReturnType<typeof boosterLayout>, r: number): void {
  const count = part.look.gridFins ?? 4;
  if (count <= 0) return;
  const fin = gridFin(b.finSpan, b.finWidth, b.finChord);
  const all: THREE.BufferGeometry[] = [];
  for (let i = 0; i < count; i++) {
    // Turned off the belly's line so none sits where the flaps of the stage above would.
    const phi = Math.PI / count + (i / count) * Math.PI * 2;
    const turn = new THREE.Matrix4().makeRotationY(phi - Math.PI / 2);
    all.push(
      fin
        .clone()
        .translate(r + 0.35, b.finY, 0)
        .applyMatrix4(turn),
    );
    // The hinge and its actuator's housing.
    all.push(new THREE.BoxGeometry(1.1, b.finChord * 1.6, 1.5).translate(r + 0.3, b.finY, 0).applyMatrix4(turn));
  }
  g.add(new THREE.Mesh(mergeGeometries(all), finSteel));
  fin.dispose();
  for (const geometry of all) geometry.dispose();
}

/** One grid fin, root at x = 0 reaching out along +x, its width along z and chord along y. */
function gridFin(span: number, width: number, chord: number): THREE.BufferGeometry {
  const parts: THREE.BufferGeometry[] = [];
  const frame = 0.14;
  const blade = 0.04;
  parts.push(
    new THREE.BoxGeometry(span, chord, frame).translate(span / 2, 0, -width / 2),
    new THREE.BoxGeometry(span, chord, frame).translate(span / 2, 0, width / 2),
    new THREE.BoxGeometry(frame, chord, width).translate(0, 0, 0),
    new THREE.BoxGeometry(frame, chord, width).translate(span, 0, 0),
  );
  // Blades on the two diagonals, cells about half a metre across.
  const cell = 0.5;
  for (const sign of [1, -1]) {
    const reach = span + width;
    for (let k = -reach; k <= reach; k += cell * Math.SQRT2) {
      // The line x - sign·z = k, clipped to the frame.
      const ends: [number, number][] = [];
      for (const z of [-width / 2, width / 2]) {
        const x = k + sign * z;
        if (x >= 0 && x <= span) ends.push([x, z]);
      }
      for (const x of [0, span]) {
        const z = (x - k) / sign;
        if (z > -width / 2 && z < width / 2) ends.push([x, z]);
      }
      const a = ends[0];
      const b = ends.find((e) => a && Math.hypot(e[0] - a[0], e[1] - a[1]) > 1e-6);
      if (!a || !b) continue;
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      if (len < 0.05) continue;
      parts.push(
        new THREE.BoxGeometry(len, chord, blade)
          .rotateY(-Math.atan2(b[1] - a[1], b[0] - a[0]))
          .translate((a[0] + b[0]) / 2, 0, (a[1] + b[1]) / 2),
      );
    }
  }
  const merged = mergeGeometries(parts);
  for (const p of parts) p.dispose();
  return merged;
}

/**
 * The ship's four flaps at the edges of its belly (two up the nose, two at the foot) and the tiles
 * over the windward side of the hull and the flaps, nose to tail.
 */
function flapsAndShield(
  g: THREE.Group,
  part: Part,
  ship: ReturnType<typeof shipLayout>,
  outer: [number, number][],
  skirtBottom: number,
  steel: THREE.Material,
  materials: THREE.Material[],
): void {
  const r = part.diameter / 2;
  // Where the tiles stop wrapping round the windward side and cover the tip all round.
  const tip = outer.find(([x, y]) => y > ship.noseBase && x < 0.32 * r);
  const tiles = heatShield(false, tip ? tip[1] : Number.POSITIVE_INFINITY);
  const plates = heatShield(true);
  materials.push(tiles, plates);

  // The tiles stand a few centimetres proud of the steel on their studs.
  const proud = 0.035;
  const shell: [number, number][] = [[r + proud, skirtBottom + 0.15]];
  for (let i = 0; i < outer.length; i++) {
    const [x, y] = outer[i] ?? [r, 0];
    if (y <= skirtBottom + 0.15) continue;
    const [px, py] = outer[Math.max(i - 1, 0)] ?? [x, y];
    const [nx, ny] = outer[Math.min(i + 1, outer.length - 1)] ?? [x, y];
    const tx = nx - px;
    const ty = ny - py;
    const norm = Math.hypot(tx, ty) || 1;
    shell.push([x + (ty / norm) * proud, y - (tx / norm) * proud]);
  }
  const shield = new THREE.Mesh(lathe(shell), tiles);
  // Whole tiles only, so the shell beyond them must not shadow the steel it stands over.
  shield.userData.castsNoShadow = true;
  g.add(shield);

  // The nose's radius at height y, from its profile.
  const radiusAt = (y: number) => {
    for (let i = 1; i < outer.length; i++) {
      const [x0, y0] = outer[i - 1] ?? [r, 0];
      const [x1, y1] = outer[i] ?? [r, 0];
      if (y >= y0 && y <= y1 && y1 > y0) return x0 + ((x1 - x0) * (y - y0)) / (y1 - y0);
    }
    return r;
  };
  const flap = (points: [number, number][], thickness: number) => {
    for (const side of [1, -1]) {
      const shape = new THREE.Shape(points.map(([x, y]) => new THREE.Vector2(side * x, y)));
      const body = new THREE.ExtrudeGeometry(shape, { depth: thickness, bevelEnabled: false, curveSegments: 2 });
      g.add(new THREE.Mesh(body.translate(0, 0, -thickness / 2), steel));
      const face = new THREE.Mesh(new THREE.ShapeGeometry(shape).translate(0, 0, thickness / 2 + 0.02), plates);
      g.add(face);
    }
  };
  // Aft flaps: root along the hull, outer edge parallel to it, leading edge swept into the body.
  const [a0, a1] = ship.aft;
  const aftTip = a0 + 0.5 * (a1 - a0);
  flap(
    [
      [r - 0.05, a0],
      [r + ship.aftSpan, a0],
      [r + ship.aftSpan, aftTip],
      [r - 0.05, a1],
    ],
    0.55,
  );
  // Forward flaps: root along the nose's curve, smaller and swept.
  const [f0, f1] = ship.forward;
  const root: [number, number][] = [];
  for (let i = 0; i <= 10; i++) {
    const y = f1 - ((f1 - f0) * i) / 10;
    root.push([radiusAt(y) - 0.05, y]);
  }
  const base = radiusAt(f0);
  flap(
    [
      ...root,
      [base + ship.forwardSpan, f0 + 0.05 * (f1 - f0)],
      [base + 0.85 * ship.forwardSpan, f0 + 0.45 * (f1 - f0)],
    ],
    0.4,
  );
}
