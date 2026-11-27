# splitter-paint

Per-triangle slicer paint of 3MF projects (`paint_color` of Bambu Studio / OrcaSlicer,
`slic3rpe:mmu_segmentation` of PrusaSlicer, and the support/seam/fuzzy-skin paints with the same
coding).

Taken over from spike S1 (`spike/S1-bemalungsformat.md` holds the format description, the
measurements on 148 real projects and the open points). The code is unchanged except for the
workspace manifest and `FlatMesh::to_mesh`.

| Module | Content |
|---|---|
| `tree` | `decode` / `encode` (hex string <-> `Node` tree), `Dialect` (Bambu, Orca, Prusa differ from state 33 on), area shares, `simplify`, `map_states` |
| `subdivide` | `subdivide(mesh, trees, close_t_junctions)` -> `FlatMesh` (one state per triangle, source triangle, shared midpoints); `FlatMesh::resolve_unpainted`, `FlatMesh::to_mesh` |
| `islands` | connected areas per state (the colour splitter has its own, richer version in `splitter-colorsplit`) |
| `model_text` | text scanner for the meshes and paint values of a `.model` part, in-place rewrite. Spike-grade; `splitter-3mf` is the real reader |
| `report` | checks one `.model` document from end to end |

## Typical use

```rust
use splitter_paint::{decode, subdivide, model_text};

let objects = model_text::scan_objects(&xml, model_text::PAINT_COLOR);
for object in &objects {
    let trees: Vec<_> = object.paint.iter()
        .map(|r| r.clone().and_then(|r| decode(&xml[r]).ok()))
        .collect();
    let mut mesh = object.mesh.clone();
    mesh.weld();                                           // touching triangles share vertices
    let mut flat = subdivide(&mesh, &trees, true);         // true = close T-junctions
    flat.resolve_unpainted(part_extruder);                 // state 0 is not a colour
    let mesh = flat.to_mesh();                             // tri_attr = filament number
}
```

## Limits

- `model_text` is a text search for what slicers write, not an XML parser.
- Orca and PrusaSlicer rules come from reading the public sources, there was no such file in the
  sample collection; states above 9 do not occur there either.
- A subdivided mesh grows up to about 12 times (0.84 -> 10.4 million triangles in one sample).

## Tests

`cargo test -p splitter-paint`; set `SPLITTER_PAINT_SAMPLES=<folder with .3mf>` to round-trip real
projects (they are not part of the repository).

## Licences

Library: only `splitter-mesh` (MIT, this workspace). Tests/examples: `zip` (MIT).
