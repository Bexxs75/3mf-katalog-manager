/**
 * Geometry of the cut planes in the "Split model" window. Everything here is in
 * model coordinates (mm, Z up), the same space the catalog's geometry reader and
 * the engine use, so a plane the user sees is exactly the plane that is cut.
 */

export type Vec3 = [number, number, number];
export type Axis = 'x' | 'y' | 'z';

/** What the user edits: an axis, a position along it, and an optional tilt. */
export interface PlaneSpec {
  id: string;
  axis: Axis;
  /** Position along the axis, absolute model coordinate in mm. */
  position: number;
  /** Angle between the plane normal and the axis, degrees (0 = square to the axis). */
  tilt: number;
  /** Direction the normal tilts to, degrees around the axis. */
  tiltDirection: number;
  /** Limits the cut to a face on the plane. Absent = the whole model is cut (also for every older state). */
  region?: RegionSpec;
}

export type RegionShape = 'rect' | 'circle';

/** What the user edits of a bounded cut face; all lengths in mm, in the plane frame of {@link planeBasis}. */
export interface RegionSpec {
  shape: RegionShape;
  width: number;
  height: number;
  radius: number;
  centerU: number;
  centerV: number;
  /** Counter-clockwise seen against the normal, degrees (rectangle only). */
  rotationDeg: number;
  /** Cut only cross sections the face covers completely; the others stay uncut. */
  onlyEnclosed: boolean;
}

/** A cut face as the engine receives it (engine feature `cut_region`); `onlyEnclosed` is left out when false. */
export type CutRegion =
  | { shape: 'rect'; width: number; height: number; centerU: number; centerV: number; rotationDeg: number; onlyEnclosed?: true }
  | { shape: 'circle'; radius: number; centerU: number; centerV: number; onlyEnclosed?: true };

/** What the engine receives: a point on the plane and its normal (pointing to side A). */
export interface CutPlane { origin: Vec3; normal: Vec3; region?: CutRegion }

/** The engine's limit for sizes and offsets of a cut face, mm. */
export const MAX_REGION_MM = 100_000;
/** Smallest size the form accepts for a cut face, mm. */
export const MIN_REGION_MM = 0.1;
/** Engine feature that must be listed before a `region` is ever sent. */
export const FEATURE_CUT_REGION = 'cut_region';

export interface Box { min: Vec3; max: Vec3 }

/** Most planes one cut may carry (the engine's limit). */
export const MAX_PLANES = 16;
/** Largest tilt the form offers; beyond that the axis choice no longer means anything. */
export const MAX_TILT = 80;

const AXIS_INDEX: Record<Axis, number> = { x: 0, y: 1, z: 2 };

export const axisIndex = (axis: Axis) => AXIS_INDEX[axis];

export const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export function normalize(v: Vec3): Vec3 {
  const length = Math.hypot(v[0], v[1], v[2]);
  return length > 0 ? [v[0] / length, v[1] / length, v[2] / length] : [0, 0, 0];
}

/** Bounding box of flat position arrays (x, y, z, x, y, z, ...). Empty input gives `null`. */
export function boundsOf(positions: ArrayLike<number>[]): Box | null {
  const min: Vec3 = [Infinity, Infinity, Infinity];
  const max: Vec3 = [-Infinity, -Infinity, -Infinity];
  for (const array of positions) {
    for (let i = 0; i + 2 < array.length; i += 3) {
      for (let k = 0; k < 3; k++) {
        const v = array[i + k];
        if (v < min[k]) min[k] = v;
        if (v > max[k]) max[k] = v;
      }
    }
  }
  return min[0] <= max[0] ? { min, max } : null;
}

export const centerOf = (box: Box): Vec3 => [0, 1, 2].map(k => (box.min[k] + box.max[k]) / 2) as Vec3;
export const sizeOf = (box: Box): Vec3 => [0, 1, 2].map(k => box.max[k] - box.min[k]) as Vec3;

/** Two unit vectors perpendicular to the axis, so tilt direction 0° and 90° are well defined. */
function perpendiculars(axis: Axis): [Vec3, Vec3] {
  switch (axis) {
    case 'x': return [[0, 1, 0], [0, 0, 1]];
    case 'y': return [[0, 0, 1], [1, 0, 0]];
    default: return [[1, 0, 0], [0, 1, 0]];
  }
}

export function normalOf(spec: Pick<PlaneSpec, 'axis' | 'tilt' | 'tiltDirection'>): Vec3 {
  const base: Vec3 = [0, 0, 0];
  base[axisIndex(spec.axis)] = 1;
  const tilt = (clamp(spec.tilt, -MAX_TILT, MAX_TILT) * Math.PI) / 180;
  const direction = (spec.tiltDirection * Math.PI) / 180;
  const [u, w] = perpendiculars(spec.axis);
  const side: Vec3 = [0, 1, 2].map(k => Math.cos(direction) * u[k] + Math.sin(direction) * w[k]) as Vec3;
  return normalize([0, 1, 2].map(k => Math.cos(tilt) * base[k] + Math.sin(tilt) * side[k]) as Vec3);
}

