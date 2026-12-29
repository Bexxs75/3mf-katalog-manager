import { describe, expect, it } from 'vitest';
import { dragRegion, handleSpots, rayToPlaneUv, uvToModel, visibleHandles } from './regionHandles';
import { insideRegion, sectionBoxes, sideOfPoint, skippedBoxes } from './regionPreview';
import { cutPlaneOf, normalOf, planeBasis, type CutPlane, type CutRegion, type PlaneSpec } from './splitPlanes';

const rect: CutRegion = { shape: 'rect', width: 20, height: 10, centerU: 5, centerV: -2, rotationDeg: 0 };
const turned: CutRegion = { shape: 'rect', width: 20, height: 10, centerU: 0, centerV: 0, rotationDeg: 90 };
const circle: CutRegion = { shape: 'circle', radius: 8, centerU: 1, centerV: 1 };

describe('handleSpots', () => {
  it('puts the rectangle handles on the edges, corners and above the top edge', () => {
    const spots = Object.fromEntries(handleSpots(rect, 6).map(s => [s.id, s.uv]));
    expect(spots.center).toEqual([5, -2]);
    expect(spots.e).toEqual([15, -2]);
    expect(spots.n).toEqual([5, 3]);
    expect(spots.sw).toEqual([-5, -7]);
    expect(spots.rotate).toEqual([5, 9]);
  });
  it('follows the rotation', () => {
    const spots = Object.fromEntries(handleSpots(turned, 6).map(s => [s.id, s.uv]));
    expect(spots.e[0]).toBeCloseTo(0, 9);
    expect(spots.e[1]).toBeCloseTo(10, 9);
    expect(spots.rotate[0]).toBeCloseTo(-11, 9);
    expect(spots.rotate[1]).toBeCloseTo(0, 9);
  });
  it('gives a circle a centre and a radius handle', () => {
    expect(handleSpots(circle, 6)).toEqual([{ id: 'center', uv: [1, 1] }, { id: 'radius', uv: [9, 1] }]);
  });
});

describe('dragRegion', () => {
  it('moves the centre with the pointer, keeping the grab offset, rounded to 0.1 mm', () => {
    expect(dragRegion(rect, 'center', [10.04, 3], [0, 0])).toEqual({ centerU: 10, centerV: 3 });
    expect(dragRegion(rect, 'center', [10, 3], [-1, 2])).toEqual({ centerU: 9, centerV: 5 });
  });
  it('resizes symmetrically about the centre', () => {
    expect(dragRegion(rect, 'e', [25, 99])).toEqual({ width: 40 });
    expect(dragRegion(rect, 'w', [-15, 0])).toEqual({ width: 40 });
    expect(dragRegion(rect, 'n', [0, 8])).toEqual({ height: 20 });
    expect(dragRegion(rect, 'ne', [15, 3])).toEqual({ width: 20, height: 10 });
  });
  it('resizes in the rotated frame', () => {
    // 90 degrees: the local x axis points along +v, so dragging along +v changes the width.
    expect(dragRegion(turned, 'e', [0, 15])).toEqual({ width: 30 });
    expect(dragRegion(turned, 'n', [-7, 0])).toEqual({ height: 14 });
  });
  it('clamps to the limits and the smallest size', () => {
    expect(dragRegion(rect, 'e', [5, 0])).toEqual({ width: 0.1 });
    expect(dragRegion(rect, 'e', [1e9, 0])).toEqual({ width: 100000 });
    expect(dragRegion(rect, 'center', [1e9, -1e9])).toEqual({ centerU: 100000, centerV: -100000 });
    expect(dragRegion(circle, 'radius', [1, 1])).toEqual({ radius: 0.1 });
  });
  it('sets the circle radius from the distance to the centre', () => {
    expect(dragRegion(circle, 'radius', [4, 5])).toEqual({ radius: 5 });
  });
  it('turns the rectangle so the handle follows the pointer', () => {
    expect(dragRegion(rect, 'rotate', [5, 10])).toEqual({ rotationDeg: 0 });
    expect(dragRegion(rect, 'rotate', [-5, -2])).toEqual({ rotationDeg: 90 });
    expect(dragRegion(rect, 'rotate', [15, -2])).toEqual({ rotationDeg: 270 });
    expect(dragRegion(rect, 'rotate', [5, -2])).toEqual({});
  });
  it('ignores handles that do not belong to the shape', () => {
    expect(dragRegion(circle, 'e', [3, 3])).toEqual({});
  });
});

