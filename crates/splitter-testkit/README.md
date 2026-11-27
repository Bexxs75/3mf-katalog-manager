# splitter-testkit

Testwerkzeuge für alle Splitter-Crates (nur als `dev-dependency` einbinden):

```toml
[dev-dependencies]
splitter-testkit = { path = "../splitter-testkit" }
proptest = { version = "1", default-features = false, features = ["std"] }
```

Alle Modelle sind deterministisch (gleiche Parameter → bitgleiches Netz), geschlossen,
verschweißt und nach außen orientiert, sofern nicht als „kaputt“ gekennzeichnet. Maße in mm.

## Inhalt

| Modul | Funktionen |
|---|---|
| `models` | `cube`, `cuboid`, `cuboid_grid` (n×n-Raster je Seite, koplanare Flächen), `icosphere(r, n)` (20·4ⁿ Dreiecke), `cylinder`, `torus`, `pyramid`, `extrude_polygon` (Ohrenschneiden), `l_shape`, `t_shape` (je 5000 mm³), `hollow_cube`, `hollow_sphere` (Innenhülle nach innen), `two_bodies`, `coplanar_faces`; exakte/analytische Volumen `cylinder_volume`, `sphere_volume`, `torus_volume` |
| `broken` | `with_hole`, `with_holes(n≤4)`, `with_flipped_faces`, `inverted_cube`, `non_manifold_edge`, `with_fin`, `with_degenerate`, `with_duplicates`, `with_loose_parts`, `touching_vertex`, `triangle_soup`, `jittered_soup(mesh, max, seed)`, `vertex_at`, PRNG `SplitMix64`; jede Funktion nennt die erwarteten `MeshReport`-Zähler |
| `painted` | `hemispheres`, `stripes(n, achse)`, `zigzag(zähne, amplitude)`, `cube_faces` (1..6), `single_island` |
| `large` | `large_torus_1m` (genau 1 000 000 Dreiecke), `large_torus_1m_painted`, `large_icosphere(8)` (1 310 720) |
| `check` | `assert_watertight`, `assert_clean`, `assert_volume_close`, `assert_same_surface_area`, `assert_attr_counts`, `assert_attr_areas_close`, `assert_no_degenerate`, `attr_counts`, `attr_areas` |
| `strategies` | `arb_ref_model` (mit Name, Genus, exaktem Volumen), `arb_closed_mesh`, `arb_rigid_transform`, `arb_similarity_transform` (mit Spiegelung, liefert Volumenfaktor), `arb_jittered_soup` (Modell + verwackelte Suppe + Toleranz), `arb_lattice_soup` (beliebige, meist kaputte Netze), `arb_painted_mesh`, `arb_garbage_bytes` |

## Beispiel

```rust
use proptest::prelude::*;
use splitter_testkit::{check, strategies::arb_closed_mesh};

proptest! {
    #[test]
    fn my_cut_keeps_volume(m in arb_closed_mesh()) {
        let v = m.signed_volume();
        // let parts = my_cut(&m, …);
        // check::assert_volume_close(&merge(&parts), v, 1e-9);
        check::assert_watertight(&m);
        prop_assert!(v > 0.0);
    }
}
```

## Lizenzen

Crate: MIT. Abhängigkeiten: `splitter-mesh` (MIT), `proptest` 1.x (MIT OR Apache-2.0) und
dessen Abhängigkeiten (MIT OR Apache-2.0).
