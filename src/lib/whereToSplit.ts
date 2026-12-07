import type { DescribeAxis, DescribeFilament, DescribeModelResult } from './api/splitter';
import { MAX_PLANES, roundMm, type PlaneSpec } from './splitPlanes';

/** What "Where to split?" shows for the figures in scope, put together from the engine's per-object answer. */
export interface WhereSummary {
  figures: number;
  sizeMm: [number, number, number];
  bodies: number;
  triangles: number;
  watertight: boolean;
  filaments: DescribeFilament[];
  /** Null without a printer. */
  fit: { fitsAsIs: boolean; usableMm: [number, number, number]; missingMm: number; bestUp?: DescribeAxis } | null;
  /** One suggestion per axis, all figures of the scope together; the planes are model coordinates. */
  axes: AxisSuggestion[];
  /** The engine stopped before it had measured every figure. */
  incomplete: boolean;
}

export interface AxisSuggestion { axis: DescribeAxis; positions: number[]; extentMm: number; limitMm: number; complete: boolean }

const AXES: DescribeAxis[] = ['x', 'y', 'z'];
const axisIndex = (axis: DescribeAxis) => AXES.indexOf(axis);

/**
 * The answer limited to the chosen figures (`scope` undefined: all). Sizes, bodies, filaments and
 * fit come from the figures' own entries, so picking other figures needs no new engine run.
 */
export function summarize(result: DescribeModelResult, scope: readonly number[] | undefined): WhereSummary {
  const objects = result.objects.filter(o => !scope || scope.includes(o.objectId));
  const lo: [number, number, number] = [Infinity, Infinity, Infinity];
  const hi: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  const filaments = new Map<number, DescribeFilament>();
  for (const o of objects) {
    for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], o.bboxMin[k]); hi[k] = Math.max(hi[k], o.bboxMax[k]); }
    for (const f of o.filaments) {
      const seen = filaments.get(f.filament);
      filaments.set(f.filament, seen ? { ...seen, triangles: seen.triangles + f.triangles, areaMm2: seen.areaMm2 + f.areaMm2 } : { ...f });
    }
  }
  const sizeMm = objects.length ? [0, 1, 2].map(k => hi[k] - lo[k]) as [number, number, number] : [0, 0, 0] as [number, number, number];
  const worst = objects.reduce<typeof objects[number] | null>((a, o) => (o.fit && (!a?.fit || o.fit.overshootMm > a.fit.overshootMm) ? o : a), null);
  const notFitting = objects.some(o => o.fit && !o.fit.fits);
  const fit = result.fit
    ? { fitsAsIs: !notFitting, usableMm: result.fit.usableMm, missingMm: worst?.fit?.overshootMm ?? 0, bestUp: notFitting ? worst?.fit?.bestUp : undefined }
    : null;
  const axes: AxisSuggestion[] = [];
  for (const axis of AXES) {
    const mine = result.suggestions.filter(s => s.axis === axis && (!scope || scope.includes(s.objectId)));
    if (!mine.length) continue;
    const k = axisIndex(axis);
    const positions = [...new Set(mine.flatMap(s => s.planes.map(p => roundMm(p.origin[k]))))].sort((a, b) => a - b);
    axes.push({
      axis, positions, extentMm: Math.max(...mine.map(s => s.extentMm)), limitMm: Math.min(...mine.map(s => s.limitMm)),
      complete: mine.every(s => s.complete),
    });
  }
  return {
    figures: objects.length, sizeMm, bodies: objects.reduce((n, o) => n + o.bodies, 0), triangles: objects.reduce((n, o) => n + o.triangles, 0),
    watertight: objects.every(o => o.watertight), filaments: [...filaments.values()].sort((a, b) => a.filament - b.filament),
    fit, axes, incomplete: !result.complete,
  };
}

/** Planes of the ticked axes as the plane tool's own settings. */
export function planeSpecs(axes: readonly AxisSuggestion[]): PlaneSpec[] {
  return axes.flatMap(a => a.positions.map(position => ({ id: `where-${a.axis}-${position}`, axis: a.axis, position, tilt: 0, tiltDirection: 0 })));
}

/** Parts a single figure falls into when it is cut along every given axis. */
export const partCount = (axes: readonly AxisSuggestion[]) => axes.reduce((n, a) => n * (a.positions.length + 1), 1);

export const planeCount = (axes: readonly AxisSuggestion[]) => axes.reduce((n, a) => n + a.positions.length, 0);

/** The plane tool carries at most this many planes. */
export const MAX_SUGGESTED_PLANES = MAX_PLANES;