describe('rayToPlaneUv on a tilted plane', () => {
  const spec: PlaneSpec = { id: 'p', axis: 'z', position: 10, tilt: 30, tiltDirection: 45 };
  const box = { min: [0, 0, 0] as [number, number, number], max: [40, 40, 20] as [number, number, number] };
  const plane = cutPlaneOf(spec, box);
  const normal = normalOf(spec);

  it('is the inverse of uvToModel for a ray along the normal', () => {
    const uv: [number, number] = [7.5, -3.25];
    const p = uvToModel(plane, uv);
    const from = [p[0] + 50 * normal[0], p[1] + 50 * normal[1], p[2] + 50 * normal[2]] as [number, number, number];
    const back = rayToPlaneUv(plane, from, [-normal[0], -normal[1], -normal[2]])!;
    expect(back[0]).toBeCloseTo(7.5, 6);
    expect(back[1]).toBeCloseTo(-3.25, 6);
  });
  it('handles an oblique ray (straight down onto the tilted plane)', () => {
    // The plane through the box centre (20, 20, 10); a vertical ray at (20, 20) hits its origin.
    const uv = rayToPlaneUv(plane, [20, 20, 100], [0, 0, -1])!;
    expect(uv[0]).toBeCloseTo(0, 9);
    expect(uv[1]).toBeCloseTo(0, 9);
    // One mm further along the in-plane axis u lands on the plane at a point whose u is cos-scaled by the tilt.
    const [u] = planeBasis(normal);
    const target = uvToModel(plane, [4, 0]);
    const hit = rayToPlaneUv(plane, [target[0], target[1], 100], [0, 0, -1])!;
    expect(hit[0]).toBeCloseTo(4, 6);
    expect(hit[1]).toBeCloseTo(0, 6);
    expect(Math.hypot(...u)).toBeCloseTo(1, 9);
  });
  it('gives null for a ray parallel to the plane or a plane behind the ray', () => {
    expect(rayToPlaneUv(plane, [0, 0, 50], [normal[1], -normal[0], 0])).toBeNull();
    expect(rayToPlaneUv(plane, [20, 20, 100], [0, 0, 1])).toBeNull();
  });
  it('drags a rectangle edge to a pointer position on the tilted plane', () => {
    const region: CutRegion = { shape: 'rect', width: 10, height: 10, centerU: 2, centerV: 0, rotationDeg: 0 };
    const hit = uvToModel(plane, [12, 1]);
    const uv = rayToPlaneUv(plane, [hit[0], hit[1], 100], [0, 0, -1])!;
    expect(dragRegion(region, 'e', uv)).toEqual({ width: 20 });
  });
});

describe('region preview tests', () => {
  it('insideRegion knows both shapes, with a margin', () => {
    expect(insideRegion(rect, [5, -2])).toBe(true);
    expect(insideRegion(rect, [15, -2])).toBe(true);
    expect(insideRegion(rect, [15, -2], 0.01)).toBe(false);
    expect(insideRegion(turned, [0, 9])).toBe(true);
    expect(insideRegion(turned, [9, 0])).toBe(false);
    expect(insideRegion(circle, [1, 9])).toBe(true);
    expect(insideRegion(circle, [1, 9.5])).toBe(false);
  });
  it('sideOfPoint: A only above the plane and inside the face', () => {
    const plane = { origin: [0, 0, 0] as [number, number, number], normal: [0, 0, 1] as [number, number, number], region: { shape: 'circle', radius: 5, centerU: 0, centerV: 0 } as CutRegion };
    expect(sideOfPoint(plane, [1, 1, 2])).toBe(1);
    expect(sideOfPoint(plane, [1, 1, -2])).toBe(-1);
    expect(sideOfPoint(plane, [9, 0, 2])).toBe(-1);
    expect(sideOfPoint({ ...plane, region: undefined }, [9, 0, 2])).toBe(1);
  });
  it('skippedBoxes: a covered loop is cut, a loop over the edge is skipped', () => {
    const plane = { origin: [0, 0, 0] as [number, number, number], normal: [0, 0, 1] as [number, number, number], region: { shape: 'rect', width: 10, height: 10, centerU: 0, centerV: 0, rotationDeg: 0 } as CutRegion };
    const square = (cx: number, cy: number, h: number) => {
      const c: [number, number][] = [[cx - h, cy - h], [cx + h, cy - h], [cx + h, cy + h], [cx - h, cy + h]];
      return c.flatMap(([x, y], i) => { const [x2, y2] = c[(i + 1) % 4]; return [x, y, 0, x2, y2, 0]; });
    };
    const inside = square(0, 0, 3);
    const over = square(4, 0, 3);
    expect(skippedBoxes(inside, plane, 10)).toEqual([]);
    // Plane frame for +Z: u = +Y, v = -X, so the loop around (x 4, y 0) spans u -3..3 and v -7..-1.
    const boxes = skippedBoxes([...inside, ...over], plane, 10);
    expect(boxes).toHaveLength(1);
    expect(boxes[0].map(Math.round)).toEqual([-3, -7, 3, -1]);
    expect(skippedBoxes([...square(10, 0, 1), ...square(20, 0, 1), ...over], plane, 10, 2)).toHaveLength(2);
  });
  it('sectionBoxes: fully enclosed sections inside the box of an overhanging one are still cut (pins on a wall strip)', () => {
    const plane = { origin: [0, 0, 0] as [number, number, number], normal: [0, 0, 1] as [number, number, number], region: { shape: 'rect', width: 50, height: 10, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: true } as CutRegion };
    const square = (cx: number, cy: number, h: number) => {
      const c: [number, number][] = [[cx - h, cy - h], [cx + h, cy - h], [cx + h, cy + h], [cx - h, cy + h]];
      return c.flatMap(([x, y], i) => { const [x2, y2] = c[(i + 1) % 4]; return [x, y, 0, x2, y2, 0]; });
    };
    // Plane frame for +Z: u = +Y, v = -X. The face spans u -25..25, v -5..5.
    const wall = square(0, 0, 30); // overhangs the face in both directions: skipped, its box holds the pins
    const pinA = square(0, 15, 2); // covered
    const pinB = square(0, -15, 2); // covered
    const ring = square(0, 15, 1); // inner ring of pin A: covered, but inside pin A's box
    const { skipped, covered } = sectionBoxes([...wall, ...pinA, ...pinB, ...ring], plane, 60);
    expect(skipped).toHaveLength(1);
    expect(skipped[0].map(Math.round)).toEqual([-30, -30, 30, 30]);
    expect(covered.map(b => b.map(Math.round))).toEqual(expect.arrayContaining([[13, -2, 17, 2], [-17, -2, -13, 2]]));
    expect(covered).toHaveLength(2);
    // The preview's rule (shader mirror): a point is part A when inside the face and not in a skipped box, or in a covered box.
    const inBox = (b: number[], u: number, v: number) => u >= b[0] && v >= b[1] && u <= b[2] && v <= b[3];
    const partA = (u: number, v: number) => insideRegion(plane.region, [u, v]) && (!skipped.some(b => inBox(b, u, v)) || covered.some(b => inBox(b, u, v)));
    expect(partA(15, 0)).toBe(true); // a pin
    expect(partA(-15, 0)).toBe(true); // the other pin
    expect(partA(0, 0)).toBe(false); // wall inside the face stays with the rest
    expect(partA(0, 29)).toBe(false); // outside the face
    // Without an overhanging section there is nothing to override.
    expect(sectionBoxes([...pinA, ...pinB], plane, 60)).toEqual({ skipped: [], covered: [] });
  });
});

