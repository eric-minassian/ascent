// Starship's skin: bare 304L stainless steel, and the black hexagonal tiles of its heat shield.
//
// The steel is a metal, so all its colour is the specular reflectance of the sky, ground and Sun
// around it (the scene's prefiltered environment). It's rolled into rings from coil, so its grain
// runs round the hull: the microfacets tilt across the grain, the highlights stretch along the
// axis. Each ring is its own sheet, welded to the next, and none is perfectly round: the seams and
// the slight waviness between them show in what the steel reflects. Nothing here is painted on;
// these are the surface's own slopes and roughness, worked out per fragment from where it lies on
// the hull.
import * as THREE from 'three';

/**
 * 304L's reflectance at normal incidence, linear sRGB: iron's and chromium's optical constants
 * (n ≈ 2.9 and 3.1, k ≈ 3.4 and 3.3 at 550 nm) give 0.55-0.56 by Fresnel's equations, a little
 * less toward the blue.
 */
const STEEL_F0: [number, number, number] = [0.57, 0.56, 0.54];
/** Cold-rolled 2B finish: a dull mill finish, not a mirror. */
const STEEL_ROUGHNESS = 0.3;
/** How much rougher the steel is across its grain than along it (KHR_materials_anisotropy's strength). */
const STEEL_ANISOTROPY = 0.45;
/** Height of each ring, m: the width of the coil it's rolled from. */
export const RING_HEIGHT = 1.83;

/**
 * Heat-shield tile size across flats, m: some 18,000 hexagons over the ~800 m² of the ship's
 * windward side and flaps.
 */
const TILE = 0.22;
/** The gap between tiles, m. */
const TILE_GAP = 0.006;
/**
 * The tiles' reflectance: black glazed silica, a solar absorptance of about 0.9 (as the Shuttle's
 * black HRSI tiles) and as rough as the glaze is.
 */
const TILE_ALBEDO = 0.09;
const TILE_ROUGHNESS = 0.72;
/** How far round from the belly the tiles reach, rad: a little past the flaps' hinge line. */
export const TILE_REACH = (96 * Math.PI) / 180;

const NOISE_GLSL = /* glsl */ `
float steelHash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float steelNoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(steelHash(i), steelHash(i + vec2(1.0, 0.0)), u.x),
             mix(steelHash(i + vec2(0.0, 1.0)), steelHash(i + vec2(1.0, 1.0)), u.x), u.y) * 2.0 - 1.0;
}
// Tilts the shading normal by the slopes of a height field h (m) over the surface, from its
// screen-space derivatives (Mikkelsen's bump mapping, as three's bumpMap does).
vec3 steelBump(vec3 n, vec3 position, float h, float facing) {
  vec3 sx = dFdx(position);
  vec3 sy = dFdy(position);
  vec3 r1 = cross(sy, n);
  vec3 r2 = cross(n, sx);
  float det = dot(sx, r1) * facing;
  vec3 grad = sign(det) * (dFdx(h) * r1 + dFdy(h) * r2);
  return normalize(abs(det) * n - grad);
}
`;

/**
 * Frost on a cryogenic tank's wall: water from the air frozen onto steel at 90 K, rough and white
 * (fresh frost's albedo is 0.6-0.9) where it's thick, thinning to bare steel at its edges.
 */
const FROST_ALBEDO = 0.72;
const FROST_ROUGHNESS = 0.9;

/** A stage's steel, and the frost on it: two bands up the hull (bottom, top), m in its frame. */
export interface Stainless {
  material: THREE.MeshPhysicalMaterial;
  frost: THREE.Vector4;
}

/**
 * Bare stainless steel for a stage's hull, built in the stage's own frame (y up its axis from its
 * base): the rings, welds and waviness follow where each fragment is on it, and so does the frost
 * over the wall of each tank up to its propellant's level.
 */
