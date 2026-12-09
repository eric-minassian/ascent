import * as THREE from 'three';

export function disposeMaterial(material: THREE.Material | THREE.Material[]): void {
  for (const m of Array.isArray(material) ? material : [material]) m.dispose();
}

/** Frees the GPU buffers of every mesh under `object` (materials here are shared and kept). */
export function disposeGeometries(object: THREE.Object3D): void {
  object.traverse((o) => {
    if (o instanceof THREE.Mesh && o.geometry instanceof THREE.BufferGeometry) o.geometry.dispose();
  });
}
