import { Button } from '@eric-minassian/design/button';
import { Field, FieldDescription, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@eric-minassian/design/field';
import { Input } from '@eric-minassian/design/input';
import { NativeSelect, NativeSelectOptGroup, NativeSelectOption } from '@eric-minassian/design/native-select';
import { Download, Upload } from 'lucide-react';
import { useId, useRef, useState } from 'react';
import { utcDateTime } from '../sim/format.ts';
import type { LandingTarget, MissionSpec } from '../sim/types.ts';
import { adopt, fileName, parseMission, recoveryFor } from '../state/designs.ts';
import { useStore } from '../state/store.ts';
import { DraftForm, NumberField } from './fields.tsx';

/** ISO 8601 UTC ↔ the `datetime-local` value, read as UTC. */
const toLocalInput = (iso: string) => iso.replace(/Z$/, '').slice(0, 16);
const fromLocalInput = (value: string) => `${value}:00Z`;

/** How a stage flown back to `target` ends, as the recovery choice names it. */
function recoveryLabel(target: LandingTarget): string {
  if (target.kind === 'landingZone') return `Landing at ${target.name}`;
  if (target.kind === 'tower') return `Catch at ${target.name}`;
  return target.kind === 'droneShip' ? 'Drone ship landing' : 'Splashdown offshore';
}

/** Saves the mission as a file, with any vehicle and payload built here. */
function exportMission(mission: MissionSpec) {
  const blob = new Blob([JSON.stringify(mission, null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = fileName(mission);
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

/** Catalog entries, then the ones built here, then the draft's own if it's neither (read from a file). */
function Choices<T extends { id: string; name: string }>({
  catalog,
  designs,
  current,
}: {
  catalog: T[];
  designs: T[];
  current: T;
}) {
  const listed = [...catalog, ...designs].some((x) => x.id === current.id);
  return (
    <>
      {catalog.map((x) => (
        <NativeSelectOption key={x.id} value={x.id}>
          {x.name}
        </NativeSelectOption>
      ))}
      {(designs.length > 0 || !listed) && (
        <NativeSelectOptGroup label="Your designs">
          {designs.map((x) => (
            <NativeSelectOption key={x.id} value={x.id}>
              {x.name}
            </NativeSelectOption>
          ))}
          {!listed && <NativeSelectOption value={current.id}>{current.name}</NativeSelectOption>}
        </NativeSelectOptGroup>
      )}
    </>
  );
}

export function MissionEditor() {
  const catalog = useStore((s) => s.catalog);
  const current = useStore((s) => s.mission);
  const draft = useStore((s) => s.draft);
  const designs = useStore((s) => s.designs);
  const update = useStore((s) => s.edit);
  const file = useRef<HTMLInputElement>(null);
  const [importError, setImportError] = useState<string | null>(null);
  const ids = {
    preset: useId(),
    vehicle: useId(),
    payload: useId(),
    site: useId(),
    time: useId(),
    atmosphere: useId(),
    direction: useId(),
    recovery: useId(),
    sideRecovery: useId(),
    upperRecovery: useId(),
  };
  if (!catalog || !draft) return null;

  // A plane fixed in space (a station's), and the azimuth and drop zone the range sets, hold for
  // this pad at this moment only: another site, clock, inclination or direction flies the plane
  // through the pad.
  const throughPad = { ...draft.orbit, raanDeg: null, launchAzimuthDeg: null, firstStageDrop: null };
  const recovery = draft.recovery;
  const ship = recovery?.target.kind === 'droneShip' ? recovery.target : null;
  const preset = catalog.missions.find((m) => m.id === draft.id);
  // The way back last chosen for this mission, else its preset's, else one flown by this vehicle.
  const flownBy = [current, preset, ...catalog.missions.filter((m) => m.vehicle.id === draft.vehicle.id)];
  const boosterReturn = recovery ?? flownBy.find((m) => m?.recovery)?.recovery ?? null;
  const upperReturn = draft.upperRecovery ?? flownBy.find((m) => m?.upperRecovery)?.upperRecovery ?? null;
  // Only boosters built to fly back (grid fins, restartable engines, legs) can land.
  const reusable = draft.vehicle.boosterDescentDrag != null;
  // And only an upper stage built to come back from orbit (heat shield, flaps) comes home.
  const upperReusable = draft.vehicle.upperDescentDrag != null && upperReturn !== null;
  // A perigee under the air is the plan for a stage that burns again or comes back down.
  const minPerigee = draft.burns.length > 0 || draft.upperRecovery ? -500 : 120;
  const sideBoosters = draft.vehicle.sideBoosters ?? null;
  const sidesReusable = sideBoosters?.descentDrag != null;
  const sidesReturn = (draft.sideRecovery?.length ?? 0) > 0;
  // A balloon sounding describes the air over its own launch site only.
  const local = preset?.site.id === draft.site.id ? preset : undefined;
  const sounding = draft.weather ?? local?.weather ?? null;
  const landingSounding = draft.landingWeather ?? local?.landingWeather ?? null;
  const vehicles = [...catalog.vehicles, ...designs.vehicles, draft.vehicle];
  const payloads = [...catalog.payloads, ...designs.payloads, draft.payload];

  return (
    <div className="flex flex-col gap-5">
      <DraftForm>
        <Field>
          <FieldLabel htmlFor={ids.preset}>Preset</FieldLabel>
          <NativeSelect
            id={ids.preset}
            size="compact"
            value={preset ? draft.id : ''}
            onChange={(e) => {
              const m = catalog.missions.find((x) => x.id === e.target.value);
              if (m) useStore.getState().setDraft(m);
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
                  const vehicle = vehicles.find((v) => v.id === e.target.value);
                  if (vehicle) update({ vehicle, ...recoveryFor(vehicle, draft) });
                }}
              >
                <Choices catalog={catalog.vehicles} designs={designs.vehicles} current={draft.vehicle} />
              </NativeSelect>
            </Field>
            <Field>
              <FieldLabel htmlFor={ids.payload}>Payload</FieldLabel>
              <NativeSelect
                id={ids.payload}
                size="compact"
                value={draft.payload.id}
                onChange={(e) => {
                  const payload = payloads.find((p) => p.id === e.target.value);
                  if (payload) update({ payload });
                }}
              >
                <Choices catalog={catalog.payloads} designs={designs.payloads} current={draft.payload} />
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
                  if (site) update({ site, weather: null, landingWeather: null, orbit: throughPad });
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
                onChange={(e) => {
                  const measured = e.target.value === 'sounding';
                  update({ weather: measured ? sounding : null, landingWeather: measured ? landingSounding : null });
                }}
              >
                {sounding && (
                  <NativeSelectOption value="sounding">Sounding, {utcDateTime(sounding.released)}</NativeSelectOption>
                )}
                <NativeSelectOption value="standard">US Standard Atmosphere 1976</NativeSelectOption>
              </NativeSelect>
              {draft.weather && (
                <FieldDescription>
                  Radiosonde from {draft.weather.station}
                  {draft.landingWeather && (
                    <>, and one released {utcDateTime(draft.landingWeather.released)} for the landing</>
                  )}
                  .
                </FieldDescription>
              )}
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
                min={minPerigee}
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
                value={recovery ? 'recover' : 'expend'}
                disabled={!reusable}
                onChange={(e) => {
                  const fallback = boosterReturn ?? catalog.missions.find((m) => m.recovery)?.recovery ?? null;
                  update({ recovery: e.target.value === 'expend' ? null : fallback });
                }}
              >
                <NativeSelectOption value="recover">
                  {boosterReturn ? recoveryLabel(boosterReturn.target) : 'Drone ship landing'}
                </NativeSelectOption>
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
            {sideBoosters && (
              <Field>
                <FieldLabel htmlFor={ids.sideRecovery}>Side boosters</FieldLabel>
                <NativeSelect
                  id={ids.sideRecovery}
                  size="compact"
                  value={sidesReturn ? 'return' : 'expend'}
                  disabled={!sidesReusable}
                  onChange={(e) => {
                    const flown =
                      [preset, current, ...catalog.missions].find(
                        (m) => m && (m.sideRecovery?.length ?? 0) >= sideBoosters.count,
                      )?.sideRecovery ?? [];
                    update({
                      sideRecovery: e.target.value === 'expend' ? [] : flown.slice(0, sideBoosters.count),
                    });
                  }}
                >
                  <NativeSelectOption value="return">Return to launch site</NativeSelectOption>
                  <NativeSelectOption value="expend">Expend</NativeSelectOption>
                </NativeSelect>
                {!sidesReusable && <FieldDescription>{draft.vehicle.name} expends its side boosters.</FieldDescription>}
              </Field>
            )}
          </FieldGroup>
        </FieldSet>

        {draft.vehicle.upperDescentDrag != null && (
          <FieldSet>
            <FieldLegend variant="label">Upper stage</FieldLegend>
            <Field>
              <FieldLabel htmlFor={ids.upperRecovery}>Return</FieldLabel>
              <NativeSelect
                id={ids.upperRecovery}
                size="compact"
                value={draft.upperRecovery ? 'recover' : 'expend'}
                disabled={!upperReusable}
                onChange={(e) => update({ upperRecovery: e.target.value === 'expend' ? null : upperReturn })}
              >
                {upperReturn && (
                  <NativeSelectOption value="recover">{recoveryLabel(upperReturn.target)}</NativeSelectOption>
                )}
                <NativeSelectOption value="expend">Expend</NativeSelectOption>
              </NativeSelect>
              <FieldDescription>
                {upperReturn
                  ? 'It comes home after its disposal burn, belly first through entry.'
                  : `No ${draft.vehicle.name} flight here plans a way home.`}
              </FieldDescription>
            </Field>
          </FieldSet>
        )}
      </DraftForm>
      <div className="flex flex-col gap-2">
        <div className="grid grid-cols-2 gap-2">
          <Button type="button" variant="outline" size="sm" onClick={() => file.current?.click()}>
            <Upload />
            Import
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => exportMission(draft)}>
            <Download />
            Export
          </Button>
        </div>
        <input
          ref={file}
          type="file"
          accept="application/json,.json"
          className="hidden"
          aria-label="Mission file"
          onChange={(e) => {
            const chosen = e.target.files?.[0];
            e.target.value = '';
            if (!chosen) return;
            const open = async () => {
              try {
                const mission = adopt(parseMission(await chosen.text()), catalog);
                setImportError(null);
                await useStore.getState().simulate(mission);
              } catch (error) {
                setImportError(error instanceof Error ? error.message : String(error));
              }
            };
            void open();
          }}
        />
        {importError && <p className="text-sm text-destructive-foreground">{importError}</p>}
      </div>
    </div>
  );
}
