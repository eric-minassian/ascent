import { Button } from '@eric-minassian/design/button';
import { Field, FieldDescription, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@eric-minassian/design/field';
import { Input } from '@eric-minassian/design/input';
import { NativeSelect, NativeSelectOption } from '@eric-minassian/design/native-select';
import { Spinner } from '@eric-minassian/design/spinner';
import { useId, useState } from 'react';
import { utcDateTime } from '../sim/format.ts';
import type { MissionSpec } from '../sim/types.ts';
import { useStore } from '../state/store.ts';

/** A number field that only commits a valid value, so typing through "" or "-" doesn't fight back. */
function NumberInput({
  value,
  onChange,
  min,
  max,
  step = 1,
  id,
}: {
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  id: string;
}) {
  // While focused the field shows what's typed; otherwise the committed value.
  const [text, setText] = useState<string | null>(null);
  return (
    <Input
      id={id}
      type="number"
      inputMode="decimal"
      size="compact"
      font="mono"
      value={text ?? String(value)}
      onFocus={() => setText(String(value))}
      min={min}
      max={max}
      step={step}
      onChange={(e) => {
        setText(e.target.value);
        const n = Number(e.target.value);
        if (
          e.target.value.trim() !== '' &&
          Number.isFinite(n) &&
          (min === undefined || n >= min) &&
          (max === undefined || n <= max)
        )
          onChange(n);
      }}
      onBlur={() => setText(null)}
    />
  );
}

function NumberField({
  label,
  unit,
  ...props
}: { label: string; unit?: string } & Omit<Parameters<typeof NumberInput>[0], 'id'>) {
  const id = useId();
  return (
    <Field>
      <FieldLabel htmlFor={id}>
        {label}
        {unit && <span className="font-normal text-muted-foreground">{unit}</span>}
      </FieldLabel>
      <NumberInput id={id} {...props} />
    </Field>
  );
}

/** ISO 8601 UTC ↔ the `datetime-local` value, read as UTC. */
const toLocalInput = (iso: string) => iso.replace(/Z$/, '').slice(0, 16);
const fromLocalInput = (value: string) => `${value}:00Z`;

export function MissionEditor() {
  const catalog = useStore((s) => s.catalog);
  const current = useStore((s) => s.mission);
  const status = useStore((s) => s.status);
  const error = useStore((s) => s.error);
  const [draft, setDraft] = useState<MissionSpec | null>(current);
  // A new run (from here or elsewhere) resets the form to the mission it ran.
  const [base, setBase] = useState(current);
  if (current !== base) {
    setBase(current);
    setDraft(current);
  }
  const ids = {
    preset: useId(),
    vehicle: useId(),
    payload: useId(),
    site: useId(),
    time: useId(),
    atmosphere: useId(),
    direction: useId(),
    recovery: useId(),
  };
  if (!catalog || !draft) return null;

  // The provider's timeline describes the preset as flown: a changed vehicle, payload, orbit, site
  // or clock makes it another flight, but the same flight through another atmosphere still compares.
  const update = (patch: Partial<MissionSpec>) =>
    setDraft({ ...draft, ...patch, ...(Object.keys(patch).every((k) => k === 'weather') ? {} : { published: null }) });
  // A plane fixed in space (a station's), and the azimuth and drop zone the range sets, hold for
  // this pad at this moment only: another site, clock, inclination or direction flies the plane
  // through the pad.
  const throughPad = { ...draft.orbit, raanDeg: null, launchAzimuthDeg: null, firstStageDrop: null };
  const recovery = draft.recovery;
  const ship = recovery?.target.kind === 'droneShip' ? recovery.target : null;
  const preset = catalog.missions.find((m) => m.id === draft.id);
  // Only boosters built to fly back (grid fins, restartable engines, legs) can land.
  const reusable = draft.vehicle.boosterDescentDrag != null;
  // A balloon sounding describes the air over its own launch site only.
  const sounding = draft.weather ?? (preset?.site.id === draft.site.id ? preset.weather : null) ?? null;

  return (
    // NumberInput commits only valid values itself; the browser's step check would refuse to
    // submit a preset whose value isn't on the step grid (an inclination of 53.16°).
    <form
      noValidate
      className="flex flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        void useStore.getState().simulate({ ...draft, id: draft.id });
      }}
    >
      <Field>
        <FieldLabel htmlFor={ids.preset}>Preset</FieldLabel>
        <NativeSelect
          id={ids.preset}
          size="compact"
          value={preset ? draft.id : ''}
          onChange={(e) => {
            const m = catalog.missions.find((x) => x.id === e.target.value);
            if (m) setDraft(m);
          }}
        >
          {!preset && <NativeSelectOption value="">Custom</NativeSelectOption>}
          {catalog.missions.map((m) => (
            <NativeSelectOption key={m.id} value={m.id}>
              {m.name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
        {preset && <FieldDescription>{preset.description}</FieldDescription>}
      </Field>

      <FieldSet>
        <FieldLegend variant="label">Vehicle and payload</FieldLegend>
        <FieldGroup className="gap-3">
          <Field>
            <FieldLabel htmlFor={ids.vehicle}>Vehicle</FieldLabel>
            <NativeSelect
              id={ids.vehicle}
              size="compact"
              value={draft.vehicle.id}
              onChange={(e) => {
                const vehicle = catalog.vehicles.find((v) => v.id === e.target.value);
                if (vehicle) update({ vehicle, recovery: vehicle.boosterDescentDrag ? draft.recovery : null });
              }}
            >
              {catalog.vehicles.map((v) => (
                <NativeSelectOption key={v.id} value={v.id}>
                  {v.name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Field>
          <Field>
            <FieldLabel htmlFor={ids.payload}>Payload</FieldLabel>
            <NativeSelect
              id={ids.payload}
              size="compact"
              value={draft.payload.id}
              onChange={(e) => {
                const payload = catalog.payloads.find((p) => p.id === e.target.value);
                if (payload) update({ payload });
              }}
            >
              {catalog.payloads.map((p) => (
                <NativeSelectOption key={p.id} value={p.id}>
                  {p.name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <NumberField
              label="Count"
              value={draft.payload.count}
              min={1}
              max={200}
              onChange={(count) => update({ payload: { ...draft.payload, count: Math.round(count) } })}
            />
            <NumberField
              label="Mass each"
              unit="kg"
              value={draft.payload.mass}
              min={1}
              max={100_000}
              onChange={(mass) => update({ payload: { ...draft.payload, mass } })}
            />
          </div>
        </FieldGroup>
      </FieldSet>

      <FieldSet>
        <FieldLegend variant="label">Launch</FieldLegend>
        <FieldGroup className="gap-3">
          <Field>
            <FieldLabel htmlFor={ids.site}>Site</FieldLabel>
            <NativeSelect
              id={ids.site}
              size="compact"
              value={draft.site.id}
              onChange={(e) => {
                const site = catalog.sites.find((s) => s.id === e.target.value);
                if (site) update({ site, weather: null, orbit: throughPad });
              }}
            >
              {catalog.sites.map((s) => (
                <NativeSelectOption key={s.id} value={s.id}>
                  {s.name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Field>
          <Field>
            <FieldLabel htmlFor={ids.time}>
              Time <span className="font-normal text-muted-foreground">UTC</span>
            </FieldLabel>
            <Input
              id={ids.time}
              type="datetime-local"
              size="compact"
              value={toLocalInput(draft.launchTime)}
              onChange={(e) => {
                if (e.target.value) update({ launchTime: fromLocalInput(e.target.value), orbit: throughPad });
              }}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor={ids.atmosphere}>Atmosphere</FieldLabel>
            <NativeSelect
              id={ids.atmosphere}
              size="compact"
              value={draft.weather ? 'sounding' : 'standard'}
              disabled={!sounding}
              onChange={(e) => update({ weather: e.target.value === 'sounding' ? sounding : null })}
            >
              {sounding && (
                <NativeSelectOption value="sounding">Sounding, {utcDateTime(sounding.released)}</NativeSelectOption>
              )}
              <NativeSelectOption value="standard">US Standard Atmosphere 1976</NativeSelectOption>
            </NativeSelect>
            {draft.weather && <FieldDescription>Radiosonde from {draft.weather.station}.</FieldDescription>}
          </Field>
        </FieldGroup>
      </FieldSet>

      <FieldSet>
        <FieldLegend variant="label">Target orbit</FieldLegend>
        <FieldGroup className="gap-3">
          <div className="grid grid-cols-2 gap-3">
            <NumberField
              label="Perigee"
              unit="km"
              value={draft.orbit.perigeeKm}
              min={120}
              max={50_000}
              onChange={(perigeeKm) => update({ orbit: { ...draft.orbit, perigeeKm } })}
            />
            <NumberField
              label="Apogee"
              unit="km"
              value={draft.orbit.apogeeKm}
              min={120}
              max={400_000}
              onChange={(apogeeKm) => update({ orbit: { ...draft.orbit, apogeeKm } })}
            />
            <NumberField
              label="Inclination"
              unit="°"
              value={draft.orbit.inclinationDeg}
              min={0}
              max={180}
              step={0.01}
              onChange={(inclinationDeg) => update({ orbit: { ...throughPad, inclinationDeg } })}
            />
            <Field>
              <FieldLabel htmlFor={ids.direction}>Direction</FieldLabel>
              <NativeSelect
                id={ids.direction}
                size="compact"
                value={draft.orbit.northbound ? 'north' : 'south'}
                onChange={(e) => update({ orbit: { ...throughPad, northbound: e.target.value === 'north' } })}
              >
                <NativeSelectOption value="north">Northeast</NativeSelectOption>
                <NativeSelectOption value="south">Southeast</NativeSelectOption>
              </NativeSelect>
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <NumberField
              label="Deploy at"
              unit="min"
              value={Math.round(((draft.deployTime ?? 0) / 60) * 10) / 10}
              min={0}
              max={draft.duration / 60}
              step={0.5}
              onChange={(min) => update({ deployTime: min * 60 })}
            />
            <NumberField
              label="Release over"
              unit="min"
              value={Math.round(((draft.deployDuration ?? 0) / 60) * 10) / 10}
              min={0}
              max={draft.duration / 60}
              step={0.5}
              onChange={(min) => update({ deployDuration: min * 60 })}
            />
          </div>
          <FieldDescription>After liftoff; 0 releases the whole stack at once.</FieldDescription>
        </FieldGroup>
      </FieldSet>

      <FieldSet>
        <FieldLegend variant="label">Booster</FieldLegend>
        <FieldGroup className="gap-3">
          <Field>
            <FieldLabel htmlFor={ids.recovery}>Recovery</FieldLabel>
            <NativeSelect
              id={ids.recovery}
              size="compact"
              value={recovery ? 'droneShip' : 'expend'}
              disabled={!reusable}
              onChange={(e) => {
                const fallback = preset?.recovery ?? catalog.missions.find((m) => m.recovery)?.recovery ?? null;
                update({ recovery: e.target.value === 'expend' ? null : (current?.recovery ?? fallback) });
              }}
            >
              <NativeSelectOption value="droneShip">Drone ship landing</NativeSelectOption>
              <NativeSelectOption value="expend">Expend</NativeSelectOption>
            </NativeSelect>
            {!reusable && <FieldDescription>{draft.vehicle.name} expends its booster.</FieldDescription>}
          </Field>
          {recovery && ship && (
            <NumberField
              label="Drone ship downrange"
              unit="km, 0 for the natural landing point"
              value={ship.downrangeKm ?? 0}
              min={0}
              max={1500}
              onChange={(km) =>
                update({ recovery: { ...recovery, target: { ...ship, downrangeKm: km > 0 ? km : null } } })
              }
            />
          )}
        </FieldGroup>
      </FieldSet>

      {status === 'error' && error && <p className="text-sm text-destructive-foreground">{error}</p>}
      <Button type="submit" disabled={status === 'running'}>
        {status === 'running' && <Spinner />}
        Simulate
      </Button>
    </form>
  );
}
