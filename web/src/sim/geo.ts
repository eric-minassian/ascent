// Earth frames on the JavaScript side: WGS84, and the turn between inertial and Earth-fixed.
import type { Vec3 } from './track.ts';

export const R_EQ = 6_378_137;
export const FLATTENING = 1 / 298.257_223_563;
export const E2 = FLATTENING * (2 - FLATTENING);
export const MU = 3.986_004_418e14;
export const OMEGA = 7.292_115e-5;
const DEG = Math.PI / 180;

export function geodeticToEcef(latDeg: number, lonDeg: number, alt: number, out: Vec3 = [0, 0, 0]): Vec3 {
  const lat = latDeg * DEG;
  const lon = lonDeg * DEG;
  const s = Math.sin(lat);
  const n = R_EQ / Math.sqrt(1 - E2 * s * s);
  out[0] = (n + alt) * Math.cos(lat) * Math.cos(lon);
  out[1] = (n + alt) * Math.cos(lat) * Math.sin(lon);
  out[2] = (n * (1 - E2) + alt) * s;
  return out;
}

/** Inertial → Earth-fixed for Earth rotation angle `theta`, in place. */
export function eciToEcef(v: Vec3, theta: number, out: Vec3 = v): Vec3 {
  const c = Math.cos(theta);
  const s = Math.sin(theta);
  const x = c * v[0] + s * v[1];
  const y = -s * v[0] + c * v[1];
  out[0] = x;
  out[1] = y;
  out[2] = v[2];
  return out;
}

export interface OrbitElements {
  a: number;
  e: number;
  inclination: number;
  perigeeKm: number;
  apogeeKm: number;
  periodMin: number;
}

/** Two-body osculating elements of an inertial state. */
export function elements(r: Vec3, v: Vec3): OrbitElements {
  const rn = Math.hypot(r[0], r[1], r[2]);
  const v2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
  const h: Vec3 = [r[1] * v[2] - r[2] * v[1], r[2] * v[0] - r[0] * v[2], r[0] * v[1] - r[1] * v[0]];
  const hn = Math.hypot(h[0], h[1], h[2]);
  const energy = v2 / 2 - MU / rn;
  const a = -MU / (2 * energy);
  const e = Math.sqrt(Math.max(0, 1 + (2 * energy * hn * hn) / (MU * MU)));
  const inclination = Math.acos(Math.min(1, Math.max(-1, h[2] / hn))) / DEG;
  const rp = (hn * hn) / MU / (1 + e);
  const ra = e < 1 ? a * (1 + e) : Number.POSITIVE_INFINITY;
  return {
    a,
    e,
    inclination,
    perigeeKm: (rp - R_EQ) / 1000,
    apogeeKm: (ra - R_EQ) / 1000,
    periodMin: e < 1 ? (2 * Math.PI * Math.sqrt((a * a * a) / MU)) / 60 : Number.POSITIVE_INFINITY,
  };
}
