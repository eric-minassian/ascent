// Runs the Rust simulator (compiled to WebAssembly) off the main thread.
import init, { blackbodyTable, catalogJson, designJson, simulate, skyLayout, skyTables } from '../wasm/ascent.js';
import wasmUrl from '../wasm/ascent_bg.wasm?url';
import type { MissionSpec, PayloadSpec, Sounding, VehicleSpec } from './types.ts';

export type WorkerRequest =
  | { id: number; type: 'catalog' }
  | { id: number; type: 'simulate'; mission: MissionSpec }
  | { id: number; type: 'sky'; weather: Sounding | null }
  | { id: number; type: 'design'; vehicle: VehicleSpec; payload: PayloadSpec };

export interface SkyTablesMessage {
  layout: string;
  transmittance: Float32Array;
  multipleScattering: Float32Array;
  irradiance: Float32Array;
  density: Float32Array;
  pressure: Float32Array;
  coefficients: number[];
  blackbody: Float32Array;
}

export type WorkerResponse =
  | { id: number; type: 'catalog'; catalog: string }
  | {
      id: number;
      type: 'simulate';
      result: string;
      tracks: Float64Array[];
      walls: Float32Array[];
      cloud: Float32Array;
      jet: Float32Array;
      elapsedMs: number;
    }
  | { id: number; type: 'sky'; sky: SkyTablesMessage }
  | { id: number; type: 'design'; design: string }
  | { id: number; type: 'error'; message: string };

const ready = init({ module_or_path: wasmUrl });

const post = (message: WorkerResponse, transfer: Transferable[] = []) => {
  self.postMessage(message, { transfer });
};

function sky(weather: Sounding | null): SkyTablesMessage {
  const tables = skyTables(weather ? JSON.stringify(weather) : undefined);
  try {
    return {
      layout: skyLayout(),
      transmittance: tables.transmittance(),
      multipleScattering: tables.multipleScattering(),
      irradiance: tables.irradiance(),
      density: tables.density(),
      pressure: tables.pressure(),
      coefficients: [...tables.coefficients()],
      blackbody: blackbodyTable(),
    };
  } finally {
    tables.free();
  }
}

function transfers(response: WorkerResponse): Transferable[] {
  if (response.type === 'simulate')
    return [...response.tracks, ...response.walls, response.cloud, response.jet].map((t) => t.buffer);
  if (response.type === 'sky') {
    const s = response.sky;
    return [s.transmittance, s.multipleScattering, s.irradiance, s.density, s.pressure, s.blackbody].map(
      (a) => a.buffer,
    );
  }
  return [];
}

function run(request: WorkerRequest): WorkerResponse {
  if (request.type === 'catalog') return { id: request.id, type: 'catalog', catalog: catalogJson() };
  if (request.type === 'sky') return { id: request.id, type: 'sky', sky: sky(request.weather) };
  if (request.type === 'design')
    return {
      id: request.id,
      type: 'design',
      design: designJson(JSON.stringify(request.vehicle), JSON.stringify(request.payload)),
    };
  const started = performance.now();
  const result = simulate(JSON.stringify(request.mission));
  try {
    const tracks: Float64Array[] = [];
    const walls: Float32Array[] = [];
    for (let i = 0; i < result.bodyCount(); i++) {
      tracks.push(result.track(i));
      walls.push(result.wall(i));
    }
    return {
      id: request.id,
      type: 'simulate',
      result: result.resultJson(),
      tracks,
      walls,
      cloud: result.cloud(),
      jet: result.jet(),
      elapsedMs: performance.now() - started,
    };
  } finally {
    result.free();
  }
}

async function handle(request: WorkerRequest): Promise<void> {
  try {
    await ready;
  } catch (error) {
    post({ id: request.id, type: 'error', message: `The simulator failed to load: ${String(error)}` });
    return;
  }
  try {
    const response = run(request);
    post(response, transfers(response));
  } catch (error) {
    post({ id: request.id, type: 'error', message: error instanceof Error ? error.message : String(error) });
  }
}

self.addEventListener('message', (event: MessageEvent<WorkerRequest>) => {
  void handle(event.data);
});
