// Runs the Rust simulator (compiled to WebAssembly) off the main thread.
import init, { catalogJson, simulate } from '../wasm/ascent.js';
import wasmUrl from '../wasm/ascent_bg.wasm?url';
import type { MissionSpec } from './types.ts';

export type WorkerRequest = { id: number; type: 'catalog' } | { id: number; type: 'simulate'; mission: MissionSpec };

export type WorkerResponse =
  | { id: number; type: 'catalog'; catalog: string }
  | { id: number; type: 'simulate'; result: string; tracks: Float64Array[]; elapsedMs: number }
  | { id: number; type: 'error'; message: string };

const ready = init({ module_or_path: wasmUrl });

const post = (message: WorkerResponse, transfer: Transferable[] = []) => {
  self.postMessage(message, { transfer });
};

function run(request: WorkerRequest): WorkerResponse {
  if (request.type === 'catalog') return { id: request.id, type: 'catalog', catalog: catalogJson() };
  const started = performance.now();
  const result = simulate(JSON.stringify(request.mission));
  try {
    const tracks: Float64Array[] = [];
    for (let i = 0; i < result.bodyCount(); i++) tracks.push(result.track(i));
    return {
      id: request.id,
      type: 'simulate',
      result: result.resultJson(),
      tracks,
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
    post(response, response.type === 'simulate' ? response.tracks.map((t) => t.buffer) : []);
  } catch (error) {
    post({ id: request.id, type: 'error', message: error instanceof Error ? error.message : String(error) });
  }
}

self.addEventListener('message', (event: MessageEvent<WorkerRequest>) => {
  void handle(event.data);
});
