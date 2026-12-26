// The splitter's paint tool: the model as a triangle soup the preview paints on, one filament per
// triangle. Long edges are split first, so a brush dab on a big flat face shows as a disc and not as
// a whole triangle. The engine repeats every stroke exactly on the full original mesh when the
// painting is applied (`paint_apply`); this module only has to look the same.
import type { GeometryColor, ParsedMesh } from './parseModelGeometry';
import type { Box, Vec3 } from './splitPlanes';

/** The preview paints on at most this many triangles (the splitter view's own budget). */
export const PAINT_PREVIEW_TRIANGLES = 1_500_000;
/** Triangles per drawn block; the blocks are what the picking tests first (bounding sphere). */
export const PAINT_CHUNK = 16_384;
/** A triangle is split into at most this many rows (k² pieces). */
const MAX_SPLIT = 48;

export interface PaintMesh {
  /** Triangle corners, 9 floats per triangle, model space (mm, Z up). */
  positions: Float32Array;
  /** Unit normal per triangle. */
  normals: Float32Array;
  centroids: Float32Array;
  /** Filament per triangle (1-based; 0 = none known). */
  colors: Uint8Array;
  count: number;
  /** Neighbours over shared edges as CSR: `adjacency[adjacencyStart[t] .. adjacencyStart[t + 1]]`. */
  adjacencyStart: Uint32Array;
  adjacency: Uint32Array;
  /** Triangles of the file as read (before splitting long edges). */
  sourceTriangles: number;
  /** Long edges could not be split as finely as wanted (budget reached). */
  coarse: boolean;
  box: Box;
}

/** The filament of every triangle of a mesh, from its colour ranges (index ranges) and the palette. */
function triangleFilaments(mesh: ParsedMesh, palette: GeometryColor[], fallback: number): Uint8Array {
  const count = mesh.index.length / 3;
  const out = new Uint8Array(count).fill(fallback);
  for (const group of mesh.groups ?? []) {
    if (group.colorIndex === null) continue;
    const filament = palette[group.colorIndex]?.filament ?? group.colorIndex + 1;
    const first = Math.floor(group.start / 3);
    const last = Math.min(count, Math.ceil((group.start + group.count) / 3));
    out.fill(Math.max(0, Math.min(255, filament)), first, last);
  }
  return out;
}

/** Interleaves the low 10 bits of three numbers (Morton order keeps near triangles together). */
function morton(x: number, y: number, z: number): number {
  const spread = (v: number) => {
    v &= 0x3ff;
    v = (v | (v << 16)) & 0x030000ff;
    v = (v | (v << 8)) & 0x0300f00f;
    v = (v | (v << 4)) & 0x030c30c3;
    v = (v | (v << 2)) & 0x09249249;
    return v;
  };
  return spread(x) | (spread(y) << 1) | (spread(z) << 2);
}

/**
 * Builds the paint mesh: all meshes as one soup in spatial order, long edges split into equal pieces
 * (each triangle into k² pieces) up to `budget` triangles, and the neighbours over shared edges.
 */
