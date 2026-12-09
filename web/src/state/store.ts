import { create } from 'zustand';
import { SimClient } from '../sim/client.ts';
import { Track } from '../sim/track.ts';
import type { Catalog, MissionSpec, SimRun } from '../sim/types.ts';

export type CameraMode = 'follow' | 'ground' | 'earth';

export interface Store {
  catalog: Catalog | null;
  /** The mission as edited; runs when changed. */
  mission: MissionSpec | null;
  run: SimRun | null;
  tracks: Track[];
  status: 'loading' | 'running' | 'ready' | 'error';
  error: string | null;
  time: number;
  playing: boolean;
  rate: number;
  selected: number;
  camera: CameraMode;
  load: () => Promise<void>;
  simulate: (mission: MissionSpec) => Promise<void>;
  setTime: (t: number) => void;
  setPlaying: (playing: boolean) => void;
  setRate: (rate: number) => void;
  select: (body: number) => void;
  setCamera: (camera: CameraMode) => void;
}

let client: SimClient | null = null;
const sim = () => (client ??= new SimClient());

export const useStore = create<Store>((set, get) => ({
  catalog: null,
  mission: null,
  run: null,
  tracks: [],
  status: 'loading',
  error: null,
  time: -10,
  playing: false,
  rate: 1,
  selected: 0,
  camera: 'follow',

  load: async () => {
    try {
      const catalog = await sim().catalog();
      set({ catalog });
      const first = catalog.missions[0];
      if (first) await get().simulate(first);
    } catch (error) {
      set({ status: 'error', error: error instanceof Error ? error.message : String(error) });
    }
  },

  simulate: async (mission) => {
    set({ mission, status: 'running', error: null });
    try {
      const run = await sim().simulate(mission);
      if (get().mission !== mission) return;
      const tracks = run.tracks.map((data) => new Track(data, run.info.fields));
      set({ run, tracks, status: 'ready', time: -10, playing: false, selected: 0 });
    } catch (error) {
      if (get().mission !== mission) return;
      set({ status: 'error', error: error instanceof Error ? error.message : String(error) });
    }
  },

  setTime: (t) => {
    const end = get().run?.info.duration ?? 0;
    set({ time: Math.min(Math.max(t, -10), end) });
  },
  setPlaying: (playing) => set({ playing }),
  setRate: (rate) => set({ rate }),
  select: (selected) => set({ selected }),
  setCamera: (camera) => set({ camera }),
}));

/** The body to show for a selection at time `t`: before a booster separates, it rides on the stack. */
export function activeBody(run: SimRun, selected: number, t: number): number {
  const body = run.bodies[selected];
  if (!body) return 0;
  if (t < body.start && body.parent !== null) return activeBody(run, body.parent, t);
  return selected;
}
