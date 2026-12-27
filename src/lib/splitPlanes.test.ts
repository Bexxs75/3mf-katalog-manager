import { describe, expect, it } from 'vitest';
import {
  boundsOf, changeAxis, crossesBox, cutPlaneOf, defaultPlane, defaultRegion, normalOf, partLabel, planeBasis, positionRange, regionOf, regionOutline, sectionSegments,
  segmentsLength, sideCombinations, signedDistance, type Box, type RegionSpec,
} from './splitPlanes';

const box: Box = { min: [0, 0, 0], max: [20, 10, 40] };
const close = (a: number[], b: number[]) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 9));

/** Closed 10 mm cube as indexed triangles (outward). */
function cube() {
  const position = new Float32Array([0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 0, 0, 0, 10, 10, 0, 10, 10, 10, 10, 0, 10, 10]);
  const index = new Uint32Array([0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7]);
  return { position, index };
}

describe('cut plane math', () => {
  it('starts in the middle of the model, square to Z', () => {
    const spec = defaultPlane(box);
    expect(spec).toMatchObject({ axis: 'z', position: 20, tilt: 0 });
    expect(cutPlaneOf(spec, box)).toEqual({ origin: [10, 5, 20], normal: [0, 0, 1] });
  });

  it('tilts the normal away from the axis toward the chosen direction', () => {
    close(normalOf({ axis: 'z', tilt: 45, tiltDirection: 0 }), [Math.SQRT1_2, 0, Math.SQRT1_2]);
    close(normalOf({ axis: 'z', tilt: 45, tiltDirection: 90 }), [0, Math.SQRT1_2, Math.SQRT1_2]);
    close(normalOf({ axis: 'x', tilt: 0, tiltDirection: 30 }), [1, 0, 0]);
    // Beyond the form's limit the tilt is clamped, the normal stays a unit vector.
    const n = normalOf({ axis: 'y', tilt: 170, tiltDirection: 0 });
    expect(Math.hypot(...n)).toBeCloseTo(1, 12);
    expect(n[1]).toBeGreaterThan(0);
  });

  it('tells whether a plane crosses the model', () => {
    expect(crossesBox(cutPlaneOf({ ...defaultPlane(box), position: 39 }, box), box)).toBe(true);
    expect(crossesBox(cutPlaneOf({ ...defaultPlane(box), position: 40 }, box), box)).toBe(false);
    expect(crossesBox(cutPlaneOf({ ...defaultPlane(box), position: -5 }, box), box)).toBe(false);
    // Tilted through the centre always crosses.
    expect(crossesBox(cutPlaneOf({ ...defaultPlane(box), tilt: 60, tiltDirection: 45 }, box), box)).toBe(true);
  });

  it('keeps the relative position when the axis changes', () => {
    const spec = { ...defaultPlane(box), position: 10 }; // 25 % of the height
    expect(changeAxis(spec, 'x', box).position).toBe(5);
    expect(positionRange(box, 'y')).toEqual([0, 10]);
    expect(positionRange({ min: [0, -2.037, 0], max: [1, 10.079, 1] }, 'y')).toEqual([-2, 10]);
  });

  it('lists the parts the preview shows, fixed sides for planes that miss', () => {
    const z = cutPlaneOf(defaultPlane(box), box);
    const x = cutPlaneOf(defaultPlane(box, 'x'), box);
    expect(sideCombinations([z], box)).toEqual([[1], [-1]]);
    expect(sideCombinations([z, x], box)).toHaveLength(4);
    const outside = cutPlaneOf({ ...defaultPlane(box), position: 100 }, box);
    expect(sideCombinations([z, outside], box)).toEqual([[1, -1], [-1, -1]]);
    expect(partLabel([1])).toBe('A');
    expect(partLabel([-1, 1])).toBe('BA');
    expect(partLabel([-1, 1], true)).toBe('A');
    expect(partLabel([-1, -1], true)).toBe('B');
  });

  it('computes the bounding box and the cap outline of a cube', () => {
    const { position, index } = cube();
    expect(boundsOf([position])).toEqual({ min: [0, 0, 0], max: [10, 10, 10] });
    expect(boundsOf([new Float32Array()])).toBeNull();
    const plane = { origin: [5, 5, 5] as [number, number, number], normal: [0, 0, 1] as [number, number, number] };
    const segments = sectionSegments(position, index, plane);
    // Square outline: 4 sides of 10 mm, each wall split in two triangles.
    expect(segmentsLength(segments)).toBeCloseTo(40, 6);
    for (let i = 0; i < segments.length; i += 3) expect(signedDistance(plane, [segments[i], segments[i + 1], segments[i + 2]])).toBeCloseTo(0, 9);
    const diagonal = { origin: [5, 5, 5] as [number, number, number], normal: [1, 0, 1].map(v => v / Math.SQRT2) as [number, number, number] };
    expect(segmentsLength(sectionSegments(position, index, diagonal))).toBeCloseTo(20 + 2 * 10 * Math.SQRT2, 6);
    expect(sectionSegments(position, index, { origin: [0, 0, 50], normal: [0, 0, 1] })).toEqual([]);
  });
});

