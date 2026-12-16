/**
 * Pure maths behind the handles of a bounded cut face in the 3D preview: where the handles sit on the
 * plane, and what a pointer position on the plane turns into. Everything is in the plane frame of
 * `planeBasis` (u, v in mm, measured from the plane's origin), the same frame the form and the engine use.
 * Dragging a rectangle edge or corner resizes it symmetrically about its centre, as the width/height
 * fields do (the centre stays put).
 */
import {
  MAX_REGION_MM, MIN_REGION_MM, clamp, dot, normalize, planeBasis, roundMm,
  type CutPlane, type CutRegion, type RegionSpec, type Vec3,
} from './splitPlanes';

export type HandleId = 'center' | 'e' | 'w' | 'n' | 's' | 'ne' | 'nw' | 'se' | 'sw' | 'rotate' | 'radius';
export interface HandleSpot { id: HandleId; uv: [number, number] }
/** What a drag changes of the cut face; merge it into the plane's `RegionSpec`. */
export type RegionPatch = Partial<Pick<RegionSpec, 'width' | 'height' | 'radius' | 'centerU' | 'centerV' | 'rotationDeg'>>;

const rad = (deg: number) => (deg * Math.PI) / 180;

/** Handles of a cut face; `rotateReach` is how far (mm) the rotation handle sits beyond the top edge. */
export function handleSpots(region: CutRegion, rotateReach: number): HandleSpot[] {
  const centre: HandleSpot = { id: 'center', uv: [region.centerU, region.centerV] };
  if (region.shape === 'circle') return [centre, { id: 'radius', uv: [region.centerU + region.radius, region.centerV] }];
  const [hw, hh] = [region.width / 2, region.height / 2];
  const [s, c] = [Math.sin(rad(region.rotationDeg)), Math.cos(rad(region.rotationDeg))];
  const at = (id: HandleId, x: number, y: number): HandleSpot => ({ id, uv: [region.centerU + c * x - s * y, region.centerV + s * x + c * y] });
  return [
    centre,
    at('e', hw, 0), at('w', -hw, 0), at('n', 0, hh), at('s', 0, -hh),
    at('ne', hw, hh), at('nw', -hw, hh), at('se', hw, -hh), at('sw', -hw, -hh),
    at('rotate', 0, hh + rotateReach),
  ];
}

const size = (value: number) => clamp(roundMm(value), MIN_REGION_MM, MAX_REGION_MM);
const offset = (value: number) => clamp(roundMm(value), -MAX_REGION_MM, MAX_REGION_MM);

/**
 * The cut face after the pointer, at `uv` on the plane, drags handle `id`. All results are rounded to
 * 0.1 mm and clamped to the same limits as the form fields. For `center`, `grab` is the vector from the
 * pointer to the centre at the start of the drag (so the face does not jump to the pointer).
 */
export function dragRegion(region: CutRegion, id: HandleId, uv: [number, number], grab: [number, number] = [0, 0]): RegionPatch {
  if (id === 'center') return { centerU: offset(uv[0] + grab[0]), centerV: offset(uv[1] + grab[1]) };
  const [du, dv] = [uv[0] - region.centerU, uv[1] - region.centerV];
  if (region.shape === 'circle') return id === 'radius' ? { radius: size(Math.hypot(du, dv)) } : {};
  const angle = rad(region.rotationDeg);
  // The pointer in the face's own (rotated) frame.
  const local: [number, number] = [Math.cos(angle) * du + Math.sin(angle) * dv, -Math.sin(angle) * du + Math.cos(angle) * dv];
  const patch: RegionPatch = {};
  if (id === 'e' || id === 'w' || id === 'ne' || id === 'nw' || id === 'se' || id === 'sw') patch.width = size(2 * Math.abs(local[0]));
  if (id === 'n' || id === 's' || id === 'ne' || id === 'nw' || id === 'se' || id === 'sw') patch.height = size(2 * Math.abs(local[1]));
  if (id === 'rotate' && (du !== 0 || dv !== 0)) {
    // The handle sits on the local +y axis, so the pointer's angle minus 90 degrees is the rotation.
    const degrees = (Math.atan2(dv, du) * 180) / Math.PI - 90;
    patch.rotationDeg = roundMm(((degrees % 360) + 360) % 360) % 360;
  }
  return patch;
}

/** Where a ray meets the plane, as `[u, v]` in the plane frame; `null` when it runs parallel to it or the plane lies behind the ray. */
export function rayToPlaneUv(plane: CutPlane, rayOrigin: Vec3, rayDirection: Vec3): [number, number] | null {
  const normal = normalize(plane.normal);
  const denominator = dot(normal, rayDirection);
  if (Math.abs(denominator) < 1e-9) return null;
  const t = dot(normal, [plane.origin[0] - rayOrigin[0], plane.origin[1] - rayOrigin[1], plane.origin[2] - rayOrigin[2]]) / denominator;
  if (t < 0) return null;
  const hit: Vec3 = [rayOrigin[0] + t * rayDirection[0] - plane.origin[0], rayOrigin[1] + t * rayDirection[1] - plane.origin[1], rayOrigin[2] + t * rayDirection[2] - plane.origin[2]];
  const [u, v] = planeBasis(normal);
  return [dot(hit, u), dot(hit, v)];
}

/** A point `[u, v]` of the plane frame in model coordinates. */
export function uvToModel(plane: CutPlane, uv: [number, number]): Vec3 {
  const [u, v] = planeBasis(normalize(plane.normal));
  return [0, 1, 2].map(k => plane.origin[k] + u[k] * uv[0] + v[k] * uv[1]) as Vec3;
}

/** Which handle is kept when two sit too close on the screen: centre first, then the corners, the edges, and last the rotation handle. */
const HANDLE_PRIORITY: Record<HandleId, number> = { center: 0, radius: 1, ne: 1, nw: 1, se: 1, sw: 1, e: 2, w: 2, n: 2, s: 2, rotate: 3 };

/**
 * The handles to show for their screen positions (px): in order of importance, a handle is left out when it is
 * closer than `gap` to one that is already shown. A big face shows all of them, a face a few dozen px wide only
 * the centre and the corners, a tiny one the centre alone.
 */
export function visibleHandles(spots: { id: HandleId; x: number; y: number }[], gap: number): Set<HandleId> {
  const shown: { id: HandleId; x: number; y: number }[] = [];
  for (const spot of [...spots].sort((a, b) => HANDLE_PRIORITY[a.id] - HANDLE_PRIORITY[b.id])) {
    if (shown.every(other => Math.hypot(other.x - spot.x, other.y - spot.y) >= gap)) shown.push(spot);
  }
  const ids = new Set(shown.map(spot => spot.id));
  // The rotation handle floats beside the face: only worth it while the face itself shows its edge handles.
  if (!(['e', 'w', 'n', 's'] as HandleId[]).every(edge => ids.has(edge))) ids.delete('rotate');
  return ids;
}
