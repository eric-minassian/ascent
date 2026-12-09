// The scrubber's scale: logarithmic in time since the countdown's start, so the first minutes of
// powered flight get as much room as the hours of coasting that follow.
const TAU = 60;
const START = -10;

export function timeToFraction(t: number, end: number): number {
  return Math.log1p((t - START) / TAU) / Math.log1p((end - START) / TAU);
}

export function fractionToTime(f: number, end: number): number {
  return START + TAU * Math.expm1(f * Math.log1p((end - START) / TAU));
}
