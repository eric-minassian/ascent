// The 3D view of a run: Earth, every body's model, trail and marker, the ground objects and the
// camera, drawn in the Earth-fixed frame at the store's playback time.
import * as THREE from 'three';
import { eciToEcef, R_EQ } from '../sim/geo.ts';
import { Track, type Vec3 } from '../sim/track.ts';
import type { BodyInfo, BodyKind, SimRun } from '../sim/types.ts';
import { activeBody, type CameraMode } from '../state/store.ts';
import { CameraRig } from './camera.ts';
import { disposeGeometries, disposeMaterial } from './dispose.ts';
import { createEarth, type EarthObjects } from './earth.ts';
import { createDroneShip, createLandingZone, createPad, placeOnSurface } from './sites.ts';
import { OrbitRing, Trail } from './trails.ts';
import { buildModel, setLegs, shapeAt, updatePlume, type VehicleModel } from './vehicles.ts';

const KIND_COLORS: Record<BodyKind, number> = {
  upper: 0x6cb6ff,
  booster: 0xf0b45a,
  sideBooster: 0xe8a05a,
  fairing: 0xb4b8bf,
  payload: 0x7ad99a,
};

/** Bodies that stay where they ended rather than vanishing. */
const RESTS = new Set(['Landed', 'Splashdown']);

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

export interface WorldState {
  run: SimRun | null;
  tracks: Track[];
  time: number;
  selected: number;
  camera: CameraMode;
}