export function buildPaintMesh(meshes: ParsedMesh[], palette: GeometryColor[], options: { budget?: number; defaultFilament?: number; targetEdgeMm?: number } = {}): PaintMesh {
  const budget = Math.max(1, options.budget ?? PAINT_PREVIEW_TRIANGLES);
  const fallback = options.defaultFilament ?? palette.find(c => c.filament)?.filament ?? 1;
  // 1. The source triangles with welded corners (quantised positions), their filament and box.
  let sourceCount = 0;
  for (const mesh of meshes) sourceCount += mesh.index.length / 3;
  const corners = new Uint32Array(sourceCount * 3);
  const filament = new Uint8Array(sourceCount);
  const min: Vec3 = [Infinity, Infinity, Infinity];
  const max: Vec3 = [-Infinity, -Infinity, -Infinity];
  for (const mesh of meshes) for (let i = 0; i < mesh.position.length; i += 3) {
    for (let k = 0; k < 3; k++) { const v = mesh.position[i + k]; if (v < min[k]) min[k] = v; if (v > max[k]) max[k] = v; }
  }
  if (!sourceCount || !Number.isFinite(min[0])) {
    return { positions: new Float32Array(), normals: new Float32Array(), centroids: new Float32Array(), colors: new Uint8Array(), count: 0,
      adjacencyStart: new Uint32Array(1), adjacency: new Uint32Array(), sourceTriangles: 0, coarse: false, box: { min: [0, 0, 0], max: [0, 0, 0] } };
  }
  const diag = Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]) || 1;
  const quantum = diag * 1e-6;
  const vertexIds = new Map<string, number>();
  const points: number[] = [];
  let t = 0;
  for (const mesh of meshes) {
    const local = new Int32Array(mesh.position.length / 3).fill(-1);
    const fil = triangleFilaments(mesh, palette, fallback);
    for (let i = 0; i < mesh.index.length; i += 3, t++) {
      for (let c = 0; c < 3; c++) {
        const v = mesh.index[i + c];
        let id = local[v];
        if (id < 0) {
          const x = mesh.position[v * 3], y = mesh.position[v * 3 + 1], z = mesh.position[v * 3 + 2];
          const key = `${Math.round(x / quantum)},${Math.round(y / quantum)},${Math.round(z / quantum)}`;
          id = vertexIds.get(key) ?? -1;
          if (id < 0) { id = points.length / 3; vertexIds.set(key, id); points.push(x, y, z); }
          local[v] = id;
        }
        corners[t * 3 + c] = id;
      }
      filament[t] = fil[i / 3];
    }
  }
  const P = Float64Array.from(points);
  // 2. Spatial order of the source triangles (their pieces stay together, so a drawn block is compact).
  const size = [max[0] - min[0] || 1, max[1] - min[1] || 1, max[2] - min[2] || 1];
  const keys = new Float64Array(sourceCount);
  for (let s = 0; s < sourceCount; s++) {
    const c = [0, 1, 2].map(k => (P[corners[s * 3] * 3 + k] + P[corners[s * 3 + 1] * 3 + k] + P[corners[s * 3 + 2] * 3 + k]) / 3);
    keys[s] = morton(...(c.map((v, k) => Math.floor(((v - min[k]) / size[k]) * 1023)) as [number, number, number]));
  }
  const order = Uint32Array.from({ length: sourceCount }, (_, i) => i).sort((a, b) => keys[a] - keys[b] || a - b);
  // 3. How finely each triangle is split: edges of about `target` mm, within the budget.
  const longest = new Float64Array(sourceCount);
  for (let s = 0; s < sourceCount; s++) {
    let m = 0;
    for (let e = 0; e < 3; e++) {
      const a = corners[s * 3 + e] * 3, b = corners[s * 3 + ((e + 1) % 3)] * 3;
      m = Math.max(m, Math.hypot(P[a] - P[b], P[a + 1] - P[b + 1], P[a + 2] - P[b + 2]));
    }
    longest[s] = m;
  }
  let target = options.targetEdgeMm ?? diag / 250;
  const splits = new Uint8Array(sourceCount);
  let coarse = false;
  for (let round = 0; ; round++) {
    let total = 0;
    for (let s = 0; s < sourceCount; s++) {
      const k = Math.max(1, Math.min(MAX_SPLIT, Math.ceil(longest[s] / target - 1e-9)));
      splits[s] = k;
      total += k * k;
    }
    if (total <= budget) break;
    if (round > 40 || sourceCount >= budget) { splits.fill(1); coarse = sourceCount > 0 && longest.some(l => l > (options.targetEdgeMm ?? diag / 250)); break; }
    target *= Math.max(1.05, Math.sqrt(total / budget));
    coarse = true;
  }
  // 4. The pieces: barycentric grid P(i,j) = v0 + i/k (v1 - v0) + j/k (v2 - v0); "up" (i,j) for
  // i + j < k and "down" (i,j) for i + j < k - 1.
  let count = 0;
  const first = new Uint32Array(sourceCount + 1);
  for (let n = 0; n < sourceCount; n++) { first[n] = count; const k = splits[order[n]]; count += k * k; }
  first[sourceCount] = count;
  const positions = new Float32Array(count * 9);
  const colors = new Uint8Array(count);
  const upIndex = (k: number, i: number, j: number) => j * k - (j * (j - 1)) / 2 + i; // up triangles row by row
  const ups = (k: number) => (k * (k + 1)) / 2;
  const downIndex = (k: number, i: number, j: number) => ups(k) + j * (k - 1) - (j * (j - 1)) / 2 + i;
  for (let n = 0; n < sourceCount; n++) {
    const s = order[n];
    const k = splits[s];
    const a = corners[s * 3] * 3, b = corners[s * 3 + 1] * 3, c = corners[s * 3 + 2] * 3;
    const point = (i: number, j: number, out: Float32Array, at: number) => {
      for (let d = 0; d < 3; d++) out[at + d] = P[a + d] + (i / k) * (P[b + d] - P[a + d]) + (j / k) * (P[c + d] - P[a + d]);
    };
    const base = first[n];
    for (let j = 0; j < k; j++) for (let i = 0; i + j < k; i++) {
      const at = (base + upIndex(k, i, j)) * 9;
      point(i, j, positions, at); point(i + 1, j, positions, at + 3); point(i, j + 1, positions, at + 6);
      if (i + j < k - 1) {
        const dn = (base + downIndex(k, i, j)) * 9;
        point(i + 1, j, positions, dn); point(i + 1, j + 1, positions, dn + 3); point(i, j + 1, positions, dn + 6);
      }
    }
    colors.fill(filament[s], base, base + k * k);
  }
  // 4b. One normal per source triangle, in double precision: its pieces lie in one plane, and a normal
  // from their rounded single-precision corners would wobble on slivers (a smart fill then leaks
  // through a sharp step that the engine, which works on the source triangles, stops at).
  const sourceNormal = new Float64Array(sourceCount * 3);
  for (let s = 0; s < sourceCount; s++) {
    const a = corners[s * 3] * 3, b = corners[s * 3 + 1] * 3, c = corners[s * 3 + 2] * 3;
    const ux = P[b] - P[a], uy = P[b + 1] - P[a + 1], uz = P[b + 2] - P[a + 2];
    const vx = P[c] - P[a], vy = P[c + 1] - P[a + 1], vz = P[c + 2] - P[a + 2];
    const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const len = Math.hypot(nx, ny, nz);
    if (len > 0) { sourceNormal[s * 3] = nx / len; sourceNormal[s * 3 + 1] = ny / len; sourceNormal[s * 3 + 2] = nz / len; }
  }
  // 5. Neighbours: inside a source triangle from the grid, across its edges by overlapping pieces.
  const pairs: number[] = [];
  for (let n = 0; n < sourceCount; n++) {
    const k = splits[order[n]];
    const base = first[n];
    for (let j = 0; j < k; j++) for (let i = 0; i + j < k; i++) {
      const up = base + upIndex(k, i, j);
      if (j > 0) pairs.push(up, base + downIndex(k, i, j - 1));
      if (i + j < k - 1) pairs.push(up, base + downIndex(k, i, j));
      if (i > 0) pairs.push(up, base + downIndex(k, i - 1, j));
    }
  }
  // The pieces along source edge e (0: v0→v1, 1: v1→v2, 2: v2→v0), in order from its first corner.
  const edgePiece = (n: number, e: number, m: number) => {
    const k = splits[order[n]];
    const base = first[n];
    if (e === 0) return base + upIndex(k, m, 0);
    if (e === 1) return base + upIndex(k, k - 1 - m, m);
    return base + upIndex(k, 0, k - 1 - m);
  };
  const edges = new Map<number, { n: number; e: number; flip: boolean }[]>();
  const vertexCount = P.length / 3;
  for (let n = 0; n < sourceCount; n++) {
    const s = order[n];
    for (let e = 0; e < 3; e++) {
      const u = corners[s * 3 + e], v = corners[s * 3 + ((e + 1) % 3)];
      if (u === v) continue;
      const key = Math.min(u, v) * vertexCount + Math.max(u, v);
      const list = edges.get(key);
      const entry = { n, e, flip: u > v };
      if (list) list.push(entry); else edges.set(key, [entry]);
    }
  }
  for (const list of edges.values()) {
    for (let x = 0; x < list.length; x++) for (let y = x + 1; y < list.length; y++) {
      const A = list[x], B = list[y];
      const ka = splits[order[A.n]], kb = splits[order[B.n]];
      // Walk both edges from the lower corner; connect pieces whose intervals overlap.
      const at = (entry: typeof A, k: number, m: number) => edgePiece(entry.n, entry.e, entry.flip ? k - 1 - m : m);
      let ma = 0, mb = 0;
      while (ma < ka && mb < kb) {
        pairs.push(at(A, ka, ma), at(B, kb, mb));
        if ((ma + 1) / ka < (mb + 1) / kb - 1e-12) ma++;
        else if ((mb + 1) / kb < (ma + 1) / ka - 1e-12) mb++;
        else { ma++; mb++; }
      }
    }
  }
  const degree = new Uint32Array(count + 1);
  for (let p = 0; p < pairs.length; p += 2) { degree[pairs[p]]++; degree[pairs[p + 1]]++; }
  const adjacencyStart = new Uint32Array(count + 1);
  for (let i = 0; i < count; i++) adjacencyStart[i + 1] = adjacencyStart[i] + degree[i];
  const fillAt = adjacencyStart.slice(0, count);
  const adjacency = new Uint32Array(adjacencyStart[count]);
  for (let p = 0; p < pairs.length; p += 2) {
    const a = pairs[p], b = pairs[p + 1];
    adjacency[fillAt[a]++] = b;
    adjacency[fillAt[b]++] = a;
  }
  // 6. Normals (of the source triangle; none for a triangle without area) and centres.
  const normals = new Float32Array(count * 3);
  const centroids = new Float32Array(count * 3);
  for (let n = 0; n < sourceCount; n++) {
    const s = order[n];
    for (let i = first[n]; i < first[n + 1]; i++) {
      normals[i * 3] = sourceNormal[s * 3]; normals[i * 3 + 1] = sourceNormal[s * 3 + 1]; normals[i * 3 + 2] = sourceNormal[s * 3 + 2];
    }
  }
  for (let i = 0; i < count; i++) {
    const o = i * 9;
    for (let d = 0; d < 3; d++) centroids[i * 3 + d] = (positions[o + d] + positions[o + 3 + d] + positions[o + 6 + d]) / 3;
  }
  return { positions, normals, centroids, colors, count, adjacencyStart, adjacency, sourceTriangles: sourceCount, coarse, box: { min, max } };
}

