import type { FitPlan, FitResult } from './api/splitter';
import type { ParsedMesh } from './parseModelGeometry';
import { autoSize, type AutoSize } from './connectorPlan';
import type { Box, CutPlane, Vec3 } from './splitPlanes';

/** One planned part as the preview draws it: the half-spaces of the cuts on its way through the plan. */
export interface FitPlanPart {
  objectId: number;
  /** `side` 1 keeps the part in front of the plane normal, -1 behind it. */
  clips: { plane: CutPlane; side: 1 | -1 }[];
  /** Centre of the part, model coordinates; the label sits there. */
  anchor: Vec3;
  label: string;
  fits: boolean;
  /** It does not lie flat on a large face: it fits the printer only tilted or on edge. */
  tilted: boolean;
  /** Build plate, 0-based. */
  plate: number;
  /**
   * Model -> bed view, as a column-major 4×4 matrix (`THREE.Matrix4.fromArray`): the part's
   * placement on the bed, its plate set beside the others along X. `null`: it does not fit.
   */
  toBed: number[] | null;
}

export interface FitPlanView {
  planes: CutPlane[];
  parts: FitPlanPart[];
  /** Box of all plates side by side in the bed view; `null` when no part lies on the bed. */
  bedBox: Box | null;
  /** Build plates in the bed view, each `plateStride` mm right of the last. */
  plates: number;
  plateStride: number;
}

/** Room between two plates in the bed view, mm. */
export const PLATE_SPACING_MM = 20;

type Placement = NonNullable<FitPlan['parts'][number]['placement']>;

/** Model -> bed matrix of a placement (bed = R · p + t), shifted by `dx` along X, column-major. */
export function bedMatrix(p: Placement, dx: number): number[] | null {
  const r = p.rotation;
  const t = p.translation;
  if (!t || r.length !== 3 || r.some(row => row.length !== 3)) return null;
  return [r[0][0], r[1][0], r[2][0], 0, r[0][1], r[1][1], r[2][1], 0, r[0][2], r[1][2], r[2][2], 0, t[0] + dx, t[1], t[2], 1];
}

const planeOf = (cut: FitPlan['cuts'][number]): CutPlane => ({ origin: cut.plane.point, normal: cut.plane.normal });

/**
 * The parts of a fit plan before anything is cut. A cut only divides the piece it was made on,
 * so every part is the intersection of the half-spaces along its path from the whole object;
 * side A of a cut lies behind its normal. Parts are numbered over all objects, like the result.
 */
export function fitPlanView(result: FitResult): FitPlanView {
  const planes: CutPlane[] = [];
  const parts: FitPlanPart[] = [];
  // Every plate uses the same bed coordinates: in the view each one lies beside the last.
  const placements = result.plans.flatMap(({ plan }) => plan.parts.map(part => part.placement).filter((p): p is Placement => !!p));
  // A round bed is centred on the origin, a rectangular one starts there.
  const left = Math.min(0, ...placements.map(p => p.position?.[0] ?? 0));
  const right = Math.max(0, ...placements.map(p => (p.position?.[0] ?? 0) + p.footprint[0]));
  const plateStride = right - left + PLATE_SPACING_MM;
  for (const { objectId, plan } of result.plans) {
    planes.push(...plan.cuts.map(planeOf));
    for (const part of plan.parts) {
      const clips: FitPlanPart['clips'] = [];
      let node = plan.nodes[part.node];
      while (node && node.parent !== null) {
        const parent = plan.nodes[node.parent];
        const cut = parent?.cut ?? null;
        if (cut !== null && plan.cuts[cut]) clips.push({ plane: planeOf(plan.cuts[cut]), side: node.side === 'A' ? -1 : 1 });
        node = parent;
      }
      const plate = part.placement?.plate ?? 0;
      parts.push({
        objectId,
        clips: clips.reverse(), anchor: plan.nodes[part.node]?.centroid ?? [0, 0, 0], label: String(parts.length + 1), fits: part.fits,
        tilted: !!part.placement?.tilted, plate, toBed: part.placement ? bedMatrix(part.placement, plate * plateStride) : null,
      });
    }
  }
  let bedBox: Box | null = null;
  let plates = 0;
  for (const p of placements) {
    if (!p.position || !p.translation) continue;
    const plate = p.plate ?? 0;
    plates = Math.max(plates, plate + 1);
    const x = p.position[0] + plate * plateStride;
    const min: Vec3 = [x, p.position[1], 0];
    const max: Vec3 = [x + p.footprint[0], p.position[1] + p.footprint[1], p.height];
    bedBox = bedBox
      ? { min: bedBox.min.map((v, k) => Math.min(v, min[k])) as Vec3, max: bedBox.max.map((v, k) => Math.max(v, max[k])) as Vec3 }
      : { min, max };
  }
  return { planes, parts, bedBox, plates, plateStride };
}

/**
 * Extent of a box lying on the bed, seen along a model direction: `toBed` turns model directions
 * onto the bed (rows, bed = toBed · p), `bedSize` is the box there. An upper bound for the part's
 * thickness along that direction.
 */
export function extentOnBed(bedSize: Vec3, toBed: number[][], normal: Vec3): number {
  return toBed.reduce((sum, row, k) => sum + Math.abs(bedSize[k] * (row[0] * normal[0] + row[1] * normal[1] + row[2] * normal[2])), 0);
}

/** The rotation rows of a row-vector 3MF transform (12 values), as `extentOnBed` takes them. */
export const rowsOf3mf = (m: number[]): number[][] => [0, 1, 2].map(j => [m[j], m[3 + j], m[6 + j]]);

/** Connector size for a fit plan, from its smallest cut face and its thinnest part at a cut face. */
export function fitAutoSize(result: FitResult): AutoSize {
  let area = Infinity;
  let thickness = Infinity;
  for (const { plan } of result.plans) {
    for (const face of plan.faces) {
      for (const label of face.labels) {
        area = Math.min(area, label.areaMm2 ?? face.areaMm2);
        const placement = plan.parts[label.part]?.placement;
        if (placement) thickness = Math.min(thickness, extentOnBed([placement.footprint[0], placement.footprint[1], placement.height], placement.rotation, face.normal));
      }
    }
  }
  return autoSize(Number.isFinite(area) ? area : 0, thickness);
}

/**
 * Parts lying on several build plates share the bed coordinates; to show them all, every plate
 * after the first moves right by the width of everything plus `PLATE_SPACING_MM`. `plates[i]`
 * is part i's plate. Parts on plate 0 (and all parts when there is one plate) stay as they are.
 */
export function besidePlates(parts: ParsedMesh[][], plates: number[]): ParsedMesh[][] {
  if (!plates.some(p => p > 0)) return parts;
  let left = Infinity;
  let right = -Infinity;
  for (const part of parts) for (const mesh of part) for (let i = 0; i < mesh.position.length; i += 3) {
    left = Math.min(left, mesh.position[i]);
    right = Math.max(right, mesh.position[i]);
  }
  if (!Number.isFinite(left)) return parts;
  const stride = right - left + PLATE_SPACING_MM;
  return parts.map((part, index) => {
    const dx = (plates[index] ?? 0) * stride;
    if (!dx) return part;
    return part.map(mesh => {
      const position = Float32Array.from(mesh.position);
      for (let i = 0; i < position.length; i += 3) position[i] += dx;
      return { ...mesh, position };
    });
  });
}
