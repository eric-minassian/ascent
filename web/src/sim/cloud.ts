// The simulator's exhaust cloud (crates/sim/src/cloud.rs) read back at any moment: each lump a
// capsule east, north and up from the pad, holding its share of its parcel.
import type { CloudInfo, JetSample } from './types.ts';

/** The record's fields, in order; the simulator's must match. */
export const CLOUD_FIELDS = [
  'headX',
  'headY',
  'headZ',
  'tailX',
  'tailY',
  'tailZ',
  'radius',
  'condensate',
  'spray',
  'alumina',
  'soot',
  'temperature',
  'column',
  'flat',
] as const;
const STRIDE = CLOUD_FIELDS.length;

/** Fields of each station along the jet, in order; the simulator's must match. */
export const JET_FIELDS = [
  'x',
  'radius',
  'speed',
  'share',
  'temperature',
  'condensate',
  'east',
  'north',
  'up',
] as const;
export const JET_STRIDE = JET_FIELDS.length;

/** Every lump in the air at one moment, in the order they were released. */
export interface CloudFrame {
  count: number;
  /** Which of the record's lumps each is. */
  index: Int32Array;
  /** Capsule ends, east, north and up from the pad, m, three to a lump. */
  head: Float32Array;
  tail: Float32Array;
  /** Its radius across, m, and how many times wider than tall it's squashed. */
  radius: Float32Array;
  flat: Float32Array;
  /** Extinction cross-sections of the condensate and the deluge's drops, m². */
  condensate: Float32Array;
  spray: Float32Array;
  /** Alumina and soot, kg. */
  alumina: Float32Array;
  soot: Float32Array;
  temperature: Float32Array;
  /** Whether the lump is a slice of the column still, rather than part of the ground cloud. */
  column: Uint8Array;
  /** How much of itself a lump released since the last sample has grown into; 1 for the rest. */
  grown: Float32Array;
}

export function emptyFrame(lumps: number): CloudFrame {
  return {
    count: 0,
    index: new Int32Array(lumps),
    head: new Float32Array(lumps * 3),
    tail: new Float32Array(lumps * 3),
    radius: new Float32Array(lumps),
    flat: new Float32Array(lumps),
    condensate: new Float32Array(lumps),
    spray: new Float32Array(lumps),
    alumina: new Float32Array(lumps),
    soot: new Float32Array(lumps),
    temperature: new Float32Array(lumps),
    column: new Uint8Array(lumps),
    grown: new Float32Array(lumps),
  };
}

/** The stack's jet at one moment. */
export interface JetProfile {
  /** m behind the exits down their axis it runs, and where it ends, east, north and up from the pad, m. */
  reach: number;
  end: number[];
  /** Whether it gives out in the air and feeds the column there. */
  column: boolean;
  /** Exhaust, kg/s; its alumina's and soot's shares; the air's speed past the vehicle along the jet, m/s. */
  flow: number;
  alumina: number;
  soot: number;
  coflow: number;
  /** Stations from the exits out to `reach`, evenly spaced in log distance along the jet, `JET_FIELDS` each; none when 0. */
  count: number;
  stations: Float32Array;
}

export function emptyProfile(stations: number): JetProfile {
  return {
    reach: 0,
    end: [0, 0, 0],
    column: false,
    flow: 0,
    alumina: 0,
    soot: 0,
    coflow: 0,
    count: 0,
    stations: new Float32Array(stations * JET_STRIDE),
  };
}

export class CloudTrack {
  readonly lumps: number;
  /** Each lump's place among the column's slices in the order they were released; −1 for the ground cloud's. */
  readonly slices: Int32Array;
  private readonly times: number[];
  private readonly data: Float32Array;
  private readonly jet: JetSample[];
  /** Stations along each firing's jet. */
  readonly stations: number;
  private readonly profiles: Float32Array;

  constructor(info: CloudInfo, data: Float32Array, jet: Float32Array) {
    if (info.fields.length !== STRIDE || info.fields.some((f, i) => f !== CLOUD_FIELDS[i]))
      throw new Error(`Unexpected cloud fields: ${info.fields.join(', ')}`);
    if (data.length !== info.lumps * info.times.length * STRIDE) throw new Error('The cloud record is the wrong size');
    if (info.jetFields.length !== JET_STRIDE || info.jetFields.some((f, i) => f !== JET_FIELDS[i]))
      throw new Error(`Unexpected jet fields: ${info.jetFields.join(', ')}`);
    if (jet.length !== info.jet.length * info.stations * JET_STRIDE)
      throw new Error('The jet record is the wrong size');
    this.lumps = info.lumps;
    this.times = info.times;
    this.data = data;
    this.jet = info.jet;
    this.stations = info.stations;
    this.profiles = jet;
    this.slices = new Int32Array(info.lumps).fill(-1);
    let slices = 0;
    for (let i = 0; i < info.lumps; i++) {
      for (let k = 0; k < info.times.length; k++) {
        const at = (k * info.lumps + i) * STRIDE;
        if ((data[at + 6] ?? 0) <= 0) continue;
        if (data[at + 12] === 1) this.slices[i] = slices++;
        break;
      }
    }
  }

