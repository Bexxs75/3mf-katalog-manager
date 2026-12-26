import { expect, it } from 'vitest';
import { fit } from '../components/splitter/testSupport';
import { bedMatrix, besidePlates, extentOnBed, fitAutoSize, fitPlanView, PLATE_SPACING_MM, rowsOf3mf } from './fitPlanView';

it('keeps every planned part by the cuts on its way through the plan', () => {
  const view = fitPlanView(fit);
  const plane = { origin: [0, 0, 1], normal: [0, 0, 1] };
  expect(view.planes).toEqual([plane]);
  expect(view.parts).toEqual([
    { objectId: 42, clips: [{ plane, side: -1 }], anchor: [0, 0, 0.5], label: '1', fits: true, tilted: false, plate: 0, toBed: null },
    { objectId: 42, clips: [{ plane, side: 1 }], anchor: [0, 0, 1.5], label: '2', fits: true, tilted: false, plate: 0, toBed: null },
  ]);
  // An older engine sent no translation: no bed view.
  expect(view.bedBox).toBeNull();
});

it('follows nested cuts only on their own branch', () => {
  const base = fit.plans[0].plan;
  const plan = { ...base, partCount: 3,
    cuts: [...base.cuts, { index: 1, node: 2, plane: { point: [3, 0, 0] as [number, number, number], normal: [1, 0, 0] as [number, number, number] } }],
    nodes: [base.nodes[0], base.nodes[1], { ...base.nodes[2], cut: 1, part: null },
      { id: 3, parent: 2, side: 'A' as const, cut: null, part: 1, centroid: [1, 0, 1.5] as [number, number, number] },
      { id: 4, parent: 2, side: 'B' as const, cut: null, part: 2, centroid: [4, 0, 1.5] as [number, number, number] }],
    parts: [base.parts[0], { ...base.parts[1], node: 3 }, { ...base.parts[1], index: 2, node: 4, fits: false }] };
  const view = fitPlanView({ ...fit, plans: [{ objectId: 1, plan }] });
  expect(view.parts.map(p => p.clips.map(c => [c.plane.normal[0], c.side]))).toEqual([[[0, -1]], [[0, 1], [1, -1]], [[0, 1], [1, 1]]]);
  expect(view.parts[2]).toEqual(expect.objectContaining({ label: '3', fits: false }));
});

it('measures a part on the bed along a model direction', () => {
  // Turned a quarter about Z: model X runs along bed Y.
  const quarter = [0, 1, 0, -1, 0, 0, 0, 0, 1, 0, 0, 0];
  expect(extentOnBed([10, 40, 5], rowsOf3mf(quarter), [1, 0, 0])).toBeCloseTo(40);
  expect(extentOnBed([10, 40, 5], rowsOf3mf(quarter), [0, 0, 1])).toBeCloseTo(5);
});

it('sizes the connectors from the plan like the connector step does', () => {
  expect(fitAutoSize(fit)).toEqual(expect.objectContaining({ sizeMm: 3, lengthMm: 1.5 }));
});

it('lays the parts out on their plates for the bed view, plates side by side', () => {
  const base = fit.plans[0].plan;
  const turned = [[0, -1, 0], [1, 0, 0], [0, 0, 1]];
  const parts = [
    { ...base.parts[0], placement: { rotation: turned, translation: [10, 2, 0] as [number, number, number], position: [2, 2] as [number, number], footprint: [10, 10] as [number, number], height: 1, plate: 0 } },
    { ...base.parts[1], placement: { rotation: turned, translation: [10, 2, -1] as [number, number, number], position: [2, 2] as [number, number], footprint: [10, 10] as [number, number], height: 1, plate: 1, tilted: true } },
  ];
  const view = fitPlanView({ ...fit, plans: [{ objectId: 1, plan: { ...base, parts } }] });
  expect(view.plates).toBe(2);
  expect(view.plateStride).toBe(12 + PLATE_SPACING_MM);
  expect(view.parts.map(p => [p.plate, p.tilted])).toEqual([[0, false], [1, true]]);
  // The second plate lies one stride to the right; the box covers both.
  expect(view.parts[1].toBed?.slice(12, 15)).toEqual([10 + view.plateStride, 2, -1]);
  expect(view.bedBox).toEqual({ min: [2, 2, 0], max: [12 + view.plateStride, 12, 1] });
  // Column-major: the first column is where model X goes (bed Y here).
  expect(bedMatrix(parts[0].placement, 0)?.slice(0, 4)).toEqual([0, 1, 0, 0]);
});

it('sets the parts of later plates beside the first plate, so none overlaps in the preview', () => {
  const square = (x: number) => ({ position: new Float32Array([x, 0, 0, x + 10, 0, 0, x, 10, 0]), normal: null, index: new Uint32Array([0, 1, 2]) });
  // Both parts lie at the same spot of the bed, one on each plate.
  const parts = [[square(0)], [square(0)]];
  expect(besidePlates(parts, [0, 0])).toBe(parts);
  const moved = besidePlates(parts, [0, 1]);
  expect(moved[0]).toBe(parts[0]);
  expect(Array.from(moved[1][0].position.filter((_, i) => i % 3 === 0))).toEqual([10 + PLATE_SPACING_MM, 20 + PLATE_SPACING_MM, 10 + PLATE_SPACING_MM]);
  // The input stays untouched.
  expect(parts[1][0].position[0]).toBe(0);
});
