import { describe, expect, it } from 'vitest';
import type { ParsedMesh } from './parseModelGeometry';
import {
  buildPaintMesh, extendPath, fillRegion, paintBrush, paintFill, paintHeightBand, redoChange, strokesFit, undoChange,
  MAX_TOTAL_POINTS, type PaintMesh, type PaintStroke,
} from './paintMesh';

/** A closed cube of `size` mm from the origin, 12 triangles, outward facing. */
function cube(size = 10): ParsedMesh {
  const s = size;
  const position = new Float32Array([0, 0, 0, s, 0, 0, s, s, 0, 0, s, 0, 0, 0, s, s, 0, s, s, s, s, 0, s, s]);
  const index = new Uint32Array([
    0, 2, 1, 0, 3, 2, // bottom
    4, 5, 6, 4, 6, 7, // top
    0, 1, 5, 0, 5, 4, // front
    1, 2, 6, 1, 6, 5, // right
    2, 3, 7, 2, 7, 6, // back
    3, 0, 4, 3, 4, 7, // left
  ]);
  return { position, normal: null, index };
}

function area(mesh: PaintMesh, t: number) {
  const p = mesh.positions, o = t * 9;
  const u = [p[o + 3] - p[o], p[o + 4] - p[o + 1], p[o + 5] - p[o + 2]];
  const v = [p[o + 6] - p[o], p[o + 7] - p[o + 1], p[o + 8] - p[o + 2]];
  return Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
}
const areaOf = (mesh: PaintMesh, color: number) => { let a = 0; for (let t = 0; t < mesh.count; t++) if (mesh.colors[t] === color) a += area(mesh, t); return a; };
const topSeed = (mesh: PaintMesh) => { for (let t = 0; t < mesh.count; t++) if (mesh.normals[t * 3 + 2] > 0.99 && Math.abs(mesh.centroids[t * 3] - 5) < 1 && Math.abs(mesh.centroids[t * 3 + 1] - 5) < 1) return t; return -1; };

describe('buildPaintMesh', () => {
  it('splits long edges, keeps the area and finds every neighbour', () => {
    const mesh = buildPaintMesh([cube()], [], { targetEdgeMm: 1 });
    expect(mesh.sourceTriangles).toBe(12);
    expect(mesh.count).toBeGreaterThan(12 * 100);
    let total = 0;
    for (let t = 0; t < mesh.count; t++) total += area(mesh, t);
    expect(total).toBeCloseTo(600, 3);
    // A closed surface split conformingly: every piece has at least three neighbours.
    for (let t = 0; t < mesh.count; t++) expect(mesh.adjacencyStart[t + 1] - mesh.adjacencyStart[t]).toBeGreaterThanOrEqual(3);
    expect(Array.from(mesh.colors).every(c => c === 1)).toBe(true);
  });

  it('stays within the budget', () => {
    const mesh = buildPaintMesh([cube()], [], { targetEdgeMm: 0.1, budget: 5_000 });
    expect(mesh.count).toBeLessThanOrEqual(5_000);
    expect(mesh.coarse).toBe(true);
  });

  it('reads the filament of colour ranges from the palette', () => {
    const painted = { ...cube(), groups: [{ start: 0, count: 6, colorIndex: 1 }, { start: 6, count: 30, colorIndex: 0 }] };
    const mesh = buildPaintMesh([painted], [{ name: 'a', color: '#ffffff', filament: 1 }, { name: 'b', color: '#ff0000', filament: 3 }], { targetEdgeMm: 100 });
    expect(mesh.count).toBe(12);
    const bottom = Array.from(mesh.colors).filter(c => c === 3).length;
    expect(bottom).toBe(2);
  });
});

