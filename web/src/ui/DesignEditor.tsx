import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@eric-minassian/design/alert-dialog';
import { Button } from '@eric-minassian/design/button';
import { Field, FieldDescription, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@eric-minassian/design/field';
import { Input } from '@eric-minassian/design/input';
import { NativeSelect, NativeSelectOption } from '@eric-minassian/design/native-select';
import { Switch } from '@eric-minassian/design/switch';
import { useEffect, useId, useState } from 'react';
import { duration, mass, number } from '../sim/format.ts';
import type {
  Catalog,
  DesignCheck,
  EngineSpec,
  Finish,
  PayloadSpec,
  SideBoosterSpec,
  StageLook,
  StageSpec,
  VehicleSpec,
} from '../sim/types.ts';
import { isDesign } from '../state/designs.ts';
import { checkDesign, useStore } from '../state/store.ts';
import { DraftForm, NumberField } from './fields.tsx';

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

const engineLabel = (e: EngineSpec) => `${e.name} · ${number(e.thrustVac / 1000)} kN · ${number(e.ispVac)} s`;

function TextField({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) {
  const id = useId();
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input id={id} size="compact" value={value} onChange={(e) => onChange(e.target.value)} />
    </Field>
  );
}

/** Deletes a design after asking, since nothing brings it back. */
function Forget({ id, name, what }: { id: string; name: string; what: string }) {
  return (
    <AlertDialog>
      <AlertDialogTrigger
        render={<Button type="button" variant="ghost-destructive" size="xs" className="self-start" />}
      >
        Delete {what}
      </AlertDialogTrigger>
      <AlertDialogContent size="sm">
        <AlertDialogHeader>
          <AlertDialogTitle>Delete {name}?</AlertDialogTitle>
          <AlertDialogDescription>
            It’s removed from this browser. Exported mission files keep their copy.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel variant="ghost">Cancel</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onClick={() => useStore.getState().forget(id)}>
            Delete
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** The rocket equation through the design's burns, refigured as it's edited. */
function OnPaper({ vehicle, payload }: { vehicle: VehicleSpec; payload: PayloadSpec }) {
  const [check, setCheck] = useState<DesignCheck | null>(null);
  useEffect(() => {
    let live = true;
    const refigure = async () => {
      try {
        const c = await checkDesign(vehicle, payload);
        if (live) setCheck(c);
      } catch (error) {
        if (live) setCheck({ problem: error instanceof Error ? error.message : String(error), performance: null });
      }
    };
    const timer = setTimeout(() => void refigure(), 100);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [vehicle, payload]);
  if (!check) return null;
  if (check.problem !== null) return <p className="text-sm text-destructive-foreground">{check.problem}</p>;
  const p = check.performance;
  return (
    <section aria-label="On paper" className="flex flex-col gap-2 rounded-xl border p-3">
      <dl className="grid grid-cols-3 gap-2 text-sm">
        <div>
          <dt className="text-2xs text-muted-foreground">Liftoff mass</dt>
          <dd className="tabular-nums">{mass(p.liftoffMass)}</dd>
        </div>
        <div>
          <dt className="text-2xs text-muted-foreground">Thrust / weight</dt>
          <dd className={`tabular-nums ${p.thrustToWeight <= 1 ? 'text-destructive-foreground' : ''}`}>
            {number(p.thrustToWeight, 2)}
          </dd>
        </div>
        <div>
          <dt className="text-2xs text-muted-foreground">Δv</dt>
          <dd className="tabular-nums">{number(p.deltaV / 1000, 2)} km/s</dd>
        </div>
      </dl>
      <table className="w-full text-xs">
        <tbody>
          {p.burns.map((b) => (
            <tr key={b.name}>
              <td className="py-0.5 pr-2 text-secondary-label">{b.name}</td>
              <td className="py-0.5 text-right tabular-nums">{duration(b.duration)}</td>
              <td className="py-0.5 pl-2 text-right tabular-nums">{number(b.deltaV / 1000, 2)} km/s</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="text-2xs text-muted-foreground">
        {p.thrustToWeight <= 1
          ? 'Too heavy to leave the pad.'
          : 'Ideal, at vacuum specific impulse. Low orbit takes about 9.4 km/s once gravity and drag take their share.'}
      </p>
    </section>
  );
}

function StageFields({
  title,
  stage,
  engines,
  upper,
  flownBack,
  onChange,
  onRemove,
}: {
  title: string;
  stage: StageSpec;
  engines: EngineSpec[];
  /** The top stage, which can carry vacuum engines and end in its own nose. */
  upper: boolean;
  /** Built to fly back: grid fins and legs on a booster, flaps on an upper stage. */
  flownBack: boolean;
  onChange: (stage: StageSpec) => void;
  /** Takes the stage out of the stack, where it can go. */
  onRemove?: () => void;
}) {
  const id = useId();
  const vacuumId = useId();
  const finishId = useId();
  const noseId = useId();
  const flapsId = useId();
  const known = engines.findIndex((e) => same(e, stage.engine));
  const set = (patch: Partial<StageSpec>) => onChange({ ...stage, ...patch });
  const vacuum = stage.vacuumEngines ?? null;
  // Vacuum engines draw on the stage's own tanks.
  const vacuumChoices = engines.filter((e) => e.thrustSl == null && e.propellant === stage.engine.propellant);
  const knownVacuum = vacuum ? vacuumChoices.findIndex((e) => same(e, vacuum.engine)) : -1;
  const look = stage.look ?? {};
  const setLook = (patch: Partial<StageLook>) => set({ look: { ...look, ...patch } });
  return (
    <FieldSet>
      <FieldLegend variant="label">{title}</FieldLegend>
      <FieldGroup className="gap-3">
        <Field>
          <FieldLabel htmlFor={id}>Engine</FieldLabel>
          <NativeSelect
            id={id}
            size="compact"
            value={known >= 0 ? String(known) : 'own'}
            onChange={(e) => {
              const engine = engines[Number(e.target.value)];
              if (engine) set({ engine: structuredClone(engine) });
            }}
          >
            {engines.map((e, i) => (
              <NativeSelectOption key={engineLabel(e)} value={String(i)}>
                {engineLabel(e)}
              </NativeSelectOption>
            ))}
            {known < 0 && <NativeSelectOption value="own">{engineLabel(stage.engine)}</NativeSelectOption>}
          </NativeSelect>
        </Field>
        {upper && (
          <Field>
            <FieldLabel htmlFor={vacuumId}>Vacuum engines alongside</FieldLabel>
            <NativeSelect
              id={vacuumId}
              size="compact"
              value={vacuum ? (knownVacuum >= 0 ? String(knownVacuum) : 'own') : 'none'}
              onChange={(e) => {
                if (e.target.value === 'none') {
                  set({ vacuumEngines: null });
                  return;
                }
                const engine = vacuumChoices[Number(e.target.value)];
                if (engine) set({ vacuumEngines: { engine: structuredClone(engine), count: vacuum?.count ?? 3 } });
              }}
            >
              <NativeSelectOption value="none">None</NativeSelectOption>
              {vacuumChoices.map((e, i) => (
                <NativeSelectOption key={engineLabel(e)} value={String(i)}>
                  {engineLabel(e)}
                </NativeSelectOption>
              ))}
              {vacuum && knownVacuum < 0 && (
                <NativeSelectOption value="own">{engineLabel(vacuum.engine)}</NativeSelectOption>
              )}
            </NativeSelect>
          </Field>
        )}
        <div className="grid grid-cols-2 gap-3">
          <NumberField
            label="Engines"
            value={stage.engineCount}
            min={1}
            max={64}
            onChange={(n) => set({ engineCount: Math.round(n) })}
          />
          {vacuum && (
            <NumberField
              label="Vacuum engines"
              value={vacuum.count}
              min={1}
              max={64}
              onChange={(n) => set({ vacuumEngines: { ...vacuum, count: Math.round(n) } })}
            />
          )}
          <NumberField
            label="Propellant"
            unit="t"
            value={stage.propellant / 1000}
            min={0.001}
            max={10_000}
            step={0.1}
            onChange={(t) => set({ propellant: t * 1000 })}
          />
          <NumberField
            label="Dry mass"
            unit="t"
            value={stage.dryMass / 1000}
            min={0.001}
            max={1_000}
            step={0.1}
            onChange={(t) => set({ dryMass: t * 1000 })}
          />
          <NumberField
            label="Diameter"
            unit="m"
            value={stage.diameter}
            min={0.1}
            max={20}
            step={0.01}
            onChange={(diameter) => set({ diameter })}
          />
          <NumberField
            label="Length"
            unit="m"
            value={stage.length}
            min={0.5}
            max={150}
            step={0.1}
            onChange={(length) => set({ length })}
          />
        </div>
        <FieldSet>
          <FieldLegend variant="label" className="font-normal text-muted-foreground">
            Outside
          </FieldLegend>
          <FieldGroup className="gap-3">
            <Field>
              <FieldLabel htmlFor={finishId}>Finish</FieldLabel>
              <NativeSelect
                id={finishId}
                size="compact"
                value={look.finish ?? 'paint'}
                onChange={(e) => setLook({ finish: finishOf(e.target.value) })}
              >
                <FinishOptions steel />
              </NativeSelect>
            </Field>
            {upper && (
              <Field orientation="horizontal">
                <Switch id={noseId} checked={look.nose ?? false} onCheckedChange={(nose) => setLook({ nose })} />
                <FieldLabel htmlFor={noseId} className="font-normal">
                  Its own nose, with the payload inside
                </FieldLabel>
              </Field>
            )}
            {upper && flownBack && (
              <Field orientation="horizontal">
                <Switch id={flapsId} checked={look.flaps ?? false} onCheckedChange={(flaps) => setLook({ flaps })} />
                <FieldLabel htmlFor={flapsId} className="font-normal">
                  Flaps and heat shield
                </FieldLabel>
              </Field>
            )}
            {!upper && flownBack && (
              <div className="grid grid-cols-2 gap-3">
                <NumberField
                  label="Grid fins"
                  value={look.gridFins ?? 4}
                  min={0}
                  max={8}
                  onChange={(n) => setLook({ gridFins: Math.round(n) })}
                />
                <NumberField
                  label="Landing legs"
                  unit="0 to be caught"
                  value={look.legs ?? 4}
                  min={0}
                  max={8}
                  onChange={(n) => setLook({ legs: Math.round(n) })}
                />
              </div>
            )}
          </FieldGroup>
        </FieldSet>
        {onRemove && (
          <Button type="button" variant="ghost-destructive" size="xs" className="self-start" onClick={onRemove}>
            Remove {title.toLowerCase()}
          </Button>
        )}
      </FieldGroup>
    </FieldSet>
  );
}

function StrapOnFields({
  current,
  motors,
  onChange,
}: {
  current: SideBoosterSpec | null;
  motors: SideBoosterSpec[];
  onChange: (strapOns: SideBoosterSpec | null) => void;
}) {
  const id = useId();
  const known = current ? motors.findIndex((m) => same({ ...m, count: 0 }, { ...current, count: 0 })) : -1;
  return (
    <FieldSet>
      <FieldLegend variant="label">Strap-ons</FieldLegend>
      <FieldGroup className="gap-3">
        <div className="grid grid-cols-2 gap-3">
          <Field>
            <FieldLabel htmlFor={id}>Booster</FieldLabel>
            <NativeSelect
              id={id}
              size="compact"
              value={current ? (known >= 0 ? String(known) : 'own') : 'none'}
              onChange={(e) => {
                if (e.target.value === 'none') {
                  onChange(null);
                  return;
                }
                const motor = motors[Number(e.target.value)];
                if (motor) onChange({ ...structuredClone(motor), count: current?.count ?? 2 });
              }}
            >
              <NativeSelectOption value="none">None</NativeSelectOption>
              {motors.map((m, i) => (
                <NativeSelectOption key={m.name} value={String(i)}>
                  {m.name}
                </NativeSelectOption>
              ))}
              {current && known < 0 && <NativeSelectOption value="own">{current.name}</NativeSelectOption>}
            </NativeSelect>
          </Field>
          {current && (
            <NumberField
              label="Count"
              value={current.count}
              min={1}
              max={12}
              onChange={(n) => onChange({ ...current, count: Math.round(n) })}
            />
          )}
        </div>
      </FieldGroup>
    </FieldSet>
  );
}

const FINISHES: { value: Finish; label: string }[] = [
  { value: 'paint', label: 'Painted' },
  { value: 'stainless', label: 'Bare stainless steel' },
  { value: 'carbon', label: 'Carbon composite' },
];

const finishOf = (value: string): Finish => FINISHES.find((f) => f.value === value)?.value ?? 'paint';

/** The finishes a hull can have; a fairing can't be bare steel. */
function FinishOptions({ steel = false }: { steel?: boolean }) {
  return FINISHES.filter((f) => steel || f.value !== 'stainless').map((f) => (
    <NativeSelectOption key={f.value} value={f.value}>
      {f.label}
    </NativeSelectOption>
  ));
}

function FairingFields({
  vehicle,
  catalog,
  onChange,
}: {
  vehicle: VehicleSpec;
  catalog: Catalog;
  onChange: (fairing: VehicleSpec['fairing']) => void;
}) {
  const id = useId();
  const fairing = vehicle.fairing;
  // A fairing added to a vehicle that flew without one starts as the catalog's first.
  const stock = catalog.vehicles.find((v) => v.fairing)?.fairing ?? null;
  return (
    <FieldSet>
      <FieldLegend variant="label">Payload fairing</FieldLegend>
      <FieldGroup className="gap-3">
        <Field orientation="horizontal">
          <Switch
            id={id}
            checked={fairing !== null}
            disabled={!fairing && !stock}
            onCheckedChange={(on) => onChange(on ? structuredClone(stock) : null)}
          />
          <FieldLabel htmlFor={id} className="font-normal">
            {fairing ? 'Carried' : 'None: the payload rides uncovered'}
          </FieldLabel>
        </Field>
        {fairing && (
          <div className="grid grid-cols-2 gap-3">
            <NumberField
              label="Mass"
              unit="kg"
              value={fairing.mass}
              min={1}
              max={50_000}
              onChange={(m) => onChange({ ...fairing, mass: m })}
            />
            <NumberField
              label="Diameter"
              unit="m"
              value={fairing.diameter}
              min={0.1}
              max={20}
              step={0.01}
              onChange={(diameter) => onChange({ ...fairing, diameter })}
            />
            <NumberField
              label="Length"
              unit="m"
              value={fairing.length}
              min={0.5}
              max={60}
              step={0.1}
              onChange={(length) => onChange({ ...fairing, length })}
            />
            <Field>
              <FieldLabel htmlFor={`${id}-finish`}>Finish</FieldLabel>
              <NativeSelect
                id={`${id}-finish`}
                size="compact"
                value={fairing.finish ?? 'paint'}
                onChange={(e) => onChange({ ...fairing, finish: finishOf(e.target.value) })}
              >
                <FinishOptions />
              </NativeSelect>
            </Field>
          </div>
        )}
      </FieldGroup>
    </FieldSet>
  );
}

function LimitFields({
  vehicle,
  onChange,
}: {
  vehicle: VehicleSpec;
  onChange: (patch: Partial<VehicleSpec['flightProfile']>) => void;
}) {
  const p = vehicle.flightProfile;
  const set = onChange;
  return (
    <FieldSet>
      <FieldLegend variant="label">Flight program</FieldLegend>
      <FieldGroup className="gap-3">
        {p.pitchKickDeg == null && (
          <>
            <NumberField
              label="First-stage cutoff altitude"
              unit="km"
              value={p.mecoAltitudeKm}
              min={10}
              max={400}
              onChange={(km) => set({ mecoAltitudeKm: km })}
            />
            <FieldDescription>The pitch-over is solved so the gravity turn reaches it.</FieldDescription>
          </>
        )}
        <FieldSet>
          <FieldLegend variant="label" className="font-normal text-muted-foreground">
            Acceleration limit
          </FieldLegend>
          <div className="grid grid-cols-2 gap-3">
            <NumberField
              label="First stage"
              unit="g"
              value={p.maxAccelG}
              min={0.5}
              max={20}
              step={0.1}
              onChange={(g) => set({ maxAccelG: g })}
            />
            <NumberField
              label="Upper stage"
              unit="g"
              value={p.upperMaxAccelG}
              min={0.1}
              max={20}
              step={0.1}
              onChange={(g) => set({ upperMaxAccelG: g })}
            />
          </div>
        </FieldSet>
        <NumberField
          label="Engines lit through staging"
          unit="0 for cold staging"
          value={p.hotStagingEngines ?? 0}
          min={0}
          max={vehicle.stages[0]?.engineCount ?? 0}
          onChange={(n) => set({ hotStagingEngines: Math.round(n) })}
        />
        <NumberField
          label="Dynamic-pressure limit"
          unit="kPa, 0 for none"
          value={p.maxQKpa ?? 0}
          min={0}
          max={200}
          step={0.5}
          onChange={(q) => set({ maxQKpa: q > 0 ? q : null })}
        />
        <FieldDescription>The engines throttle back to hold these limits.</FieldDescription>
      </FieldGroup>
    </FieldSet>
  );
}

const AXES = [
  ['Length', 0],
  ['Width', 1],
  ['Height', 2],
] as const;

function PayloadFields({
  payload,
  onChange,
}: {
  payload: PayloadSpec;
  onChange: (patch: Partial<PayloadSpec>) => void;
}) {
  const set = onChange;
  const size = (i: 0 | 1 | 2, m: number) => {
    const next: [number, number, number] = [...payload.size];
    next[i] = m;
    set({ size: next });
  };
  return (
    <FieldSet>
      <FieldLegend variant="label">Payload</FieldLegend>
      <FieldGroup className="gap-3">
        <TextField label="Name" value={payload.name} onChange={(name) => set({ name })} />
        <div className="grid grid-cols-3 gap-3">
          {AXES.map(([label, i]) => (
            <NumberField
              key={label}
              label={label}
              unit="m"
              value={payload.size[i]}
              min={0.01}
              max={30}
              step={0.01}
              onChange={(m) => size(i, m)}
            />
          ))}
        </div>
        <div className="grid grid-cols-2 gap-3">
          <NumberField
            label="Adapter"
            unit="kg"
            value={payload.adapterMass}
            min={0}
            max={20_000}
            onChange={(adapterMass) => set({ adapterMass })}
          />
          <NumberField
            label="Separation"
            unit="m/s"
            value={payload.separationSpeed}
            min={0}
            max={10}
            step={0.01}
            onChange={(separationSpeed) => set({ separationSpeed })}
          />
          <NumberField
            label="Drag area"
            unit="m²"
            value={payload.dragArea}
            min={0}
            max={1_000}
            step={0.1}
            onChange={(dragArea) => set({ dragArea })}
          />
          <NumberField
            label="Drag coefficient"
            value={payload.dragCd}
            min={0}
            max={5}
            step={0.1}
            onChange={(dragCd) => set({ dragCd })}
          />
        </div>
        <FieldDescription>
          Size is one satellite’s body without its solar arrays. Count and mass are set with the mission.
        </FieldDescription>
      </FieldGroup>
    </FieldSet>
  );
}

const ORDINALS = ['First', 'Second', 'Third', 'Fourth', 'Fifth'];

/** The first stage, the upper stage on top, and what's between by its place in the stack. */
function stageTitle(i: number, count: number): string {
  if (i === count - 1) return 'Upper stage';
  const nth = ORDINALS[i];
  return nth ? `${nth} stage` : `Stage ${i + 1}`;
}

/** Most stages a design stacks: as many as any vehicle that has flown. */
const MOST_STAGES = 5;

/**
 * A stage to slot in under the upper stage: a copy of the middle stage already there, or of the
 * upper stage on a two-stage vehicle (its own nose, flaps and vacuum engines left on top), staging
 * as the flight program does.
 */
function middleStage(vehicle: VehicleSpec): StageSpec {
  const model = vehicle.stages.length > 2 ? vehicle.stages.at(-2) : vehicle.stages.at(-1);
  if (!model) throw new Error('a vehicle has stages');
  const { vacuumEngines: _vacuum, staging: _staging, ...rest } = structuredClone(model);
  // Named by its place in the stack, unless a stage already goes by that.
  let n = vehicle.stages.length;
  while (vehicle.stages.some((s) => s.name === `Stage ${n}`)) n++;
  return { ...rest, name: `Stage ${n}`, look: { finish: model.look?.finish ?? 'paint' } };
}

export function DesignEditor() {
  const catalog = useStore((s) => s.catalog);
  const draft = useStore((s) => s.draft);
  const editVehicle = useStore((s) => s.editVehicle);
  const editPayload = useStore((s) => s.editPayload);
  if (!catalog || !draft) return null;
  const { vehicle, payload } = draft;
  const changeVehicle = (patch: Partial<VehicleSpec>) => editVehicle((v) => ({ ...v, ...patch }));

  return (
    <DraftForm>
      <FieldGroup className="gap-3">
        <TextField label="Vehicle" value={vehicle.name} onChange={(name) => changeVehicle({ name })} />
        {vehicle.description && <FieldDescription>{vehicle.description}</FieldDescription>}
        {isDesign(vehicle.id) && <Forget id={vehicle.id} name={vehicle.name} what="vehicle" />}
      </FieldGroup>

      <OnPaper vehicle={vehicle} payload={payload} />

      {vehicle.stages.map((stage, i, stages) => {
        const upper = i === stages.length - 1;
        const title = stageTitle(i, stages.length);
        return (
          <StageFields
            key={title}
            title={title}
            stage={stage}
            engines={catalog.engines}
            upper={upper}
            // Only the first stage flies back from the ascent, and only the top one from orbit.
            flownBack={upper ? vehicle.upperDescentDrag != null : i === 0 && vehicle.boosterDescentDrag != null}
            onChange={(next) =>
              editVehicle((v) => ({
                ...v,
                stages: v.stages.map((s, j) => (j === i ? next : s)),
                // A stage with its own nose carries the payload inside, where no fairing goes.
                fairing: upper && next.look?.nose ? null : v.fairing,
              }))
            }
            onRemove={
              i > 0 && !upper
                ? () => editVehicle((v) => ({ ...v, stages: v.stages.filter((_, j) => j !== i) }))
                : undefined
            }
          />
        );
      })}
      {vehicle.stages.length < MOST_STAGES && (
        <Button
          type="button"
          variant="outline"
          size="xs"
          className="self-start"
          onClick={() =>
            editVehicle((v) => ({ ...v, stages: [...v.stages.slice(0, -1), middleStage(v), ...v.stages.slice(-1)] }))
          }
        >
          Add stage
        </Button>
      )}

      <StrapOnFields
        current={vehicle.sideBoosters ?? null}
        motors={catalog.strapOns}
        onChange={(sideBoosters) => changeVehicle({ sideBoosters })}
      />

      {!vehicle.stages.at(-1)?.look?.nose && (
        <FairingFields vehicle={vehicle} catalog={catalog} onChange={(fairing) => changeVehicle({ fairing })} />
      )}

      <LimitFields
        vehicle={vehicle}
        onChange={(patch) => editVehicle((v) => ({ ...v, flightProfile: { ...v.flightProfile, ...patch } }))}
      />

      <PayloadFields payload={payload} onChange={(patch) => editPayload((p) => ({ ...p, ...patch }))} />
      {isDesign(payload.id) && <Forget id={payload.id} name={payload.name} what="payload" />}
    </DraftForm>
  );
}