describe('visibleHandles (handles that would melt together are left out)', () => {
  /** Handle positions of a face `w` x `h` px big on the screen, rotation handle 30 px above the top edge. */
  const onScreen = (w: number, h: number) => handleSpots({ shape: 'rect', width: w, height: h, centerU: 0, centerV: 0, rotationDeg: 0 }, 30).map(spot => ({ id: spot.id, x: spot.uv[0], y: spot.uv[1] }));
  it('shows everything on a big face', () => {
    expect(visibleHandles(onScreen(200, 120), 18).size).toBe(10);
  });
  it('shows only the centre and the corners on a small face', () => {
    expect([...visibleHandles(onScreen(28, 28), 18)].sort()).toEqual(['center', 'ne', 'nw', 'se', 'sw']);
  });
  it('shows the centre alone on a tiny face', () => {
    expect([...visibleHandles(onScreen(8, 8), 18)]).toEqual(['center']);
  });
  it('keeps the circle radius handle only when it is clear of the centre', () => {
    const spots = (r: number) => handleSpots({ shape: 'circle', radius: r, centerU: 0, centerV: 0 }, 0).map(spot => ({ id: spot.id, x: spot.uv[0], y: spot.uv[1] }));
    expect(visibleHandles(spots(40), 18).has('radius')).toBe(true);
    expect(visibleHandles(spots(10), 18).has('radius')).toBe(false);
  });
});

it('colours a flush 40 mm cube while skipping its neighbour across the rectangle edge', () => {
  const plane: CutPlane = { origin: [75, 20, 20], normal: [0, 0, 1], region: {
    shape: 'rect', width: 50, height: 80, centerU: 0, centerV: -15, rotationDeg: 0, onlyEnclosed: true,
  } } as const;
  const cube = (x: number) => [x, 0, 20, x + 40, 0, 20, x + 40, 0, 20, x + 40, 40, 20,
    x + 40, 40, 20, x, 40, 20, x, 40, 20, x, 0, 20];
  expect(skippedBoxes([...cube(20), ...cube(90)], plane, 110)).toEqual([[-20, 15, 20, 55]]);
});

it('takes a flush edge that single precision moved outwards as covered, but no real overhang', () => {
  const plane: CutPlane = { origin: [0, 0, 0], normal: [0, 0, 1], region: {
    shape: 'rect', width: 20.1, height: 20.1, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: true,
  } };
  const square = (h: number) => new Float32Array([-h, -h, 0, h, -h, 0, h, -h, 0, h, h, 0, h, h, 0, -h, h, 0, -h, h, 0, -h, -h, 0]);
  const edge = Math.fround(20.1) / 2;
  expect(edge).toBeGreaterThan(20.1 / 2);
  expect(skippedBoxes(square(edge), plane, 20.1)).toEqual([]);
  expect(skippedBoxes(square(edge + 0.01), plane, 20.1)).toHaveLength(1);
  expect(sideOfPoint(plane, [edge, edge, 1])).toBe(1);
  expect(sideOfPoint(plane, [edge + 0.01, 0, 1])).toBe(-1);
});
