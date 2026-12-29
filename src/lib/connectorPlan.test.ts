import { describe, expect, it } from 'vitest';
import type { ConnectorSourcePart } from './api/splitter';
import { autoSize, connectorReasonKey, connectorSettings, extentAlong, facePairs, fitConnectorParts, FIT_CLEARANCE_MM, markersOf, maxTiltDeg, plainCaps, requestParts, type ConnectorChoice } from './connectorPlan';

const cap = (capId: string, partId: string, otherCap: string, areaMm2 = 400, normal: [number, number, number] = [0, 0, 1]) =>
  ({ capId, plane: 0, areaMm2, centroid: [0, 0, 0] as [number, number, number], normal, pair: { partId, capId: otherCap } });
const choice = (over: Partial<ConnectorChoice> = {}): ConnectorChoice => ({
  kind: 'pin', fit: 'normal', shape: 'cylinder', withRim: false, custom: {}, count: { kind: 'area', cm2: 4 }, minWallMm: 1.2, minSpacingMm: 2, axis: 'normal', tiltDeg: null, ...over,
});

describe('fit', () => {
  it('maps loose, normal and tight to 0.3, 0.2 and 0.1 mm on every side', () => {
    expect(FIT_CLEARANCE_MM).toEqual({ loose: 0.3, normal: 0.2, tight: 0.1 });
    for (const fit of ['loose', 'normal', 'tight'] as const) {
      const s = connectorSettings(choice({ fit, withRim: true }), autoSize(900));
      expect(s.spec.clearanceMm).toBe(FIT_CLEARANCE_MM[fit]);
      expect(s.spec.axialClearanceMm).toBe(FIT_CLEARANCE_MM[fit]);
      expect(s.rim).toMatchObject({ clearanceMm: FIT_CLEARANCE_MM[fit], axialClearanceMm: FIT_CLEARANCE_MM[fit] });
    }
  });
  it('keeps an own clearance from "Advanced" over the fit', () => {
    const s = connectorSettings(choice({ fit: 'tight', custom: { clearanceMm: 0.25 } }), autoSize(900));
    expect(s.spec).toMatchObject({ clearanceMm: 0.25, axialClearanceMm: 0.25 });
  });
});

describe('automatic size', () => {
  it('takes about a fifth of the face width, in half millimetres between 3 and 10 mm', () => {
    expect(autoSize(30 * 30).sizeMm).toBe(6);
    expect(autoSize(22 * 22).sizeMm).toBe(4.5);
    expect(autoSize(5 * 5).sizeMm).toBe(3);
    expect(autoSize(200 * 200).sizeMm).toBe(10);
    expect(autoSize(0).sizeMm).toBe(3);
  });
  it('makes the depth a little more than the size, limited by the part thickness', () => {
    expect(autoSize(30 * 30).lengthMm).toBe(7);
    expect(autoSize(30 * 30, 10).lengthMm).toBe(4);
    expect(autoSize(30 * 30, 2).lengthMm).toBe(1.5);
    expect(autoSize(200 * 200).lengthMm).toBe(12);
  });
  it('sizes a rim from the face as well', () => {
    expect(autoSize(50 * 50)).toMatchObject({ rimWidthMm: 3, rimHeightMm: 4, rimEdgeMm: 3 });
    expect(autoSize(10 * 10, 4)).toMatchObject({ rimWidthMm: 1.5, rimHeightMm: 1, rimEdgeMm: 1.5 });
  });
  it('measures a part along the face normal', () => {
    expect(extentAlong([30, 20, 10], [0, 0, -1])).toBe(10);
    expect(extentAlong([30, 20, 10], [1, 0, 0])).toBe(30);
    expect(extentAlong([10, 10, 0], [Math.SQRT1_2, Math.SQRT1_2, 0])).toBeCloseTo(14.142, 3);
  });
});

describe('engine settings', () => {
  it('maps the three kinds', () => {
    const auto = autoSize(900);
    expect(connectorSettings(choice(), auto).spec).toMatchObject({ shape: 'cylinder', peg: 'partial', sizeMm: 6, lengthMm: 7 });
    expect(connectorSettings(choice({ kind: 'dowel', shape: 'cuboid' }), auto).spec).toMatchObject({ shape: 'cuboid', peg: 'body' });
    const rim = connectorSettings(choice({ kind: 'rim' }), auto);
    expect(rim.spec.shape).toBe('none');
    expect(rim.rim).toEqual({ widthMm: 2, heightMm: 2.5, edgeDistanceMm: 2, clearanceMm: 0.2, axialClearanceMm: 0.2 });
    expect(connectorSettings(choice(), auto)).not.toHaveProperty('rim');
  });
  it('sends axis and tiltDeg only for tilted pegs and dowels, never for straight ones or the rim', () => {
    const auto = autoSize(900);
    for (const s of [connectorSettings(choice(), auto), connectorSettings(choice({ axis: 'normal', tiltDeg: 20 }), auto), connectorSettings(choice({ kind: 'rim', axis: 'tilted', tiltDeg: 20 }), auto)]) {
      expect(s).not.toHaveProperty('axis');
      expect(s).not.toHaveProperty('tiltDeg');
    }
    const automatic = connectorSettings(choice({ axis: 'tilted' }), auto);
    expect(automatic).toMatchObject({ axis: 'tilted' });
    expect(automatic).not.toHaveProperty('tiltDeg');
    expect(connectorSettings(choice({ kind: 'dowel', axis: 'tilted', tiltDeg: 30 }), auto)).toMatchObject({ axis: 'tilted', tiltDeg: 30 });
    expect(connectorSettings(choice({ axis: 'tilted', tiltDeg: 80 }), auto)).toMatchObject({ tiltDeg: 45 });
    expect(connectorSettings(choice({ axis: 'tilted', tiltDeg: -5 }), auto)).toMatchObject({ tiltDeg: 0 });
  });
  it('takes the axis and the peg length of a tilted pair into the markers', () => {
    const plan = { pairs: [{ capA: 'a', capB: 'b', points: [[1, 2, 3]] as [number, number, number][], normal: [0, 0, 1] as [number, number, number], axis: [0.6, 0, 0.8] as [number, number, number], tiltDeg: 37 },
      { capA: 'c', capB: 'd', points: [[4, 5, 6]] as [number, number, number][], normal: [0, 0, 1] as [number, number, number] }] };
    expect(markersOf(plan, 4, 5)).toEqual([
      { point: [1, 2, 3], normal: [0, 0, 1], radiusMm: 2, axis: [0.6, 0, 0.8], lengthMm: 5 },
      { point: [4, 5, 6], normal: [0, 0, 1], radiusMm: 2 },
    ]);
    expect(maxTiltDeg(plan)).toBe(37);
    expect(maxTiltDeg({ pairs: [plan.pairs[1]] })).toBe(0);
  });
  it('lets own sizes replace the automatic ones', () => {
    expect(connectorSettings(choice({ custom: { sizeMm: 8 } }), autoSize(900)).spec).toMatchObject({ sizeMm: 8, lengthMm: 7 });
  });
});

