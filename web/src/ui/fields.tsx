import { Button } from '@eric-minassian/design/button';
import { Field, FieldLabel } from '@eric-minassian/design/field';
import { Input } from '@eric-minassian/design/input';
import { Spinner } from '@eric-minassian/design/spinner';
import { type ReactNode, useId, useState } from 'react';
import { useStore } from '../state/store.ts';

/** Seven significant figures: enough for any input, and none of the binary noise a unit conversion leaves. */
const shown = (value: number) => String(Number(value.toPrecision(7)));

/** A number field that only commits a valid value, so typing through "" or "-" doesn't fight back. */
export function NumberInput({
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
      value={text ?? shown(value)}
      onFocus={() => setText(shown(value))}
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

export function NumberField({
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

/** A form over the draft mission that runs it when submitted. */
export function DraftForm({ children }: { children: ReactNode }) {
  const status = useStore((s) => s.status);
  const error = useStore((s) => s.error);
  return (
    // NumberInput commits only valid values itself; the browser's step check would refuse to
    // submit a preset whose value isn't on the step grid (an inclination of 53.16°).
    <form
      noValidate
      className="flex flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        const draft = useStore.getState().draft;
        if (draft) void useStore.getState().simulate(draft);
      }}
    >
      {children}
      {status === 'error' && error && <p className="text-sm text-destructive-foreground">{error}</p>}
      <Button type="submit" disabled={status === 'running'}>
        {status === 'running' && <Spinner />}
        Simulate
      </Button>
    </form>
  );
}
