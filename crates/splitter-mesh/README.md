# splitter-mesh

Gemeinsamer Netz-Kern aller Splitter-Crates: der Typ `Mesh` plus Topologie, Prüfung,
Reparatur-Grundbausteine, Massen­eigenschaften, Transformationen und STL/OBJ-Ein-/Ausgabe.
Reines Rust, **keine Abhängigkeiten**, `#![forbid(unsafe_code)]`, deterministisch
(gleiche Eingabe → bitgleiche Ausgabe, keine Hash-Iterationsreihenfolge im Ergebnis).

## Datenmodell

```rust
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,   // mm, rechtshändig, Z oben
    pub triangles: Vec<[u32; 3]>,   // gegen den Uhrzeigersinn von außen gesehen (Normalen nach außen)
    pub tri_attr: Vec<u32>,         // leer oder genau eins je Dreieck (Farbe/Filament, 0 = Standard)
}
```

Die ursprüngliche Struktur und ihre Methoden (`new`, `attr`, `corners`, `bounding_box`,
`signed_volume`, `is_valid_indexing`) sind unverändert; alles Weitere ist additiv.

## API-Übersicht

| Bereich | Einstieg | Inhalt |
|---|---|---|
| Mesh-Methoden | `Mesh::…` | `vertex_count`, `triangle_count`, `has_attr`, `triangle_area`, `triangle_normal`, `face_normals`, `vertex_normals`, `surface_area`, `surface_centroid`, `centroid`, `transform(&Mat4)` (Spiegelung dreht Dreiecke mit), `transformed`, `translate`, `flip_orientation`, `append`, `report`, `topology` |
| Verschweißen | `weld(&mesh, &WeldOptions) -> WeldResult`, `weld_vertices(&mesh, tol)` | Toleranz in mm (0 = bitgleich, `-0.0 == 0.0`), frühester Repräsentant gewinnt, Position wird nie gemittelt; `vertex_map`, `triangle_source`, kollabierte Dreiecke/ungenutzte Punkte optional entfernt, `tri_attr` bleibt erhalten |
| Topologie | `Topology::build(&mesh)` | Kanten (sortiert), Halbkanten `h = 3t+k`, `twin`, `triangle_neighbors`, `edge_kind` (Rand/Manifold/Non-manifold), `is_inconsistent`, `vertex_triangles`, `components()` (über Kanten), `vertex_components()`, `boundary_loops()` (Löcher, mit `closed`/`consistent`), `vertex_fan_count`, `singular_vertices()`; ungültige Indizes werden ignoriert statt zu paniken |
| Prüfung | `analyze(&mesh) -> MeshReport` | Löcher, offene/Non-manifold-/inkonsistente Kanten, gedrehte Flächen (`flipped_triangles`), Null­flächen, doppelte Dreiecke, Komponenten (geschlossen/offen = lose Teile), ungenutzte Punkte, selbstberührende Eckpunkte, nicht endliche Koordinaten, Euler-Charakteristik, Genus, Volumen, Fläche, BBox; `is_watertight`, `is_manifold`, `is_clean` |
| Orientierung | `orient_outward(&mut mesh)`, `plan_orientation` | konsistent über Manifold-Kanten, je Patch nach außen (Volumen > 0), verschachtelte geschlossene Schalen (Hohlkörper-Innenwand) nach innen; `winding_number`, `contains_point` |
| Masse | `mass_properties(&mesh)` | Volumen, Fläche, Volumen- und Flächen­schwerpunkt, Trägheitstensor um den Schwerpunkt (Dichte 1), Hauptträgheits­momente und -achsen |
| Teilen/Zusammenführen | `submesh`, `split_components`, `split_by_attr`, `merge` | Teilnetze je Komponente oder je Attribut, Attribute bleiben erhalten |
| Mathe | `math::{Mat4, Vec3, …}` | 4x4-Matrix (Verschiebung, Skalierung, Rotation um Achse, Produkt, Inverse, Determinante), Vektorhelfer, symmetrische 3x3-Eigenwerte |
| Dateien | `io::{read_stl, read_stl_file, write_stl, write_stl_file, read_obj, read_obj_file, write_obj, write_obj_file}` | STL binär+ASCII (Erkennung automatisch, auch binär mit „solid“-Kopf), OBJ (Polygone → Fächer, negative Indizes, `usemtl` → `tri_attr`); streamend, `ReadOptions` mit Grenzen (Dreiecke, Punkte, Bytes, Zeilenlänge); kaputte Dateien liefern `MeshIoError` statt Panik |

## Grenzen / bewusst nicht enthalten

- Kein Schnitt/Boolean: das liegt hinter dem Trait der Geometrie-Crates (E3 offen).
- STL lesen verschmilzt nur **bitgleiche** Eckpunkte (verlustfrei); toleranzbasiertes Verschweißen
  danach mit `weld_vertices`. Binär-STL schreibt `f32` (verlustbehaftet), ASCII-STL und OBJ
  schreiben `f64` in kürzester runder Darstellung (verlustfrei).