// ---------------------------------------------------------------------------------------------
// Strokes: what the user did, in the form the engine takes (`paint_apply`).

export type PaintMode = 'brush' | 'bucket' | 'smart' | 'height_range';
export type PaintStroke =
  | { mode: 'brush'; color: number; radiusMm: number; path: Vec3[]; normal?: Vec3 }
  | { mode: 'bucket'; color: number; seed: Vec3; normal?: Vec3 }
  | { mode: 'smart'; color: number; seed: Vec3; normal?: Vec3; maxEdgeAngleDeg: number }
  | { mode: 'height_range'; color: number; zMinMm: number; zMaxMm: number };

/** Limits of one `paint_apply` request (the engine checks the same). */
export const MAX_STROKES = 5_000;
export const MAX_PATH_POINTS = 4_096;
export const MAX_TOTAL_POINTS = 50_000;

/** One change of the preview: the triangles that changed and their colour before. */
export interface PaintChange { triangles: Uint32Array; before: Uint8Array; color: number }

function changeOf(mesh: PaintMesh, triangles: number[], color: number): PaintChange {
  const list = Uint32Array.from(triangles.filter(t => mesh.colors[t] !== color));
  const before = new Uint8Array(list.length);
  for (let i = 0; i < list.length; i++) { before[i] = mesh.colors[list[i]]; mesh.colors[list[i]] = color; }
  return { triangles: list, before, color };
}

