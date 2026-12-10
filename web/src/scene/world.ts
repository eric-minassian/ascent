// The 3D view of a run: Earth, Moon and stars where they stood on the day, every body's model, trail
// and marker, the ground objects and the camera, drawn in the Earth-fixed frame at the store's
// playback time and lit by the Sun and Moon through the flight's own air.
import * as THREE from 'three';
import { CloudTrack, emptyProfile } from '../sim/cloud.ts';
import { eciToEcef, R_EQ } from '../sim/geo.ts';
import { Track, type Vec3 } from '../sim/track.ts';
import { type BodyInfo, type BodyKind, PAD_ABORT, type SimRun, type SkyData } from '../sim/types.ts';
import { WallRecord } from '../sim/wall.ts';
import { activeBody, type CameraMode } from '../state/store.ts';
import { CameraRig } from './camera.ts';
import { ExhaustCloud } from './cloud.ts';
import { disposeGeometries, disposeMaterial } from './dispose.ts';
import { DEFAULT_SEA_WIND, Earth } from './earth.ts';
import type { PlumeInput } from './plume.ts';
import { createDroneShip, createLandingZone, createPad, placeOnSurface } from './sites.ts';
import { Air, stretch } from './sky/air.ts';
import { Environment } from './sky/environment.ts';
import { Moon, moonlight } from './sky/moon.ts';
import { LAYER_OVERLAY, LAYER_SKY, Pipeline } from './sky/pipeline.ts';
import { Stars } from './sky/stars.ts';
import { OrbitRing, Trail } from './trails.ts';
import { buildModel, disposeModel, setLegs, shapeAt, type VehicleModel } from './vehicles.ts';

const KIND_COLORS: Record<BodyKind, number> = {
  upper: 0x6cb6ff,
  booster: 0xf0b45a,
  sideBooster: 0xe8a05a,
  fairing: 0xb4b8bf,
  payload: 0x7ad99a,
};

/** Bodies that stay where they ended rather than vanishing. */
const RESTS = new Set(['Landed', 'Splashdown', PAD_ABORT]);

const J2000 = Date.UTC(2000, 0, 1, 12);
const JULIAN_YEAR = 365.25 * 86_400_000;
/** Shadow map resolution, texels a side. */
const SHADOW_MAP = 2048;

interface BodyView {
  info: BodyInfo;
  track: Track;
  root: THREE.Group;
  model: VehicleModel | null;
  shape: number;
  trail: Trail | null;
  dot: THREE.Points;
  label: HTMLButtonElement;
  recoverable: boolean;
  /** Earth-fixed position this frame (the base of the model). */
  position: THREE.Vector3;
  /** Earth-fixed long axis this frame. */
  axis: THREE.Vector3;
  /** Middle of the model, which the camera looks at. */
  centre: THREE.Vector3;
  visible: boolean;
  /**
   * For the exhaust this frame: the core's engines firing and their throttle, the strap-ons'
   * thrust level, and the altitude (m).
   */
  engines: number;
  throttle: number;
  strapOn: number;
  altitude: number;
  /** Its nozzle skirts' temperatures over the flight, and this frame's (K). */
  wall: WallRecord | null;
  temperatures: Float32Array;
}

