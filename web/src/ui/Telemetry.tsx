import { number } from '../sim/format.ts';
import { elements } from '../sim/geo.ts';
import type { Vec3 } from '../sim/track.ts';
import { PAD_ABORT } from '../sim/types.ts';
import { activeBody, useStore } from '../state/store.ts';
import { useClock } from './useClock.ts';

function Row({ label, value, unit }: { label: string; value: string; unit?: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="font-mono text-sm tabular-nums">
        {value}
        {unit && <span className="ml-1 text-2xs text-muted-foreground">{unit}</span>}
      </dd>
    </div>
  );
}

/** Live readouts for the body the camera follows. */
export function Telemetry() {
  const run = useStore((s) => s.run);
  const tracks = useStore((s) => s.tracks);
  const selected = useStore((s) => s.selected);
  const time = useClock(12);
  if (!run) return null;
  const id = activeBody(run, selected, time);
  const body = run.bodies[id];
  const track = tracks[id];
  if (!body || !track || track.length === 0) return null;
  const t = Math.min(Math.max(time, body.start), body.end);
  const v = (name: string) => track.value(name, t);
  const r: Vec3 = [0, 0, 0];
  const vel: Vec3 = [0, 0, 0];
  track.state(t, r, vel);
  const orbit = elements(r, vel);
  const alt = v('alt');
  const flying = time >= body.start && time <= body.end;
  const thrust = flying ? v('thrust') : 0;
  const ended = time > body.end;
  // A stack too heavy to rise sits on the pad until it stands down.
  const grounded = time < 0 || (body.endReason === PAD_ABORT && !ended);
  // On the pad the stack senses only the ground holding it up.
  const accel = grounded ? 9.80665 : flying ? v('accel') : 0;
  const status = grounded ? 'On the pad' : ended ? body.endReason : thrust > 0 ? 'Powered flight' : 'Coasting';

  return (
    <section aria-label="Telemetry" className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <h2 className="truncate text-sm font-medium">{body.name}</h2>
        <span className="shrink-0 text-2xs text-muted-foreground">{status}</span>
      </div>
      <dl className="flex flex-col gap-1">
        <Row label="Altitude" value={number(alt / 1000, alt < 10_000 ? 2 : 1)} unit="km" />
        <Row label="Speed" value={number(v('speed') * 3.6)} unit="km/h" />
        <Row label="Inertial speed" value={number(v('inertialSpeed'))} unit="m/s" />
        <Row label="Downrange" value={number(v('downrange') / 1000, 1)} unit="km" />
        <Row label="Flight path" value={number(v('fpa'), 1)} unit="°" />
        <Row label="Acceleration" value={number(accel / 9.80665, 2)} unit="g" />
        <Row label="Dynamic pressure" value={number(v('q') / 1000, 1)} unit="kPa" />
        <Row label="Mach" value={number(v('mach'), 2)} />
        <Row label="Thrust" value={number(thrust / 1000)} unit="kN" />
        <Row
          label="Engines"
          value={thrust > 0 ? `${number(track.step('engines', t))} × ${number(v('throttle') * 100)}%` : '—'}
        />
        <Row label="Mass" value={number(v('mass') / 1000, 2)} unit="t" />
        <Row label="Propellant" value={number(v('prop') / 1000, 2)} unit="t" />
      </dl>
      {alt > 80_000 && orbit.e < 1 && (
        <div className="flex flex-col gap-1 border-t pt-2">
          <h3 className="text-2xs text-muted-foreground">Osculating orbit</h3>
          <dl className="flex flex-col gap-1">
            <Row label="Perigee" value={number(orbit.perigeeKm)} unit="km" />
            <Row label="Apogee" value={number(orbit.apogeeKm)} unit="km" />
            <Row label="Inclination" value={number(orbit.inclination, 2)} unit="°" />
            <Row label="Period" value={number(orbit.periodMin, 1)} unit="min" />
          </dl>
        </div>
      )}
    </section>
  );
}
