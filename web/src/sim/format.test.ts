import { describe, expect, it } from 'vitest';
import { duration, mass, missionTime, number, offset, shortTime, utcDateTime } from './format.ts';

describe('format', () => {
  it('writes mission time as launch broadcasts do', () => {
    expect(missionTime(-10)).toBe('T-00:00:10');
    expect(missionTime(148.7)).toBe('T+00:02:28');
    expect(missionTime(3725)).toBe('T+01:02:05');
    expect(shortTime(148.7)).toBe('T+2:29');
    expect(shortTime(3725)).toBe('T+1:02:05');
  });

  it('prints values that round to zero without a sign', () => {
    expect(number(-0.0001, 2)).toBe('0.00');
    expect(number(1234.567, 1)).toBe('1,234.6');
    expect(number(Number.NaN)).toBe('—');
  });

  it('says which way the simulation misses a published time', () => {
    expect(offset(0.62)).toBe('0.6 s late');
    expect(offset(-7.34)).toBe('7.3 s early');
    expect(offset(0.04)).toBe('on time');
  });

  it('switches mass and duration units where they read best', () => {
    expect(mass(800)).toBe('800 kg');
    expect(mass(16_800)).toBe('16.8 t');
    expect(duration(42)).toBe('42 s');
    expect(duration(510)).toBe('8 min 30 s');
    expect(duration(3900)).toBe('1 h 05 min');
  });

  it('writes instants in UTC whatever the local zone', () => {
    expect(utcDateTime('2025-11-13T23:15Z')).toBe('13 Nov 2025 23:15 UTC');
    expect(utcDateTime('2026-04-19T11:25:00Z')).toBe('19 Apr 2026 11:25 UTC');
    expect(utcDateTime('not a time')).toBe('not a time');
  });
});
