// Earth (WGS84 ellipsoid, day and night imagery lit by the Sun), its atmosphere's glow and the
// stars. Built in the Earth-fixed frame with z through the North Pole.
import * as THREE from 'three';
import { FLATTENING, geodeticToEcef, R_EQ } from '../sim/geo.ts';
import type { Vec3 } from '../sim/track.ts';
import { disposeMaterial } from './dispose.ts';

export interface EarthObjects {
  group: THREE.Group;
  /** A high-resolution piece of the surface (see `surfacePatch`) that shares the globe's look. */
  addPatch: (latDeg: number, lonDeg: number, radiusM: number) => THREE.Mesh;
  clearPatches: () => void;
  stars: THREE.Points;
  starMaterial: THREE.PointsMaterial;
  sunLight: THREE.DirectionalLight;
  setSun: (dirEcef: THREE.Vector3) => void;
  dispose: () => void;
}

function textureSize(renderer: THREE.WebGLRenderer): number {
  return renderer.capabilities.maxTextureSize >= 8192 && window.devicePixelRatio * window.innerWidth >= 1600
    ? 8192
    : 4096;
}

export function createEarth(renderer: THREE.WebGLRenderer): EarthObjects {
  const group = new THREE.Group();
  const loader = new THREE.TextureLoader();
  const size = textureSize(renderer);
  const anisotropy = renderer.capabilities.getMaxAnisotropy();
  const load = (url: string, srgb: boolean) => {
    const t = loader.load(url);
    t.anisotropy = anisotropy;
    if (srgb) t.colorSpace = THREE.SRGBColorSpace;
    return t;
  };
  const day = load(`/textures/earth-day-${size}.jpg`, true);
  const night = load(`/textures/earth-night-${size}.jpg`, true);

  // SphereGeometry has its poles on y and longitude −180° at −x; turned about x, its texture lines
  // up with the Earth-fixed frame (x through 0° longitude, z north). Then flatten to the ellipsoid.
  const geometry = new THREE.SphereGeometry(R_EQ, 512, 256);
  geometry.rotateX(Math.PI / 2);
  geometry.scale(1, 1, 1 - FLATTENING);

  const sunDir = { value: new THREE.Vector3(1, 0, 0) };
  const material = new THREE.MeshPhongMaterial({
    map: day,
    emissiveMap: night,
    emissive: new THREE.Color(0xffd9a0),
    emissiveIntensity: 1.4,
    shininess: 12,
    specular: new THREE.Color(0x1a2a3a),
  });
  // City lights only on the night side, fading through twilight.
  material.onBeforeCompile = (shader) => {
    shader.uniforms.sunDir = sunDir;
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vEarthNormal;')
      .replace(
        '#include <beginnormal_vertex>',
        '#include <beginnormal_vertex>\nvEarthNormal = normalize(objectNormal);',
      );
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vEarthNormal;\nuniform vec3 sunDir;')
      .replace(
        '#include <emissivemap_fragment>',
        '#include <emissivemap_fragment>\ntotalEmissiveRadiance *= smoothstep(0.05, -0.2, dot(normalize(vEarthNormal), sunDir));',
      );
  };
  const earth = new THREE.Mesh(geometry, material);
  group.add(earth);

  // Limb glow: a shell a little above the surface, brightest edge-on and on the lit side.
  const atmosphere = new THREE.Mesh(
    new THREE.SphereGeometry(R_EQ * 1.018, 128, 64).rotateX(Math.PI / 2).scale(1, 1, 1 - FLATTENING),
    new THREE.ShaderMaterial({
      uniforms: { sunDir },
      vertexShader: /* glsl */ `
        #include <common>
        #include <logdepthbuf_pars_vertex>
        varying vec3 vNormal;
        varying vec3 vView;
        varying vec3 vWorldNormal;
        void main() {
          vec4 mv = modelViewMatrix * vec4(position, 1.0);
          vNormal = normalize(normalMatrix * normal);
          vView = normalize(-mv.xyz);
          vWorldNormal = normalize(normal);
          gl_Position = projectionMatrix * mv;
          #include <logdepthbuf_vertex>
        }`,
      fragmentShader: /* glsl */ `
        #include <common>
        #include <logdepthbuf_pars_fragment>
        uniform vec3 sunDir;
        varying vec3 vNormal;
        varying vec3 vView;
        varying vec3 vWorldNormal;
        void main() {
          #include <logdepthbuf_fragment>
          float rim = 1.0 - abs(dot(vNormal, vView));
          float glow = pow(rim, 3.5);
          float lit = smoothstep(-0.35, 0.4, dot(vWorldNormal, sunDir));
          vec3 color = mix(vec3(0.05, 0.08, 0.2), vec3(0.35, 0.6, 1.0), lit);
          gl_FragColor = vec4(color * glow * (0.25 + 1.1 * lit), glow * (0.15 + 0.85 * lit));
        }`,
      side: THREE.BackSide,
      transparent: true,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    }),
  );
  group.add(atmosphere);

  // Stars: fixed in the inertial frame, so the caller turns them against Earth's rotation.
  const count = 6000;
  const positions = new Float32Array(count * 3);
  const colors = new Float32Array(count * 3);
  let seed = 12345;
  const random = () => {
    seed = (seed * 1_664_525 + 1_013_904_223) >>> 0;
    return seed / 4_294_967_296;
  };
  for (let i = 0; i < count; i++) {
    const z = random() * 2 - 1;
    const phi = random() * Math.PI * 2;
    const r = Math.sqrt(1 - z * z);
    const dist = 5e10;
    positions.set([r * Math.cos(phi) * dist, r * Math.sin(phi) * dist, z * dist], i * 3);
    const b = 0.35 + 0.65 * random() ** 3;
    const warm = random();
    colors.set([b * (0.85 + 0.15 * warm), b * 0.9, b * (1.0 - 0.15 * warm)], i * 3);
  }
  const starGeometry = new THREE.BufferGeometry();
  starGeometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  starGeometry.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  const starMaterial = new THREE.PointsMaterial({
    size: 1.6,
    sizeAttenuation: false,
    vertexColors: true,
    depthWrite: false,
    fog: false,
    transparent: true,
  });
  const stars = new THREE.Points(starGeometry, starMaterial);

  const sunLight = new THREE.DirectionalLight(0xffffff, 2.6);
  group.add(sunLight);
  group.add(sunLight.target);

  const patches: THREE.Mesh[] = [];
  return {
    group,
    addPatch: (latDeg, lonDeg, radiusM) => {
      const patch = new THREE.Mesh(surfacePatch(latDeg, lonDeg, radiusM), material);
      const centre = geodeticToEcef(latDeg, lonDeg, 0);
      patch.position.set(centre[0], centre[1], centre[2]);
      group.add(patch);
      patches.push(patch);
      return patch;
    },
    clearPatches: () => {
      for (const p of patches) {
        p.geometry.dispose();
        group.remove(p);
      }
      patches.length = 0;
    },
    stars,
    starMaterial,
    sunLight,
    setSun: (dir) => {
      sunDir.value.copy(dir);
      sunLight.position.copy(dir).multiplyScalar(1.5e11);
    },
    dispose: () => {
      for (const p of patches) p.geometry.dispose();
      geometry.dispose();
      material.dispose();
      day.dispose();
      night.dispose();
      atmosphere.geometry.dispose();
      disposeMaterial(atmosphere.material);
      starGeometry.dispose();
      disposeMaterial(stars.material);
    },
  };
}

