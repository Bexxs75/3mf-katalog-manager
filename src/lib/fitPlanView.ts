import type { FitPlan, FitResult } from './api/splitter';
import { autoSize, type AutoSize } from './connectorPlan';
import type { CutPlane, Vec3 } from './splitPlanes';

/** One planned part as the preview draws it: the half-spaces of the cuts on its way through the plan. */
export interface FitPlanPart {
  /** `side` 1 keeps the part in front of the plane normal, -1 behind it. */
  clips: { plane: CutPlane; side: 1 | -1 }[];
  /** Centre of the part, model coordinates; the label sits there. */
  anchor: Vec3;
  label: string;
  fits: boolean;
}

export interface FitPlanView { planes: CutPlane[]; parts: FitPlanPart[] }

const planeOf = (cut: FitPlan['cuts'][number]): CutPlane => ({ origin: cut.plane.point, normal: cut.plane.normal });

/**
 * The parts of a fit plan before anything is cut. A cut only divides the piece it was made on,
 * so every part is the intersection of the half-spaces along its path from the whole object;
 * side A of a cut lies behind its normal. Parts are numbered over all objects, like the result.
 */
export function fitPlanView(result: FitResult): FitPlanView {
  const planes: CutPlane[] = [];
  const parts: FitPlanPart[] = [];
  for (const { plan } of result.plans) {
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
      parts.push({ clips: clips.reverse(), anchor: plan.nodes[part.node]?.centroid ?? [0, 0, 0], label: String(parts.length + 1), fits: part.fits });
    }
  }
  return { planes, parts };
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
