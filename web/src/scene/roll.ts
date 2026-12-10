// A body's roll about its long axis, which the simulator doesn't record. A stage with flaps comes
// home belly first: its heat shield faces the flow, the air-relative velocity's part across the
// axis. Wherever that gives no direction (burning, coasting nose first, falling straight down its
// axis, standing on the pad) nothing turns it about its axis, so it keeps the roll it had: carried
// along as the axis moves, by the least turn that keeps it square to the axis. Worked out sample by
// sample over the whole track, so any moment gives the same answer whether played to or sought.
import type { Track, Vec3 } from '../sim/track.ts';

/** Angle of attack (as its sine) past which the flow begins to set the roll, and past which it alone does. */
const ALPHA: [number, number] = [Math.sin((8 * Math.PI) / 180), Math.sin((20 * Math.PI) / 180)];
/** Air-relative speed below which there's no flow to speak of, and above which there's plenty, m/s. */
const SPEED: [number, number] = [5, 20];

const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.min(Math.max((x - a) / (b - a), 0), 1);
  return t * t * (3 - 2 * t);
};

/** `v` made square to the unit vector `axis` and normalised in place; false if nothing's left of it. */
function across(v: Vec3, axis: Vec3): boolean {
  const d = v[0] * axis[0] + v[1] * axis[1] + v[2] * axis[2];
  v[0] -= d * axis[0];
  v[1] -= d * axis[1];
  v[2] -= d * axis[2];
  const n = Math.hypot(v[0], v[1], v[2]);
  if (n < 1e-9) return false;
  v[0] /= n;
  v[1] /= n;
  v[2] /= n;
  return true;
}

/** Any unit vector square to the unit vector `axis`. */
function anyAcross(axis: Vec3, out: Vec3): Vec3 {
  const pick: Vec3 = Math.abs(axis[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  out[0] = pick[0];
  out[1] = pick[1];
  out[2] = pick[2];
  across(out, axis);
  return out;
}

/** Which way a body's belly faces at each of its track's samples: inertial unit vectors square to its axis. */
export class Bellies {
  private readonly data: Float64Array;
  private readonly track: Track;

  /**
   * `omega` is the Earth's rotation rate (rad/s), `flapped` whether the flow turns it belly first,
   * and `first` which way the belly faces (inertial) at its first sample.
   */
  constructor(track: Track, omega: number, flapped: boolean, first: Vec3) {
    this.track = track;
    const n = track.length;
    this.data = new Float64Array(n * 3);
    if (n === 0) return;
    const x = track.column('x');
    const vx = track.column('vx');
    const ax = track.column('ax');
    const thrust = track.column('thrust');
    const belly: Vec3 = [first[0], first[1], first[2]];
    const axis: Vec3 = [0, 0, 1];
    const flow: Vec3 = [0, 0, 0];
    for (let i = 0; i < n; i++) {
      for (let k = 0; k < 3; k++) axis[k] = track.at(i, ax + k);
      const norm = Math.hypot(axis[0], axis[1], axis[2]) || 1;
      for (let k = 0; k < 3; k++) axis[k] = (axis[k] ?? 0) / norm;
      if (!across(belly, axis)) anyAcross(axis, belly);
      if (flapped && !(track.at(i, thrust) > 0)) {
        // Air-relative velocity: v − ω × r, with ω along z.
        const [rx, ry] = [track.at(i, x), track.at(i, x + 1)];
        flow[0] = track.at(i, vx) + omega * ry;
        flow[1] = track.at(i, vx + 1) - omega * rx;
        flow[2] = track.at(i, vx + 2);
        const speed = Math.hypot(flow[0], flow[1], flow[2]);
        const along = speed > 0 ? (flow[0] * axis[0] + flow[1] * axis[1] + flow[2] * axis[2]) / speed : 1;
        const sinAlpha = Math.sqrt(Math.max(0, 1 - along * along));
        const w = smoothstep(ALPHA[0], ALPHA[1], sinAlpha) * smoothstep(SPEED[0], SPEED[1], speed);
        if (w > 0 && across(flow, axis)) {
          for (let k = 0; k < 3; k++) belly[k] = (belly[k] ?? 0) * (1 - w) + (flow[k] ?? 0) * w;
          if (!across(belly, axis)) anyAcross(axis, belly);
        }
      }
      this.data.set(belly, i * 3);
    }
  }

  /** The belly at `t` (inertial unit vector), square to `axis` (the inertial long axis there). */
  at(t: number, axis: Vec3, out: Vec3): Vec3 {
    const track = this.track;
    if (track.length === 0) return anyAcross(axis, out);
    const i = track.index(t);
    const j = Math.min(i + 1, track.length - 1);
    const t0 = track.at(i, 0);
    const t1 = track.at(j, 0);
    const f = t1 > t0 ? Math.min(1, Math.max(0, (t - t0) / (t1 - t0))) : 0;
    for (let k = 0; k < 3; k++) out[k] = (this.data[i * 3 + k] ?? 0) * (1 - f) + (this.data[j * 3 + k] ?? 0) * f;
    if (!across(out, axis)) anyAcross(axis, out);
    return out;
  }
}