export function stainless(): Stainless {
  const frost = new THREE.Vector4(0, 0, 0, 0);
  const material = new THREE.MeshPhysicalMaterial({
    color: new THREE.Color().setRGB(...STEEL_F0, THREE.LinearSRGBColorSpace),
    metalness: 1,
    roughness: STEEL_ROUGHNESS,
    anisotropy: STEEL_ANISOTROPY,
    // Three's anisotropy direction is the one roughened: across the grain, so along the axis
    // (the lathed hull's v, a quarter turn from its tangent).
    anisotropyRotation: Math.PI / 2,
  });
  material.onBeforeCompile = (shader) => {
    shader.uniforms.frost = { value: frost };
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vHull;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvHull = position;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>\nvarying vec3 vHull;\nuniform vec4 frost;\n${NOISE_GLSL}`)
      .replace(
        '#include <metalnessmap_fragment>',
        `#include <metalnessmap_fragment>
float hullRho = length(vHull.xz);
float hullArc = atan(vHull.x, vHull.z) * hullRho;
float ring = floor(vHull.y / ${RING_HEIGHT.toFixed(3)});
float ringSeed = steelHash(vec2(ring, 7.0));
// Each ring is its own sheet: its own sheen, a slightly different tint.
roughnessFactor *= 0.92 + 0.16 * ringSeed + 0.08 * steelNoise(vec2(hullArc, vHull.y) * 0.35);
diffuseColor.rgb *= 0.97 + 0.04 * steelHash(vec2(ring, 3.0));
// The circumferential weld at each ring's foot and the one vertical seam, at its own angle.
float joint = abs(fract(vHull.y / ${RING_HEIGHT.toFixed(3)} + 0.5) - 0.5) * ${RING_HEIGHT.toFixed(3)};
float seamAngle = (steelHash(vec2(ring, 11.0)) * 2.0 - 1.0) * PI;
float seam = abs(mod(atan(vHull.x, vHull.z) - seamAngle + PI, 2.0 * PI) - PI) * hullRho;
float weldWidth = 0.012;
float weld = max(
  (1.0 - smoothstep(weldWidth, weldWidth + fwidth(joint), joint)) * clamp(weldWidth / max(fwidth(joint), 1e-5), 0.0, 1.0),
  (1.0 - smoothstep(weldWidth, weldWidth + fwidth(seam), seam)) * clamp(weldWidth / max(fwidth(seam), 1e-5), 0.0, 1.0)
);
// The weld's heat tint: straw to bronze oxide, rougher than the sheet.
roughnessFactor = mix(roughnessFactor, 0.55, weld);
diffuseColor.rgb *= mix(vec3(1.0), vec3(0.78, 0.66, 0.5), weld);
roughnessFactor = clamp(roughnessFactor, 0.08, 1.0);
// Frost over each tank's wetted wall: patchy, streaked where it has cracked and shed, its edge
// ragged where the wall above the propellant has warmed.
float frostEdge = 0.25 + 0.2 * steelNoise(vec2(hullArc * 1.7, 3.1));
float iced = max(
  smoothstep(frost.x, frost.x + 0.3, vHull.y) * (1.0 - smoothstep(frost.y - frostEdge, frost.y + frostEdge, vHull.y)),
  smoothstep(frost.z, frost.z + 0.3, vHull.y) * (1.0 - smoothstep(frost.w - frostEdge, frost.w + frostEdge, vHull.y))
);
// Over the wetted wall it's a continuous coat, thinner in runs down the hull where condensate
// streams, and in the odd patch that has cracked off.
float runs = steelNoise(vec2(hullArc * 3.0, vHull.y * 0.06)) + 0.5 * steelNoise(vec2(hullArc * 9.0, vHull.y * 0.1));
float shed = steelNoise(vec2(hullArc * 0.5, vHull.y * 0.25));
iced *= smoothstep(-1.15, -0.75, shed + 0.25 * runs);
float thickness = clamp(0.8 + 0.25 * runs, 0.4, 1.0);
diffuseColor.rgb = mix(diffuseColor.rgb, vec3(${FROST_ALBEDO.toFixed(2)} * thickness), iced);
metalnessFactor = mix(metalnessFactor, 0.0, iced);
roughnessFactor = mix(roughnessFactor, ${FROST_ROUGHNESS.toFixed(2)}, iced);`,
      )
      .replace(
        '#include <normal_fragment_maps>',
        `#include <normal_fragment_maps>
{
  // No ring is perfectly round: a few millimetres of waviness over a metre or so, and each weld
  // pulls the sheets in a little as it shrinks.
  float wave = 0.003 * steelNoise(vec2(hullArc, vHull.y) * 0.9) + 0.0015 * steelNoise(vec2(hullArc, vHull.y) * 2.3);
  float pull = -0.002 * exp(-pow(joint / 0.06, 2.0));
  normal = steelBump(normal, -vViewPosition, wave + pull, faceDirection);
}`,
      );
  };
  material.customProgramCacheKey = () => 'stainless';
  return { material, frost };
}

const HEX_GLSL = /* glsl */ `
// The hexagon of a grid of unit flats that p falls in: p from its centre, and the centre.
vec4 hexCell(vec2 p) {
  const vec2 s = vec2(1.0, 1.7320508);
  vec4 c = floor(vec4(p, p - vec2(0.5, 1.0)) / s.xyxy) + 0.5;
  vec4 h = vec4(p - c.xy * s, p - (c.zw + 0.5) * s);
  return dot(h.xy, h.xy) < dot(h.zw, h.zw) ? vec4(h.xy, c.xy * s) : vec4(h.zw, (c.zw + 0.5) * s);
}
// Distance in from the hexagon's edge, in flats.
float hexInset(vec2 h) {
  h = abs(h);
  return 0.5 - max(dot(h, vec2(0.5, 0.8660254)), h.x);
}
`;

/**
 * The heat shield's tiles. On the hull (built in the stage's frame, belly toward +z) they cover the
 * windward side, whole tiles only, so their edge is the hexagons' own; above `tipFrom` (m up the
 * stage) they wrap all round the nose's tip. On a plate (a flap's windward face, in its own plane)
 * they cover it all.
 */
export function heatShield(plate: boolean, tipFrom = Number.POSITIVE_INFINITY): THREE.MeshStandardMaterial {
  const material = new THREE.MeshStandardMaterial({
    color: new THREE.Color().setRGB(TILE_ALBEDO, TILE_ALBEDO, TILE_ALBEDO, THREE.LinearSRGBColorSpace),
    roughness: TILE_ROUGHNESS,
    metalness: 0,
  });
  const uniforms = { tipFrom: { value: Number.isFinite(tipFrom) ? tipFrom : 1e9 } };
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, uniforms);
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vHull;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvHull = position;');
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        `#include <common>\nvarying vec3 vHull;\nuniform float tipFrom;\n${NOISE_GLSL}\n${HEX_GLSL}`,
      )
      .replace(
        '#include <metalnessmap_fragment>',
        `#include <metalnessmap_fragment>
{
  vec2 surface;
  ${
    plate
      ? 'surface = vHull.xy;'
      : `float rho = length(vHull.xz);
  bool tip = vHull.y > tipFrom;
  // Round the hull, arc length and height; over the tip, its plan.
  surface = tip ? vHull.xz : vec2(atan(vHull.x, vHull.z) * rho, vHull.y);`
  }
  vec4 cell = hexCell(surface / ${TILE.toFixed(3)});
  ${plate ? '' : `if (!tip && abs(cell.z * ${TILE.toFixed(3)} / max(rho, 1e-3)) > ${TILE_REACH.toFixed(4)}) discard;`}
  float inset = hexInset(cell.xy) * ${TILE.toFixed(3)};
  float aa = fwidth(inset);
  float gapHalf = ${(TILE_GAP / 2).toFixed(4)};
  // The gaps between tiles, as much of each pixel as they cover.
  float gap = (1.0 - smoothstep(gapHalf, gapHalf + aa, inset)) * clamp(2.0 * gapHalf / max(aa, 1e-5), 0.0, 1.0);
  float seed = steelHash(cell.zw + 0.37);
  // No two tiles fire to quite the same glaze; now and then one is a paler replacement.
  float shade = 0.8 + 0.4 * seed + step(0.993, steelHash(cell.zw + 5.1)) * 1.8;
  diffuseColor.rgb *= mix(shade, 0.35, gap);
  roughnessFactor = mix(roughnessFactor * (0.9 + 0.2 * steelHash(cell.zw + 2.3)), 0.95, gap);
}`,
      );
  };
  material.customProgramCacheKey = () => (plate ? 'tiles-plate' : 'tiles-hull');
  return material;
}
