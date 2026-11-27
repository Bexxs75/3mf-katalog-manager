# splitter-repair

Mesh check, repair, simplification and voxel rebuild for the model splitter
(phase 6, "Prüfen, Reparieren, Vereinfachen"). Pure Rust library, no `unsafe`,
no dependency on Tauri or `katalog-core`. All functions take a
`splitter_mesh::Mesh` by reference and return a new mesh plus a report; the input is
never modified, so a caller can always throw a result away.

## API

```rust
use splitter_repair::*;

// 1. Check: counts + sample positions (for highlighting in the viewer)
let report: CheckReport = check(&mesh, &CheckOptions::default());
report.watertight; report.holes; report.flipped_faces; report.parts; …

// 2. Repair with step log and before/after assessment
let res = repair(&mesh, &RepairOptions {
    fill_holes: HoleFill::Small { max_edges: 100, max_length: None }, // or All / None
    min_part_volume: Some(1.0),      // mm³, optional
    min_part_percent: Some(0.1),     // % of total volume, optional
    ..Default::default()
});
res.mesh; res.before; res.after; res.steps; res.assessment.risky;

// 3. Simplify ("keep N % of the triangles")
let s = simplify(&mesh, &SimplifyOptions { keep_ratio: 0.25, ..Default::default() });
s.report.hausdorff; // two-sided, vertex-sampled estimate in mm

// 4. Rebuild with voxels (meshes that cannot be repaired locally)
let v = voxel_remesh(&mesh, &VoxelOptions { voxel_size: Some(0.3), close_gaps: 1.0, ..Default::default() })?;
```

Feature `serde`: `Serialize` for all options and reports (sidecar JSON protocol).

