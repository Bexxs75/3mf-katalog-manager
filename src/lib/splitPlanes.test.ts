import { describe, expect, it } from 'vitest';
import {
  boundsOf, changeAxis, crossesBox, cutPlaneOf, defaultPlane, normalOf, partLabel, positionRange, sectionSegments,
  segmentsLength, sideCombinations, signedDistance, type Box,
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
