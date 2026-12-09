const pad = (n: number) => String(n).padStart(2, '0');

/** Mission time as launch broadcasts show it: T+00:02:28, T-00:00:10. */
export function missionTime(t: number): string {
  const sign = t < 0 ? '-' : '+';
  const s = Math.floor(Math.abs(t));
  return `T${sign}${pad(Math.floor(s / 3600))}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}`;
}

/** Compact T+ for lists: T+2:28, T+1:05:00. */
export function shortTime(t: number): string {
  const sign = t < 0 ? '−' : '+';
  const s = Math.round(Math.abs(t));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h > 0 ? `T${sign}${h}:${pad(m)}:${pad(s % 60)}` : `T${sign}${m}:${pad(s % 60)}`;
}

/** How far the simulation runs ahead of or behind a published time, to a tenth of a second. */
export function offset(simulatedMinusPublished: number): string {
  const tenths = Math.round(simulatedMinusPublished * 10) / 10;
  if (tenths === 0) return 'on time';
  return `${Math.abs(tenths).toFixed(1)} s ${tenths > 0 ? 'late' : 'early'}`;
}

export function number(value: number, digits = 0): string {
  if (!Number.isFinite(value)) return '—';
  // Values that round to zero print as 0, not −0.
  if (Math.abs(value) < 0.5 * 10 ** -digits) value = 0;
  return value.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

export function mass(kg: number): string {
  return kg >= 10_000 ? `${number(kg / 1000, 1)} t` : `${number(kg)} kg`;
}

/** A duration in compact form: 42 s, 8 min 30 s, 1 h 05 min. */
export function duration(seconds: number): string {
  const s = Math.round(Math.abs(seconds));
  if (s < 90) return `${s} s`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return `${h} h ${pad(m)} min`;
  return s % 60 === 0 ? `${m} min` : `${m} min ${s % 60} s`;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** An ISO 8601 instant in UTC: 13 Nov 2025 23:15 UTC. */
export function utcDateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())} UTC`;
}
