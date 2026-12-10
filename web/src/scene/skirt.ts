// Radiatively cooled nozzle skirts drawn as what they are: dark coated metal or carbon composite
// that glows at the temperature the simulator's heat balance gives each station along it
// (crates/sim/src/skirt.rs). A fragment finds its place along the skirt from its distance to the
// nozzle's axis, so the glow follows the wall however the bell is tessellated.
import * as THREE from 'three';
import type { SkirtMaterial, SkirtView } from '../sim/types.ts';
import type { Air } from './sky/air.ts';

/** How each material looks cold: none of them is a bare metal. */
const LOOK: Record<SkirtMaterial, { color: number; roughness: number }> = {
  // The silicide coating fires to a dull dark grey.
  niobium: { color: 0x4a4845, roughness: 0.6 },
  carbonCarbon: { color: 0x1c1c1d, roughness: 0.75 },
  carbonSiliconCarbide: { color: 0x2b2b2c, roughness: 0.7 },
};

/** A skirt material for one stage's nozzles, its glow set each frame from the wall's temperatures. */
export class SkirtGlow {
  readonly material: THREE.MeshStandardMaterial;
  readonly view: SkirtView;
  private readonly glow: THREE.Vector3[];
  private readonly scratch = new THREE.Vector3();

  /** `throat` is the nozzles' throat radius, m. */
  constructor(view: SkirtView, throat: number) {
    this.view = view;
    const n = view.stations.length;
    this.glow = Array.from({ length: n }, () => new THREE.Vector3());
    const uniforms = {
      skirtThroat: { value: throat },
      skirtRadii: { value: view.stations.map((e) => Math.sqrt(e)) },
      skirtGlow: { value: this.glow },
    };
    const look = LOOK[view.material];
    this.material = new THREE.MeshStandardMaterial({
      color: look.color,
      roughness: look.roughness,
      metalness: 0,
      side: THREE.DoubleSide,
    });
    this.material.onBeforeCompile = (shader) => {
      Object.assign(shader.uniforms, uniforms);
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nvarying float vSkirtRadius;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvSkirtRadius = length(transformed.xz);');
      shader.fragmentShader = shader.fragmentShader
        .replace(
          '#include <common>',
          `#include <common>
varying float vSkirtRadius;
uniform float skirtThroat;
uniform float skirtRadii[${n}];
uniform vec3 skirtGlow[${n}];`,
        )
        .replace(
          '#include <emissivemap_fragment>',
          `#include <emissivemap_fragment>
{
  // Stations run from the skirt's top to its lip at rising radius (in throat radii).
  float rho = vSkirtRadius / skirtThroat;
  vec3 glow = skirtGlow[0];
  for (int i = 1; i < ${n}; i++) {
    if (rho >= skirtRadii[i - 1]) {
      float f = clamp((rho - skirtRadii[i - 1]) / (skirtRadii[i] - skirtRadii[i - 1]), 0.0, 1.0);
      glow = mix(skirtGlow[i - 1], skirtGlow[i], f);
    }
  }
  totalEmissiveRadiance += glow;
}`,
        );
    };
    this.material.customProgramCacheKey = () => `skirt-${n}`;
  }

  /**
   * Lights each station at its temperature (K): its emissivity times a blackbody's luminance,
   * scaled by `seen` (the air's transmittance on the way to the camera times the exposure).
   */
  set(temperatures: Float32Array, air: Air, seen: THREE.Vector3): void {
    this.glow.forEach((g, i) => {
      const kelvin = temperatures[i] ?? 0;
      air.blackbody(kelvin, this.scratch);
      g.copy(this.scratch).multiply(seen).multiplyScalar(emissivity(this.view.emissivity, kelvin));
    });
  }

  /** No glow: a cold skirt, or one not firing in this run. */
  dark(): void {
    for (const g of this.glow) g.set(0, 0, 0);
  }

  dispose(): void {
    this.material.dispose();
  }
}

/** Emissivity at `kelvin` from rows of [K, emissivity], held flat past the ends. */
export function emissivity(table: [number, number][], kelvin: number): number {
  const first = table[0];
  const last = table[table.length - 1];
  if (!first || !last) return 1;
  if (kelvin <= first[0]) return first[1];
  if (kelvin >= last[0]) return last[1];
  for (let i = 1; i < table.length; i++) {
    const [k1, e1] = table[i] ?? last;
    if (kelvin < k1) {
      const [k0, e0] = table[i - 1] ?? first;
      return e0 + ((e1 - e0) * (kelvin - k0)) / (k1 - k0);
    }
  }
  return last[1];
}
