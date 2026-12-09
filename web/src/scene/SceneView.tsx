import { useEffect, useRef } from 'react';
import { useStore } from '../state/store.ts';
import { World } from './world.ts';

/** The 3D view. Playback advances here, once per animation frame. */
export function SceneView() {
  const host = useRef<HTMLDivElement>(null);
  const overlay = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = host.current;
    const labels = overlay.current;
    if (!element || !labels) return () => {};
    const world = new World(element, labels, (body) => useStore.getState().select(body));
    const resize = () => world.resize(element.clientWidth, element.clientHeight);
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(element);

    let state = useStore.getState();
    world.setRun(state.run, state.tracks, state.sky);
    const unsubscribe = useStore.subscribe((next) => {
      if (next.run !== state.run || next.sky !== state.sky) world.setRun(next.run, next.tracks, next.sky);
      state = next;
    });

    let frame = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      const s = useStore.getState();
      if (s.playing && s.run) {
        const end = s.run.info.duration;
        const next = s.time + dt * s.rate;
        s.setTime(next);
        if (next >= end) s.setPlaying(false);
      }
      const current = useStore.getState();
      world.render(dt, current);
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      unsubscribe();
      observer.disconnect();
      world.dispose();
    };
  }, []);

  return (
    <div className="absolute inset-0 overflow-hidden">
      <div ref={host} className="absolute inset-0" />
      <div ref={overlay} className="pointer-events-none absolute inset-0" />
    </div>
  );
}
