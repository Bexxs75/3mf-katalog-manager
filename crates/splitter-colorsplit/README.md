# splitter-colorsplit

Farbtrennung für den Modell-Splitter („Nach Farbe teilen“): Ein bemaltes Modell wird in
einfarbige, geschlossene Teilkörper zerlegt, die einzeln (je Farbe auf eigener Druckplatte)
ohne Filamentwechsel gedruckt und danach zusammengesetzt werden. Dazu Eignungsampel und
Ersparnis-Schätzung. Reines Rust, `#![forbid(unsafe_code)]`, deterministisch, **ohne
Boolean-Operationen** (topologische Methode, siehe unten).

Eingabe ist ein `splitter_mesh::Mesh` mit einer Farbe (Filamentnummer) je Dreieck in
`tri_attr`, also Slicer-Bemalung nach der Unterteilung:

```rust
// splitter-paint: decode → subdivide(.., close_t_junctions = true) → Zustand 0 auflösen
let mut flat = splitter_paint::subdivide(&mesh, &trees, true);
flat.resolve_unpainted(object_extruder);      // Zustand 0 = Filament des Teils
let mesh = flat.to_mesh();
```

## API

| Schritt | Funktion | Ergebnis |
|---|---|---|
| Zustand 0 auflösen (ohne splitter-paint) | `resolve_unpainted(&mut mesh, extruder)` | „unbemalt“ wird Filament des Teils |
| Farbinseln | `find_islands(&mesh, &IslandConfig)` | `Islands`: Farbe und Insel je Dreieck, Inseln mit Fläche, Randlänge, Z-Bereich, Nachbarn |
| Klick → Insel | `islands.select(tri)` / `island_at(tri)` | ganze zusammenhängende Fläche gleicher Farbe |
| Eignungsampel | `assess(&mesh, &islands, &SuitabilityConfig)` | `Rating::{Green,Yellow,Red}` + `reasons` (schlimmste zuerst) + Kennzahlen |
| Trennung | `split_by_color(&mesh, &islands, &SplitConfig)` | `SplitResult { parts, cuts, report }` |
| Ersparnis | `estimate_savings(&mesh, &islands.colors, &parts, &SavingsParams)` | vorher/nachher: Wechsel, Zeit, Filament, Kosten, Platten |
| Prüfen | `check_partition(..)`, `sample_winding(..)` | exakte Buchführung bzw. geometrische Stichprobe |

**Inseln:** zwei Dreiecke gehören zusammen, wenn sie eine Kante teilen und gleiche Farbe haben
(Berührung in einem Punkt verbindet nicht). Krümel unter `min_island_area` (Standard 1 mm²)
werden der Nachbarinsel mit der längsten gemeinsamen Grenze zugeschlagen (`merge_crumbs`),
mehrere Runden bis keine Krümel mehr übrig sind. Gezählt werden Rohinseln, Krümel und
umgefärbte Fläche.

**`SplitConfig`:**
- `grouping`: `ByColor` (alle Flächen einer Farbe, zerfallen ggf. in mehrere Körper),
  `ByIsland` (jede Insel einzeln), `Selected(ids)` (nur angeklickte Inseln heraustrennen,
  der Rest bleibt ein mehrfarbiges Teil).
- `method`: `Patch` (Schnittfläche entlang der Farbgrenze) oder
  `Interlock(InterlockConfig)` (Patch plus Zapfen/Buchse, Sechseck Standard 2 mm hoch,
  Radius ½ des Platzes bis zum Rand, 1,5…8 mm, optional Spiel `clearance`; passt kein Zapfen,
  bleibt es ein Patch und wird gezählt).
- `cap_style`: `Planar` (Ear-Clipping in der Ausgleichsebene, Umriss mit Löchern gemeinsam)
  mit Rückfall auf `Fan` (Fächer um den Schwerpunkt).
- `inlay_depth` (mm, Standard 0): flache Farbflächen (Logo auf ebener Fläche, Flächen
  mit nur einem Rand) werden als Einleger um diese Tiefe in den Körper versenkt, sonst wären
  sie flache Hüllen ohne Volumen. Vorher wird geprüft, dass der Einleger im Körper liegt.