describe('cut face of a plane', () => {
  const rect: RegionSpec = { shape: 'rect', width: 8, height: 4, radius: 2, centerU: 1, centerV: -2, rotationDeg: 0, onlyEnclosed: false };

  // Values worked out by hand from Plane::basis of the engine: u = normalize(n x a), v = n x u.
  it.each([
    ['z', [0, 0, 1], [0, 1, 0], [-1, 0, 0]],
    ['x', [1, 0, 0], [0, 0, 1], [0, -1, 0]],
    ['y', [0, 1, 0], [0, 0, -1], [-1, 0, 0]],
  ] as const)('has the engine\'s in-plane frame for the %s axis', (_axis, normal, u, v) => {
    const [fu, fv] = planeBasis([...normal]);
    close(fu, [...u]);
    close(fv, [...v]);
  });

  it('has the engine\'s frame for a tilted plane, right-handed and perpendicular to the normal', () => {
    const n = normalOf({ axis: 'z', tilt: 45, tiltDirection: 0 });
    const [u, v] = planeBasis(n);
    // a = +X (|n.x| = 0.707 < 0.9); u = normalize(n x X) = (0, 1, 0) for n = (s, 0, s); v = n x u = (-s, 0, s).
    close(u, [0, 1, 0]);
    close(v, [-Math.SQRT1_2, 0, Math.SQRT1_2]);
    // a steep tilt switches the helper axis to +Y (|n.x| >= 0.9): n = (sin 70, 0, cos 70).
    const steep = normalOf({ axis: 'z', tilt: 70, tiltDirection: 0 });
    expect(Math.abs(steep[0])).toBeGreaterThanOrEqual(0.9 - 1e-9);
    const [su, sv] = planeBasis(steep);
    // n x Y = (-n.z, 0, n.x); v = n x u = (0, -1, 0).
    close(su, [-steep[2], 0, steep[0]]);
    close(sv, [0, -1, 0]);
  });

  it('sends no region without one, for an engine without cut_region and for an old state', () => {
    const plane = defaultPlane(box);
    expect('region' in cutPlaneOf(plane, box)).toBe(false);
    const limited = { ...plane, region: rect };
    expect(cutPlaneOf(limited, box).region).toEqual({ shape: 'rect', width: 8, height: 4, centerU: 1, centerV: -2, rotationDeg: 0 });
    expect('region' in cutPlaneOf(limited, box, false)).toBe(false);
  });

  it('leaves onlyEnclosed out when off and sends true when on', () => {
    expect('onlyEnclosed' in regionOf(rect)).toBe(false);
    expect(regionOf({ ...rect, onlyEnclosed: true })).toMatchObject({ onlyEnclosed: true });
    expect(regionOf({ ...rect, shape: 'circle', onlyEnclosed: true })).toEqual({ shape: 'circle', radius: 2, centerU: 1, centerV: -2, onlyEnclosed: true });
  });

  it('draws the rectangle in the plane frame, turned counter-clockwise about its centre', () => {
    const plane = { origin: [10, 5, 20] as [number, number, number], normal: [0, 0, 1] as [number, number, number], region: regionOf({ ...rect, centerU: 0, centerV: 0 }) };
    // z axis: u = +Y, v = -X; corners (-4,-2) (4,-2) (4,2) (-4,2) in (u, v).
    const corners = regionOutline(plane)!;
    close(corners[0], [10 + 2, 5 - 4, 20]);
    close(corners[2], [10 - 2, 5 + 4, 20]);
    const turned = regionOutline({ ...plane, region: regionOf({ ...rect, centerU: 0, centerV: 0, rotationDeg: 90 }) })!;
    // (-4,-2) turned by 90 degrees is (2,-4) in (u, v).
    close(turned[0], [10 + 4, 5 + 2, 20]);
    expect(regionOutline({ origin: [0, 0, 0], normal: [0, 0, 1] })).toBeNull();
  });

  it('draws the circle with all points at the radius', () => {
    const plane = { origin: [0, 0, 0] as [number, number, number], normal: [1, 0, 0] as [number, number, number], region: regionOf({ ...rect, shape: 'circle', radius: 5, centerU: 0, centerV: 0 }) };
    const ring = regionOutline(plane)!;
    expect(ring.length).toBeGreaterThan(16);
    for (const point of ring) { expect(point[0]).toBeCloseTo(0, 9); expect(Math.hypot(point[1], point[2])).toBeCloseTo(5, 9); }
  });

  it('starts with half the model extent in the plane', () => {
    const plane = defaultPlane(box); // z: u = +Y (10), v = -X (20)
    expect(defaultRegion(plane, box)).toMatchObject({ shape: 'rect', width: 5, height: 10, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: false });
  });
});