describe('painting the preview', () => {
  it('smart fill stops at the cube edges, bucket fill at the colour', () => {
    const mesh = buildPaintMesh([cube()], [], { targetEdgeMm: 1 });
    const seed = topSeed(mesh);
    expect(seed).toBeGreaterThanOrEqual(0);
    paintFill(mesh, seed, 2, { maxEdgeAngleDeg: 10 });
    expect(areaOf(mesh, 2)).toBeCloseTo(100, 3);
    // Bucket on the rest (colour 1) paints the five other faces.
    const side = Array.from({ length: mesh.count }, (_, t) => t).find(t => mesh.colors[t] === 1)!;
    expect(fillRegion(mesh, side, { sameColor: true }).length).toBe(Array.from(mesh.colors).filter(c => c === 1).length);
    paintFill(mesh, side, 4, { sameColor: true });
    expect(areaOf(mesh, 4)).toBeCloseTo(500, 3);
  });

  it('a dab paints about a disc and can be undone and redone', () => {
    const mesh = buildPaintMesh([cube(20)], [], { targetEdgeMm: 0.25 });
    let seed = -1;
    let best = Infinity;
    for (let t = 0; t < mesh.count; t++) {
      if (mesh.normals[t * 3 + 2] < 0.99) continue;
      const d = Math.hypot(mesh.centroids[t * 3] - 10, mesh.centroids[t * 3 + 1] - 10);
      if (d < best) { best = d; seed = t; }
    }
    const center: [number, number, number] = [10, 10, 20];
    const change = paintBrush(mesh, [seed], [center], 3, 2);
    expect(areaOf(mesh, 2)).toBeGreaterThan(Math.PI * 9 * 0.8);
    expect(areaOf(mesh, 2)).toBeLessThan(Math.PI * 9 * 1.2);
    undoChange(mesh, change);
    expect(areaOf(mesh, 2)).toBe(0);
    redoChange(mesh, change);
    expect(areaOf(mesh, 2)).toBeGreaterThan(0);
  });

  it('a stroke stays on the surface it started on', () => {
    const mesh = buildPaintMesh([cube(10)], [], { targetEdgeMm: 0.5 });
    const seed = topSeed(mesh);
    paintBrush(mesh, [seed], [[2, 5, 10], [8, 5, 10]], 1, 5);
    for (let t = 0; t < mesh.count; t++) if (mesh.colors[t] === 5) expect(mesh.centroids[t * 3 + 2]).toBeGreaterThan(9);
  });

  it('a height band paints every face between the heights', () => {
    const mesh = buildPaintMesh([cube(10)], [], { targetEdgeMm: 0.5 });
    paintHeightBand(mesh, 4, 6, 7);
    // Four side faces × 10 mm wide × 2 mm high.
    expect(areaOf(mesh, 7)).toBeGreaterThan(80 * 0.9);
    expect(areaOf(mesh, 7)).toBeLessThan(80 * 1.15);
  });
});

describe('strokes', () => {
  it('thins out stroke paths and checks the request limits', () => {
    const path: [number, number, number][] = [];
    expect(extendPath(path, [0, 0, 0], 2)).toBe(true);
    expect(extendPath(path, [0.2, 0, 0], 2)).toBe(false);
    expect(extendPath(path, [1.0004, 0, 0], 2)).toBe(true);
    expect(path[1]).toEqual([1, 0, 0]);
    const many: PaintStroke[] = Array.from({ length: 2 }, () => ({ mode: 'brush', color: 1, radiusMm: 1, path: Array.from({ length: MAX_TOTAL_POINTS / 2 + 1 }, () => [0, 0, 0]) }));
    expect(strokesFit(many)).toBe(false);
    expect(strokesFit([{ mode: 'bucket', color: 1, seed: [0, 0, 0] }])).toBe(true);
  });
});