- `merge_inverted` (Standard an): kommt ein Teil „umgestülpt“ heraus (negatives Volumen,
  Schnittfläche außerhalb des Körpers, typisch: bemalte Vertiefung, deren Deckel über der
  Öffnung liegt), werden seine Inseln der Nachbarinsel zugeschlagen und neu getrennt
  (höchstens `MERGE_ROUNDS` = 4 Runden). Die Fläche behält ihre Farbe auf dem nun
  mehrfarbigen Teil (`mixed`), gelistet in `report.merged_islands`.

**`ColorPart`:** `mesh` (Dreiecke `0..outer_triangles` = Originaloberfläche mit Farbe,
danach Schnittflächen), `source_triangles`, `cut_ids`, `island_ids`, `boundary_loops`,
`neighbors`, `volume`, `outer_area`, `cut_area`, `watertight`, `mixed`, `unsplit`,
`inverted`. `CutFace` je Schnitt: Art, Planarität, Länge, gefaltet, `part_a`/`parts_b`.
`SplitReport`: Volumenbilanz, Zähler je Schnittart, abgelehnte Zapfen/Einleger, Warnungen
(`UnsplitComponent`, `FlatParts`, `InvertedParts`, `LooseCavity`, …).

## Methode (ohne Boolean)

„Schälen“: Gruppen werden von klein nach groß herausgelöst. Die Dreiecke einer Gruppe werden
entlang ihrer Randschleifen (= Farbgrenzen, also Netzkanten) abgetrennt, jede Schleife bekommt
eine Deckfläche, dieselbe Fläche umgekehrt schließt den Rest. Der Rest ist wieder ein
geschlossenes bemaltes Netz; seine neuen Flächen gehen an die angrenzenden Gruppen. Daraus
folgt **exakt**: jede Schnittfläche existiert zweimal gegenläufig, jedes Originaldreieck liegt
in genau einem Teil, die vorzeichenbehafteten Volumina addieren sich zum Original (mit Spiel:
plus `clearance_volume`). T-Stöße sind durch `subdivide(.., true)` geschlossen; Randschleifen,
die sich in einem Punkt berühren, werden in einfache Schleifen zerlegt. Nicht geschlossene
oder nicht-mannigfaltige Stücke der Eingabe werden **nicht** verschweißt oder geraten, sondern
unverändert durchgereicht (`unsplit`, Warnung).

Der Engine-Kernel-Trait (`splitter-kernel::GeomKernel`, Agent E) ist inzwischen auf `main`, wird hier aber noch nicht genutzt. Eine
Boolean-Variante (Verzahnung mit echter Geometrie, Schnitte quer zu gekrümmten Grenzen) kann
dahinter gesetzt werden. Die topologische Methode bleibt als schneller, exakter Standardweg.

## Ersparnis: Annahmen (`SavingsParams`)

Reine Rechnung, kein Slicen. **Vorher** = Modell in einem Stück mit Wechseln, **nachher** =
jedes Teil einfarbig ohne Wechsel.
- Schichten aus der Z-Ausdehnung der bemalten Oberfläche (Schichthöhe 0,2 mm); eine Farbe
  zählt für eine Schicht, wenn eines ihrer Dreiecke hineinreicht (wie tief der Slicer Farbe
  in den Körper zieht, ist nicht modelliert).
- Wechsel je Schicht = Farben − 1, plus 1 zwischen Schichten ohne gemeinsame Farbe.
- Je Wechsel 90 s und 300 mm³ Spülmenge; je Mehrfarbschicht 40 mm³ Reinigungsturm.
- Gedrucktes Volumen = Haut 0,8 mm unter der Oberfläche + 15 % Füllung; mittlerer
  Volumenstrom 8 mm³/s; PLA 1,24 g/cm³; 20 €/kg.
- Nachher zählen die Schnittflächen als zusätzliche Haut (deshalb kann sich Teilen bei sehr
  wenigen Wechseln **nicht** lohnen: Torus in zwei Hälften = 1 Wechsel → Ersparnis negativ).
- Nicht enthalten: Plattenwechsel/Druckstarts, Kleben/Zusammenbau, Stützmaterial,
  Druckreihenfolge, Ausrichtung der Teile.

## Eignungsampel (`SuitabilityConfig`)

