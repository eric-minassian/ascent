import { create } from 'zustand';
import { SimClient } from '../sim/client.ts';
import { Track } from '../sim/track.ts';
import type {
  Catalog,
  DesignCheck,
  MissionSpec,
  PayloadSpec,
  SimRun,
  SkyData,
  Sounding,
  VehicleSpec,
} from '../sim/types.ts';
import {
  type Designs,
  keep,
  loadDesigns,
  remove,
  saveDesigns,
  recoveryFor,
  withPayload,
  withVehicle,
} from './designs.ts';

export type CameraMode = 'follow' | 'ground' | 'earth';

export interface Store {
  catalog: Catalog | null;
  /** The mission that ran. */
  mission: MissionSpec | null;
  /** The mission as edited, to run next. */
  draft: MissionSpec | null;
  /** Vehicles and payloads built here, kept in this browser. */
  designs: Designs;
  run: SimRun | null;
  /** How sunlight crosses the run's air. */
  sky: SkyData | null;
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
  /** Starts editing another mission (a preset, or one read from a file). */
  setDraft: (mission: MissionSpec) => void;
  edit: (patch: Partial<MissionSpec>) => void;
  /** Changes the draft's vehicle, copying a catalog vehicle into a design first. */
  editVehicle: (change: (vehicle: VehicleSpec) => VehicleSpec) => void;
  editPayload: (change: (payload: PayloadSpec) => PayloadSpec) => void;
  /** Deletes a design; a draft flying it goes back to its preset's. */
  forget: (id: string) => void;
  setTime: (t: number) => void;
  setPlaying: (playing: boolean) => void;
  setRate: (rate: number) => void;
  select: (body: number) => void;
  setCamera: (camera: CameraMode) => void;
}

let client: SimClient | null = null;
const sim = () => (client ??= new SimClient());

// The sky tables and a design's figures come from a second worker, so the sky is ready about when
// the flight is and the figures keep up with the editor while a flight runs.
let sideClient: SimClient | null = null;
const side = () => (sideClient ??= new SimClient());
const skies = new Map<string, Promise<SkyData>>();
function skyFor(weather: Sounding | null | undefined): Promise<SkyData> {
  const key = weather ? `${weather.station} ${weather.released}` : 'standard';
  let sky = skies.get(key);
  if (!sky) {
    sky = side().sky(weather ?? null);
    sky.catch(() => skies.delete(key));
    skies.set(key, sky);
  }
  return sky;
}

/** A vehicle and payload on paper. */
export const checkDesign = (vehicle: VehicleSpec, payload: PayloadSpec): Promise<DesignCheck> =>
  side().design(vehicle, payload);

export const useStore = create<Store>((set, get) => ({
  catalog: null,
  mission: null,
  draft: null,
  designs: loadDesigns(),
  run: null,
  sky: null,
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
    const designs = keep(get().designs, mission);
    if (designs !== get().designs) saveDesigns(designs);
    set({ mission, draft: mission, designs, status: 'running', error: null });
    try {
      const [run, sky] = await Promise.all([sim().simulate(mission), skyFor(mission.weather)]);
      if (get().mission !== mission) return;
      const tracks = run.tracks.map((data) => new Track(data, run.info.fields));
      set({ run, sky, tracks, status: 'ready', time: -10, playing: false, selected: 0 });
    } catch (error) {
      if (get().mission !== mission) return;
      set({ status: 'error', error: error instanceof Error ? error.message : String(error) });
    }
  },

  setDraft: (draft) => set({ draft }),

  edit: (patch) => {
    const { draft, designs } = get();
    if (!draft) return;
    // The provider's timeline describes the preset as flown: a changed vehicle, payload, orbit,
    // site or clock makes it another flight, but the same flight through another atmosphere still
    // compares.
    const sameFlight = Object.keys(patch).every((k) => k === 'weather' || k === 'landingWeather');
    const next = { ...draft, ...patch, ...(sameFlight ? {} : { published: null }) };
    const kept = keep(designs, next);
    if (kept !== designs) saveDesigns(kept);
    set({ draft: next, designs: kept });
  },

  editVehicle: (change) => {
    const draft = get().draft;
    if (draft) get().edit(withVehicle(draft, change));
  },

  editPayload: (change) => {
    const draft = get().draft;
    if (draft) get().edit(withPayload(draft, change));
  },

  forget: (id) => {
    const { draft, designs, catalog } = get();
    const kept = remove(designs, id);
    saveDesigns(kept);
    const preset = draft && catalog && (catalog.missions.find((m) => m.id === draft.id) ?? catalog.missions[0]);
    if (!draft || !preset) {
      set({ designs: kept });
      return;
    }
    let next = draft;
    if (draft.vehicle.id === id) {
      const vehicle = preset.vehicle;
      next = { ...next, vehicle, ...recoveryFor(vehicle, preset) };
    }
    if (draft.payload.id === id) next = { ...next, payload: preset.payload };
    set({ designs: kept, draft: next });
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