export function undoChange(mesh: PaintMesh, change: PaintChange) {
  for (let i = 0; i < change.triangles.length; i++) mesh.colors[change.triangles[i]] = change.before[i];
}

export function redoChange(mesh: PaintMesh, change: PaintChange) {
  for (let i = 0; i < change.triangles.length; i++) mesh.colors[change.triangles[i]] = change.color;
}

/** Squared distance from a point to the segment a–b. */
function segmentDistance2(px: number, py: number, pz: number, a: Vec3, b: Vec3): number {
  const dx = b[0] - a[0], dy = b[1] - a[1], dz = b[2] - a[2];
  const len2 = dx * dx + dy * dy + dz * dz;
  let s = len2 > 0 ? ((px - a[0]) * dx + (py - a[1]) * dy + (pz - a[2]) * dz) / len2 : 0;
  s = Math.max(0, Math.min(1, s));
  const x = a[0] + s * dx - px, y = a[1] + s * dy - py, z = a[2] + s * dz - pz;
  return x * x + y * y + z * z;
}

function pathDistance2(mesh: PaintMesh, t: number, path: Vec3[]): number {
  const x = mesh.centroids[t * 3], y = mesh.centroids[t * 3 + 1], z = mesh.centroids[t * 3 + 2];
  if (path.length === 1) return segmentDistance2(x, y, z, path[0], path[0]);
  let best = Infinity;
  for (let i = 0; i + 1 < path.length; i++) best = Math.min(best, segmentDistance2(x, y, z, path[i], path[i + 1]));
  return best;
}

