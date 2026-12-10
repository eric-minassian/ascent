import { Alert, AlertDescription } from '@eric-minassian/design/alert';
import { Badge } from '@eric-minassian/design/badge';
import type { ReactNode } from 'react';
import { duration, mass, number, offset, shortTime, utcDateTime } from '../sim/format.ts';
import type { Comparison, Elements, Landing } from '../sim/types.ts';
import { useStore } from '../state/store.ts';

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-1">
      <h3 className="text-xs font-medium text-muted-foreground">{title}</h3>
      <dl className="flex flex-col gap-0.5">{children}</dl>
    </section>
  );
}

function Item({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-3 text-sm">
      <dt className="text-secondary-label">{label}</dt>
      <dd className="text-right tabular-nums">{children}</dd>
    </div>
  );
}

const orbit = (e: Elements) => `${number(e.perigeeKm)} × ${number(e.apogeeKm)} km, ${number(e.inclination, 2)}°`;
const orbitLabel = (e: Elements) => (e.mean ? 'Mean orbit' : 'Orbit');

/** Bound for the Moon or beyond: the osculating apogee near Earth says little, the C3 says it all. */
const departure = (e: Elements) => e.eccentricity >= 1 || e.apogeeKm > 100_000;

/** How closely the simulated events keep to the provider's published times. */
function Timeline({ comparison }: { comparison: Comparison }) {
  const reached = comparison.events.flatMap((c) =>
    c.difference === null ? [] : [{ label: c.label, delta: c.difference }],
  );
  const missed = comparison.events.filter((c) => c.difference === null);
  const largest = reached.reduce<(typeof reached)[number] | null>(
    (worst, c) => (worst && Math.abs(worst.delta) >= Math.abs(c.delta) ? worst : c),
    null,
  );
  const mean = reached.reduce((sum, c) => sum + Math.abs(c.delta), 0) / reached.length;
  return (
    <Section title={`Against ${comparison.source}’s timeline`}>
      <Item label="Events compared">{reached.length}</Item>
      {largest && (
        <>
          <Item label="Mean difference">{number(mean, 1)} s</Item>
          <Item label="Largest difference">
            {largest.label}, {offset(largest.delta)}
          </Item>
        </>
      )}
      {missed.length > 0 && <Item label="Not reached">{missed.map((c) => c.label).join(', ')}</Item>}
    </Section>
  );
}

/** How a vehicle flown back ends: on legs, in the tower's arms, or at sea. */
const ending = (l: Landing) =>
  l.caught
    ? { noun: 'catch', done: 'Caught' }
    : l.splashdown
      ? { noun: 'splashdown', done: 'Splashed down' }
      : { noun: 'landing', done: 'Landed' };

function LandingSection({ who, landing }: { who: string; landing: Landing }) {
  const end = ending(landing);
  return (
    <Section title={`${who} ${end.noun}`}>
      <Item label="Result">
        <Badge variant={landing.success ? 'success' : 'error'} size="sm">
          {landing.success ? end.done : 'Lost'}
        </Badge>
      </Item>
      <Item label="Target">{landing.target}</Item>
      <Item label="Time">{shortTime(landing.t)}</Item>
      <Item label="Downrange">{number(landing.downrangeKm)} km</Item>
      <Item label="Miss distance">{number(landing.missM, 1)} m</Item>
      <Item
        label={landing.splashdown ? 'Speed at the water' : landing.caught ? 'Speed when caught' : 'Touchdown speed'}
      >
        {number(landing.verticalSpeed, 1)} m/s down, {number(landing.horizontalSpeed, 1)} m/s across
      </Item>
      <Item label="Propellant left">{mass(landing.propLeft)}</Item>
    </Section>
  );
}

const OUTCOME = {
  success: { label: 'Success', variant: 'success' },
  partial: { label: 'Partial success', variant: 'warning' },
  failure: { label: 'Failure', variant: 'error' },
  '': { label: 'Incomplete', variant: 'secondary' },
} as const;