- STL kennt keine Farben: `tri_attr` wird weder gelesen noch geschrieben (Farben → 3MF/OBJ).
- OBJ: nur `v`/`f`/`usemtl`; Texturen, Normalen, Gruppen werden ignoriert. `usemtl attr_<n>`
  wird beim Lesen wieder zu Attribut `n`, sonst Nummerierung nach erstem Auftreten (1, 2, …).
- Verschweißen ist gierig (nicht transitiv): eine Kette von Punkten mit Abstand 0,9·tol wird gegen
  die Repräsentanten, nicht zu einem Punkt zusammengefasst.
- `flipped_triangles` zählt, was `orient_outward` umdrehen würde; bei nicht orientierbaren
  Flächen (Möbius) zusätzlich `orientation_conflicts`.
- Verschachtelungs-Erkennung der Schalen ist O(Schalen² · Dreiecke) mit BBox-Vorfilter.

## Tests

- Unit-Tests je Modul (`cargo test -p splitter-mesh`).
- Eigenschaftstests `tests/props.rs` (proptest, mit `splitter-testkit`): Verschweißen stellt
  verwackelte Suppen wieder her (Topologie, Genus, Volumen, kein Punkt wandert > tol),
  deterministisch/idempotent, Repräsentanten paarweise > tol; Topologie-Invarianten geschlossener
  Modelle (E = 3F/2, Nachbarschaft symmetrisch, χ = 2 − 2g); entfernte Dreiecke → Randschleifen
  decken genau die offenen Kanten; zufällig gedrehte Flächen werden erkannt und repariert;
  Ähnlichkeitstransformationen (inkl. Spiegelung) skalieren Volumen/Trägheit korrekt;
  Teilen/Zusammenführen; beliebige kaputte Gitter-Suppen ohne Panik mit Zählinvarianten;
  OBJ-Roundtrip bitgleich, STL-Roundtrip; Leser paniken nie bei Müll-Bytes.
  Mehr Fälle: `PROPTEST_CASES=5000 cargo test --release --test props`.
- Leistung: `cargo run --release --example bench_1m`.

## Lizenzen

Crate: MIT. Laufzeit-Abhängigkeiten: **keine**. Nur für Tests/Beispiele (dev-dependencies):
`splitter-testkit` (MIT), `proptest` 1.12 (MIT OR Apache-2.0) und dessen Abhängigkeiten laut
`cargo metadata`: autocfg, bitflags, cfg-if, chacha20, core_detect, cpufeatures, getrandom, libc,
num-traits, rand, rand_core, rand_xorshift, regex-syntax, unarray (alle MIT OR Apache-2.0),
r-efi (MIT OR Apache-2.0 OR LGPL-2.1-or-later, nur UEFI-Ziel).

## Messwerte (1 Mio. Dreiecke)

ObiWan (Intel i5-14600K, 20 Threads, 64 GB; parallel liefen weitere Agenten-Builds), Release-Build,
einzelner Thread, 26.11.2026. Modell: `splitter_testkit::large::large_torus_1m_painted()`
(500 000 Punkte, 1 000 000 Dreiecke, 2 Farben; das Netz selbst belegt ≈ 30 MB).
Jede Phase als eigener Prozess (`cargo run --release --example bench_1m -- <phase> <ordner>`),
„Spitze“ = VmHWM des Prozesses (inkl. Ausgangsnetz). Werte schwanken je nach Last um ca. ±50 %.

| Phase | Zeit | Spitze RAM |
|---|---:|---:|
| Torus erzeugen | 17 ms | 30 MB |
| Verschweißen exakt (Suppe mit 3 Mio. Punkten) | 99–115 ms | 191 MB |
| Verschweißen Toleranz 1e-4 (verwackelte Suppe) | 190–245 ms | 204 MB |
| `Topology::build` | 83–125 ms | 144 MB |
| Komponenten / singuläre Punkte | 7 ms / 25–30 ms | 144 MB |
| `analyze` (vollständiger `MeshReport`) | 185–335 ms | 146 MB |
| `orient_outward` (jedes 7. Dreieck gedreht) | 120–205 ms | 173 MB |
| `mass_properties` | 11–21 ms | 30 MB |
| `split_by_attr` | 8–20 ms | 63 MB |
| STL binär schreiben / lesen (+ exaktes Zusammenführen) | 14–19 ms / 76–90 ms | 30 / 86 MB |
| STL ASCII schreiben / lesen (322 MB Datei) | 0,9–1,0 s / 1,0 s | 30 / 101 MB |
| OBJ schreiben / lesen (verlustfrei) | 190–215 ms / 215 ms | 30 / 60 MB |

Lesen streamt (64-KiB-Puffer, Binär-STL in 4096er-Blöcken); der Speicherbedarf ist im Wesentlichen
das Ergebnisnetz plus die Hash-Tabelle der Eckpunkte.
