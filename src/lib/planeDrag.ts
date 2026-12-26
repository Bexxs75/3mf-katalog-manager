/**
 * Pure helpers behind the interactive cut preview: dragging the plane along its
 * axis, keyboard steps, camera views, the parts the preview draws and the print
 * bed outline. Model space is mm with Z up, like everything in `splitPlanes`.
 */
import { clamp, corners, dot, normalize, roundMm, signedDistance, type Box, type CutPlane, type Vec3 } from './splitPlanes';
import { sideOfPoint } from './regionPreview';

const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

/** Arrow keys move the plane by this much, Shift by the coarse step. */
export const FINE_STEP_MM = 1;
export const COARSE_STEP_MM = 10;

/**
 * Parameter `t` of the point on the line `origin + t * direction` that comes
 * closest to the ray `rayOrigin + s * rayDirection`. `null` when both are close
 * to parallel (looking straight down the axis), where the answer jumps around
 * and the caller should fall back to screen movement.
 */
export function closestOnLine(origin: Vec3, direction: Vec3, rayOrigin: Vec3, rayDirection: Vec3): number | null {
  const w: Vec3 = [origin[0] - rayOrigin[0], origin[1] - rayOrigin[1], origin[2] - rayOrigin[2]];
  const a = dot(direction, direction);
  const b = dot(direction, rayDirection);
  const c = dot(rayDirection, rayDirection);
  const d = dot(direction, w);
  const e = dot(rayDirection, w);
  const denominator = a * c - b * b;
  // sin² of the angle between the two; below ~8° a pixel moves the plane by far too much.
  if (a === 0 || c === 0 || denominator / (a * c) < 0.02) return null;
  return (b * e - c * d) / denominator;
}

/** New plane position while dragging: the grab point follows the pointer, clamped to the model. */
export function draggedPosition(start: number, grabT: number, nowT: number, range: [number, number]): number {
  return roundMm(clamp(start + (nowT - grabT), range[0], range[1]));
}

/** Millimetres per screen pixel at `distance` from a perspective camera. */
export function mmPerPixel(distance: number, fovDegrees: number, zoom: number, heightPx: number): number {
  if (!(heightPx > 0)) return 0;
  return (2 * distance * Math.tan((fovDegrees * Math.PI) / 360)) / Math.max(zoom, 1e-6) / heightPx;
}

/** Fallback while looking down the axis: moving the pointer up moves the plane to higher values. */
export function screenDragPosition(start: number, startY: number, nowY: number, mmPerPx: number, range: [number, number]): number {
  return roundMm(clamp(start + (startY - nowY) * mmPerPx, range[0], range[1]));
}

export type KeyMove = { delta: number } | { to: 'min' | 'max' };

/** What a key does to the plane position; `null` for keys that are not ours. */
export function keyMove(key: string, shift: boolean): KeyMove | null {
  const step = shift ? COARSE_STEP_MM : FINE_STEP_MM;
  switch (key) {
    case 'ArrowUp': case 'ArrowRight': return { delta: step };
    case 'ArrowDown': case 'ArrowLeft': return { delta: -step };
    case 'PageUp': return { delta: COARSE_STEP_MM };
    case 'PageDown': return { delta: -COARSE_STEP_MM };
    case 'Home': return { to: 'min' };
    case 'End': return { to: 'max' };
    default: return null;
  }
}

export function applyKeyMove(position: number, move: KeyMove, range: [number, number]): number {
  if ('to' in move) return move.to === 'min' ? range[0] : range[1];
  return roundMm(clamp(position + move.delta, range[0], range[1]));
}

export type PreviewView = 'iso' | 'top' | 'front' | 'side';

/** Direction from the model centre to the camera, model space. */
export function viewDirection(view: PreviewView): Vec3 {
  switch (view) {
    // A hair of Y keeps the orbit camera's up vector defined when looking straight down.
    case 'top': return normalize([0, -0.001, 1]);
    case 'front': return [0, -1, 0];
    case 'side': return [1, 0, 0];
    default: return normalize([0.8, -0.9, 0.6]);
  }
}

