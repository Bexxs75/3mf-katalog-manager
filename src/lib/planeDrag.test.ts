import { describe, expect, it } from 'vitest';
import {
  COARSE_STEP_MM, FINE_STEP_MM, applyKeyMove, bedOutline, bedOutlineFits, cellAnchors, closestOnLine, defaultBed, draggedPosition, keyMove,
  mmPerPixel, modelToWorld, previewCells, screenDragPosition, viewDirection,
} from './planeDrag';
import { cutPlaneOf, defaultPlane, type Box } from './splitPlanes';

const box: Box = { min: [0, 0, 0], max: [20, 10, 40] };

describe('dragging along the axis', () => {
  it('finds the point on the axis under a ray that crosses it', () => {
    // Axis: the Z line through (5, 0, 0). Ray: from (5, -10, 12) towards +Y, it passes the axis at z = 12.
    expect(closestOnLine([5, 0, 0], [0, 0, 1], [5, -10, 12], [0, 1, 0])).toBeCloseTo(12);
    // A ray that misses the axis still maps to the nearest point on it.
    expect(closestOnLine([0, 0, 0], [0, 0, 1], [3, -10, -4], [0, 1, 0])).toBeCloseTo(-4);
  });

  it('gives up when looking down the axis', () => {
    expect(closestOnLine([0, 0, 0], [0, 0, 1], [0, 0, 50], [0, 0, -1])).toBeNull();
    expect(closestOnLine([0, 0, 0], [0, 0, 1], [0, 0, 50], [0.05, 0, -1])).toBeNull();
    expect(closestOnLine([0, 0, 0], [0, 0, 1], [0, -50, 0], [0, 1, 0.5])).not.toBeNull();
  });

  it('moves the plane by the distance the grab point travelled, inside the model, on 0.1 mm', () => {
    expect(draggedPosition(20, 12, 17.04, [0, 40])).toBe(25);
    expect(draggedPosition(20, 12, 100, [0, 40])).toBe(40);
    expect(draggedPosition(20, 12, -100, [0, 40])).toBe(0);
  });

  it('falls back to vertical pointer movement', () => {
    const perPx = mmPerPixel(100, 90, 1, 200);
    expect(perPx).toBeCloseTo(1);
    expect(screenDragPosition(20, 300, 290, perPx, [0, 40])).toBe(30);
    expect(screenDragPosition(20, 300, 400, perPx, [0, 40])).toBe(0);
    expect(mmPerPixel(100, 90, 1, 0)).toBe(0);
  });
});

describe('keyboard', () => {
  it('steps fine, coarse with Shift and jumps with Home/End', () => {
    expect(keyMove('ArrowUp', false)).toEqual({ delta: FINE_STEP_MM });
    expect(keyMove('ArrowLeft', true)).toEqual({ delta: -COARSE_STEP_MM });
    expect(keyMove('PageDown', false)).toEqual({ delta: -COARSE_STEP_MM });
    expect(keyMove('Enter', false)).toBeNull();
    expect(applyKeyMove(20, { delta: 1 }, [0, 40])).toBe(21);
    expect(applyKeyMove(39.5, { delta: 10 }, [0, 40])).toBe(40);
    expect(applyKeyMove(20, { to: 'min' }, [0, 40])).toBe(0);
    expect(applyKeyMove(20.04 + 0.1, { delta: 0.1 }, [0, 40])).toBe(20.2);
  });
});

describe('views', () => {
  it('looks from the named side, in the Y-up world', () => {
    expect(viewDirection('front')).toEqual([0, -1, 0]);
    expect(modelToWorld(viewDirection('front'))).toEqual([0, 0, 1]);
    expect(modelToWorld(viewDirection('side'))).toEqual([1, 0, -0]);
    const top = modelToWorld(viewDirection('top'));
    expect(top[1]).toBeCloseTo(1);
    // Not exactly straight down: the orbit camera needs a defined up direction.
    expect(top[2]).toBeGreaterThan(0);
    expect(Math.hypot(...viewDirection('iso'))).toBeCloseTo(1);
  });
});

