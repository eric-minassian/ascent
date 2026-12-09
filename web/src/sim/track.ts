// Reading a body's sampled track at any instant. Positions use cubic Hermite interpolation on the
// sampled velocities, which stays well under a metre between samples seconds apart on orbit.

export type Vec3 = [number, number, number];

export class Track {
  readonly data: Float64Array;
  readonly stride: number;
  readonly length: number;
  private readonly col: Record<string, number>;
  private last = 0;

  constructor(data: Float64Array, fields: string[]) {
    this.data = data;
    this.stride = fields.length;
    this.length = Math.floor(data.length / this.stride);
    this.col = Object.fromEntries(fields.map((f, i) => [f, i]));
  }

  column(name: string): number {
    const c = this.col[name];
    if (c === undefined) throw new Error(`No track field ${name}`);
    return c;
  }

  get start(): number {
    return this.length > 0 ? this.at(0, 0) : 0;
  }

  get end(): number {
    return this.length > 0 ? this.at(this.length - 1, 0) : 0;
  }

  at(i: number, column: number): number {
    return this.data[i * this.stride + column] ?? Number.NaN;
  }

  covers(t: number): boolean {
    return this.length > 0 && t >= this.start && t <= this.end;
  }

  /** The sample index i with t_i <= t < t_{i+1}, clamped to the track. */
  index(t: number): number {
    const n = this.length;
    if (n < 2 || t <= this.start) return 0;
    if (t >= this.end) return n - 2;
    // Playback mostly moves forward a little: try around the last answer first.
    let i = this.last;
    if (i < n - 1 && this.at(i, 0) <= t && t < this.at(i + 1, 0)) return i;
    if (i + 1 < n - 1 && this.at(i + 1, 0) <= t && t < this.at(i + 2, 0)) return (this.last = i + 1);
    let lo = 0;
    let hi = n - 1;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (this.at(mid, 0) <= t) lo = mid;
      else hi = mid;
    }
    this.last = lo;
    return lo;
  }

  /** A field, linearly interpolated. */
  value(name: string, t: number): number {
    const c = this.column(name);
    if (this.length === 1) return this.at(0, c);
    const i = this.index(t);
    const t0 = this.at(i, 0);
    const t1 = this.at(i + 1, 0);
    const f = t1 > t0 ? Math.min(1, Math.max(0, (t - t0) / (t1 - t0))) : 0;
    return this.at(i, c) + (this.at(i + 1, c) - this.at(i, c)) * f;
  }

  /** A field at the sample at or before `t` (for stepwise values such as engine count). */
  step(name: string, t: number): number {
    const c = this.column(name);
    const i = this.index(t);
    return t >= this.at(i + 1, 0) ? this.at(i + 1, c) : this.at(i, c);
  }

  /** Inertial position and velocity at `t`. */
  state(t: number, pos: Vec3, vel: Vec3): void {
    const x = this.column('x');
    const vx = this.column('vx');
    if (this.length === 1) {
      for (let k = 0; k < 3; k++) {
        pos[k] = this.at(0, x + k);
        vel[k] = this.at(0, vx + k);
      }
      return;
    }
    const i = this.index(t);
    const t0 = this.at(i, 0);
    const t1 = this.at(i + 1, 0);
    const h = t1 - t0;
    const s = h > 0 ? Math.min(1, Math.max(0, (t - t0) / h)) : 0;
    const s2 = s * s;
    const s3 = s2 * s;
    const h00 = 2 * s3 - 3 * s2 + 1;
    const h10 = s3 - 2 * s2 + s;
    const h01 = -2 * s3 + 3 * s2;
    const h11 = s3 - s2;
    const d00 = 6 * s2 - 6 * s;
    const d10 = 3 * s2 - 4 * s + 1;
    const d01 = -6 * s2 + 6 * s;
    const d11 = 3 * s2 - 2 * s;
    for (let k = 0; k < 3; k++) {
      const p0 = this.at(i, x + k);
      const p1 = this.at(i + 1, x + k);
      const v0 = this.at(i, vx + k);
      const v1 = this.at(i + 1, vx + k);
      pos[k] = h00 * p0 + h10 * h * v0 + h01 * p1 + h11 * h * v1;
      vel[k] = h > 0 ? (d00 * p0 + d10 * h * v0 + d01 * p1 + d11 * h * v1) / h : v0;
    }
  }

  /** The vehicle's long axis (inertial unit vector), interpolated. */
  attitude(t: number, out: Vec3): void {
    const a = this.column('ax');
    const i = this.index(t);
    const t0 = this.at(i, 0);
    const t1 = this.at(i + 1, 0);
    const f = this.length > 1 && t1 > t0 ? Math.min(1, Math.max(0, (t - t0) / (t1 - t0))) : 0;
    let n = 0;
    for (let k = 0; k < 3; k++) {
      const v =
        this.at(i, a + k) + ((this.length > 1 ? this.at(i + 1, a + k) : this.at(i, a + k)) - this.at(i, a + k)) * f;
      out[k] = v;
      n += v * v;
    }
    n = Math.sqrt(n) || 1;
    for (let k = 0; k < 3; k++) out[k] = (out[k] ?? 0) / n;
  }
}