/** The preview turns the Z-up model into three.js' Y-up world. */
export const modelToWorld = (v: Vec3): Vec3 => [v[0], v[2], -v[1]];

/** Unit vector of an axis-aligned cut's axis. */
export function axisVector(axis: 'x' | 'y' | 'z'): Vec3 {
  return axis === 'x' ? [1, 0, 0] : axis === 'y' ? [0, 1, 0] : [0, 0, 1];
}

/** `normal · x <= offset`. */
interface HalfSpace { normal: Vec3; offset: number }

/** Corners of the convex region the half-spaces bound (every feasible triple intersection). */
function regionVertices(spaces: HalfSpace[], eps: number): Vec3[] {
  const out: Vec3[] = [];
  for (let i = 0; i < spaces.length; i++) {
    for (let j = i + 1; j < spaces.length; j++) {
      for (let k = j + 1; k < spaces.length; k++) {
        const [a, b, c] = [spaces[i], spaces[j], spaces[k]];
        const bc = cross(b.normal, c.normal);
        const det = dot(a.normal, bc);
        if (Math.abs(det) < 1e-9) continue;
        // Cramer's rule for the point on all three planes.
        const ca = cross(c.normal, a.normal);
        const ab = cross(a.normal, b.normal);
        const p = [0, 1, 2].map(n => (a.offset * bc[n] + b.offset * ca[n] + c.offset * ab[n]) / det) as Vec3;
        if (spaces.every(s => dot(s.normal, p) <= s.offset + eps)) out.push(p);
      }
    }
  }
  return out;
}

export interface PreviewCell {
  /** Side of every plane: 1 = A (normal side), -1 = B. */
  sides: number[];
  /** Middle of the cell's corners, model space. */
  center: Vec3;
}

/**
 * The pieces the planes cut the bounding box into, without the empty
 * combinations: three parallel planes give four pieces, not eight. Returns
 * `null` as soon as there are more than `limit` pieces, so many planes cannot
 * stall the preview. A piece of the box can still hold no material (an L shape);
 * drawing it costs nothing visible.
 */
export function previewCells(planes: CutPlane[], box: Box, limit: number): PreviewCell[] | null {
  const scale = Math.max(...box.max.map((v, k) => Math.abs(v - box.min[k])), 1);
  const eps = scale * 1e-6;
  const boxSpaces: HalfSpace[] = [];
  for (let k = 0; k < 3; k++) {
    const axis: Vec3 = [0, 0, 0];
    axis[k] = 1;
    boxSpaces.push({ normal: axis, offset: box.max[k] }, { normal: axis.map(v => -v) as Vec3, offset: -box.min[k] });
  }
  let cells: { sides: number[]; spaces: HalfSpace[]; vertices: Vec3[] }[] = [{ sides: [], spaces: boxSpaces, vertices: corners(box) }];
  for (const plane of planes) {
    const next: typeof cells = [];
    for (const cell of cells) {
      const distances = cell.vertices.map(v => signedDistance(plane, v));
      const sides = [1, -1].filter(side => distances.some(d => d * side > eps));
      if (sides.length < 2) {
        next.push({ ...cell, sides: [...cell.sides, sides[0] ?? 1] });
        continue;
      }
      for (const side of sides) {
        // Keep side * (normal · (x - origin)) >= 0.
        const normal = plane.normal.map(v => -side * v) as Vec3;
        const spaces = [...cell.spaces, { normal, offset: dot(normal, plane.origin) }];
        next.push({ sides: [...cell.sides, side], spaces, vertices: regionVertices(spaces, eps) });
      }
    }
    if (next.length > limit) return null;
    cells = next;
  }
  return cells.map(cell => ({
    sides: cell.sides,
    center: [0, 1, 2].map(k => cell.vertices.reduce((sum, v) => sum + v[k], 0) / Math.max(cell.vertices.length, 1)) as Vec3,
  }));
}

/**
 * Where to put each cell's A/B label: the average of the model's vertices in
 * that cell (sampled, at most `maxSamples` per call), or the cell's middle when
 * no vertex lies in it.
 */
