import { NativeSelect, NativeSelectOptGroup, NativeSelectOption } from '@eric-minassian/design/native-select';
import { Spinner } from '@eric-minassian/design/spinner';
import { ToggleGroup, ToggleGroupItem } from '@eric-minassian/design/toggle-group';
import { useId } from 'react';
import type { BodyKind } from '../sim/types.ts';
import { type CameraMode, useStore } from '../state/store.ts';

const GROUPS: { kind: BodyKind; label: string }[] = [
  { kind: 'upper', label: 'Vehicle' },
  { kind: 'booster', label: 'Booster' },
  { kind: 'stage', label: 'Stages' },
  { kind: 'sideBooster', label: 'Side boosters' },
  { kind: 'fairing', label: 'Fairing' },
  { kind: 'payload', label: 'Payloads' },
];

const CAMERAS: { value: CameraMode; label: string }[] = [
  { value: 'follow', label: 'Chase' },
  { value: 'ground', label: 'Ground' },
  { value: 'earth', label: 'Earth' },
];

export function TopBar() {
  const run = useStore((s) => s.run);
  const status = useStore((s) => s.status);
  const selected = useStore((s) => s.selected);
  const camera = useStore((s) => s.camera);
  const followId = useId();

  return (
    <header className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <div className="flex min-w-0 items-baseline gap-2">
        <h1 className="text-sm font-semibold tracking-tight">Ascent</h1>
        <span className="truncate text-xs text-muted-foreground">{run?.info.missionName}</span>
        {status === 'running' && <Spinner className="size-3.5 self-center" />}
      </div>
      <div className="ml-auto flex items-center gap-2">
        <label htmlFor={followId} className="sr-only">
          Follow
        </label>
        <NativeSelect
          id={followId}
          size="compact"
          className="w-44"
          value={String(selected)}
          onChange={(e) => useStore.getState().select(Number(e.target.value))}
          disabled={!run}
        >
          {GROUPS.map((g) => {
            const bodies = run?.bodies.filter((b) => b.kind === g.kind) ?? [];
            if (bodies.length === 0) return null;
            return (
              <NativeSelectOptGroup key={g.kind} label={g.label}>
                {bodies.map((b) => (
                  <NativeSelectOption key={b.id} value={b.id}>
                    {b.name}
                  </NativeSelectOption>
                ))}
              </NativeSelectOptGroup>
            );
          })}
        </NativeSelect>
        <ToggleGroup
          aria-label="Camera"
          size="sm"
          variant="outline"
          value={[camera]}
          onValueChange={(v: unknown[]) => {
            const next = v[0];
            if (next === 'follow' || next === 'ground' || next === 'earth') useStore.getState().setCamera(next);
          }}
        >
          {CAMERAS.map((c) => (
            <ToggleGroupItem key={c.value} value={c.value} aria-label={`${c.label} camera`}>
              {c.label}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </div>
    </header>
  );
}
