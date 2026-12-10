import { Button } from '@eric-minassian/design/button';
import { NativeSelect, NativeSelectOption } from '@eric-minassian/design/native-select';
import { Slider } from '@eric-minassian/design/slider';
import { Pause, Play, RotateCcw } from 'lucide-react';
import { useEffect } from 'react';
import { missionTime, shortTime } from '../sim/format.ts';
import { useStore } from '../state/store.ts';
import { fractionToTime, timeToFraction } from './timeScale.ts';
import { useClock } from './useClock.ts';

const RATES = [1, 2, 5, 10, 30, 60, 120, 300];
const STEPS = 2000;

/** Event kinds worth a tick on the scrubber. */
const MARKED = new Set([
  'liftoff',
  'padAbort',
  'maxq',
  'meco',
  'stageSep',
  'ses1',
  'stageIgnition',
  'stageCutoff',
  'jettison',
  'fairingSep',
  'seco1',
  'burn',
  'deploy',
  'deployEnd',
  'landing',
  'entryBurn',
  'landingBurn',
  'boostback',
  'beco',
  'sideBoosterSep',
]);

/** Bodies whose touchdowns are marked: boosters flown back. */
const LANDERS = new Set(['booster', 'sideBooster']);

export function Timeline() {
  const run = useStore((s) => s.run);
  const playing = useStore((s) => s.playing);
  const rate = useStore((s) => s.rate);
  const time = useClock(30);
  const end = run?.info.duration ?? 600;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof Element && e.target.closest('input, textarea, select, [contenteditable="true"]')) return;
      const s = useStore.getState();
      if (e.key === ' ') {
        e.preventDefault();
        if (s.time >= (s.run?.info.duration ?? 0)) s.setTime(-10);
        s.setPlaying(!s.playing);
      } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        e.preventDefault();
        const step = (e.shiftKey ? 60 : 5) * (e.key === 'ArrowRight' ? 1 : -1);
        s.setTime(s.time + step);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const ticks = (run?.events ?? []).filter(
    (e) => MARKED.has(e.kind) && (e.kind !== 'landing' || LANDERS.has(run?.bodies[e.body]?.kind ?? '')),
  );
  const atEnd = time >= end;

  return (
    <div className="flex items-center gap-2 sm:gap-3">
      <Button
        size="icon-sm"
        variant="ghost"
        aria-label={playing ? 'Pause' : atEnd ? 'Replay' : 'Play'}
        onClick={() => {
          const s = useStore.getState();
          if (atEnd) s.setTime(-10);
          s.setPlaying(!playing || atEnd);
        }}
        disabled={!run}
      >
        {playing ? <Pause /> : atEnd ? <RotateCcw /> : <Play />}
      </Button>
      <span className="w-[86px] shrink-0 font-mono text-sm tabular-nums" data-testid="clock">
        {missionTime(time)}
      </span>
      <div className="relative min-w-0 flex-1 pt-2 pb-2 sm:pb-4">
        <div className="pointer-events-none absolute inset-x-0 top-2 h-4">
          {ticks.map((e) => (
            <span
              key={`${e.kind}-${e.body}-${e.t}`}
              className="absolute top-1/2 h-3 w-px -translate-y-1/2 bg-foreground/40"
              style={{ left: `calc(8px + ${timeToFraction(e.t, end)} * (100% - 16px))` }}
            />
          ))}
        </div>
        <Slider
          aria-label="Mission time"
          min={0}
          max={STEPS}
          step={1}
          value={Math.round(timeToFraction(Math.min(Math.max(time, -10), end), end) * STEPS)}
          onValueChange={(v) => {
            const f = (Array.isArray(v) ? (v[0] ?? 0) : v) / STEPS;
            useStore.getState().setTime(fractionToTime(f, end));
          }}
          disabled={!run}
        />
        <div className="pointer-events-none absolute inset-x-0 bottom-0 hidden h-3 text-3xs leading-3 text-muted-foreground sm:block">
          {[0, 60, 600, 3600]
            .filter((t) => t < end)
            .map((t) => (
              <span
                key={t}
                className="absolute -translate-x-1/2"
                style={{ left: `calc(8px + ${timeToFraction(t, end)} * (100% - 16px))` }}
              >
                {shortTime(t)}
              </span>
            ))}
        </div>
      </div>
      <NativeSelect
        size="compact"
        aria-label="Playback speed"
        value={String(rate)}
        onChange={(e) => useStore.getState().setRate(Number(e.target.value))}
        className="w-[76px]"
      >
        {RATES.map((r) => (
          <NativeSelectOption key={r} value={r}>
            {r}×
          </NativeSelectOption>
        ))}
      </NativeSelect>
    </div>
  );
}
