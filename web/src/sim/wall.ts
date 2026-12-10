// Reading a body's nozzle-skirt temperatures (crates/sim/src/skirt.rs `record`) at any instant.
// Rows run only while a skirt fires or still glows: time, the exhaust whose skirt it is, then the
// temperature (K) of each station from the skirt's top to its lip.

export class WallRecord {
  private readonly data: Float32Array;
  private readonly stride: number;
  private readonly length: number;
  private last = 0;

  constructor(data: Float32Array, stations: number) {
    this.data = data;
    this.stride = stations + 2;
    this.length = Math.floor(data.length / this.stride);
  }

  private time(i: number): number {
    return this.data[i * this.stride] ?? Number.NaN;
  }

  private row(t: number): number {
    let i = this.last;
    if (i < this.length - 1 && this.time(i) <= t && t < this.time(i + 1)) return i;
    let lo = 0;
    let hi = this.length - 1;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (this.time(mid) <= t) lo = mid;
      else hi = mid;
    }
    this.last = lo;
    return lo;
  }

  /**
   * Writes each station's temperature at `t` into `out` and returns whose exhaust's skirt it is, or
   * −1 when no skirt glows then (before the first row, past the last).
   */
  at(t: number, out: Float32Array): number {
    if (this.length < 2 || t < this.time(0) || t > this.time(this.length - 1)) return -1;
    const i = this.row(t);
    const a = i * this.stride;
    const b = a + this.stride;
    const exhaust = this.data[a + 1] ?? -1;
    // A skirt doesn't blend into the next stage's.
    const f = this.data[b + 1] === exhaust ? (t - this.time(i)) / (this.time(i + 1) - this.time(i)) : 0;
    for (let k = 0; k < out.length; k++) {
      const t0 = this.data[a + 2 + k] ?? 0;
      const t1 = this.data[b + 2 + k] ?? t0;
      out[k] = t0 + (t1 - t0) * f;
    }
    return exhaust;
  }
}
