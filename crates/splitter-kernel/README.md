# splitter-kernel

Geometrie-Kern des Splitters: Ebenenschnitt mit Deckeln, nummerierte Schnittflächen mit
Partnerzuordnung, Schnittbaum für mehrere Ebenen, Booleans (nur mit Manifold).
Reines Rust per Voreinstellung; Manifold (C++) nur hinter dem Feature `manifold`.

> Herkunft: Crate `splitter-engine` des Splitter-Workspaces (Forgejo `3mf-katalog-splitter`,
> Stand `f07a595`), im Katalog-Repo umbenannt in `splitter-kernel`, weil hier `splitter-engine`
> das Sidecar-Programm (Protokoll, Prozess) ist. Das Programm bindet diesen Kernel über
> `geometry::Backend` ein (`crates/splitter-engine/src/geometry.rs`, Modul `kernel`).
> Das Feature `manifold` ist hier noch nicht verdrahtet (siehe `Cargo.toml`); der Katalog nutzt
> den eigenen Ebenenschnitt.

```toml
[dependencies]
splitter-kernel = { path = "../splitter-kernel" }                          # nur eigener Kernel
# splitter-kernel = { path = "../splitter-engine", features = ["manifold"] } # + Manifold
```

## API in Kürze

```rust
use splitter_kernel::{KernelChoice, Plane, Splitter, FaceTag};

let s = Splitter::new(KernelChoice::Auto);           // Auto | Own | Manifold (Feature)
let out = s.split(&mesh, &Plane::axis(2, 10.0))?;     // SplitOutcome
let (below, above) = (&out.split.below, &out.split.above); // Piece { mesh, faces }
for f in &out.split.faces { /* CutFace: number, area[2], centroid, attr[2], paired */ }

let tree = s.split_multi(&mesh, &[p1, p2, p3])?;      // CutTree: nodes, faces, leaves()
```

- **`Piece`** = `splitter_mesh::Mesh` + `faces: Vec<FaceTag>` (ein Tag je Dreieck).
  `mesh.tri_attr` trägt das Attribut (Farbe/Material) jedes Dreiecks, auch für neue Dreiecke.
- **`FaceTag`**: `SURFACE` (0) = Originaloberfläche; `FaceTag::cap(n, side)` = Deckel der
  Schnittfläche `n` auf Seite `Below`/`Above`; `partner()` liefert das Gegenstück auf dem
  anderen Teil. `NEW_CAP` nur kernel-intern (noch nicht nummeriert).
- **`CutFace`**: eine Schnittfläche je zusammenhängendem Deckelbereich, nummeriert stabil
  (Fläche absteigend, dann Schwerpunkt), `paired` = auf beiden Seiten vorhanden.
  Nummern sind im Schnittbaum global eindeutig; `CutTree::face(n)` mit aktualisierten Flächen
  und Blättern.
- **`SplitOptions`**: `cap_attr` (`Majority` = Attribut nach Randlänge, Voreinstellung;
  `Fixed(a)`), `weld` (bitgleiche Punkte verschweißen, für STL-Suppe), `fill_holes`
  (offene Ränder vor dem Schnitt schließen), `snap` (1e-9 × Bbox-Diagonale).
- **`GeomKernel`** (Trait): `plane_split(&Piece, &Plane) -> RawSplit`,
  `boolean(&Piece, &Piece, BoolOp) -> Piece`. Implementiert von `OwnPlaneKernel` und
  `ManifoldKernel`. `finish_split` nummeriert und paart Deckel eines `RawSplit`.
- **`fill_holes(&mut Mesh)`**: minimale Lochfüllung (CDT, Fächer als Rückfall), bis das
  Reparatur-Crate da ist.

### Kernel-Auswahl (`Auto`)

1. Eingabe validieren, verschweißen, Defekte zählen (offene/nicht-mannigfaltige/
   inkonsistente Kanten); bei Defekten Löcher füllen.
2. Saubere Eingabe: erst eigener Kernel, dann Manifold. Defekte Eingabe: erst Manifold.
3. Jedes Ergebnis wird geprüft (Kantendefekte beider Teile, Deckelkonflikte); das erste
   saubere gewinnt, sonst das mit den wenigsten Defekten plus Warnung in `warnings`.

### Grenzen

- `ManifoldKernel::plane_split` lehnt Ebenen ab, in denen Eingabedreiecke liegen
  (`KernelError::Rejected`): Manifold markiert solche Flächen sonst als Deckel um oder lässt
  Nullvolumen-Häute stehen. `Auto` nimmt dann den eigenen Kernel.
- Manifold verschiebt Punkte nahe der Ebene um einige ulp; Deckelpaare werden daher auch
  über Schwerpunkt/Fläche zugeordnet, Flächen stimmen auf ~1e-8 relativ statt bitgleich.
- Berührt die Oberfläche die Ebene entlang einer Kante (Röhre tangential), erhält der eigene
  Kernel die Mannigfaltigkeit durch doppelte Punkte an dieser Kante; die Teile berühren sich
  dort geometrisch.
