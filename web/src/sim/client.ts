import { decodeCatalog, decodeDesign, decodeRun, decodeSkyLayout } from './decode.ts';
import type {
  Catalog,
  DesignCheck,
  MissionSpec,
  PayloadSpec,
  SimRun,
  SkyData,
  Sounding,
  VehicleSpec,
} from './types.ts';
import type { WorkerRequest, WorkerResponse } from './worker.ts';

/** `Omit` over each member of a union, not the union as a whole. */
type WithoutId<T> = T extends unknown ? Omit<T, 'id'> : never;

type Pending = { resolve: (value: WorkerResponse) => void; reject: (error: Error) => void };

/** The simulator, running in a Web Worker. */
export class SimClient {
  private readonly worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;

  constructor() {
    this.worker.addEventListener('message', (event: MessageEvent<WorkerResponse>) => {
      const response = event.data;
      const pending = this.pending.get(response.id);
      if (!pending) return;
      this.pending.delete(response.id);
      if (response.type === 'error') pending.reject(new Error(response.message));
      else pending.resolve(response);
    });
    this.worker.addEventListener('error', (event) => {
      for (const p of this.pending.values()) p.reject(new Error(event.message || 'The simulator stopped'));
      this.pending.clear();
    });
  }

  private request(message: WithoutId<WorkerRequest>): Promise<WorkerResponse> {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      const request: WorkerRequest = { ...message, id };
      this.worker.postMessage(request, []);
    });
  }

  async catalog(): Promise<Catalog> {
    const response = await this.request({ type: 'catalog' });
    if (response.type !== 'catalog') throw new Error('Unexpected response');
    return decodeCatalog(response.catalog);
  }

  /** The sky tables for a flight's weather (the standard atmosphere's without one). */
  async sky(weather: Sounding | null): Promise<SkyData> {
    const response = await this.request({ type: 'sky', weather });
    if (response.type !== 'sky') throw new Error('Unexpected response');
    const { layout, ...tables } = response.sky;
    return { layout: decodeSkyLayout(layout), ...tables };
  }

  /** A vehicle and payload on paper, before they fly. */
  async design(vehicle: VehicleSpec, payload: PayloadSpec): Promise<DesignCheck> {
    const response = await this.request({ type: 'design', vehicle, payload });
    if (response.type !== 'design') throw new Error('Unexpected response');
    return decodeDesign(response.design);
  }

  async simulate(mission: MissionSpec): Promise<SimRun> {
    const response = await this.request({ type: 'simulate', mission });
    if (response.type !== 'simulate') throw new Error('Unexpected response');
    return {
      mission,
      ...decodeRun(response.result),
      tracks: response.tracks,
      walls: response.walls,
      cloud: response.cloud,
      jet: response.jet,
      elapsedMs: response.elapsedMs,
    };
  }
}