export function Summary() {
  const run = useStore((s) => s.run);
  if (!run) return null;
  const s = run.summary;
  const outcome = OUTCOME[s.outcome];
  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center justify-between gap-2">
        <Badge variant={outcome.variant}>{outcome.label}</Badge>
        <span className="text-2xs text-muted-foreground">Simulated in {number(run.elapsedMs)} ms</span>
      </div>
      {s.warnings.length > 0 && (
        <Alert variant="warning">
          <AlertDescription>
            <ul className="flex list-disc flex-col gap-1 pl-4">
              {s.warnings.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
      <Section title="Launch">
        <Item label="Liftoff mass">{mass(s.liftoffMass)}</Item>
        <Item label="Payload">{mass(s.payloadMass)}</Item>
        <Item label="Launch azimuth">{number(s.launchAzimuthDeg, 1)}°</Item>
        {s.pitchKickDeg !== null && <Item label="Pitch kick">{number(s.pitchKickDeg, 2)}°</Item>}
        {s.maxQ && (
          <Item label="Max-Q">
            {number(s.maxQ.value / 1000, 1)} kPa at {shortTime(s.maxQ.t)}, {number(s.maxQ.altKm, 1)} km
          </Item>
        )}
        {s.maxAccelG && (
          <Item label="Peak acceleration">
            {number(s.maxAccelG.value, 2)} g at {shortTime(s.maxAccelG.t)}
          </Item>
        )}
      </Section>
      <Section title="Atmosphere">
        {s.weather ? (
          <>
            {/* The station id (in parentheses) is on the mission form. */}
            <Item label="Sounding">{s.weather.station.replace(/\s*\(.*\)$/, '')}</Item>
            <Item label="Released">{utcDateTime(s.weather.released)}</Item>
            {s.weather.maxQWind && (
              <Item label="Wind at max-Q">
                {number(s.weather.maxQWind[0])} m/s from {number(s.weather.maxQWind[1])}°
              </Item>
            )}
            {s.landingWeather && (
              <Item label="Landing sonde">
                {s.landingWeather.station !== s.weather.station &&
                  `${s.landingWeather.station.replace(/\s*\(.*\)$/, '')}, `}
                {utcDateTime(s.landingWeather.released)}
              </Item>
            )}
          </>
        ) : (
          <Item label="Model">US Standard 1976</Item>
        )}
      </Section>
      {s.meco && (
        <Section title="Main engine cutoff">
          <Item label="Time">{shortTime(s.meco.t)}</Item>
          <Item label="Altitude">{number(s.meco.altKm, 1)} km</Item>
          <Item label="Speed">{number(s.meco.speed * 3.6)} km/h</Item>
          <Item label="Downrange">{number(s.meco.downrangeKm)} km</Item>
        </Section>
      )}
      {s.seco && (
        <Section title="Second-stage cutoff">
          <Item label="Time">{shortTime(s.seco.t)}</Item>
          <Item label="Altitude">{number(s.seco.altKm, 1)} km</Item>
          <Item label="Inertial speed">{number(s.seco.inertialSpeed)} m/s</Item>
          {s.insertion && <Item label={orbitLabel(s.insertion)}>{orbit(s.insertion)}</Item>}
          {s.upperPropAtSeco !== null && <Item label="Propellant left">{mass(s.upperPropAtSeco)}</Item>}
        </Section>
      )}
      {s.deploy && s.deployTime !== null && (
        <Section title="Deployment">
          <Item label="Time">
            {shortTime(s.deployTime)} ({duration(s.deployTime)})
          </Item>
          {s.deployC3 !== null && departure(s.deploy) ? (
            <>
              <Item label="Orbit">
                {number(s.deploy.perigeeKm)} km perigee, {number(s.deploy.inclination, 2)}°
              </Item>
              <Item label="C3">{number(s.deployC3, 2)} km²/s²</Item>
            </>
          ) : (
            <>
              <Item label={orbitLabel(s.deploy)}>{orbit(s.deploy)}</Item>
              <Item label="Period">{number(s.deploy.periodMin, 1)} min</Item>
            </>
          )}
        </Section>
      )}
      {s.sideLandings.map((landing) => (
        <LandingSection key={landing.booster} who={landing.booster} landing={landing} />
      ))}
      {s.landing && <LandingSection who="Booster" landing={s.landing} />}
      {s.upperLanding && <LandingSection who={s.upperLanding.booster} landing={s.upperLanding} />}
      {s.published && <Timeline comparison={s.published} />}
    </div>
  );
}
