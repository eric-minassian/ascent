import { describe, expect, it } from 'vitest';
import { fractionToTime, timeToFraction } from './timeScale.ts';

describe('scrubber scale', () => {
  it('runs from the countdown to the end and round-trips', () => {
    expect(timeToFraction(-10, 10_800)).toBe(0);
    expect(timeToFraction(10_800, 10_800)).toBeCloseTo(1, 12);
    for (const t of [-5, 0, 148, 600, 3600])
      expect(fractionToTime(timeToFraction(t, 10_800), 10_800)).toBeCloseTo(t, 6);
  });

  it('gives the first ten minutes close to half the track', () => {
    const f = timeToFraction(600, 10_800);
    expect(f).toBeGreaterThan(0.4);
    expect(f).toBeLessThan(0.55);
  });
});
