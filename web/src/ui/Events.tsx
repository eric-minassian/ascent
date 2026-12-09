import { cn } from '@eric-minassian/design/utils';
import { shortTime } from '../sim/format.ts';
import { useStore } from '../state/store.ts';
import { useClock } from './useClock.ts';

/** The flight's events in order; choosing one jumps there and follows the body it happened to. */
export function Events() {
  const run = useStore((s) => s.run);
  const time = useClock(4);
  if (!run) return null;
  const events = run.events.toSorted((a, b) => a.t - b.t);
  return (
    <ol className="flex flex-col">
      {events.map((e) => {
        const past = e.t <= time;
        return (
          <li key={`${e.kind}-${e.body}-${e.t}`}>
            <button
              type="button"
              className={cn(
                'grid w-full grid-cols-[64px_1fr] gap-x-2 rounded-md px-2 py-1.5 text-left hover:bg-accent',
                !past && 'text-muted-foreground',
              )}
              onClick={() => {
                const s = useStore.getState();
                s.select(e.body);
                s.setTime(Math.max(-10, e.t - 2));
              }}
            >
              <span className="font-mono text-xs tabular-nums leading-5">{shortTime(e.t)}</span>
              <span className="min-w-0">
                <span className="block truncate text-sm">{e.label}</span>
                {e.detail && <span className="block truncate text-2xs text-muted-foreground">{e.detail}</span>}
              </span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}
