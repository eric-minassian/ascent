import { useEffect, useState } from 'react';
import { useStore } from '../state/store.ts';

/**
 * The playback time, refreshed at most `hz` times a second: text panels don't need every frame.
 */
export function useClock(hz = 15): number {
  const [time, setTime] = useState(() => useStore.getState().time);
  useEffect(() => {
    let last = 0;
    let pending: ReturnType<typeof setTimeout> | null = null;
    const period = 1000 / hz;
    const unsubscribe = useStore.subscribe((s, prev) => {
      if (s.time === prev.time) return;
      const now = performance.now();
      if (now - last >= period) {
        last = now;
        setTime(s.time);
      } else if (!pending) {
        pending = setTimeout(
          () => {
            pending = null;
            last = performance.now();
            setTime(useStore.getState().time);
          },
          period - (now - last),
        );
      }
    });
    return () => {
      unsubscribe();
      if (pending) clearTimeout(pending);
    };
  }, [hz]);
  return time;
}
