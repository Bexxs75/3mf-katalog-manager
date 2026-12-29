/**
 * What the "Parts" preview needs to divide the model along a bounded cut face (variant B of the engine):
 * part A = model above the plane inside the face's prism, part B = everything else. The preview does this
 * per pixel in a shader; these are the matching point tests and the approximation for "only fully
 * enclosed sections" (see `skippedBoxes`).
 */
import { dot, normalize, planeBasis, signedDistance, type CutPlane, type CutRegion, type Vec3 } from './splitPlanes';

/** Whether `[u, v]` lies in the face; `margin` > 0 shrinks the face (a point on the edge is then outside). */
export function insideRegion(region: CutRegion, uv: [number, number], margin = 0): boolean {
  const [du, dv] = [uv[0] - region.centerU, uv[1] - region.centerV];
  if (region.shape === 'circle') return Math.hypot(du, dv) <= region.radius - margin;
  const angle = (region.rotationDeg * Math.PI) / 180;
  const x = Math.cos(angle) * du + Math.sin(angle) * dv;
  const y = -Math.sin(angle) * du + Math.cos(angle) * dv;
  return Math.abs(x) <= region.width / 2 - margin && Math.abs(y) <= region.height / 2 - margin;
}

/** Points this close outside a cut face still count as in it (mm): the model's points are single precision, so a flush wall can lie just past the edge. */
export const FLUSH_MM = 1e-3;

const uvOf = (plane: CutPlane, point: Vec3): [number, number] => {
  const [u, v] = planeBasis(normalize(plane.normal));
  const q: Vec3 = [point[0] - plane.origin[0], point[1] - plane.origin[1], point[2] - plane.origin[2]];
  return [dot(q, u), dot(q, v)];
};

/** Side of a plane a model point belongs to: 1 = part A, -1 = the rest. With a cut face, A is only "above the plane and in the face". */
export function sideOfPoint(plane: CutPlane, point: Vec3): 1 | -1 {
  if (signedDistance(plane, point) < 0) return -1;
  return !plane.region || insideRegion(plane.region, uvOf(plane, point), -FLUSH_MM) ? 1 : -1;
}

/** Bounding box in the plane frame: `[uMin, vMin, uMax, vMax]`. */
export type UvBox = [number, number, number, number];

/**
 * Approximation of "cut only fully enclosed sections" for the preview. The engine skips every section
 * (connected cross-section of the model with the plane) that the face does not cover completely. Here the
 * section outline (`segments` as `sectionSegments` returns them) is chained into closed outlines by its
 * end points; each outline that has a point outside the face edge gives its bounding box in the plane
 * frame, and the preview keeps everything above the plane inside such a box with the rest. Boxes of
 * neighbouring or overhanging parts can differ from the engine's exact parts; at most `limit` boxes are
 * returned (more are merged into the last one).
 *
 * The box of an overhanging section also contains the sections of fully enclosed parts that stand inside it
 * (pins on a wall strip), so those are cut after all: `coveredBoxes` gives their boxes and they win over the
 * skipped ones (see `sectionBoxes`).
 */
export function skippedBoxes(segments: ArrayLike<number>, plane: CutPlane, scale: number, limit = 4): UvBox[] {
  return sectionBoxes(segments, plane, scale, limit).skipped;
}

const boxArea = (b: UvBox) => (b[2] - b[0]) * (b[3] - b[1]);
const contains = (a: UvBox, b: UvBox, slack: number) => a[0] <= b[0] + slack && a[1] <= b[1] + slack && a[2] >= b[2] - slack && a[3] >= b[3] - slack;

/**
 * Both kinds of boxes of the section outlines: `skipped` = sections the face does not cover completely (they stay
 * with the rest), `covered` = sections it covers completely (they are cut). A covered box that lies inside another
 * covered one (the inner ring of a tube) is dropped; if there are still more than `coveredLimit`, the largest stay.
 * The preview lets a covered box win over a skipped one, so a fully enclosed part inside the box of an overhanging
 * section is still cut.
 */
export function sectionBoxes(segments: ArrayLike<number>, plane: CutPlane, scale: number, limit = 4, coveredLimit = 8): { skipped: UvBox[]; covered: UvBox[] } {
  const region = plane.region;
  if (!region) return { skipped: [], covered: [] };
  const count = Math.floor(segments.length / 6);
  const quantum = Math.max(scale, 1) * 1e-5;
  const key = (i: number) => `${Math.round(segments[i] / quantum)},${Math.round(segments[i + 1] / quantum)},${Math.round(segments[i + 2] / quantum)}`;
  // Union-find over segments that share an end point.
  const parent = Array.from({ length: count }, (_, i) => i);
  const find = (i: number): number => { while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i]; } return i; };
  const seen = new Map<string, number>();
  for (let s = 0; s < count; s++) {
    for (const offset of [0, 3]) {
      const k = key(s * 6 + offset);
      const other = seen.get(k);
      if (other === undefined) seen.set(k, s);
      else parent[find(s)] = find(other);
    }
  }
  const margin = Math.max(scale, 1) * 1e-5;
  const loops = new Map<number, { box: UvBox; covered: boolean }>();
  for (let s = 0; s < count; s++) {
    const root = find(s);
    const loop = loops.get(root) ?? { box: [Infinity, Infinity, -Infinity, -Infinity] as UvBox, covered: true };
    for (const offset of [0, 3]) {
      const uv = uvOf(plane, [segments[s * 6 + offset], segments[s * 6 + offset + 1], segments[s * 6 + offset + 2]]);
      loop.box = [Math.min(loop.box[0], uv[0]), Math.min(loop.box[1], uv[1]), Math.max(loop.box[2], uv[0]), Math.max(loop.box[3], uv[1])];
      // A flush section creates no new prism wall and is cut by the engine.
      if (!insideRegion(region, uv, -Math.max(margin, FLUSH_MM))) loop.covered = false;
    }
    loops.set(root, loop);
  }
  const boxes = [...loops.values()].filter(loop => !loop.covered).map(loop => loop.box);
  const skipped = boxes.length <= limit ? boxes
    : [...boxes.slice(0, limit - 1), boxes.slice(limit - 1).reduce<UvBox>((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])], [Infinity, Infinity, -Infinity, -Infinity])];
  const all = [...loops.values()].filter(loop => loop.covered).map(loop => loop.box).sort((a, b) => boxArea(b) - boxArea(a));
  const covered: UvBox[] = [];
  for (const box of all) if (!covered.some(outer => contains(outer, box, margin))) covered.push(box);
  // Only worth keeping where a skipped box could swallow them.
  const needed = skipped.length ? covered.filter(box => skipped.some(over => contains(over, box, 0))) : [];
  return { skipped, covered: needed.slice(0, coveredLimit) };
}