/**
 * The plane the engine cuts with. Its origin lies on the line through the box
 * centre parallel to the axis, at `position`, so tilting turns the plane about
 * the middle of the model instead of moving it away.
 */
export function cutPlaneOf(spec: PlaneSpec, box: Box, withRegion = true): CutPlane {
  const origin = centerOf(box);
  origin[axisIndex(spec.axis)] = spec.position;
  const plane: CutPlane = { origin, normal: normalOf(spec) };
  // `withRegion` is false for an engine without `cut_region`: it would ignore the field and cut everything.
  if (spec.region && withRegion) plane.region = regionOf(spec.region);
  return plane;
}

const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

/**
 * In-plane axes `[u, v]` of a unit normal, the frame a cut face is measured in. Mirrors `Plane::basis`
 * of the engine (crates/splitter-kernel/src/plane.rs): `u = normalize(n x a)` with `a = +X`
 * (`+Y` when `|n.x| >= 0.9`), `v = n x u`. For a normal of +Z that is u = +Y, v = -X.
 */
export function planeBasis(normal: Vec3): [Vec3, Vec3] {
  const a: Vec3 = Math.abs(normal[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
  const u = normalize(cross(normal, a));
  return [u, cross(normal, u)];
}

/** The cut face as the engine takes it. */
export function regionOf(region: RegionSpec): CutRegion {
  const enclosed = region.onlyEnclosed ? { onlyEnclosed: true as const } : {};
  return region.shape === 'rect'
    ? { shape: 'rect', width: region.width, height: region.height, centerU: region.centerU, centerV: region.centerV, rotationDeg: region.rotationDeg, ...enclosed }
    : { shape: 'circle', radius: region.radius, centerU: region.centerU, centerV: region.centerV, ...enclosed };
}

const CIRCLE_SEGMENTS = 64;

/** Corners of the cut face in model coordinates, counter-clockwise around the normal; null without a face. */
export function regionOutline(plane: CutPlane): Vec3[] | null {
  const region = plane.region;
  if (!region) return null;
  const [u, v] = planeBasis(normalize(plane.normal));
  let points: [number, number][];
  if (region.shape === 'rect') {
    const [hw, hh] = [region.width / 2, region.height / 2];
    const [s, c] = [Math.sin((region.rotationDeg * Math.PI) / 180), Math.cos((region.rotationDeg * Math.PI) / 180)];
    points = ([[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]] as [number, number][])
      .map(([x, y]) => [region.centerU + c * x - s * y, region.centerV + s * x + c * y]);
  } else {
    points = Array.from({ length: CIRCLE_SEGMENTS }, (_, i) => {
      const angle = (2 * Math.PI * i) / CIRCLE_SEGMENTS;
      return [region.centerU + region.radius * Math.cos(angle), region.centerV + region.radius * Math.sin(angle)];
    });
  }
  return points.map(([x, y]) => [0, 1, 2].map(k => plane.origin[k] + u[k] * x + v[k] * y) as Vec3);
}

/** Size to start a new cut face with: half the model's extent in the plane, so it is visibly smaller than the model. */
export function defaultRegion(spec: PlaneSpec, box: Box, shape: RegionShape = 'rect'): RegionSpec {
  const [u, v] = planeBasis(normalOf(spec));
  const extent = (axis: Vec3) => {
    const values = corners(box).map(c => dot(c, axis));
    return Math.max(...values) - Math.min(...values);
  };
  const half = (value: number) => clamp(roundMm(value / 2), 1, MAX_REGION_MM);
  const [width, height] = [half(extent(u)), half(extent(v))];
  return { shape, width, height, radius: clamp(roundMm(Math.min(width, height) / 2), MIN_REGION_MM, MAX_REGION_MM), centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: false };
}

export const signedDistance = (plane: CutPlane, point: Vec3) =>
  dot(plane.normal, [point[0] - plane.origin[0], point[1] - plane.origin[1], point[2] - plane.origin[2]]);

export function corners(box: Box): Vec3[] {
  const out: Vec3[] = [];
  for (const x of [box.min[0], box.max[0]]) for (const y of [box.min[1], box.max[1]]) for (const z of [box.min[2], box.max[2]]) out.push([x, y, z]);
  return out;
}

/** Whether the plane passes through the box at all (otherwise it cuts nothing). */
export function crossesBox(plane: CutPlane, box: Box): boolean {
  let below = false;
  let above = false;
  for (const corner of corners(box)) {
    const d = signedDistance(plane, corner);
    if (d < 0) below = true;
    if (d > 0) above = true;
  }
  return below && above;
}

export function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

/** Rounds to 0.1 mm, the step the form offers. */
export const roundMm = (value: number) => Math.round(value * 10) / 10;
/** Typed values keep 0.01 mm; the displays and the slider still round to 0.1. */
export const roundFine = (value: number) => Math.round(value * 100) / 100;

let nextId = 0;
export function newPlaneId() {
  nextId += 1;
  return `plane-${nextId}`;
}

/** A new plane through the middle of the model, square to `axis`. */
export function defaultPlane(box: Box, axis: Axis = 'z'): PlaneSpec {
  return { id: newPlaneId(), axis, position: roundMm(centerOf(box)[axisIndex(axis)]), tilt: 0, tiltDirection: 0 };
}

/** Range of the position slider along the axis. */
export function positionRange(box: Box, axis: Axis): [number, number] {
  const k = axisIndex(axis);
  // Rounded inwards to tenths: a value outside the model would be rejected by the position field.
  const low = Math.ceil(box.min[k] * 10 - 1e-6) / 10 + 0, high = Math.floor(box.max[k] * 10 + 1e-6) / 10;
  return low <= high ? [low, high] : [box.min[k], box.max[k]];
}

/** A plane of one box moved into another at the same relative place (the middle stays the middle). */
export function moveIntoBox(spec: PlaneSpec, from: Box, to: Box): PlaneSpec {
  const [fromMin, fromMax] = positionRange(from, spec.axis);
  const [toMin, toMax] = positionRange(to, spec.axis);
  const share = fromMax > fromMin ? (spec.position - fromMin) / (fromMax - fromMin) : 0.5;
  return { ...spec, position: roundMm(toMin + clamp(share, 0, 1) * (toMax - toMin)) };
}

/** Switching the axis keeps the relative position (25 % of the height stays 25 % of the width). */
export function changeAxis(spec: PlaneSpec, axis: Axis, box: Box): PlaneSpec {
  const [fromMin, fromMax] = positionRange(box, spec.axis);
  const [toMin, toMax] = positionRange(box, axis);
  const share = fromMax > fromMin ? (spec.position - fromMin) / (fromMax - fromMin) : 0.5;
  return { ...spec, axis, position: roundMm(toMin + clamp(share, 0, 1) * (toMax - toMin)) };
}

/**
 * Every combination of plane sides that holds material, as the preview shows
 * the parts. `1` = in front of the plane (side A), `-1` = behind it (side B).
 * Sides of planes that do not cross the box are fixed, so they add no parts.
 */
export function sideCombinations(planes: CutPlane[], box: Box): number[][] {
  let combos: number[][] = [[]];
  for (const plane of planes) {
    const options = crossesBox(plane, box) ? [1, -1] : [signedDistance(plane, centerOf(box)) >= 0 ? 1 : -1];
    combos = combos.flatMap(c => options.map(o => [...c, o]));
  }
  return combos;
}

/** Bounded faces share a cut-off side. Use its first positive side for labels and selection. */
export function resultPlaneIndex(sides: number[], bounded: boolean): number {
  return bounded ? Math.max(0, sides.indexOf(1)) : 0;
}

/** Bounded faces share one A/B label. Otherwise each plane contributes a letter. */
export function partLabel(sides: number[], bounded = false): string {
  if (bounded || sides.length === 1) return sides[resultPlaneIndex(sides, bounded)] > 0 ? 'A' : 'B';
  return sides.map(s => (s > 0 ? 'A' : 'B')).join('');
}

/**
 * Cross-section of a triangle mesh with a plane: line segments (pairs of
 * points, flat array) where the surface meets the plane. The preview draws them
 * as the outline of the cap.
 */
export function sectionSegments(position: ArrayLike<number>, index: ArrayLike<number>, plane: CutPlane): number[] {
  const out: number[] = [];
  const point = (i: number): Vec3 => [position[i * 3], position[i * 3 + 1], position[i * 3 + 2]];
  for (let t = 0; t + 2 < index.length; t += 3) {
    const p = [point(index[t]), point(index[t + 1]), point(index[t + 2])];
    const d = p.map(q => signedDistance(plane, q));
    const hits: Vec3[] = [];
    for (let k = 0; k < 3; k++) {
      const a = k;
      const b = (k + 1) % 3;
      if ((d[a] < 0 && d[b] >= 0) || (d[a] >= 0 && d[b] < 0)) {
        const f = d[a] / (d[a] - d[b]);
        hits.push([0, 1, 2].map(c => p[a][c] + f * (p[b][c] - p[a][c])) as Vec3);
      }
    }
    if (hits.length === 2) out.push(...hits[0], ...hits[1]);
  }
  return out;
}

/** Total length of the segments `sectionSegments` returned. */
export function segmentsLength(segments: number[]): number {
  let total = 0;
  for (let i = 0; i + 5 < segments.length; i += 6) {
    total += Math.hypot(segments[i + 3] - segments[i], segments[i + 4] - segments[i + 1], segments[i + 5] - segments[i + 2]);
  }
  return total;
}
