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
] as const;
const STRIDE = CLOUD_FIELDS.length;

/** Every lump in the air at one moment, in the order they were released. */
export interface CloudFrame {
  count: number;
  /** Which of the record's lumps each is. */
  index: Int32Array;
  /** Capsule ends, east, north and up from the pad, m, three to a lump. */
  head: Float32Array;
  tail: Float32Array;
  radius: Float32Array;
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
    condensate: new Float32Array(lumps),
    spray: new Float32Array(lumps),
    alumina: new Float32Array(lumps),
    soot: new Float32Array(lumps),
    temperature: new Float32Array(lumps),
    column: new Uint8Array(lumps),
    grown: new Float32Array(lumps),
  };
}

export class CloudTrack {
  readonly lumps: number;
  /** Each lump's place among the column's slices in the order they were released; −1 for the ground cloud's. */
  readonly slices: Int32Array;
  private readonly times: number[];
  private readonly data: Float32Array;
  private readonly jet: JetSample[];

  constructor(info: CloudInfo, data: Float32Array) {
    if (info.fields.length !== STRIDE || info.fields.some((f, i) => f !== CLOUD_FIELDS[i]))
      throw new Error(`Unexpected cloud fields: ${info.fields.join(', ')}`);
    if (data.length !== info.lumps * info.times.length * STRIDE) throw new Error('The cloud record is the wrong size');
    this.lumps = info.lumps;
    this.times = info.times;
    this.data = data;
    this.jet = info.jet;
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
   * How far behind the stack's engines its exhaust is still a jet at `t`, m, between firings; 0
   * outside the record. `end` gets where it ends, east, north and up from the pad.
   */
  jetAt(t: number, end?: number[]): number {
    const jet = this.jet;
    const last = jet.length - 1;
    if (last < 0 || t < (jet[0]?.t ?? 0) || t > (jet[last]?.t ?? 0)) return 0;
    let lo = 0;
    let hi = last;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if ((jet[mid]?.t ?? 0) <= t) lo = mid;
      else hi = mid;
    }
    const a = jet[lo];
    const b = jet[hi];
    if (!a || !b) return 0;
    const f = b.t > a.t ? (t - a.t) / (b.t - a.t) : 0;
    if (end) for (let j = 0; j < 3; j++) end[j] = (a.end[j] ?? 0) + ((b.end[j] ?? 0) - (a.end[j] ?? 0)) * f;
    return a.reach + (b.reach - a.reach) * f;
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