function dotTexture(): THREE.Texture {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 64;
  const g = canvas.getContext('2d');
  if (g) {
    g.beginPath();
    g.arc(32, 32, 24, 0, Math.PI * 2);
    g.fillStyle = '#fff';
    g.fill();
    g.lineWidth = 6;
    g.strokeStyle = 'rgba(0,0,0,0.6)';
    g.stroke();
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

/** Puts an object and its children on the overlay: drawn after the exposure, in their own colours. */
function onOverlay(object: THREE.Object3D): void {
  object.traverse((o) => {
    o.layers.set(LAYER_OVERLAY);
    if (o instanceof THREE.Line || o instanceof THREE.Points || o instanceof THREE.Mesh) {
      const materials: unknown = o.material;
      for (const m of Array.isArray(materials) ? materials : [materials])
        if (m instanceof THREE.Material) m.toneMapped = false;
    }
  });
}

/** Inertial → Earth-fixed for Earth rotation angle `theta`, in place. */
function toEarthFixed(v: THREE.Vector3, theta: number): THREE.Vector3 {
  const c = Math.cos(theta);
  const s = Math.sin(theta);
  return v.set(c * v.x + s * v.y, -s * v.x + c * v.y, v.z);
}

/** Years from J2000 to the run's launch. */
function yearsSinceJ2000(run: SimRun): number {
  const years = (Date.parse(run.info.epoch) - J2000) / JULIAN_YEAR;
  return Number.isFinite(years) ? years : 0;
}

export interface WorldState {
  run: SimRun | null;
  tracks: Track[];
  sky: SkyData | null;
  time: number;
  playing: boolean;
  /** Flight seconds per second of playback. */
  rate: number;
  selected: number;
  camera: CameraMode;
}

export class World {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly pipeline: Pipeline;
  private readonly cloud: ExhaustCloud;
  private cloudTrack: CloudTrack | null = null;
  /** The camera's exposure, shared by every material that draws light of its own. */
  private readonly exposure: THREE.IUniform<number> = { value: 1 };
  private readonly earth: Earth;
  private readonly stars: Stars;
  private readonly moon: Moon;
  private readonly environment: Environment;
  private readonly sunLight = new THREE.DirectionalLight(0xffffff, 0);
  private readonly moonLight = new THREE.DirectionalLight(0xffffff, 0);
  private readonly rig: CameraRig;
  private readonly overlay: HTMLDivElement;
  private readonly dotMap = dotTexture();
  private readonly ring = new OrbitRing(0x9cc8ff);
  private bodies: BodyView[] = [];
  private ground: THREE.Group[] = [];
  private run: SimRun | null = null;
  private sky: SkyData | null = null;
  private air: Air | null = null;
  /** Wind over the sea, m/s, from the flight's sounding. */
  private wind = DEFAULT_SEA_WIND;
  /** Earth-fixed pole of the ecliptic at liftoff, before the Earth turns. */
  private readonly eclipticPole = new THREE.Vector3(0, 0, 1);
  private followed = -1;
  private mode: CameraMode | null = null;
  /** The flight time and the followed body's place last frame, to tell a seek from playback. */
  private lastTime = Number.NaN;
  private readonly lastCentre = new THREE.Vector3();
  private readonly scratch = {
    r: [0, 0, 0] as Vec3,
    v: [0, 0, 0] as Vec3,
    a: [0, 0, 0] as Vec3,
    sun: new THREE.Vector3(1, 0, 0),
    moon: new THREE.Vector3(),
    moonDir: new THREE.Vector3(),
    moonlight: new THREE.Vector3(),
    north: new THREE.Vector3(),
    light: new THREE.Vector3(),
    seen: new THREE.Vector3(),
    plumeSun: new THREE.Vector3(),
    plumeSky: new THREE.Vector3(),
    stretched: new THREE.Vector3(),
    idle: new THREE.Vector3(R_EQ * 3, 0, 0),
    size: new THREE.Vector2(),
    jet: emptyProfile(0),
  };
  private readonly onSelect: (body: number) => void;

  constructor(canvasHost: HTMLElement, overlay: HTMLDivElement, onSelect: (body: number) => void) {
    this.overlay = overlay;
    this.onSelect = onSelect;
    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      logarithmicDepthBuffer: true,
      powerPreference: 'high-performance',
    });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    canvasHost.appendChild(this.renderer.domElement);
    this.renderer.domElement.style.touchAction = 'none';
    this.renderer.domElement.style.display = 'block';
    this.pipeline = new Pipeline(this.renderer);
    this.cloud = new ExhaustCloud(this.renderer, this.pipeline.depth);
    this.earth = new Earth(this.renderer, this.exposure);
    this.stars = new Stars(this.exposure);
    this.moon = new Moon(this.exposure);
    this.stars.points.layers.set(LAYER_SKY);
    this.moon.mesh.layers.set(LAYER_SKY);
    this.environment = new Environment(this.renderer, this.earth.dayMap);

    // The Sun's shadows, cast in a box around the followed vehicle (see `aimLights`).
    this.sunLight.castShadow = true;
    this.sunLight.shadow.mapSize.set(SHADOW_MAP, SHADOW_MAP);
    this.sunLight.shadow.bias = -0.0002;
    onOverlay(this.ring.line);
    this.scene.add(
      this.earth.group,
      this.stars.points,
      this.moon.mesh,
      this.sunLight,
      this.sunLight.target,
      this.moonLight,
      this.moonLight.target,
      this.ring.line,
      this.cloud.group,
    );
    this.rig = new CameraRig(this.renderer.domElement);
  }

  resize(width: number, height: number): void {
    this.renderer.setSize(width, height, false);
    this.renderer.domElement.style.width = `${width}px`;
    this.renderer.domElement.style.height = `${height}px`;
    this.rig.resize(width, height);
    const size = this.renderer.getDrawingBufferSize(this.scratch.size);
    this.pipeline.resize(size.x, size.y);
  }

  setRun(run: SimRun | null, tracks: Track[], sky: SkyData | null): void {
    this.clearRun();
    this.setSky(sky);
    this.run = run;
    if (!run) return;
    const years = yearsSinceJ2000(run);
    if (this.air) this.stars.setAir(this.air, years);
    const obliquity = THREE.MathUtils.degToRad(23.439_291 - 0.013_004_2 * (years / 100));
    this.eclipticPole.set(0, -Math.sin(obliquity), Math.cos(obliquity));
    const surface = run.mission.weather?.winds[0];
    this.wind = surface ? Math.hypot(surface[1], surface[2]) : DEFAULT_SEA_WIND;
    // Everything flown back, landed or lost, has its legs and grid fins.
    const landings = [run.summary.landing, ...run.summary.sideLandings].flatMap((l) => (l ? [l] : []));
    const flownBack = new Set(landings.map((l) => l.booster));
    const stations = run.info.exhausts.find((e) => e.skirt)?.skirt?.stations.length ?? 0;
    this.bodies = run.bodies.map((info, i) => {
      const walls = run.walls[i];
      const track = tracks[i] ?? new Track(new Float64Array(0), run.info.fields);
      const root = new THREE.Group();
      const color = KIND_COLORS[info.kind];
      const dot = new THREE.Points(
        new THREE.BufferGeometry().setAttribute('position', new THREE.Float32BufferAttribute([0, 0, 0], 3)),
        new THREE.PointsMaterial({
          color,
          size: 9,
          sizeAttenuation: false,
          map: this.dotMap,
          transparent: true,
          depthWrite: false,
          alphaTest: 0.1,
          fog: false,
        }),
      );
      dot.frustumCulled = false;
      onOverlay(dot);
      const showTrail = info.kind !== 'payload' && info.kind !== 'fairing';
      const trail = track.length > 1 ? new Trail(track, run.info.theta0, run.info.omega, color) : null;
      if (trail) {
        trail.group.visible = showTrail;
        onOverlay(trail.group);
      }
      const label = document.createElement('button');
      label.type = 'button';
      label.className = 'scene-label';
      label.textContent = info.name;
      label.style.setProperty('--dot', `#${color.toString(16).padStart(6, '0')}`);
      label.addEventListener('click', () => this.onSelect(i));
      this.overlay.appendChild(label);
      this.scene.add(root, dot);
      if (trail) this.scene.add(trail.group);
      return {
        info,
        track,
        root,
        model: null,
        shape: -1,
        trail,
        dot,
        label,
        recoverable: flownBack.has(info.name) && (info.kind === 'booster' || info.kind === 'sideBooster'),
        position: new THREE.Vector3(),
        axis: new THREE.Vector3(0, 1, 0),
        centre: new THREE.Vector3(),
        visible: false,
        engines: 0,
        throttle: 0,
        strapOn: 0,
        altitude: 0,
        wall: walls && walls.length > 0 ? new WallRecord(walls, stations) : null,
        temperatures: new Float32Array(stations),
      };
    });

    // The pad, plus the drone ship or landing zone where the booster came down.
    const stack = run.bodies[0]?.shapes[0]?.parts ?? [];
    const stackLength = stack.filter((p) => p.kind !== 'sideBoosters').reduce((sum, p) => sum + p.length, 0);
    const coreRadius = (stack.find((p) => p.kind === 'stage')?.diameter ?? 3.7) / 2;
    const launch = run.mission.site;
    const pad = createPad(coreRadius, stackLength, launch.pad);
    placeOnSurface(pad, launch.lat, launch.lon, launch.alt);
    this.cloudTrack = new CloudTrack(run.info.cloud, run.cloud, run.jet);
    this.scratch.jet = emptyProfile(this.cloudTrack.stations);
    this.cloud.setTrack(this.cloudTrack);
    placeOnSurface(this.cloud.group, launch.lat, launch.lon, launch.alt);
    this.ground.push(pad);
    this.earth.addPatch(run.mission.site.lat, run.mission.site.lon, 250_000);
    for (const landing of [run.summary.landing, ...run.summary.sideLandings]) {
      if (!landing) continue;
      const site = landing.ship ? createDroneShip() : createLandingZone();
      placeOnSurface(site, landing.lat, landing.lon, 0);
      this.ground.push(site);
      this.earth.addPatch(landing.lat, landing.lon, 60_000);
    }
    for (const g of this.ground) {
      g.traverse((o) => {
        if (o instanceof THREE.Mesh) o.castShadow = o.receiveShadow = true;
      });
      this.scene.add(g);
    }
    this.placeObserver(run);
    this.followed = -1;
    this.pipeline.cut();
  }

  /** The flight's air: rebuilds everything that draws with it when it changes. */
  private setSky(sky: SkyData | null): void {
    if (sky === this.sky) return;
    this.sky = sky;
    this.air?.dispose();
    this.air = sky ? new Air(sky) : null;
    this.pipeline.setAir(this.air);
    this.earth.setAir(this.air);
    this.environment.setAir(this.air);
  }

  /** A viewing site 7 km from the pad, off to the side of the flight path. */
  private placeObserver(run: SimRun): void {
    const { lat, lon } = run.mission.site;
    const bearing = THREE.MathUtils.degToRad(run.summary.launchAzimuthDeg - 100);
    const d = 7_000 / R_EQ;
    const lat0 = THREE.MathUtils.degToRad(lat);
    const lon0 = THREE.MathUtils.degToRad(lon);
    const lat1 = Math.asin(Math.sin(lat0) * Math.cos(d) + Math.cos(lat0) * Math.sin(d) * Math.cos(bearing));
    const lon1 =
      lon0 +
      Math.atan2(Math.sin(bearing) * Math.sin(d) * Math.cos(lat0), Math.cos(d) - Math.sin(lat0) * Math.sin(lat1));
    const p = new THREE.Object3D();
    placeOnSurface(p, THREE.MathUtils.radToDeg(lat1), THREE.MathUtils.radToDeg(lon1), 4);
    this.rig.observer.copy(p.position);
  }

  private clearRun(): void {
    for (const b of this.bodies) {
      if (b.model) disposeModel(b.model);
      b.trail?.dispose();
      b.dot.geometry.dispose();
      disposeMaterial(b.dot.material);
      b.label.remove();
      this.scene.remove(b.root, b.dot);
      if (b.trail) this.scene.remove(b.trail.group);
    }
    this.bodies = [];
    for (const g of this.ground) {
      disposeGeometries(g);
      this.scene.remove(g);
    }
    this.ground = [];
    this.cloudTrack = null;
    this.cloud.setTrack(null);
    this.earth.clearPatches();
  }

  /**
   * The Sun (unit vector) and Moon (m) at run time `t`, Earth-fixed, from the run's ephemeris.
   * Ten minutes apart, the samples are close enough to interpolate in straight lines.
   */
  private bodiesInSky(run: SimRun, t: number, theta: number): void {
    const { sun, moon } = this.scratch;
    const e = run.info.ephemeris;
    const first = e[0];
    if (!first) {
      sun.set(...run.info.sun);
      moon.set(0, 0, 0);
    } else {
      const second = e[1] ?? first;
      const step = second[0] - first[0] || 1;
      const x = Math.min(Math.max((t - first[0]) / step, 0), e.length - 1);
      const i = Math.min(Math.floor(x), Math.max(e.length - 2, 0));
      const a = e[i] ?? first;
      const b = e[i + 1] ?? a;
      const f = x - i;
      sun.set(a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, a[3] + (b[3] - a[3]) * f).normalize();
      moon.set(a[4] + (b[4] - a[4]) * f, a[5] + (b[5] - a[5]) * f, a[6] + (b[6] - a[6]) * f);
    }
    toEarthFixed(sun, theta);
    toEarthFixed(moon, theta);
  }

  render(dt: number, state: WorldState): void {
    const run = this.run;
    const air = this.air;
    const camera = this.rig.camera;
    const s = this.scratch;
    const exposure = this.pipeline.exposure;
    this.exposure.value = exposure;
    if (!run || !air) {
      this.rig.update(dt, { position: s.idle, size: 1e6 });
      this.pipeline.render(dt, this.scene, camera, s.sun, false);
      return;
    }
    const { time } = state;
    const { theta0, omega } = run.info;
    const theta = theta0 + omega * time;
    this.bodiesInSky(run, time, theta);
    air.setSun(s.sun, run.info.sunDistance);
    moonlight(s.moon, s.sun, air.sunIlluminance, s.moonlight);
    s.moonDir.copy(s.moon).normalize();
    this.earth.setLights(s.sun, s.moonDir, s.moonlight, this.wind);
    toEarthFixed(s.north.copy(this.eclipticPole), theta);
    this.moon.update(s.moon, s.north, s.sun, air.sunIlluminance);

    for (const b of this.bodies) this.updateBody(b, time, theta0, omega, b.info.id === state.selected);

    // Camera on the active body (before a booster separates, that's the stack it rides on).
    const active = activeBody(run, state.selected, time);
    const followed = this.bodies[active];
    if (followed) {
      if (this.followed >= 0 && this.followed !== active) {
        const before = this.bodies[this.followed];
        if (before) {
          this.rig.retarget(before.centre, followed.centre);
          if (before.centre.distanceTo(followed.centre) > 20_000) this.pipeline.cut();
        }
      }
      // A seek that carries the body far is a cut too, as much as switching to another body is.
      const played = state.playing ? dt * state.rate : 0;
      const seeked = Math.abs(time - this.lastTime - played) > Math.max(1, played);
      if (seeked && this.followed === active && this.lastCentre.distanceTo(followed.centre) > 20_000)
        this.pipeline.cut();
      this.lastTime = time;
      this.lastCentre.copy(followed.centre);
      this.followed = active;
      const target = { position: followed.centre, size: followed.model?.length ?? 50 };
      this.rig.setMode(state.camera, target);
      if (this.mode !== state.camera) this.pipeline.cut();
      this.mode = state.camera;
      this.rig.update(dt, target);
      this.updateRing(followed, time, theta);
      this.aimLights(followed, exposure);
      this.scene.environment = this.environment.update(dt, followed.centre, s.sun, exposure);
      this.scene.environmentIntensity = exposure / this.environment.exposure;
    }
    const plumes = this.updatePlumes(camera, exposure, time);
    const cloud = this.cloud.update({ time, camera, air, sun: s.sun, exposure });
    const glow = plumes || cloud;
    this.updateSkirts(camera, exposure, time);
    this.stars.update(theta, camera, this.pipeline.renderHeight);
    this.updateMarkers(this.renderer.domElement.clientWidth, this.renderer.domElement.clientHeight, state.selected);
    this.pipeline.render(dt, this.scene, camera, s.sun, glow);
  }

  /**
   * Sunlight and moonlight on the followed vehicle, as they arrive through the air there, with the
   * Sun's shadow box fitted around it (and the pad, while it stands there).
   */
  private aimLights(b: BodyView, exposure: number): void {
    const air = this.air;
    if (!air) return;
    const { sun, moonDir, moonlight: moon, light, stretched } = this.scratch;
    air.sunlightAt(b.centre, light);
    this.sunLight.color.setRGB(light.x, light.y, light.z);
    this.sunLight.intensity = exposure;
    air.transmittedAt(b.centre, stretch(stretched.copy(moonDir)).normalize(), light).multiply(moon);
    this.moonLight.color.setRGB(light.x, light.y, light.z);
    this.moonLight.intensity = exposure;
    this.moonLight.position.copy(b.centre).addScaledVector(moonDir, 1_000);
    this.moonLight.target.position.copy(b.centre);

    const extent = Math.max(b.model?.length ?? 50, 20) * 1.2;
    const shadow = this.sunLight.shadow.camera;
    this.sunLight.position.copy(b.centre).addScaledVector(sun, extent * 4);
    this.sunLight.target.position.copy(b.centre);
    shadow.left = -extent;
    shadow.right = extent;
    shadow.top = extent;
    shadow.bottom = -extent;
    shadow.near = extent * 2;
    shadow.far = extent * 6;
    shadow.updateProjectionMatrix();
    this.sunLight.shadow.normalBias = (2 * extent) / SHADOW_MAP;
  }

  /**
   * The exhaust of every burning body, lit by the Sun and sky there and seen through the air
   * between it and the camera; whether any shows.
   */
  private updatePlumes(camera: THREE.Camera, exposure: number, time: number): boolean {
    const air = this.air;
    if (!air) return false;
    const { seen, plumeSun, plumeSky } = this.scratch;
    camera.updateMatrixWorld();
    const input: PlumeInput = {
      nozzles: 0,
      level: 0,
      altitude: 0,
      jet: null,
      padFrame: this.cloud.group.quaternion,
      seen,
      sunlight: plumeSun,
      skylight: plumeSky,
      sun: this.scratch.sun,
    };
    let any = false;
    for (const b of this.bodies) {
      if (!b.model) continue;
      if (!b.visible || (b.engines <= 0 && b.strapOn <= 0)) {
        for (const { plume } of b.model.plumes) plume.mesh.visible = false;
        continue;
      }
      air.transmittanceBetween(camera.position, b.centre, seen).multiplyScalar(exposure);
      air.sunlightAt(b.centre, plumeSun);
      air.skylightAt(b.centre, plumeSky);
      input.altitude = b.altitude;
      // The simulator follows the stack's exhaust down to the ground or the column.
      const jet = this.scratch.jet;
      input.jet = b === this.bodies[0] && this.cloudTrack?.jetProfile(time, jet) ? jet : null;
      for (const slot of b.model.plumes) {
        const nozzles = b.engines * slot.chambers;
        if (slot.source === 'strapOn') {
          // A solid's one nozzle, or a liquid booster's whole cluster as one plume.
          input.nozzles = b.strapOn > 0 ? (slot.index < 0 ? slot.engines * slot.chambers : 1) : 0;
          input.level = b.strapOn;
        } else {
          input.nozzles = slot.index < 0 ? nozzles : slot.index < nozzles ? 1 : 0;
          input.level = b.throttle;
        }
        if (slot.plume.update(input, air, camera)) any = true;
      }
    }
    return any;
  }

  /** Each body's nozzle skirts aglow at their wall's temperatures now, seen through the air. */
  private updateSkirts(camera: THREE.Camera, exposure: number, t: number): void {
    const air = this.air;
    if (!air) return;
    const { seen } = this.scratch;
    for (const b of this.bodies) {
      const skirts = b.model?.skirts ?? [];
      if (skirts.length === 0) continue;
      const exhaust = b.visible && b.wall ? b.wall.at(t, b.temperatures) : -1;
      if (exhaust >= 0) air.transmittanceBetween(camera.position, b.centre, seen).multiplyScalar(exposure);
      for (const slot of skirts) {
        if (slot.exhaust === exhaust) slot.glow.set(b.temperatures, air, seen);
        else slot.glow.dark();
      }
    }
  }

  private updateBody(b: BodyView, t: number, theta0: number, omega: number, selected: boolean): void {
    const { info, track } = b;
    const resting = RESTS.has(info.endReason);
    const visible = (t >= info.start || info.parent === null) && (t <= info.end || resting) && track.length > 0;
    b.visible = visible;
    b.root.visible = visible;
    b.dot.visible = visible;
    if (b.trail)
      b.trail.group.visible = t >= info.start && (selected || (info.kind !== 'payload' && info.kind !== 'fairing'));
    if (!visible && !b.trail?.group.visible) return;

    const tc = Math.min(Math.max(t, info.start), info.end);
    const th = theta0 + omega * tc;
    const { r, v, a } = this.scratch;
    track.state(tc, r, v);
    eciToEcef(r, th);
    b.position.set(r[0], r[1], r[2]);
    b.centre.copy(b.position);
    b.trail?.update(tc, r, selected);
    if (!visible) return;

    const shape = shapeAt(info, tc);
    if (shape !== b.shape) {
      if (b.model) {
        b.root.remove(b.model.group);
        disposeModel(b.model);
      }
      const parts = info.shapes[shape]?.parts ?? [];
      const exhausts = this.run?.info.exhausts ?? [];
      const booster = info.kind === 'booster' || info.kind === 'sideBooster';
      const strapOnsReturn = (this.run?.mission.sideRecovery?.length ?? 0) > 0;
      b.model = buildModel(parts, exhausts, this.pipeline.depth, booster, b.recoverable, strapOnsReturn);
      b.root.add(b.model.group);
      b.shape = shape;
    }
    b.root.position.copy(b.position);
    b.dot.position.copy(b.position);
    track.attitude(tc, a);
    eciToEcef(a, th);
    b.axis.set(a[0], a[1], a[2]);
    b.root.quaternion.setFromUnitVectors(THREE.Object3D.DEFAULT_UP, b.axis);
    const model = b.model;
    if (!model) return;
    b.centre.copy(b.position).addScaledVector(b.axis, model.length / 2);
    const burning = t >= info.start && t <= info.end;
    b.engines = burning ? track.step('engines', tc) : 0;
    b.throttle = burning ? track.value('throttle', tc) : 0;
    b.strapOn = burning ? track.value('strapOn', tc) : 0;
    b.altitude = track.value('alt', tc);
    if (model.legs.length > 0) {
      // Legs swing out in the last seconds before touchdown.
      const deploy = info.endReason === 'Landed' ? (t - (info.end - 9)) / 2.5 : 0;
      setLegs(model, Math.min(1, Math.max(0, deploy)));
    }
  }

  private updateRing(b: BodyView, t: number, theta: number): void {
    const alt = b.track.value('alt', Math.min(Math.max(t, b.info.start), b.info.end));
    if (!b.visible || alt < 60_000 || t > b.info.end) {
      this.ring.line.visible = false;
      return;
    }
    const { r, v } = this.scratch;
    b.track.state(Math.min(Math.max(t, b.info.start), b.info.end), r, v);
    this.ring.update(r, v, theta);
  }

  /**
   * Dots and labels for bodies too small to see; the model takes over when it's a few pixels long.
   */
  private updateMarkers(width: number, height: number, selected: number): void {
    const camera = this.rig.camera;
    const pixelsPerMetreAt1m = height / 2 / Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2);
    const projected = new THREE.Vector3();
    const toBody = new THREE.Vector3();
    const view = new THREE.Vector3();
    camera.getWorldDirection(view);
    const camPos = camera.position;
    const camRadius = camPos.length();
    const placed: [number, number][] = [];
    // The selected body labels first, then the vehicle and booster, so they win any overlap.
    const order = this.bodies.toSorted((a, b) => this.labelRank(a, selected) - this.labelRank(b, selected));
    for (const b of order) {
      if (!b.visible) {
        b.label.style.display = 'none';
        continue;
      }
      toBody.copy(b.position).sub(camPos);
      const distance = toBody.length();
      const size = ((b.model?.length ?? 10) * pixelsPerMetreAt1m) / Math.max(distance, 1);
      const small = size < 10;
      // Hidden behind the Earth: the line of sight passes through the globe before the body.
      const along = -camPos.dot(toBody) / distance;
      const closest = camRadius * camRadius - along * along;
      const occluded = along > 0 && along < distance && closest < (R_EQ * 0.997) ** 2;
      b.dot.visible = small && !occluded;
      projected.copy(b.position).project(camera);
      const onScreen = projected.z < 1 && Math.abs(projected.x) <= 1.05 && Math.abs(projected.y) <= 1.05;
      const named = b.info.kind === 'upper' || b.info.kind === 'booster' || b.recoverable || b.info.id === selected;
      const x = ((projected.x + 1) / 2) * width;
      const y = ((1 - projected.y) / 2) * height;
      const clear = placed.every(([px, py]) => Math.abs(px - x) > 140 || Math.abs(py - y) > 18);
      if (small && !occluded && onScreen && named && clear) {
        placed.push([x, y]);
        b.label.style.display = '';
        b.label.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
        b.label.dataset.selected = String(b.info.id === selected);
      } else {
        b.label.style.display = 'none';
      }
    }
  }

  private labelRank(b: BodyView, selected: number): number {
    if (b.info.id === selected) return 0;
    return b.info.kind === 'upper' ? 1 : b.info.kind === 'booster' ? 2 : 3;
  }

  dispose(): void {
    this.clearRun();
    this.rig.dispose();
    this.earth.dispose();
    this.stars.dispose();
    this.moon.dispose();
    this.environment.dispose();
    this.cloud.dispose();
    this.pipeline.dispose();
    this.air?.dispose();
    this.ring.dispose();
    this.dotMap.dispose();
    this.sunLight.dispose();
    this.moonLight.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}
