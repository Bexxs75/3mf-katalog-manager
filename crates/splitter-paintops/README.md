# splitter-paintops

Pure Rust painting and colour-boundary smoothing on `splitter_mesh::Mesh`.
Coordinates and brush radii are in mm, Z is up, `tri_attr` holds one `u32`
colour ID per triangle (0 = unpainted). Palette creation and RGB/material
mapping belong to the caller. No UI, file writes, network, or unsafe code in
the library.

## API

`Session` owns the mesh, caches topology and records undo/redo automatically:

```rust
use splitter_paintops::{models, Brush, FillOptions, HeightBand, Session,
    SmoothOptions};

let mut session = Session::new(models::jagged_sphere(20.0, 3, [0.3, 0.2, 1.0]));
session.fill(0, 3, &FillOptions::same_color());
session.brush(&Brush::dab([20.0, 0.0, 0.0], 4.0, 7).fine());
session.height_band(&HeightBand::relative(0.4, 0.6, 2));
session.brush(&Brush::dab([20.0, 0.0, 0.0], 2.0, 0).eraser());
let report = session.smooth_boundaries(&SmoothOptions::default()).unwrap();
session.undo().unwrap();
session.redo().unwrap();
let mesh = session.into_mesh();
```

Low-level operations return `Edit`; `edit.revert(&mut mesh)` returns the
inverse edit for redo. `History` offers stacks. Edits must be applied in order
to the same mesh; the mismatch check checks counts, not mesh identity or all
contents. Empty edits do not clear redo. Missing triangle attributes are
normalised to zero before recording, so undo restores colour semantics but
does not restore an originally empty attribute vector.

| Operation | Options / behaviour |
| --- | --- |
| `select_region`, `fill` | Edge-connected region from a seed; `same_color`, `smooth_patch`, `plane`, optional seed-colour restriction |
| `paint_triangles` | Explicit triangle selection; use colour 0 to erase |
| `brush` | `Brush::dab` or `stroke`; radius (not diameter); whole triangles by default, `.fine()` splits the rim |
| `Brush::on_surface` | Restrict to connectivity from hit triangles within the spatial brush radius |
| `height_band` | `HeightBand::mm` or `relative` (fractions of bounding-box height); exact planar cuts by default, `.coarse()` uses triangle centres |
| Eraser | `Brush::eraser`, `HeightBand::eraser`, or fill with `UNPAINTED` |
| `smooth_boundaries` | Returns `(Edit, SmoothReport)` or `SmoothError::InvalidOptions` |
| `measure` | Area by colour, total surface, signed volume, edge topology, boundary length and turning |

Low-level `fill`/`brush` require a `Topology` built from the current mesh.
Rebuild it after operations that split triangles, undo or redo; `Session`
handles this. Use valid finite indexed meshes, consistently oriented and
welded at shared edges. The algorithms do not repair arbitrary input meshes.
Attributes represent colour IDs only; external per-triangle metadata needs
its own mapping when triangles split.

## Smoothing

Boundary chains are smoothed with Laplace (default) or Taubin, then cut into
the original surface. Shared edges are split on both incident triangles;
original vertex positions remain unchanged. A strip offset balances colour
areas. Taubin alternates `lambda` and `mu` steps to reduce curve shrinkage;
`preserve_area` is enabled for both methods by default.

- `Band::Mm` or `PercentOfDiagonal` controls the strip width on each side
  (default 2% of the bounding-box diagonal).
- `Selection::Stroke { points, radius_mm }` selects near a click or polyline;
  `pairs` restricts colour pairs.
- Default step factors: `lambda=0.5`, `mu=-0.53`; automatic iterations 30–400.
  Boundary displacement is capped at 0.8 times the band before area balancing.
- Refinement defaults to half the band. `max_edge_mm=Some(INFINITY)` disables
  it. `snap=0.02` avoids cuts extremely close to existing vertices.
- Junctions, endpoints, creases above 30 degrees and stretches without enough
  zigzag remain fixed by default. `min_zigzag_deg=None` also rounds corners.
- `SmoothReport` records per-chain areas, offsets, movement, cut counts and
  deviation from the target curve. Measure the final mesh for final boundary
  length: `ChainReport::length_smoothed_mm` describes the intermediate curve.

### Numerical limits

This is a local floating-point method, not an exact global optimisation.
The offset is bounded; snapping, fixed junctions and the guard against
recolouring disconnected regions can prevent exact area balance. No universal
strict decrease of length or turning is promised for every mesh/selection
(an already straight or unselected boundary must remain unchanged).
`preserve_area=false` explicitly disables balancing. Taubin alone is not an
exact area constraint.

The generated jagged-sphere property test requires relative area error below
`1e-6` per colour and decreased length/turning for jagged inputs, with both
methods. Random multi-colour and optional real samples allow colour-area
error of `2e-3` of the **whole surface** per colour; this is a test tolerance,
not a guarantee for arbitrary models or a relative bound for tiny islands.
Surface and volume preservation tests use `1e-9` relative error. Edge manifold
checks do not prove absence of self-intersections or non-manifold vertex fans.
Determinism is tested by exact equality on the same build/input, not across
different architectures or compiler versions.

