import * as THREE from 'three';
import { FLUSH_MM, type UvBox } from '../../lib/regionPreview';
import { normalize, planeBasis, type CutPlane } from '../../lib/splitPlanes';

/** Planes with a cut face the preview can divide the model along at once (shader uniform budget). */
export const MAX_REGION_PLANES = 4;
/** Boxes of skipped sections per plane (see `skippedBoxes`). */
export const MAX_SKIPPED_BOXES = 4;
/** Boxes of fully enclosed sections per plane that win over a skipped box around them (see `sectionBoxes`). */
export const MAX_COVERED_BOXES = 8;

/** One plane with a cut face, as one cell of the preview sees it: `side` 1 = part A, -1 = the rest. */
export interface RegionClip { plane: CutPlane; side: 1 | -1; skipped: UvBox[]; covered?: UvBox[] }

/**
 * Makes `material` keep only what side `side` of each cut face keeps: part A = above the plane and inside
 * the face (prism), the rest = everything else. Decided per pixel from the vertex's model position (the
 * geometry's own coordinates, so the pulled-apart offset does not matter); this is exact up to pixel
 * precision, unlike the half-space clipping planes used for planes without a face.
 */
export function applyRegionClip(material: THREE.Material, clips: RegionClip[]) {
  if (!clips.length) return;
  const n = clips.length;
  const vec3 = (f: (c: RegionClip) => THREE.Vector3) => clips.map(f);
  const basis = clips.map(c => planeBasis(normalize(c.plane.normal)));
  const uniforms = {
    uRegO: { value: vec3(c => new THREE.Vector3(...c.plane.origin)) },
    uRegN: { value: vec3(c => new THREE.Vector3(...normalize(c.plane.normal))) },
    uRegU: { value: basis.map(([u]) => new THREE.Vector3(...u)) },
    uRegV: { value: basis.map(([, v]) => new THREE.Vector3(...v)) },
    // shape (1 rectangle, 2 circle), side, half width or radius, half height; a touch larger so flush walls are not lost
    uRegA: { value: clips.map(c => {
      const r = c.plane.region!;
      return r.shape === 'rect' ? new THREE.Vector4(1, c.side, r.width / 2 + FLUSH_MM, r.height / 2 + FLUSH_MM) : new THREE.Vector4(2, c.side, r.radius + FLUSH_MM, 0);
    }) },
    // centre u, centre v, cos and sin of the rotation
    uRegB: { value: clips.map(c => {
      const r = c.plane.region!;
      const a = r.shape === 'rect' ? (r.rotationDeg * Math.PI) / 180 : 0;
      return new THREE.Vector4(r.centerU, r.centerV, Math.cos(a), Math.sin(a));
    }) },
    uRegX: { value: clips.flatMap(c => Array.from({ length: MAX_SKIPPED_BOXES }, (_, k) => {
      const b = c.skipped[k];
      // An unused slot is an empty box (min > max).
      return b ? new THREE.Vector4(...b) : new THREE.Vector4(1, 1, 0, 0);
    })) },
    uRegC: { value: clips.flatMap(c => Array.from({ length: MAX_COVERED_BOXES }, (_, k) => {
      const b = c.covered?.[k];
      return b ? new THREE.Vector4(...b) : new THREE.Vector4(1, 1, 0, 0);
    })) },
  };
  material.onBeforeCompile = shader => {
    Object.assign(shader.uniforms, uniforms);
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vRegPos;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvRegPos = position;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>
varying vec3 vRegPos;
uniform vec3 uRegO[${n}]; uniform vec3 uRegN[${n}]; uniform vec3 uRegU[${n}]; uniform vec3 uRegV[${n}];
uniform vec4 uRegA[${n}]; uniform vec4 uRegB[${n}]; uniform vec4 uRegX[${n * MAX_SKIPPED_BOXES}]; uniform vec4 uRegC[${n * MAX_COVERED_BOXES}];`)
      .replace('#include <clipping_planes_fragment>', `#include <clipping_planes_fragment>
for (int i = 0; i < ${n}; i++) {
  vec3 q = vRegPos - uRegO[i];
  vec2 raw = vec2(dot(q, uRegU[i]), dot(q, uRegV[i]));
  vec2 d = raw - uRegB[i].xy;
  bool inside;
  if (uRegA[i].x < 1.5) {
    vec2 l = vec2(uRegB[i].z * d.x + uRegB[i].w * d.y, -uRegB[i].w * d.x + uRegB[i].z * d.y);
    inside = abs(l.x) <= uRegA[i].z && abs(l.y) <= uRegA[i].w;
  } else {
    inside = length(d) <= uRegA[i].z;
  }
  bool skippedHit = false;
  for (int j = 0; j < ${MAX_SKIPPED_BOXES}; j++) {
    vec4 b = uRegX[i * ${MAX_SKIPPED_BOXES} + j];
    if (raw.x >= b.x && raw.y >= b.y && raw.x <= b.z && raw.y <= b.w) skippedHit = true;
  }
  // A fully enclosed section inside a skipped box is cut after all.
  for (int j = 0; j < ${MAX_COVERED_BOXES}; j++) {
    vec4 b = uRegC[i * ${MAX_COVERED_BOXES} + j];
    if (raw.x >= b.x && raw.y >= b.y && raw.x <= b.z && raw.y <= b.w) skippedHit = false;
  }
  if (skippedHit) inside = false;
  bool partA = dot(q, uRegN[i]) >= 0.0 && inside;
  if (uRegA[i].y > 0.0 ? !partA : partA) discard;
}`);
  };
  material.customProgramCacheKey = () => `region${n}`;
  material.needsUpdate = true;
}