describe('face pairs', () => {
  const parts: ConnectorSourcePart[] = [
    { file: 'a.3mf', partId: 'a', caps: [cap('ab', 'b', 'ba', 900)] },
    { file: 'b.3mf', partId: 'b', caps: [cap('ba', 'a', 'ab', 900, [0, 0, -1]), cap('bc', 'c', 'cb')] },
    { file: 'c.3mf', partId: 'c', caps: [cap('cb', 'b', 'bc', 400, [0, 0, -1]), cap('cx', 'x', 'xc')] },
  ];
  it('lists every shared face once, side A from the earlier part', () => {
    expect(facePairs(parts)).toEqual([
      { capA: 'ab', capB: 'ba', partA: 0, partB: 1, areaMm2: 900, normal: [0, 0, 1] },
      { capA: 'bc', capB: 'cb', partA: 1, partB: 2, areaMm2: 400, normal: [0, 0, 1] },
    ]);
  });
  it('sizes connectors by the shared section when the opposite part was divided again', () => {
    const slab = { ...parts[0], caps: [cap('ab', 'b', 'ba', 1800), cap('ac', 'c', 'ca', 1800)] };
    const section = { ...parts[2], caps: [cap('ca', 'a', 'ac', 900, [0, 0, -1])] };
    expect(facePairs([slab, parts[1], section]).map(p => p.areaMm2)).toEqual([900, 900]);
  });
  it('ignores faces whose partner is missing or does not point back', () => {
    const broken = parts.map(p => p.partId === 'c' ? { ...p, caps: [cap('cb', 'b', 'other')] } : p);
    expect(facePairs(broken).map(p => p.capA)).toEqual(['ab']);
    expect(facePairs([{ ...parts[0], partId: null }, parts[1]])).toEqual([]);
  });
});

describe('markers', () => {
  it('draws every planned position as a disc of the connector size', () => {
    const plan = { pairs: [
      { capA: 'ab', capB: 'ba', points: [[1, 2, 10], [5, 6, 10]] as [number, number, number][], normal: [0, 0, 1] as [number, number, number] },
      { capA: 'bc', capB: 'cb', points: [[3, 3, 20]] as [number, number, number][], normal: [0, 1, 0] as [number, number, number] },
    ] };
    expect(markersOf(plan, 6)).toEqual([
      { point: [1, 2, 10], normal: [0, 0, 1], radiusMm: 3 },
      { point: [5, 6, 10], normal: [0, 0, 1], radiusMm: 3 },
      { point: [3, 3, 20], normal: [0, 1, 0], radiusMm: 3 },
    ]);
    expect(markersOf({ pairs: [{ ...plan.pairs[0], points: [] }] }, 6)).toEqual([]);
  });
  it('drops the display label of the fit planner from caps', () => {
    expect(plainCaps([{ ...cap('ab', 'b', 'ba'), label: 'A1' } as never])).toEqual([cap('ab', 'b', 'ba')]);
  });
});

describe('fit sources', () => {
  it('names the reasons of the engine and requests parts with their placement', () => {
    expect(connectorReasonKey('connector_placement_blocked')).toBe('splitterErrConnectorPlacement');
    expect(connectorReasonKey('something_else')).toBe('splitterErrGeometryFailed');
    const cap = { capId: 'c', plane: 0, areaMm2: 1, centroid: [0, 0, 0] as [number, number, number], normal: [0, 0, 1] as [number, number, number], pair: null };
    const parts = fitConnectorParts({ runId: 'r', alreadyFits: false, parts: 1, plans: [], files: [{ file: 'part-01.3mf', partId: 'p', objectId: 3, placement: [1], caps: [{ ...cap, label: 'A1' }] }] });
    expect(parts).toEqual([{ file: 'part-01.3mf', partId: 'p', objectId: 3, caps: [cap], placement: [1] }]);
    expect(requestParts('s', [...parts, { file: '', partId: null, caps: [] }])).toEqual([{ input: 'session:s/part-01.3mf', partId: 'p', objectId: 3, caps: [cap], placement: [1] }]);
  });
});