Rot: nur eine Farbe; > 150 Inseln; > 60 % kleine Inseln (< 25 mm², ab 8 Inseln);
Grenzlänge/√Fläche > 40. Gelb: > 30 Inseln; > 30 % kleine Inseln; > 5 % Detailfläche
(Krümel + kleine Inseln); Grenzlänge/√Fläche > 12; Zackigkeit > 0,08 (Pinsel-Treppe,
Bezug: Treppe ≈ 0,13, rechtwinklige Stufen 0,29); offenes/nicht-mannigfaltiges Netz.
Grün: nichts davon. Jeder Grund trägt seine eigene Stufe, `rating` = schlimmster Grund.
Schwellen sind Faustwerte; an 348 echten bemalten Objekten: 107 grün, 188 gelb, 53 rot.

## Grenzen (ehrlich)

- **Geometrie wird nur stichprobenartig geprüft.** Die Buchführung ist exakt (siehe oben),
  aber eine Deckfläche über einer stark gekrümmten oder zackigen Grenze kann den Körper
  verlassen oder sich falten (`CutFace::folded`, `planarity`). `sample_winding` fand bei
  300 echten Objekten (≤ 60 000 Dreiecke) in 9 Objekten fehlerhafte Punkte (18 von ~2200
  beurteilten Stichproben). Abhilfe später: Grenze glätten, Boolean-Schnitt über den Kernel.
- Fächer statt planarer Fläche, wo Ear-Clipping eine schon vorhandene Netzkante bräuchte
  (häufig bei feinen Treppenrändern): topologisch sauber, aber gefaltet möglich.
- Schnittflächen liegen auf der Farbgrenze, die Teile sind so zackig wie die Bemalung.
- Flache Farbflächen ohne `inlay_depth` werden flache Hüllen (`FlatParts`).
- Inseln sind je Netz; Farbflächen, die auf einem anderen Objekt weitergehen, muss die
  aufrufende Schicht zusammenführen.
- Zapfen nur bei planarer Schnittfläche mit genau einem Nachbarn.

## Belege

- `cargo test -p splitter-colorsplit`: Halbkugeln, Streifen (X/Y/Z), Zickzack, Torus
  (Ring-Schnitt), Hohlkugel, Hohlwürfel, Würfelseiten, Einleger, verschachtelte Einleger,
  Auswahl per Klick, Zapfen ± Spiel, kaputte Netze (durchgereicht), Inseln/Krümel,
  Ampel, Ersparnis, bemalte Vertiefung; Eigenschaftstests (proptest, 96 Fälle je Test):
  zufällige Farbe je Dreieck auf allen Referenzmodellen und zufällige Ebenen durch eine Kugel.
- Echte Projekte: `SPLITTER_COLORSPLIT_SAMPLES=<ordner> cargo test --release --test
  real_files` (Kopien, nie den Sammelordner selbst), Auswertung je Objekt mit
  `cargo run --release --example colorsplit_report -- *.3mf`.
- Großmodelle: `cargo run --release --example colorsplit_bench_1m -- torus|stripes|sphere`. ObiWan,
  release, ein Kern, 26.11.2026:

  | Modell | Dreiecke | Inseln | Trennung | gesamt (Inseln+Ampel+Trennung+Ersparnis) | Spitzen-RSS |
  |---|---|---|---|---|---|
  | Torus, zwei Hälften | 1 000 000 | 0,11 s | 0,39 s | 0,60 s | 278 MB |
  | Torus, 5 Streifen (6 Schnitte) | 1 000 000 | 0,11 s | 0,39 s | 0,60 s | 248 MB |
  | Kugel, Zickzack | 1 310 720 | 0,16 s | 0,75 s | 1,07 s | 374 MB |

  Echte Projekte (21 Dateien, 348 bemalte Objekte, 28,1 Mio. Dreiecke nach Unterteilung):
  alle exakt (Test 72 s release), größtes Objekt 10,3 Mio. Dreiecke in 13 s.

## Lizenzen der Abhängigkeiten

| Crate | Zweck | Lizenz |
|---|---|---|
| `splitter-mesh` | Netz-Kern (Workspace) | MIT |
| `earcut` 0.4 | Triangulierung der Schnittflächen | MIT OR Apache-2.0 |
| dev: `splitter-testkit`, `splitter-paint` | Testmodelle, Bemalung echter Dateien | MIT (Workspace) |
| dev: `proptest` 1 | Eigenschaftstests | MIT OR Apache-2.0 |
| dev: `zip` 9 | 3MF-Container in Tests/Beispielen | MIT |
