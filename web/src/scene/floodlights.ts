// The floodlights round a launch pad, on through the night of a launch as every pad's are: banks of
// stadium floods on masts a hundred metres and more out, lighting the vehicle at around a thousand
// lux. Against the plume or the Sun they're nothing; before liftoff at night they're what shows it.
import * as THREE from 'three';
import { LocalLight } from './local-lights.ts';
import { toward } from './sites.ts';

/** Masts round the pad, and how tall they stand, m. */
const MASTS = 4;
const MAST_HEIGHT = 30;
/** Nearest a mast stands to the vehicle, m, and how far out it stands for each metre of stack. */
const MAST_DISTANCE = 120;
const MAST_DISTANCE_PER_LENGTH = 1.6;
/**
 * Each mast's bank, aimed at the middle of the stack: a dozen 2 kW floods of about a million
 * candela each, which light a stack 150 m off at some 500 lux a bank.
 */
const BANK_CANDELA = 1.2e7;
/** The bank's lit face, m: three rows of four floods. */
const FACE = [3, 2] as const;
/** The floods' colour temperature, K: daylight-white LED and metal halide. */
export const FLOOD_KELVIN = 5000;
/** Brightest a lamp's face is drawn, in the scene's exposed units (the frame's half floats top out at 65,504). */
const BRIGHTEST = 6e4;

const steel = new THREE.MeshStandardMaterial({ color: 0x8a8d92, roughness: 0.6, metalness: 0.5 });
const housing = new THREE.MeshStandardMaterial({ color: 0x2b2d30, roughness: 0.7, metalness: 0.4 });

interface Bank {
  light: LocalLight;
  /** Where its face is and what it's aimed at, in the pad's frame. */
  head: THREE.Vector3;
  aim: THREE.Vector3;
  /** The lit face, as bright as the bank looks from where the camera is. */
  face: THREE.MeshBasicMaterial;
}

/** Floodlights round a pad with the vehicle standing at the origin, x east, y up and z south. */
export class Floodlights {
  readonly group = new THREE.Group();
  private readonly banks: Bank[] = [];
  private readonly scratch = { toCamera: new THREE.Vector3(), aim: new THREE.Vector3() };

  /** `stackLength` (m) sets how far out the masts stand and how wide their beams spread. */
  constructor(stackLength: number) {
    const distance = Math.max(MAST_DISTANCE, MAST_DISTANCE_PER_LENGTH * stackLength);
    const aim = new THREE.Vector3(0, stackLength / 2, 0);
    for (let i = 0; i < MASTS; i++) {
      const base = toward(45 + (360 / MASTS) * i, distance);
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.4, 0.6, MAST_HEIGHT, 8), steel);
      pole.position.copy(base).setY(MAST_HEIGHT / 2);
      const head = base.clone().setY(MAST_HEIGHT + FACE[1] / 2);
      // The bank's box faces the stack with its lit side (+z, the fifth of a box's faces).
      const face = new THREE.MeshBasicMaterial({ color: 0x000000 });
      const bank = new THREE.Mesh(new THREE.BoxGeometry(FACE[0], FACE[1], 0.5), [
        housing,
        housing,
        housing,
        housing,
        face,
        housing,
      ]);
      bank.position.copy(head);
      bank.lookAt(aim);
      this.group.add(pole, bank);
      // Wide enough to take in the whole stack from where the mast stands, with the beam's soft
      // edge past its ends.
      const reach = head.distanceTo(aim);
      const spread = Math.atan2(stackLength * 0.6, reach);
      const light = new LocalLight({ angle: spread * 1.3, penumbra: 0.4 });
      light.size = Math.hypot(...FACE) / 2;
      this.banks.push({ light, head, aim: aim.clone(), face });
    }
  }

  get lights(): LocalLight[] {
    return this.banks.map((b) => b.light);
  }

  /** Their illuminance at `point` (Earth-fixed) on a surface square to each, lux. */
  illuminanceAt(point: THREE.Vector3): number {
    let lux = 0;
    for (const { light } of this.banks) lux += light.luminous * light.reachAt(point);
    return lux;
  }

  /**
   * Sets the floods for this frame: `on` from 0 by day to 1 at night, in `color` (unit luminance),
   * with each lamp's face as bright as it looks from `camera` (Earth-fixed) at this exposure.
   */
  update(color: THREE.Vector3, on: number, exposure: number, camera: THREE.Vector3): void {
    const { toCamera, aim } = this.scratch;
    this.group.updateWorldMatrix(true, false);
    for (const { light, head, aim: target, face } of this.banks) {
      this.group.localToWorld(light.position.copy(head));
      this.group.localToWorld(aim.copy(target));
      light.axis.copy(aim).sub(light.position).normalize();
      light.intensity.copy(color).multiplyScalar(BANK_CANDELA * on);
      // The face's luminance toward the camera: the beam's intensity that way over the face's
      // area as seen from there.
      const cos = toCamera.copy(camera).sub(light.position).normalize().dot(light.axis);
      const beam = THREE.MathUtils.smoothstep(cos, light.cosOuter, light.cosInner);
      const luminance = (BANK_CANDELA * on * beam) / (FACE[0] * FACE[1] * Math.max(cos, 0.05));
      const shown = Math.min(luminance * exposure, BRIGHTEST);
      face.color.setRGB(color.x * shown, color.y * shown, color.z * shown);
    }
  }

  /** Frees the lamps' faces (the masts' geometry goes with the rest of the ground's). */
  dispose(): void {
    for (const { face } of this.banks) face.dispose();
  }
}