- Booleans nur mit Feature `manifold` (`OwnPlaneKernel` liefert `Unsupported`).
- Selbstdurchdringende Eingaben werden nicht repariert; der eigene Kernel fällt bei
  kreuzenden Schnittschleifen auf Deckel je Schale zurück (`shell_fallbacks`).

## Nachweise (ObiWan, i5-14600K, `-j 4`)

- Tests: 8 Unit, 12 Integration (`tests/cut.rs`, 10 ohne Manifold), 3 Property-Tests
  (`tests/props.rs`, 96 Fälle je Eigenschaft, `PROPTEST_CASES` überschreibt).
  Geprüft: Volumensumme = Original, beide Teile wasserdicht und nach außen orientiert,
  Deckelfläche = Querschnitt, Attribut-Flächenbilanz, Paare flächengleich, Determinismus;
  Ebenen allgemein, exakt durch Punkte/Kanten, achsparallel durch Punkte.
  Zusätzlich 8 × 3000 Fälle je Eigenschaft im Release-Modus mit Manifold grün.
- 1 Mio. Dreiecke (bemalter Torus aus splitter-testkit), Release:

  | Kernel   | Schnitt mitte-z | schräg  | 3 Ebenen (8 Teile) | Spitze RSS |
  |----------|-----------------|---------|--------------------|------------|
  | Own      | 462 ms          | 487 ms  | 1072 ms            | 235 MiB    |
  | Manifold | 1506 ms         | 1733 ms | 4407 ms            | 678 MiB    |
  | Auto     | 917 ms          | 958 ms  | 1974 ms            | 231 MiB    |

  Zeiten inkl. Verschweißen und Prüfung; `Auto` prüft zusätzlich Eingabe und Ergebnis.
  Volumenfehler ≤ 4,5e-13 relativ. Messung: `cargo run --release --example bench_cut
  --features manifold -- own|manifold|auto`.
- Binärgröße (`examples/cut_stl`, LTO, codegen-units=1, panic=abort, strip):
  0,74 MB ohne, 2,2 MB mit Manifold (dynamisch gegen libstdc++/libgcc_s). Ziel ≤ 5 MB erfüllt.

## Manifold-Build und CI

`manifold-csg-sys` 3.5.106 baut Manifold v3.5.5 im Build-Skript aus Quellen, ohne TBB
(`default-features = false`):

- **Netz**: `git clone https://github.com/elalish/manifold.git` (Tag v3.5.5, ~165 MB
  Arbeitskopie) und per CMake-FetchContent Clipper2
  (`https://github.com/AngusJohnson/Clipper2.git`, Commit 46f63917…, ~17 MB).
  Werkzeuge: git, CMake, C++17-Compiler. Frischer Build ~20 s bei 4 Jobs.
- **Cache**: liegt im `OUT_DIR` (`target/<profil>/build/manifold-csg-sys-*/out`); CI muss
  `target/` cachen, sonst wird jedes Mal geklont. `CMAKE_BUILD_PARALLEL_LEVEL` begrenzt
  die C++-Jobs.
- **Ohne Netz (Vendoring)**: vorgebaute statische Bibliotheken `libmanifold.a`,
  `libmanifoldc.a`, `libClipper2.a` (zusammen 3 MB) in einen Ordner legen und
  `MANIFOLD_CSG_LIB_DIR=<ordner> MANIFOLD_CSG_LIB_KIND=static` setzen. Erprobt: frischer
  `target/`, `git` blockiert, Proxy unerreichbar, `cargo test --offline --release
  --features manifold` → alle Tests grün in 8 s. Die Bibliotheken müssen zur Version
  (v3.5.5) und zum Ziel passen; je Plattform ein Satz (als CI-Artefakt oder in einem
  internen Paket).

## Abhängigkeiten und Lizenzen

| Crate | Lizenz | Zweck |
|-------|--------|-------|
| splitter-mesh (Workspace) | MIT | Netzdatentyp, Topologie |
| spade 2.15 | MIT OR Apache-2.0 | CDT für Deckel/Lochfüllung |
| robust 1.2 | MIT OR Apache-2.0 | exakte Orientierungstests |
| manifold-csg 0.4.2 (optional) | Apache-2.0 OR MIT | Manifold-Bindung |
| manifold-csg-sys 3.5.106 (optional) | Apache-2.0 OR MIT | C-API, Build |
| Manifold v3.5.5 (C++, optional) | Apache-2.0 | Booleans, Schnitt |
| Clipper2 (C++, optional) | BSL-1.0 | von Manifold genutzt |
| transitiv: num-traits, smallvec, hashbrown, allocator-api2, equivalent, thiserror, log, cc, cmake, shlex, find-msvc-tools, autocfg, proc-macro2, quote, syn | MIT OR Apache-2.0 | |
| transitiv: foldhash | Zlib | |
| transitiv: unicode-ident | (MIT OR Apache-2.0) AND Unicode-3.0 | |

Dev: splitter-testkit (Workspace), proptest 1 (MIT OR Apache-2.0).
Alle Lizenzen MIT-verträglich; Hinweise für Weitergabe in `THIRD-PARTY-LICENSES.md`.