/**
 * The globe's facets cut up to ~100 m inside the ellipsoid, which shows when a vehicle stands on it.
 * A patch is a disc of the exact ellipsoid around a point (rings closer together near the middle),
 * with vertices relative to its centre so they keep float32 precision.
 */
function surfacePatch(latDeg: number, lonDeg: number, radiusM: number): THREE.BufferGeometry {
  const rings = 48;
  const segments = 96;
  const centre = geodeticToEcef(latDeg, lonDeg, 0);
  const lat0 = THREE.MathUtils.degToRad(latDeg);
  const lon0 = THREE.MathUtils.degToRad(lonDeg);
  const positions: number[] = [];
  const normals: number[] = [];
  const uvs: number[] = [];
  const p: Vec3 = [0, 0, 0];
  const push = (lat: number, lon: number) => {
    geodeticToEcef(THREE.MathUtils.radToDeg(lat), THREE.MathUtils.radToDeg(lon), 0, p);
    positions.push(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]);
    normals.push(Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat));
    const wrapped = ((((lon + Math.PI) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) - Math.PI;
    uvs.push((wrapped + Math.PI) / (2 * Math.PI), (lat + Math.PI / 2) / Math.PI);
  };
  push(lat0, lon0);
  for (let i = 1; i <= rings; i++) {
    // Geometric spacing from 20 m out to the edge.
    const d = (20 * (radiusM / 20) ** ((i - 1) / (rings - 1))) / R_EQ;
    for (let j = 0; j < segments; j++) {
      const bearing = (j / segments) * Math.PI * 2;
      const lat = Math.asin(Math.sin(lat0) * Math.cos(d) + Math.cos(lat0) * Math.sin(d) * Math.cos(bearing));
      const lon =
        lon0 +
        Math.atan2(Math.sin(bearing) * Math.sin(d) * Math.cos(lat0), Math.cos(d) - Math.sin(lat0) * Math.sin(lat));
      push(lat, lon);
    }
  }
  const index: number[] = [];
  for (let j = 0; j < segments; j++) index.push(0, 1 + ((j + 1) % segments), 1 + j);
  for (let i = 1; i < rings; i++) {
    const a = 1 + (i - 1) * segments;
    const b = 1 + i * segments;
    for (let j = 0; j < segments; j++) {
      const k = (j + 1) % segments;
      // Counter-clockwise seen from above: bearings run clockwise (north → east).
      index.push(a + j, a + k, b + k, a + j, b + k, b + j);
    }
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geometry.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3));
  geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geometry.setIndex(index);
  return geometry;
}