describe('preview parts', () => {
  const z = (position: number) => cutPlaneOf({ ...defaultPlane(box, 'z'), position }, box);
  const x = (position: number) => cutPlaneOf({ ...defaultPlane(box, 'x'), position }, box);

  it('two parts for one plane, with A on the normal side', () => {
    const cells = previewCells([z(10)], box, 16)!;
    expect(cells.map(c => c.sides)).toEqual([[1], [-1]]);
    expect(cells[0].center[2]).toBeCloseTo(25);
    expect(cells[1].center[2]).toBeCloseTo(5);
  });

  it('parallel planes add one part each instead of doubling', () => {
    const cells = previewCells([z(10), z(20), z(30)], box, 16)!;
    expect(cells).toHaveLength(4);
    expect(cells.map(c => c.sides)).toEqual([[1, 1, 1], [1, 1, -1], [1, -1, -1], [-1, -1, -1]]);
  });

  it('crossing planes multiply, planes outside the model add nothing', () => {
    expect(previewCells([z(20), x(10)], box, 16)).toHaveLength(4);
    expect(previewCells([z(20), z(500)], box, 16)!.map(c => c.sides)).toEqual([[1, -1], [-1, -1]]);
  });

  it('tilted planes are handled like any other', () => {
    const tilted = cutPlaneOf({ ...defaultPlane(box, 'z'), position: 20, tilt: 30, tiltDirection: 0 }, box);
    expect(previewCells([tilted, z(20)], box, 16)).toHaveLength(4);
  });

  it('stops at the limit instead of building every piece', () => {
    const many = Array.from({ length: 8 }, (_, n) => [z(4 + n * 4), x(2 + n * 2)]).flat();
    expect(previewCells(many, box, 16)).toBeNull();
    // Sixteen parallel planes are only seventeen pieces; the limit counts pieces, not planes.
    expect(previewCells(Array.from({ length: 16 }, (_, n) => z(1 + n * 2)), box, 17)).toHaveLength(17);
  });

  it('labels sit on the material of each part', () => {
    const planes = [z(20)];
    const cells = previewCells(planes, box, 16)!;
    const positions = [new Float32Array([0, 0, 30, 10, 0, 30, 0, 0, 2, 4, 0, 2])];
    expect(cellAnchors(cells, planes, positions)).toEqual([[5, 0, 30], [2, 0, 2]]);
    // No vertex in a part: its middle.
    expect(cellAnchors(cells, planes, [new Float32Array([1, 1, 35])])[1]).toEqual(cells[1].center);
  });
});

describe('print bed', () => {
  it('takes the first printer with a bed size', () => {
    expect(defaultBed([])).toBeNull();
    expect(defaultBed([
      { name: 'Ohne', bedXMm: null, bedYMm: 200 },
      { name: 'X1', bedXMm: 256, bedYMm: 256 },
      { name: 'Delta', bedXMm: 200, bedYMm: 200, bedShape: 'circle' },
    ])).toEqual({ name: 'X1', width: 256, depth: 256, round: false });
  });

  it('leaves out the outline of a bed far larger than the model, which would run out of the picture', () => {
    // box is 20 × 10 × 40 mm: a bed up to 1.5 × 40 = 60 mm is drawn.
    expect(bedOutlineFits({ name: 'P', width: 60, depth: 50, round: false }, box)).toBe(true);
    expect(bedOutlineFits({ name: 'P', width: 61, depth: 50, round: false }, box)).toBe(false);
    expect(bedOutlineFits({ name: 'X1', width: 256, depth: 256, round: false }, box)).toBe(false);
    expect(bedOutlineFits({ name: 'Deep', width: 100, depth: 200, round: false }, box)).toBe(false);
    expect(bedOutlineFits({ name: 'Delta', width: 200, depth: 0, round: true }, box)).toBe(false);
    expect(bedOutlineFits({ name: 'X1', width: 256, depth: 256, round: false }, { min: [0, 0, 0], max: [300, 50, 50] })).toBe(true);
  });

  it('draws the outline under the model, centred on it', () => {
    expect(bedOutline({ name: 'P', width: 100, depth: 60, round: false }, box)).toEqual([[-40, -25, 0], [60, -25, 0], [60, 35, 0], [-40, 35, 0]]);
    const round = bedOutline({ name: 'D', width: 100, depth: 100, round: true }, box, 4);
    expect(round).toHaveLength(4);
    expect(round[0][0]).toBeCloseTo(60);
    expect(round[1][1]).toBeCloseTo(55);
  });
});

it('uses the selected printer for the preview bed', () => {
  const bed = { id: '1', name: 'First', bedXMm: 200, bedYMm: 200 };
  expect(defaultBed([bed, { ...bed, id: '2', name: 'Second' }], '2')?.name).toBe('Second');
  expect(defaultBed([bed, { ...bed, id: '2', bedXMm: null }], '2')).toBeNull();
  expect(defaultBed([bed], 'missing')).toBeNull();
});