describe('smart fill as the engine does it', () => {
  /** A 10 mm square with a small pyramid (base `base` mm) in its middle: steep faces inside a flat one. */
  function dimple(base: number): ParsedMesh {
    const lo = 5 - base / 2, hi = 5 + base / 2;
    const position = new Float32Array([0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 0, lo, lo, 0, hi, lo, 0, hi, hi, 0, lo, hi, 0, 5, 5, base / 2]);
    const index = new Uint32Array([
      0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7, // the flat ring
      4, 5, 8, 5, 6, 8, 6, 7, 8, 7, 4, 8, // the pyramid
    ]);
    return { position, normal: null, index };
  }
  const flatSeed = (mesh: PaintMesh) => { for (let t = 0; t < mesh.count; t++) if (mesh.normals[t * 3 + 2] > 0.99) return t; return -1; };

  it('closes a crumb the fill encloses, not a larger area', () => {
    // Pyramid faces stand at 45°: the fill up to 10° stops there. 1 mm base = 1.4 mm² of faces.
    const small = buildPaintMesh([dimple(1)], [], { targetEdgeMm: 0.5 });
    const all = fillRegion(small, flatSeed(small), { maxEdgeAngleDeg: 10 });
    expect(all.length).toBe(small.count);
    // 3 mm base = 12.7 mm²: a shape of its own, it stays.
    const large = buildPaintMesh([dimple(3)], [], { targetEdgeMm: 0.5 });
    const ring = fillRegion(large, flatSeed(large), { maxEdgeAngleDeg: 10 });
    expect(ring.length).toBeLessThan(large.count);
    expect(ring.every(t => large.normals[t * 3 + 2] > 0.99)).toBe(true);
    // The bucket fill (same colour) never closes anything.
    const bucket = buildPaintMesh([dimple(1)], [], { targetEdgeMm: 0.5 });
    paintFill(bucket, flatSeed(bucket), 2, { maxEdgeAngleDeg: 10 });
    expect(areaOf(bucket, 2)).toBeGreaterThan(100);
  });

  it('gives every piece the normal of its source triangle', () => {
    // A sliver far from the origin: normals from its pieces' single-precision corners would scatter by
    // degrees, and a fill up to 10° would leak across it or stop inside it.
    const sliver: ParsedMesh = { position: new Float32Array([350, 100, 0, 370, 100, 0, 360, 100.0005, 0.0003]), normal: null, index: new Uint32Array([0, 1, 2]) };
    const mesh = buildPaintMesh([sliver], [], { targetEdgeMm: 0.5 });
    expect(mesh.count).toBeGreaterThan(100);
    for (let t = 1; t < mesh.count; t++) for (let k = 0; k < 3; k++) expect(mesh.normals[t * 3 + k]).toBe(mesh.normals[k]);
    expect(Math.hypot(mesh.normals[0], mesh.normals[1], mesh.normals[2])).toBeCloseTo(1, 5);
    expect(fillRegion(mesh, 0, { maxEdgeAngleDeg: 1 }).length).toBe(mesh.count);
  });
});

/** A closed house: a 10 mm cube as walls plus a gable roof (slopes at 45° to the walls, the ridge a 90° edge). */
function house(): ParsedMesh {
  const v: number[][] = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [0, 0, 10], [10, 0, 10], [10, 10, 10], [0, 10, 10], [5, 0, 15], [5, 10, 15]];
  const faces: number[][] = [[0, 1, 2, 3], [0, 1, 5, 4], [2, 3, 7, 6], [0, 3, 7, 4], [1, 2, 6, 5], [4, 5, 8], [7, 6, 9], [4, 7, 9, 8], [5, 6, 9, 8]];
  const centre = [5, 5, 6];
  const index: number[] = [];
  for (const f of faces) for (let k = 1; k < f.length - 1; k++) {
    const [a, b, c] = [v[f[0]], v[f[k]], v[f[k + 1]]];
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    const out = n[0] * (a[0] - centre[0]) + n[1] * (a[1] - centre[1]) + n[2] * (a[2] - centre[2]) > 0;
    index.push(f[0], out ? f[k] : f[k + 1], out ? f[k + 1] : f[k]);
  }
  return { position: new Float32Array(v.flat()), normal: null, index: new Uint32Array(index) };
}

describe('fill tools on a house', () => {
  const roofSeed = (mesh: PaintMesh) => { for (let t = 0; t < mesh.count; t++) if (mesh.normals[t * 3] < -0.5 && mesh.normals[t * 3 + 2] > 0.5) return t; return -1; };

  it('smart fill at the default 25 degrees paints only one roof side; the colour fill paints the whole unpainted house', () => {
    const smart = buildPaintMesh([house()], [], { targetEdgeMm: 2 });
    const seed = roofSeed(smart);
    expect(seed).toBeGreaterThanOrEqual(0);
    const total = areaOf(smart, smart.colors[0]);
    const base = smart.colors[0];
    paintFill(smart, seed, 7, { maxEdgeAngleDeg: 25 });
    expect(areaOf(smart, 7)).toBeCloseTo(10 * Math.hypot(5, 5), 1);
    expect(areaOf(smart, base)).toBeCloseTo(total - areaOf(smart, 7), 3);

    const bucket = buildPaintMesh([house()], [], { targetEdgeMm: 2 });
    const change = paintFill(bucket, roofSeed(bucket), 7, { sameColor: true });
    expect(change.triangles.length).toBe(bucket.count);
    expect(areaOf(bucket, 7)).toBeCloseTo(total, 3);
  });

  it('smart fill at 90 degrees leaks over the ridge into the rest of the house', () => {
    const mesh = buildPaintMesh([house()], [], { targetEdgeMm: 2 });
    const filled = fillRegion(mesh, roofSeed(mesh), { maxEdgeAngleDeg: 90 });
    expect(filled.length).toBeGreaterThan(mesh.count * 0.5);
  });
});