Brush strokes use spatial distances, not geodesic distance. A spherical
brush can paint the opposite side of a thin wall; use `on_surface` to restrict
connectivity. Fine strokes test path points and triangle corners when finding
candidates; an isolated segment crossing a large triangle without either
inside the radius can be missed. Densify such strokes before painting.
Very narrow bands or small refinement lengths can grow meshes substantially.
Million-triangle performance and real painted files require the ObiWan run.

## Proof and examples

From the checkout root on Anakin, use the prescribed cache and two jobs:

```sh
export CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR=/tmp/codex-paintops-target
cargo fmt -p splitter-paintops --check
cargo clippy -p splitter-paintops -j 2 --locked --all-targets -- -D warnings
cargo test -p splitter-paintops --release -j 2 --locked
cargo run -p splitter-paintops --release -j 2 --locked --example smooth_demo
cargo run -p splitter-paintops --release -j 2 --locked --example smooth_demo -- 4 --taubin
cargo run -p splitter-paintops --release -j 2 --locked --example measure_file
```

`measure_file` without paths/environment measures a generated sphere, so the
example works without private files. The tests also always exercise generated
meshes, including a PMSH roundtrip and malformed-file rejection.

Optional real samples are read only, never fetched automatically:

```sh
export SPLITTER_PAINTOPS_SAMPLES=/path/to/converted-pmesh-directory
cargo test -p splitter-paintops --release -j 2 --locked --test samples -- --nocapture
cargo run -p splitter-paintops --release -j 2 --locked --example measure_file
```

The variable names a directory of `.pmesh` files (nonrecursive, sorted).
Unset means skip real files; an unreadable directory, no `.pmesh` files, or
invalid contents fails explicitly. Sample tests require closed manifold
inputs and check topology, area, volume, colour IDs, determinism and undo.
They do not assert improvement for every arbitrary real boundary.
Explicit file arguments to `measure_file` override the environment. Options:
`--band-mm`, `--band-percent`, `--max-edge`, `--iterations`, `--taubin`,
`--no-refine`. Files are loaded one at a time.

The existing standalone `tools/realmesh` converter reads painted 3MF files
through the spike's `splitter-paint` prototype and writes PMSH copies to a
chosen output directory. Its path dependency `spike/splitter-paint` is missing
in this checkout, so the converter cannot be built here. It is outside the
workspace proof and was not run. Proposed handoff: use already converted
PMSH copies on ObiWan; restoring the prototype requires a separate scope. Use copies on ObiWan and point the environment
variable at its output, not at the original 3MF collection. PMSH contains
little-endian `PMSH1\0\0\0`, vertex/triangle counts (`u32`), positions
(`3*f64` each), triangles (`3*u32` each), and colour IDs (`u32` each).

### Measured generated examples (2026-11-26)

`smooth_demo`, subdivisions 4, Laplace, band 3 mm; measured in this checkout:

| Model | Triangles before → after | Boundary mm before → after | Turning rad before → after |
| --- | --- | --- | --- |
| Jagged sphere, radius 20 | 5120 → 6304 | 152.159 → 125.621 | 93.237 → 0.919 |
| Three-colour sphere | 5120 → 6696 | 231.990 → 189.108 | 153.433 → 4.593 |
| Staircase box 40×30×20 | 10400 → 10832 | 169.941 → 108.165 | 226.195 → 8.485 |
| Sphere, 0.5 mm refinement | 5120 → 12124 | 152.159 → 125.623 | 93.237 → 1.737 |

With Taubin, the unrefined jagged sphere measured 152.159 → 125.951 mm
boundary length and 93.237 → 6.285 rad turning, with 6240 output triangles.

All four Laplace examples remained watertight with unchanged volume at the printed precision;
per-colour area changes round to 0.0000%. `measure_file` with defaults measured
length ×0.826, turning ×0.055, relative total area change −2.54e−15 and volume
change −2.28e−14. These are generated-model results, not measurements on the
unavailable real files. Anakin has known RAM faults; the coordinator must
repeat proof on ObiWan before acceptance.

### Local validation result

The final release proof completed with 33 integration tests passing:
`paint` 11, `properties` 5 (96 cases each), `samples` 3, `smooth` 14;
0 failures. With the sample variable unset, `optional_real_samples` is a
successful no-op and prints the skip reason under `--nocapture`; this count
is not evidence for real-file coverage. A separate run exercised that path
with a generated octahedron PMSH file (3 sample tests passed).
`cargo fmt -p splitter-paintops --check` and the Clippy command above passed.
Both smoothing demos and `measure_file` (generated default and file via
sample environment) ran successfully. The initial `--locked` proof failed
because this crate was absent from Cargo.lock; offline Cargo added only its
workspace package entry. Subsequent locked runs succeeded.

## Dependencies and licences

Library: local `splitter-mesh` (MIT). Tests: local `splitter-testkit` (MIT),
`proptest` (MIT OR Apache-2.0). Existing standalone converter: local
`splitter-paint` (absent here; licence not verified), `zip` (MIT). No new dependencies added. The workspace
forbids unsafe code. This crate is MIT and `publish=false`.
