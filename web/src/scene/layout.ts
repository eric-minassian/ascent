// Where a stage's nozzles go on its base.

/** Bells keep this much clearance round their exits. */
const CLEARANCE = 1.03;

/**
 * Nozzle positions on the base of a stage of radius `r`: one in the middle, a ring (with one in
 * the middle past four), or for clusters that won't fit one ring under the base, rings packed in
 * from the rim. Bells never overlap; only a cluster too big for its base spills past the rim.
 */
export function engineLayout(n: number, r: number, exitRadius: number): [number, number][] {
  if (n <= 1) return [[0, 0]];
  const clear = exitRadius * CLEARANCE;
  const ring = n <= 4 ? n : n - 1;
  const spaced = Math.max(clear / Math.sin(Math.PI / ring), ring < n ? 2 * clear : 0);
  const radius = Math.max(n <= 4 ? r * 0.42 : r * 0.64, spaced);
  if (radius + clear <= r || n <= 9) return circle(ring, radius, ring < n);
  return packed(n, r, clear) ?? hexagonal(n, clear);
}

function circle(count: number, radius: number, centre: boolean): [number, number][] {
  const out: [number, number][] = [];
  for (let i = 0; i < count; i++) {
    const a = (i / count) * Math.PI * 2;
    out.push([Math.cos(a) * radius, Math.sin(a) * radius]);
  }
  if (centre) out.push([0, 0]);
  return out;
}

/** Rings filled from the rim inward, as on boosters with dozens of engines; null if they won't fit. */
function packed(n: number, r: number, clear: number): [number, number][] | null {
  const out: [number, number][] = [];
  let radius = r - clear;
  while (out.length < n && radius >= 0) {
    // Neighbours on a ring sit a chord of 2·clear apart; inside one clearance only one fits.
    const room = radius < clear ? 1 : Math.floor(Math.PI / Math.asin(Math.min(1, clear / radius)));
    const count = Math.min(room, n - out.length);
    out.push(...(radius < clear ? ([[0, 0]] as [number, number][]) : circle(count, radius, false)));
    radius -= 2 * clear;
  }
  return out.length === n ? out : null;
}

/** The n points of a hexagonal grid nearest the axis: the tightest cluster, rim or not. */
function hexagonal(n: number, clear: number): [number, number][] {
  const pitch = 2 * clear;
  const reach = Math.ceil(Math.sqrt(n)) + 1;
  const points: [number, number][] = [];
  for (let row = -reach; row <= reach; row++)
    for (let col = -reach; col <= reach; col++)
      points.push([(col + (row % 2 === 0 ? 0 : 0.5)) * pitch, row * pitch * (Math.sqrt(3) / 2)]);
  return points.toSorted((a, b) => Math.hypot(...a) - Math.hypot(...b)).slice(0, n);
}

/** Where one nozzle of a ringed cluster sits on the stage's base, and which ring (innermost 0) it's in. */
export interface Seat {
  x: number;
  z: number;
  ring: number;
}

/**
 * Nozzles in concentric rings of the given counts, innermost first, as Super Heavy carries its 33:
 * three in the middle, ten round them and twenty at the rim. Each ring sits as tight round the
 * last as the bells' clearance allows, its nozzles evenly spaced and turned half a spacing from
 * the ring inside it; `turn` turns the whole cluster (rad, from +z toward +x).
 */
export function ringedLayout(rings: readonly number[], exitRadius: number, turn = 0): Seat[] {
  const clear = exitRadius * CLEARANCE;
  const seats: Seat[] = [];
  let radius = 0;
  rings.forEach((count, ring) => {
    const spaced = count > 1 ? clear / Math.sin(Math.PI / count) : 0;
    radius = ring === 0 ? spaced : Math.max(radius + 2 * clear, spaced);
    const offset = turn + (ring % 2 === 0 ? 0 : Math.PI / count);
    for (let i = 0; i < count; i++) {
      const a = offset + (i / count) * Math.PI * 2;
      seats.push({ x: Math.sin(a) * radius, z: Math.cos(a) * radius, ring });
    }
  });
  return seats;
}

/**
 * Which nozzles of a ringed cluster burn when `lit` of them do, in the order of `ringedLayout`'s
 * seats: the innermost rings first, and a ring only partly lit spread evenly round it, so the
 * thrust stays on the axis (Super Heavy's five through hot staging are the middle three and two
 * opposite each other on the ring round them).
 */
export function litSeats(rings: readonly number[], lit: number): boolean[] {
  const out: boolean[] = [];
  let left = Math.max(0, Math.round(lit));
  for (const count of rings) {
    const burning = Math.min(left, count);
    left -= burning;
    const ring = Array.from({ length: count }, () => false);
    for (let i = 0; i < burning; i++) ring[Math.floor((i * count) / burning + 0.5) % count] = true;
    out.push(...ring);
  }
  return out;
}