/** Largest distance of a corner from the centre: a triangle reaches into the brush up to this far. */
function reach(mesh: PaintMesh, t: number): number {
  let r = 0;
  for (let c = 0; c < 3; c++) {
    const o = t * 9 + c * 3;
    r = Math.max(r, Math.hypot(mesh.positions[o] - mesh.centroids[t * 3], mesh.positions[o + 1] - mesh.centroids[t * 3 + 1], mesh.positions[o + 2] - mesh.centroids[t * 3 + 2]));
  }
  return r;
}

/**
 * A brush along `path` (one point = a dab): the triangles connected over the surface to the `seeds`
 * (the triangles under the pointer) whose centre lies within `radius`.
 */
export function paintBrush(mesh: PaintMesh, seeds: number[], path: Vec3[], radius: number, color: number): PaintChange {
  const r2 = radius * radius;
  const seen = new Set<number>();
  const hit: number[] = [];
  const stack: number[] = [];
  for (const s of seeds) if (s >= 0 && s < mesh.count && !seen.has(s)) { seen.add(s); stack.push(s); }
  while (stack.length) {
    const t = stack.pop()!;
    const d2 = pathDistance2(mesh, t, path);
    if (d2 <= r2) hit.push(t);
    // Walk on while the triangle still reaches into the brush.
    const limit = radius + reach(mesh, t);
    if (d2 > limit * limit) continue;
    for (let a = mesh.adjacencyStart[t]; a < mesh.adjacencyStart[t + 1]; a++) {
      const n = mesh.adjacency[a];
      if (!seen.has(n)) { seen.add(n); stack.push(n); }
    }
  }
  return changeOf(mesh, hit, color);
}

/** The connected region around `seed`: the whole component, same colour (bucket) or up to sharp edges (smart). */
export function fillRegion(mesh: PaintMesh, seed: number, rule: { sameColor: true } | { maxEdgeAngleDeg: number } | { connected: true }): number[] {
  if (seed < 0 || seed >= mesh.count) return [];
  const inside = new Uint8Array(mesh.count);
  inside[seed] = 1;
  const stack = [seed];
  const out: number[] = [];
  const seedColor = mesh.colors[seed];
  const cos = 'maxEdgeAngleDeg' in rule ? Math.cos((rule.maxEdgeAngleDeg * Math.PI) / 180) - 1e-9 : -2;
  while (stack.length) {
    const t = stack.pop()!;
    out.push(t);
    for (let a = mesh.adjacencyStart[t]; a < mesh.adjacencyStart[t + 1]; a++) {
      const n = mesh.adjacency[a];
      if (inside[n]) continue;
      if ('sameColor' in rule) { if (mesh.colors[n] !== seedColor) continue; }
      else if ('maxEdgeAngleDeg' in rule) {
        const dot = mesh.normals[t * 3] * mesh.normals[n * 3] + mesh.normals[t * 3 + 1] * mesh.normals[n * 3 + 1] + mesh.normals[t * 3 + 2] * mesh.normals[n * 3 + 2];
        if (dot < cos) continue;
      }
      inside[n] = 1;
      stack.push(n);
    }
  }
  if ('maxEdgeAngleDeg' in rule) fillEnclosed(mesh, inside, out);
  return out;
}

