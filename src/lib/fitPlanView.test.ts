import { expect, it } from 'vitest';
import { fit } from '../components/splitter/testSupport';
import { extentOnBed, fitAutoSize, fitPlanView, rowsOf3mf } from './fitPlanView';

it('keeps every planned part by the cuts on its way through the plan', () => {
  const view = fitPlanView(fit);
  const plane = { origin: [0, 0, 1], normal: [0, 0, 1] };
  expect(view.planes).toEqual([plane]);
  expect(view.parts).toEqual([
    { clips: [{ plane, side: -1 }], anchor: [0, 0, 0.5], label: '1', fits: true },
    { clips: [{ plane, side: 1 }], anchor: [0, 0, 1.5], label: '2', fits: true },
  ]);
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
