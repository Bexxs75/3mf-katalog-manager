import { describe, expect, it } from 'vitest';
import type { DescribeModelResult, DescribeObject } from './api/splitter';
import { partCount, planeCount, planeSpecs, summarize } from './whereToSplit';

const object = (objectId: number, min: [number, number, number], max: [number, number, number], fit?: DescribeObject['fit'], filament = 1): DescribeObject => ({
  objectId, triangles: 12, bboxMin: min, bboxMax: max, sizeMm: [max[0] - min[0], max[1] - min[1], max[2] - min[2]], bodies: 1, watertight: true,
  filaments: [{ filament, triangles: 12, areaMm2: 10, name: `F${filament}` }], fit,
});
const plane = (axis: 0 | 1 | 2, at: number) => ({ origin: [0, 0, 0].map((_, k) => (k === axis ? at : 5)) as [number, number, number], normal: [0, 0, 0].map((_, k) => (k === axis ? 1 : 0)) as [number, number, number] });
const result: DescribeModelResult = {
  objectCount: 2, complete: true, objectsSkipped: 0, triangles: 24, sizeMm: [600, 50, 120], bodies: 2, watertight: true, filaments: [],
  fit: { fitsAsIs: false, usableMm: [252, 252, 256], notFitting: [1] },
  suggestions: [{ objectId: 1, axis: 'x', extentMm: 600, limitMm: 252, planes: [plane(0, 200), plane(0, 400)], complete: true }],
  objects: [
    object(1, [0, 0, 0], [600, 50, 20], { fits: false, overshootMm: 309, bestUp: 'y' }),
    object(2, [0, 0, 20], [40, 50, 120], { fits: true, overshootMm: 0, bestUp: 'z' }, 2),
  ],
};

describe('summarize', () => {
  it('puts the whole model together and names the worst figure\'s best position', () => {
    const s = summarize(result, undefined);
    expect(s.figures).toBe(2);
    expect(s.sizeMm).toEqual([600, 50, 120]);
    expect(s.bodies).toBe(2);
    expect(s.filaments.map(f => f.filament)).toEqual([1, 2]);
    expect(s.fit).toEqual({ fitsAsIs: false, usableMm: [252, 252, 256], missingMm: 309, bestUp: 'y' });
    expect(s.axes).toEqual([{ axis: 'x', positions: [200, 400], extentMm: 600, limitMm: 252, complete: true }]);
  });

  it('narrows everything to the chosen figures without a new run', () => {
    const only2 = summarize(result, [2]);
    expect(only2.sizeMm).toEqual([40, 50, 100]);
    expect(only2.fit?.fitsAsIs).toBe(true);
    expect(only2.fit?.bestUp).toBeUndefined();
    expect(only2.axes).toEqual([]);
    expect(summarize(result, [1]).axes).toHaveLength(1);
  });

  it('merges the planes of several figures on one axis and has no fit without a printer', () => {
    const two: DescribeModelResult = { ...result, fit: undefined, suggestions: [
      ...result.suggestions, { objectId: 2, axis: 'x', extentMm: 300, limitMm: 252, planes: [plane(0, 200.04), plane(0, 150)], complete: false }] };
    const s = summarize(two, undefined);
    expect(s.fit).toBeNull();
    expect(s.axes[0].positions).toEqual([150, 200, 400]);
    expect(s.axes[0].complete).toBe(false);
  });

  it('keeps an older engine\'s answer without best position readable and flags a cut-short run', () => {
    const old = summarize({ ...result, complete: false, objects: [object(1, [0, 0, 0], [600, 50, 20], { fits: false, overshootMm: 309 })] }, undefined);
    expect(old.fit?.bestUp).toBeUndefined();
    expect(old.incomplete).toBe(true);
  });
});

describe('planes', () => {
  it('turn the ticked axes into plane settings and count parts and planes', () => {
    const axes = [{ axis: 'x' as const, positions: [200, 400], extentMm: 600, limitMm: 252, complete: true }, { axis: 'z' as const, positions: [60], extentMm: 120, limitMm: 100, complete: true }];
    expect(planeSpecs(axes)).toEqual([
      { id: 'where-x-200', axis: 'x', position: 200, tilt: 0, tiltDirection: 0 },
      { id: 'where-x-400', axis: 'x', position: 400, tilt: 0, tiltDirection: 0 },
      { id: 'where-z-60', axis: 'z', position: 60, tilt: 0, tiltDirection: 0 },
    ]);
    expect(planeCount(axes)).toBe(3);
    expect(partCount(axes)).toBe(6);
    expect(partCount([])).toBe(1);
  });
});
