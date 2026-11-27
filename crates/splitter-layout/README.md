# splitter-layout

Size, position, lay-flat and bed packing ("Größe, Position, Kopien", phase 8a of the
model splitter). Pure Rust library, no UI, deterministic, `#![forbid(unsafe_code)]`.
Works on `splitter_mesh::Mesh` (mm, Z up, outward triangles).

## API

### Transformations (`transform`, `math`)
Every operation returns `Transformed { matrix: Mat4, mesh: Mesh }`; `Transformed::then`
chains operations and multiplies the matrices. `apply(mesh, &Mat4)` flips the winding
for mirroring matrices, so volumes stay positive.

| Function | Purpose |
|---|---|
| `translate(mesh, [dx,dy,dz])` | move |
| `rotate(mesh, Rotation, Pivot)` | `Rotation::EulerDeg([x,y,z])` (extrinsic X, then Y, then Z), `AxisAngleDeg{axis,deg}`, `Quaternion(Quat)` |
| `scale(mesh, Scale, Pivot)` | `Uniform`, `PerAxis`, `PercentUniform`, `PercentPerAxis`, `ToSize{axis, Length::Mm/Cm, uniform}`, `ToDimensions([Option<Length>;3])`, `FitInto([Length;3])` |
| `mirror(mesh, Axis, Pivot)` | mirror on the plane through the pivot |
| `drop_to_bed(mesh)` | Z-min = 0 |
| `center_xy(mesh, [x,y])`, `center_on_bed` | centre the bounding box (and drop) |
| `*_matrix` variants | matrix only, for a UI that accumulates |

`Pivot`: `Origin`, `BoxCenter`, `BoxBottomCenter` (stays on the bed while scaling), `Point`.
`Mat4` (row-major, column vectors) has `to_column_major()` (three.js) and `to_3mf()`
(12 values of the 3MF `transform` attribute).

### Lay flat (`layflat`)
* `lay_flat_on_triangle(mesh, tri)` / `lay_flat_on_normal(mesh, n)`: the chosen face is put on the bed (rotation about the box centre, then Z-min = 0).
* `coplanar_region(mesh, tri, tol_deg)`: edge-connected flat region of a face (for highlighting).
* `rest_candidates(mesh, &RestOptions)`: automatic resting faces, best first. Candidates are the largest groups of equally oriented triangles (1° bins) that lie on the outer support plane. Each has `contact_area`, `overhang_area` (faces steeper than `support_angle_deg`, default 45° from vertical), `height`, `stable` (centre of mass inside the contact hull), `score` and `matrix`. Weights: `RestWeights::default()` (balanced), `largest_face()`, `least_overhang()`.
* `best_rest(mesh, opts)`: candidate + applied mesh.

### Packing (`pack`)
`pack(&[PackItem{mesh, count: Count::Exact(n) | Count::Fill}], &Bed, &PackOptions) -> PackResult`

* `Bed { shape: Rect | Circle | Polygon, exclusions: Vec<Zone>, max_height }`, `Zone` = rectangle, circle or polygon; helpers `Bed::rect(w,d,h)`, `Bed::circle(r,h)` (centre at 0,0).
* `PackOptions`: `spacing` (gap between models, default 2 mm), `edge_margin` (to bed edge and exclusion zones, 1 mm), `resolution` (raster cell, 0.5 mm), `rotation_step_deg` (`Some(90)`; `None` = no rotation), `max_plates` (1), `footprint` (`Exact` shadow, concave parts interlock, or `ConvexHull`), `threads` (0 = cores, max 10), `max_fill`.
* Result: `placements` (item, copy, plate, rotation, `matrix` mesh → plate coordinates, Z = 0 on the bed), `plates` (parts, footprint area, usable area, utilisation), `unplaced` (`TooTall`, `TooLarge`, `NoSpace`, `EmptyMesh`).
* Order: `Exact` items largest first, then `Fill` items round robin until nothing fits on the allowed plates. New plates are opened when a part fits nowhere.
* `verify::verify_packing(...)`: exact, raster-independent geometric check (on bed, height, inside bed minus margin, exclusion distance, pairwise spacing). Quadratic in the triangles of neighbouring parts: meant for tests and small meshes.