export class World {
  private readonly renderer: THREE.WebGLRenderer;
  private readonly scene = new THREE.Scene();
  private readonly earth: EarthObjects;
  private readonly rig: CameraRig;
  private readonly overlay: HTMLDivElement;
  private readonly dotMap = dotTexture();
  private readonly ring = new OrbitRing(0x9cc8ff);
  private readonly ambient = new THREE.AmbientLight(0xffffff, 0.12);
  private readonly fog = new THREE.FogExp2(0x000000, 0);
  /** Skylight in the lower atmosphere, re-aimed every frame at the local zenith. */
  private readonly skylight = new THREE.HemisphereLight(0x9cc4ff, 0x52504a, 0);
  private bodies: BodyView[] = [];
  private ground: THREE.Group[] = [];
  private run: SimRun | null = null;
  private followed = -1;
  private readonly scratch = { r: [0, 0, 0] as Vec3, v: [0, 0, 0] as Vec3, a: [0, 0, 0] as Vec3 };
  private readonly sky = new THREE.Color();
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
    canvasHost.appendChild(this.renderer.domElement);
    this.renderer.domElement.style.touchAction = 'none';
    this.renderer.domElement.style.display = 'block';
    this.earth = createEarth(this.renderer);
    this.scene.add(this.earth.group, this.earth.stars, this.ambient, this.skylight, this.ring.line);
    // Haze between the camera and distant ground, only while low in the atmosphere.
    this.scene.fog = this.fog;
    this.rig = new CameraRig(this.renderer.domElement);
  }

  resize(width: number, height: number): void {
    this.renderer.setSize(width, height, false);
    this.renderer.domElement.style.width = `${width}px`;
    this.renderer.domElement.style.height = `${height}px`;
    this.rig.resize(width, height);
  }

  setRun(run: SimRun | null, tracks: Track[]): void {
    this.clearRun();
    this.run = run;
    if (!run) return;
    const recoverable = run.mission.recovery != null;
    this.bodies = run.bodies.map((info, i) => {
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
      const showTrail = info.kind !== 'payload' && info.kind !== 'fairing';
      const trail = track.length > 1 ? new Trail(track, run.info.theta0, run.info.omega, color) : null;
      if (trail) trail.group.visible = showTrail;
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
        recoverable: recoverable && info.kind === 'booster',
        position: new THREE.Vector3(),
        axis: new THREE.Vector3(0, 1, 0),
        centre: new THREE.Vector3(),
        visible: false,
      };
    });

    // The pad, plus the drone ship or landing zone where the booster came down.
    const stack = run.bodies[0]?.shapes[0]?.parts ?? [];
    const stackLength = stack.filter((p) => p.kind !== 'sideBoosters').reduce((sum, p) => sum + p.length, 0);
    const coreRadius = (stack.find((p) => p.kind === 'stage')?.diameter ?? 3.7) / 2;
    const pad = createPad(coreRadius, stackLength);
    placeOnSurface(pad, run.mission.site.lat, run.mission.site.lon, run.mission.site.alt);
    this.ground.push(pad);
    this.earth.addPatch(run.mission.site.lat, run.mission.site.lon, 250_000);
    const landing = run.summary.landing;
    const target = run.mission.recovery?.target;
    if (landing && target) {
      const lat = target.kind === 'landingZone' ? target.lat : landing.lat;
      const lon = target.kind === 'landingZone' ? target.lon : landing.lon;
      const site = target.kind === 'droneShip' ? createDroneShip() : createLandingZone();
      placeOnSurface(site, lat, lon, 0);
      this.ground.push(site);
      this.earth.addPatch(lat, lon, 60_000);
    }
    for (const g of this.ground) this.scene.add(g);
    this.placeObserver(run);
    this.followed = -1;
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
      if (b.model) disposeGeometries(b.model.group);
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
    this.earth.clearPatches();
  }

  render(dt: number, state: WorldState): void {
    const run = this.run;
    const width = this.renderer.domElement.clientWidth;
    const height = this.renderer.domElement.clientHeight;
    if (!run) {
      this.rig.update(dt, { position: new THREE.Vector3(R_EQ * 3, 0, 0), size: 1e6 });
      this.renderer.render(this.scene, this.rig.camera);
      return;
    }
    const { time } = state;
    const { theta0, omega } = run.info;
    const theta = theta0 + omega * time;
    const sun = new THREE.Vector3(...eciToEcef([...run.info.sun], theta));
    this.earth.setSun(sun);
    this.earth.stars.rotation.z = -theta;

    for (const b of this.bodies) this.updateBody(b, time, theta0, omega, b.info.id === state.selected);

    // Camera on the active body (before a booster separates, that's the stack it rides on).
    const active = activeBody(run, state.selected, time);
    const followed = this.bodies[active];
    if (followed) {
      if (this.followed >= 0 && this.followed !== active) {
        const before = this.bodies[this.followed];
        if (before) this.rig.retarget(before.centre, followed.centre);
      }
      this.followed = active;
      const target = { position: followed.centre, size: followed.model?.length ?? 50 };
      this.rig.setMode(state.camera, target);
      this.rig.update(dt, target);
      this.updateRing(followed, time, theta);
    }
    this.updateSky(sun);
    this.updateMarkers(width, height, state.selected);
    this.renderer.render(this.scene, this.rig.camera);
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
        disposeGeometries(b.model.group);
      }
      const parts = info.shapes[shape]?.parts ?? [];
      b.model = buildModel(parts, info.kind === 'booster' || info.kind === 'sideBooster', b.recoverable);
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
    updatePlume(model, burning ? track.value('thrust', tc) : 0, track.value('alt', tc), model.radius);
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

  /** Daylight sky low in the atmosphere, fading to black with height and after sunset. */
  private updateSky(sun: THREE.Vector3): void {
    const p = this.rig.camera.position;
    const radius = p.length();
    const alt = radius - R_EQ * (1 - (1 / 298.257) * (p.z / radius) ** 2);
    const elevation = p.dot(sun) / radius;
    const day = THREE.MathUtils.smoothstep(elevation, -0.12, 0.08);
    const air = Math.exp(-Math.max(0, alt) / 9_000);
    const amount = day * air;
    const dusk = THREE.MathUtils.smoothstep(elevation, -0.05, 0.25);
    this.sky
      .setRGB(0.32 + 0.22 * (1 - dusk), 0.52 - 0.12 * (1 - dusk), 0.82 - 0.3 * (1 - dusk), THREE.SRGBColorSpace)
      .multiplyScalar(amount);
    this.renderer.setClearColor(this.sky);
    this.earth.starMaterial.opacity = 1 - Math.min(1, amount * 3);
    this.ambient.intensity = 0.1;
    this.skylight.position.copy(p).normalize();
    this.skylight.intensity = 1.6 * amount;
    this.fog.color.copy(this.sky);
    this.fog.density = air / 120_000;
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
      const named = b.info.kind === 'upper' || b.info.kind === 'booster' || b.info.id === selected;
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
    this.ring.dispose();
    this.dotMap.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}