  get start(): number {
    return this.times[0] ?? 0;
  }

  get end(): number {
    return this.times.at(-1) ?? 0;
  }

  /**
   * The stack's jet at `t`, between firings, into `out`; false outside the record. Each firing's
   * stations run from its exits to its end evenly in log x, so the n-th of one blends with the
   * n-th of the next.
   */
  jetProfile(t: number, out: JetProfile): boolean {
    const at = this.firings(t);
    if (!at) return false;
    const [a, b, f, i, j] = at;
    const mix = (p: number, q: number) => p + (q - p) * f;
    out.reach = mix(a.reach, b.reach);
    for (let k = 0; k < 3; k++) out.end[k] = mix(a.end[k] ?? 0, b.end[k] ?? 0);
    const nearer = f < 0.5 ? a : b;
    out.column = nearer.column;
    out.flow = mix(a.flow, b.flow);
    out.alumina = mix(a.alumina, b.alumina);
    out.soot = mix(a.soot, b.soot);
    out.coflow = mix(a.coflow, b.coflow);
    const n = this.stations * JET_STRIDE;
    const p = this.profiles;
    if (a.reach > 0 && b.reach > 0) {
      for (let k = 0; k < n; k++) out.stations[k] = mix(p[i * n + k] ?? 0, p[j * n + k] ?? 0);
      out.count = this.stations;
    } else if (nearer.reach > 0) {
      // Where it starts or stops being followed, the nearer firing's whole.
      out.stations.set(p.subarray((nearer === a ? i : j) * n, (nearer === a ? i : j) * n + n));
      out.reach = nearer.reach;
      out.count = this.stations;
    } else {
      out.count = 0;
    }
    return true;
  }

  /** The firings either side of `t` and how far between them it is, with their places in the record. */
  private firings(t: number): [JetSample, JetSample, number, number, number] | null {
    const jet = this.jet;
    const last = jet.length - 1;
    if (last < 0 || t < (jet[0]?.t ?? 0) || t > (jet[last]?.t ?? 0)) return null;
    let lo = 0;
    let hi = last;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if ((jet[mid]?.t ?? 0) <= t) lo = mid;
      else hi = mid;
    }
    const a = jet[lo];
    const b = jet[hi];
    if (!a || !b) return null;
    return [a, b, b.t > a.t ? (t - a.t) / (b.t - a.t) : 0, lo, hi];
  }

  /**
   * The lumps at `t` s from liftoff, in straight lines between samples. One released between two
   * samples grows from nothing to its size at the later one, holding as much of its parcel as it
   * has grown into.
   */
  at(t: number, out: CloudFrame): CloudFrame {
    out.count = 0;
    const times = this.times;
    const n = times.length;
    if (n === 0 || t < (times[0] ?? 0)) return out;
    // The sample at or before t.
    let lo = 0;
    let hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if ((times[mid] ?? 0) <= t) lo = mid;
      else hi = mid - 1;
    }
    const k = lo;
    const next = Math.min(k + 1, n - 1);
    const t0 = times[k] ?? 0;
    const t1 = times[next] ?? t0;
    const f = t1 > t0 ? Math.min((t - t0) / (t1 - t0), 1) : 0;
    const d = this.data;
    const rowA = k * this.lumps * STRIDE;
    const rowB = next * this.lumps * STRIDE;
    for (let i = 0; i < this.lumps; i++) {
      const a = rowA + i * STRIDE;
      const b = rowB + i * STRIDE;
      const ra = d[a + 6] ?? 0;
      const rb = d[b + 6] ?? 0;
      if (ra <= 0 && (rb <= 0 || f <= 0)) continue;
      // Blend from the earlier sample, or grow in from the later one's.
      const [from, w, grow] = ra > 0 ? [a, f, 1] : [b, 0, f];
      const to = ra > 0 && rb > 0 ? b : from;
      const lerp = (j: number) => {
        const x = d[from + j] ?? 0;
        return x + ((d[to + j] ?? 0) - x) * w;
      };
      const c = out.count++;
      out.index[c] = i;
      for (let j = 0; j < 3; j++) {
        out.head[c * 3 + j] = lerp(j);
        out.tail[c * 3 + j] = lerp(3 + j);
      }
      out.radius[c] = lerp(6) * grow;
      out.flat[c] = lerp(13);
      out.condensate[c] = lerp(7) * grow;
      out.spray[c] = lerp(8) * grow;
      out.alumina[c] = lerp(9) * grow;
      out.soot[c] = lerp(10) * grow;
      out.temperature[c] = lerp(11);
      out.column[c] = (w < 0.5 ? d[from + 12] : d[to + 12]) === 1 ? 1 : 0;
      out.grown[c] = grow;
    }
    return out;
  }
}
