import { describe, expect, it } from 'vitest';
import { chosenBox, figureOfMesh, figureRows, pickFigure, scopeIds, toggleFigure } from './splitFigures';
import { moveIntoBox } from './splitPlanes';
import type { ParsedMesh } from './parseModelGeometry';

const mesh = (objectId: number | undefined, x: number): ParsedMesh => ({
  position: new Float32Array([x, 0, 0, x + 10, 0, 0, x, 10, 20]), normal: null, index: new Uint32Array([0, 1, 2]), ...(objectId !== undefined && { objectId }),
});
const meshes = [mesh(3, 0), mesh(3, 5), mesh(4, 100), mesh(6, 200)];
const unnamed = (n: number) => `Figur ${n}`;

describe('figureRows', () => {
  it('lists the engine figures with their triangles and numbers names that repeat', () => {
    const rows = figureRows([{ objectId: 3, name: 'Disc', plate: 1 }, { objectId: 4, name: 'Disc', plate: 2 }, { objectId: 6, name: null, plate: null }], meshes, unnamed);
    expect(rows).toEqual([
      { objectId: 3, label: 'Disc (1)', plate: 1, triangles: 2, exact: false },
      { objectId: 4, label: 'Disc (2)', plate: 2, triangles: 1, exact: false },
      { objectId: 6, label: 'Figur 3', plate: null, triangles: 1, exact: false },
    ]);
  });

  it('takes the triangles of the file from the engine, not the simplified ones of the view', () => {
    const rows = figureRows([{ objectId: 3, name: 'Flexy', plate: 1, triangles: 5_673_026 }, { objectId: 4, name: 'Magnet', plate: 1, triangles: 0 },
      { objectId: 6, name: 'Alt', plate: null, triangles: null }], meshes, unnamed);
    expect(rows.map(r => [r.triangles, r.exact])).toEqual([[5_673_026, true], [0, true], [1, false]]);
  });

  it('offers nothing for one figure or a view without figure ids', () => {
    expect(figureRows([{ objectId: 3, name: 'A', plate: null }], meshes, unnamed)).toEqual([]);
    expect(figureRows([{ objectId: 1, name: 'A', plate: null }, { objectId: 2, name: 'B', plate: null }], [mesh(undefined, 0)], unnamed)).toEqual([]);
  });
});

describe('choosing figures', () => {
  const rows = figureRows([{ objectId: 3, name: 'A', plate: null }, { objectId: 4, name: 'B', plate: null }, { objectId: 6, name: 'C', plate: null }], meshes, unnamed);

  it('a click chooses only that figure, with Ctrl it is added or taken out', () => {
    expect(pickFigure(rows, null, 4, false)).toEqual(new Set([4]));
    expect(pickFigure(rows, new Set([4]), 6, true)).toEqual(new Set([4, 6]));
    expect(pickFigure(rows, new Set([4, 6]), 6, true)).toEqual(new Set([4]));
    // The last chosen figure stays; choosing every figure means "all" again.
    expect(pickFigure(rows, new Set([4]), 4, true)).toEqual(new Set([4]));
    expect(pickFigure(rows, new Set([4, 6]), 3, true)).toBeNull();
    expect(toggleFigure(rows, null, 3)).toEqual(new Set([4, 6]));
  });

  it('sends the ids only when some figures are left out', () => {
    expect(scopeIds(rows, null)).toBeUndefined();
    expect(scopeIds(rows, new Set([3, 4, 6]))).toBeUndefined();
    expect(scopeIds(rows, new Set([6, 3]))).toEqual([3, 6]);
    expect(scopeIds([], new Set([3]))).toBeUndefined();
  });

  it('measures the chosen figures and moves the planes into them', () => {
    const whole = { min: [0, 0, 0] as [number, number, number], max: [210, 10, 20] as [number, number, number] };
    expect(figureOfMesh(meshes)).toEqual([3, 3, 4, 6]);
    expect(chosenBox(meshes, null, whole)).toBe(whole);
    const box = chosenBox(meshes, new Set([4]), whole);
    expect(box).toEqual({ min: [100, 0, 0], max: [110, 10, 20] });
    expect(chosenBox(meshes, new Set([99]), whole)).toBe(whole);
    const middle = { id: 'p', axis: 'x' as const, position: 105, tilt: 0, tiltDirection: 0 };
    expect(moveIntoBox(middle, whole, box).position).toBe(105);
    expect(moveIntoBox({ ...middle, position: 0 }, whole, box).position).toBe(100);
    expect(moveIntoBox({ ...middle, axis: 'z', position: 10 }, whole, box).position).toBe(10);
  });
});