### Algorithm
Footprints (shadow = union of all projected triangles, or its convex hull) are rasterised
**conservatively** per allowed rotation (a cell is set if the shape touches it), in parallel.
The plate raster blocks everything outside the usable bed (whole cell must lie inside
bed minus margin), exclusion zones grown by the margin, and every placed footprint grown
by the spacing (exact Minkowski dilation for square cells). Placement is bottom-left
(lowest top edge, then leftmost, then rotation index) with 64-bit word collision tests,
run skipping and a resume position per item/rotation (the plate only fills up, so earlier
positions stay blocked). Because every raster is conservative, a raster without collisions
means the real geometry keeps the distances; the cost is at most about one cell of extra
gap. Deterministic: same result for 1 or 10 threads (tested).

## Limits
* Packing is greedy bottom-left, not optimal nesting; free rotation only in steps.
* Raster granularity: the gap can grow by up to ~1 cell (0.5 mm default) per side; small resolutions cost time quadratically.
* Utilisation figures count raster cells (upper bound of the true shadow area).
* Parts are only rotated about Z when packing; their orientation (lay flat) is chosen before.
* The skip heuristic may miss positions inside holes of a footprint row (still valid, only less dense).
* Rest candidates need real flat faces; for organic models without flat areas the list may be empty (`NoFlatFace`) — then use `lay_flat_on_triangle` or a fixed orientation.
* `testshapes` holds a few shapes for the benchmark/property tests; reference models come from `splitter-testkit` (tests/testkit_models.rs).
* `splitter_layout::Mat4` has the same layout/convention as `splitter_mesh::Mat4`; `From` conversions exist both ways (could be merged into one type later).

## Dependencies and licences
* `splitter-mesh` (workspace, MIT)
* `rayon` 1.x — MIT OR Apache-2.0 (parallel footprints, candidates, rotations)
* dev: `proptest` 1.x — MIT OR Apache-2.0, `splitter-testkit` (workspace, MIT)

## Measurements (ObiWan, 10 threads, bed 256x256 mm, spacing 2 mm, margin 1 mm, res 0.5 mm, 26.11.2026)
Utilisation = rasterised footprint area / usable bed area.

| Case | Time | Result |
|---|---|---|
| 300 mixed synthetic parts (boxes, L, cylinders), rot 90° | 0.04 s | 4 plates, 80.7 / 77.0 / 68.3 / 46.5 % |
| same, rot 15° | 0.14 s | 4 plates, 80.7 / 77.4 / 64.8 / 51.1 % |
| 600 mixed parts, rot 90° | 0.05 s | 8 plates, first seven 61–84 % |
| Fill cube 20 mm | 0.003 s | 121 (= ideal 11 x 11), 78.8 % |
| Fill L 40x40x8, exact / convex hull / no rotation | 0.003 s | 53 / 35 / 36 parts (interlocking works) |
| 2.0 M-triangle synthetic block: best_rest / fill rot 90 / rot 15 | 0.37 / 0.10 / 0.41 s | |
| Real STL (copies, read-only from the collection), fill rot 15°: knob 7k tris | 0.015 s | 203 parts, 63 % |
| stand drawer 140k / foot 150k / Bender body 226k | 0.05 / 0.07 / 0.08 s | 9 / 7 / 5 parts, 54 / 55 / 42 % |
| MF armor 465k / MF fuselage 852k / crochet ghost 2.24 M tris | 0.11 / 0.23 / 0.54 s | 23 / 4 / 10 parts, 67 / 42 / 57 % |
| 9 real models x 4, rot 45°, multi-plate | 0.38 s | 36 parts on 4 plates, 50–61 % |
| rest_candidates on real models (7k–2.24 M tris) | 0.002–0.21 s | flat bottom found first on all tested models |

Exact verification (`verify_packing`) of real packings: knob and Sette cover, 8 copies each, 0 violations.
Reproduce: `cargo run --release -p splitter-layout --example bench -- --threads 10 a.stl b.stl`.