/** What a smart fill closes: areas it encloses completely, below this size in mm² (as the engine does). */
export const SMART_ENCLOSED_MM2 = 2;

function pieceArea(mesh: PaintMesh, t: number): number {
  const p = mesh.positions, o = t * 9;
  const ux = p[o + 3] - p[o], uy = p[o + 4] - p[o + 1], uz = p[o + 5] - p[o + 2];
  const vx = p[o + 6] - p[o], vy = p[o + 7] - p[o + 1], vz = p[o + 8] - p[o + 2];
  return 0.5 * Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
}

/**
 * Adds the crumbs next to the region that it encloses completely (behind a tiny step or a sliver), so no
 * pinholes of the old colour stay inside the painted area. An area at an open edge is not enclosed.
 */
function fillEnclosed(mesh: PaintMesh, inside: Uint8Array, out: number[]) {
  // Search that reached each piece (0 = none); areas that were too large keep their mark.
  const mark = new Uint32Array(mesh.count);
  let search = 0;
  const regionEnd = out.length;
  for (let r = 0; r < regionEnd; r++) {
    const t = out[r];
    for (let a = mesh.adjacencyStart[t]; a < mesh.adjacencyStart[t + 1]; a++) {
      const start = mesh.adjacency[a];
      if (inside[start] || mark[start]) continue;
      search++;
      const found = [start];
      mark[start] = search;
      let area = 0, enclosed = true;
      for (let next = 0; next < found.length; next++) {
        const cur = found[next];
        area += pieceArea(mesh, cur);
        if (area >= SMART_ENCLOSED_MM2 || found.length > 100_000) { enclosed = false; break; }
        // A piece at an open edge has fewer than three neighbours.
        if (mesh.adjacencyStart[cur + 1] - mesh.adjacencyStart[cur] < 3) enclosed = false;
        for (let b = mesh.adjacencyStart[cur]; b < mesh.adjacencyStart[cur + 1]; b++) {
          const nb = mesh.adjacency[b];
          if (inside[nb] || mark[nb] === search) continue;
          if (mark[nb]) enclosed = false;
          else { mark[nb] = search; found.push(nb); }
        }
      }
      if (enclosed) for (const f of found) { inside[f] = 1; out.push(f); }
    }
  }
}

export function paintFill(mesh: PaintMesh, seed: number, color: number, rule: { sameColor: true } | { maxEdgeAngleDeg: number }): PaintChange {
  return changeOf(mesh, fillRegion(mesh, seed, rule), color);
}

/** Every triangle whose centre lies between the two heights. */
export function paintHeightBand(mesh: PaintMesh, zMin: number, zMax: number, color: number): PaintChange {
  const hit: number[] = [];
  for (let t = 0; t < mesh.count; t++) {
    const z = mesh.centroids[t * 3 + 2];
    if (z >= zMin && z <= zMax) hit.push(t);
  }
  return changeOf(mesh, hit, color);
}

/** Rounds to 0.001 mm: the request stays small and the engine gets what the preview used. */
const round3 = (v: number) => Math.round(v * 1000) / 1000;
export const roundPoint = (p: Vec3): Vec3 => [round3(p[0]), round3(p[1]), round3(p[2])];

/** Adds a point to a stroke path unless it is closer than a quarter radius to the last one. */
export function extendPath(path: Vec3[], point: Vec3, radius: number): boolean {
  const last = path[path.length - 1];
  if (last && Math.hypot(point[0] - last[0], point[1] - last[1], point[2] - last[2]) < radius / 4) return false;
  if (path.length >= MAX_PATH_POINTS) return false;
  path.push(roundPoint(point));
  return true;
}

/** Whether a list of strokes fits into one request. */
export function strokesFit(strokes: PaintStroke[]): boolean {
  if (strokes.length > MAX_STROKES) return false;
  let points = 0;
  for (const s of strokes) points += s.mode === 'brush' ? s.path.length : 1;
  return points <= MAX_TOTAL_POINTS;
}

/** `#RRGGBB` of a colour as three bytes (sRGB). */
export function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})/i.exec(hex);
  if (!m) return [200, 200, 200];
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}