export function cellAnchors(cells: PreviewCell[], planes: CutPlane[], positions: ArrayLike<number>[], maxSamples = 30000): Vec3[] {
  const total = positions.reduce((n, p) => n + Math.floor(p.length / 3), 0);
  const stride = Math.max(1, Math.ceil(total / maxSamples));
  const key = (sides: number[]) => sides.map(s => (s > 0 ? 'a' : 'b')).join('');
  const slot = new Map(cells.map((cell, n) => [key(cell.sides), n]));
  const sums = cells.map(() => [0, 0, 0, 0]);
  for (const array of positions) {
    for (let i = 0; i + 2 < array.length; i += 3 * stride) {
      const p: Vec3 = [array[i], array[i + 1], array[i + 2]];
      // A plane with a cut face puts only the points above it and inside the face on side A.
      const n = slot.get(key(planes.map(plane => sideOfPoint(plane, p))));
      if (n === undefined) continue;
      sums[n][0] += p[0]; sums[n][1] += p[1]; sums[n][2] += p[2]; sums[n][3] += 1;
    }
  }
  return cells.map((cell, n) => (sums[n][3] ? [sums[n][0] / sums[n][3], sums[n][1] / sums[n][3], sums[n][2] / sums[n][3]] : cell.center));
}

export interface DefaultBed { name: string; width: number; depth: number; round: boolean }

const positive = (v: number | null | undefined): v is number => typeof v === 'number' && Number.isFinite(v) && v > 0;

export function hasBuildVolume(p: { bedXMm: number | null; bedYMm: number | null; bedZMm: number | null }): boolean {
  return positive(p.bedXMm) && positive(p.bedYMm) && positive(p.bedZMm);
}

/** Use the first sized bed only when no printer was selected. */
export function defaultBed(printers: { id?: string; name: string; bedXMm: number | null; bedYMm: number | null; bedShape?: 'rect' | 'circle' }[], printerId?: string | null): DefaultBed | null {
  const sized = (p: typeof printers[number]) => positive(p.bedXMm) && positive(p.bedYMm);
  const printer = printerId == null ? printers.find(sized) : printers.find(p => p.id === printerId && sized(p));
  if (!printer) return null;
  return { name: printer.name, width: printer.bedXMm!, depth: printer.bedYMm!, round: printer.bedShape === 'circle' };
}

/**
 * The view frames the model, so a bed much larger than the model would run far past the edges
 * of the picture: its outline is drawn only while it stays within this many model sizes.
 */
export const BED_OUTLINE_MAX_RATIO = 1.5;

/** Whether the bed outline fits the picture framed on `box` (see {@link BED_OUTLINE_MAX_RATIO}). */
export function bedOutlineFits(bed: DefaultBed, box: Box): boolean {
  const model = Math.max(box.max[0] - box.min[0], box.max[1] - box.min[1], box.max[2] - box.min[2], 1);
  return Math.max(bed.width, bed.round ? bed.width : bed.depth) <= BED_OUTLINE_MAX_RATIO * model;
}

/**
 * Closed outline of the bed under the model (z = bottom of the model), centred
 * on the model: where the model lands on the bed is up to the slicer, so the
 * outline is a size reference, not a placement.
 */
export function bedOutline(bed: DefaultBed, box: Box, segments = 64): Vec3[] {
  const cx = (box.min[0] + box.max[0]) / 2;
  const cy = (box.min[1] + box.max[1]) / 2;
  const z = box.min[2];
  if (bed.round) {
    const r = bed.width / 2;
    return Array.from({ length: segments }, (_, n) => {
      const a = (n / segments) * Math.PI * 2;
      return [cx + r * Math.cos(a), cy + r * Math.sin(a), z] as Vec3;
    });
  }
  const w = bed.width / 2;
  const d = bed.depth / 2;
  return [[cx - w, cy - d, z], [cx + w, cy - d, z], [cx + w, cy + d, z], [cx - w, cy + d, z]];
}
