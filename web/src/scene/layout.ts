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