### Check (`check`)
Welds with `weld_tolerance` (default 1e-5 mm; `< 0` = use the mesh's own indices) and
reports: triangles/vertices, merged duplicate vertices, area, signed volume, bounding box;
zero-area triangles, needles (quality < 0.01), duplicate faces; open edges and holes
(boundary loops with edge count, length, centre, outline); non-manifold edges and vertices;
orientation conflicts, flipped faces (triangles disagreeing with a consistent *outward*
orientation, nesting-aware), inside-out parts, non-orientable spots; loose parts with
triangle count, volume, area, box, closed flag; coarse self-intersections (BVH, pairs of
non-adjacent triangles whose edges pierce each other); `watertight`.

### Repair (`repair`)
Steps, each logged in `steps`:
1. **weld** (tolerance, max vertex shift reported)
2. **degenerate**: repeated-index and zero-area triangles; collinear slivers whose middle
   corner sits on the neighbour's edge (T-junction) split that neighbour instead of
   leaving a crack; nearly coincident corners are merged
3. **duplicates**: same orientation → one kept; opposite pairs (inner double wall between
   two touching solids) → both removed
4. **nonmanifold**: faces around an edge with > 2 uses are paired geometrically (each face
   with the next one on its inner side), then every vertex is split into one copy per
   triangle fan → manifold (touching copies stay geometrically in place)
5. **orientation**: BFS for consistency per part (majority kept)
6. **holes**: boundary loops → minimum-area DP triangulation (≤ 160 edges) with penalty
   for folded triangles; quality check (no folds, not strongly warped) for `Small`, centre
   fan for big loops in `All` mode; colours from the neighbour across the loop edge, else the
   loop's majority colour
7. **outward**: top-level parts with negative volume are turned outward; nested parts
   (all of 4 sample points inside another closed part, ray parity) follow their innermost
   container, so voids stay voids. A positive part inside another is left alone (embedded
   solid or mis-oriented void cannot be told apart); merely overlapping parts are not nested
8. **small_parts**: remove parts below mm³ / % thresholds
9. **self-intersections** (`self_intersections`, default `Keep`): `Union` merges the
   closed parts with a `UnionKernel` passed to `repair_with` (meant for the
   `splitter-kernel` kernel / Manifold), `Voxel(opts)` rebuilds with voxels,
   `UnionThenVoxel(opts)` tries the union and falls back to voxels if intersections remain.
Hole patches never reuse an existing edge as a diagonal (fallback: centre fan).
`assessment`: volume before/after and change in %, bbox change, triangles added/removed,
holes filled/skipped, parts removed, `watertight_after`, `risky` + notes.

### Simplify (`simplify`)
Garland–Heckbert quadric edge collapse. Mesh borders and colour borders get perpendicular
penalty quadrics; edges between two border vertices that are not border edges are never
collapsed (colour regions keep their topology). Rejected: link-condition violations,
normal changes > 60°, new slivers, fold-overs, closed parts losing more than 25 % volume
in one step or changing sign. Optional `max_error` (mm) stops early, `lock_border` keeps
border vertices fixed. Deterministic: quadrics/costs/measurement parallel (rayon), the
collapse loop sequential with a total order.

### Voxel rebuild (`voxel_remesh`)
Narrow-band unsigned distance (BVH, parallel per 8³ block) → flood fill of the outside from
the grid border, blocked within τ = 0.505·h + `close_gaps` → morphological closing
(exact Euclidean distance transform, outside grown back by τ: walls return to their
place, gaps narrower than ≈ 2τ stay closed) → marching tetrahedra (Kuhn split; closed,
consistently oriented manifold) → optional projection onto the input surface (only along
the normal, max. 2 voxels, 95 %; flips are undone stepwise) → colours from the nearest
input triangle. Inner junk, flipped faces and self-intersections are ignored by design.
Memory: grid buffers ≈ 9 bytes per node, bounded by `max_memory_mb` (voxel size is
coarsened and `coarsened` set).

## Measurements (ObiWan, release)

1 M triangles (`splitter_testkit::large::large_torus_1m_painted`):

| step | time | result |
|---|---|---|
| check incl. self-intersection (6 threads) | 0.7 s | watertight, 0 intersections |
| repair: STL soup + 2000 holes + 5000 flips (6 threads) | 3.1 s | watertight, 2000 holes filled, volume deviation 5e-13 % |
| simplify keep 50 % | 1.9 s | Hausdorff 0.0007 mm, watertight, both colours |
| simplify keep 10 % | 5.3 s | Hausdorff 0.0055 mm, volume −0.007 % |
| simplify keep 2 % | 5.1 s | Hausdorff 0.036 mm, volume −0.04 % |
| voxel 256 (h = 0.51 mm) | 0.6 s | watertight, volume +1.0 %, mean dev. 0.07 mm, 1.0 M tris |
| voxel 512 (h = 0.25 mm) | 2.0 s | watertight, volume +0.5 %, mean dev. 0.036 mm, 4.1 M tris, peak RSS 1.3 GB |

(simplify/voxel rows: 10 threads; simplify 6 threads: 1.1 s / 3.1 s / 3.4 s.)

Real files: 412 .3mf files < 40 MB of the user's collection (copies), every `<mesh>` as one
object: **4941 objects, 247 M triangles**, 6 threads.

| | count |
|---|---|
| watertight before | 4534 |
| broken before | 407 |
| watertight after `repair` (defaults) | 4861 (327 of 407 rescued = 80.3 %) |
| rest rebuilt watertight with `voxel_remesh` (res. 128) | 69 of 80 |
| not rescued | 11 — all 4–8-triangle flat scraps that repair reduces to nothing |
| volume change on objects that were already watertight | max 5e-12 % |
| `risky` assessments | 80 |
| simplify to 50 %, Hausdorff / bbox diagonal (2083 objects) | median 0.010 %, p95 0.076 %, max 4.1 % |
| time | check 411 s, repair 1017 s in total; peak RSS 2.0 GB |

Earlier runs found two bugs fixed since: interleaved non-manifold fans (bodies touching
along an edge, now paired per sheet) and overlapping parts treated as nested (volume
−94 %, now conservative orientation rule).
Reproduce: `RAYON_NUM_THREADS=10 cargo run --release -p splitter-repair --example bench -- large`
and `… --example bench -- files <dir>`.

## Limits

- Self-intersection test is coarse (coplanar overlaps ignored). Resolving them needs a
  union kernel (not part of this crate; adapter to `splitter-kernel` still to be written)
  or the voxel rebuild.
- Hole filling: no refinement/fairing of the patch (flat minimum-area patch); loops that
  are open chains (e.g. around unresolved non-manifold spots) are not filled.
- Non-manifold splitting keeps touching copies at the same position (fine for slicers,
  but geometrically still touching).
- Simplify: the collapse loop is single-threaded (deterministic); Hausdorff value is a
  vertex-sampled estimate (≤ 200 k samples per side), not an exact bound.
- Voxel rebuild: sharp edges are chamfered by about one voxel; output has many triangles
  (simplify afterwards); detail thinner than ~1 voxel is lost or thickened.
- Topology helpers (`topo`) are internal; `splitter-mesh::Topology` lacks the geometric
  pairing of non-manifold fans this crate needs.

## Dependencies and licences

| crate | use | licence |
|---|---|---|
| splitter-mesh | core mesh type, STL reading in the bench | MIT (workspace) |
| rayon | parallelism | MIT OR Apache-2.0 |
| serde (optional) | report serialisation | MIT OR Apache-2.0 |
| dev: splitter-testkit | reference models, strategies | MIT (workspace) |
| dev: proptest | property tests | MIT OR Apache-2.0 |
| dev: zip, quick-xml | 3MF reading in the bench example | MIT / MIT |
