# splitter-connectors

Verbinder für geteilte Modelle (Phase 5, Forgejo-Issue #8): parametrische Zapfen und Sockel,
Platzierung auf einer Schnittfläche und Anwendung auf die beiden Teile über einen schmalen
Boolean-Trait. Reine Bibliothek, `#![forbid(unsafe_code)]`, keine Abhängigkeit außer
`splitter-mesh`.

## Konventionen

- Einheiten mm, Netze außen-orientiert (`splitter_mesh::Mesh`).
- `Frame` beschreibt die Schnittfläche: `u`, `v` spannen die Schnittebene auf, `n = u × v` ist die
  Außennormale der Schnittfläche von **Teil A** (trägt den Zapfen) und zeigt in **Teil B**
  (bekommt den Sockel).
- Schnittflächen sind `Region2`: ein Außenumriss und beliebig viele Löcher in den lokalen
  `(u, v)`-Koordinaten des Frames. Die Orientierung wird beim Anlegen normalisiert.
- Lokale Verbinderkoordinaten: Schnittebene `z = 0`, Teil A bei `z < 0`, Teil B bei `z > 0`.

## API im Überblick

| Bereich | Einstieg |
|---|---|
| Parameter | `ConnectorSpec { shape, peg, size_mm, aspect, length_mm, chamfer_mm, clearance, segments }`, `validate()` |
| Formen | `ConnectorShape::{None, TriangularPrism, Cylinder, Cuboid}` |
| Zapfenart | `PegKind::Partial` (Teilzapfen: Zapfen an A, Sockel in B), `PegKind::Body` (Körperzapfen: loser Dübel doppelter Länge, Sockel in A und B) |
| Spiel | `Clearance::uniform`, `::lateral_axial`, `::per_face_axis`, `::for_print_direction(frame, build_dir, in_layer, across_layers)` |
| Körper | `shape::{peg_local, socket_local, dowel_local, keepout_local, to_world}`, `build_solids(spec, frame, placement) -> ConnectorSolids` |
| Anzahl | `CountRule::{Fixed, AreaPerConnector { cm2 }, Coverage { percent }}`, `place::target_count`, `place::size_for_coverage` |
| Platzierung | `place_auto`, `place_auto_with(…, extra)`, `check_manual`, `nearest_valid`, `place::footprint`, `place::edge_distance` |
| Anwendung | `apply_connectors(ops, part_a, part_b, frame, spec, placements, opts) -> Applied { part_a, part_b, dowels }`, `depth_clear` |
| Boolean | Trait `BooleanOps { union, difference }`, Referenz `PlanarConvexBoolean` |
| Hilfen | `geom2` (Polygon mit Löchern, Abstände, Offset, `triangulate`), `convex::ConvexSolid`, `check::{topology, is_watertight}`, `solid::extrude_region` |

### Körper

- Querschnitt: gleichseitiges Dreieck (`size_mm` = Seitenlänge), regelmäßiges Vieleck als Kreis
  (`size_mm` = Durchmesser, Ecken auf dem Nennradius) oder Rechteck (`size_mm` breit,
  `size_mm * aspect` hoch). Drehung um die Flächennormale je Verbinder (`Placement::rotation`).
- Zapfen: Nennquerschnitt, Länge `length_mm`, 45°-Fase `chamfer_mm` an der Spitze.
- Sockel: Zapfenquerschnitt, seitlich um das Spiel vergrößert, Tiefe `length_mm + axiales Spiel`,
  am Boden dieselbe Fase (hält die Wandstärke, vermeidet eine flache Brücke).
- Spiel anisotrop: Die Sockelwand mit Außennormale `m` rückt um `sqrt(mᵀ Q m)` nach außen
  (Zapfenprofil plus Ellipse). `for_print_direction` leitet `Q` und das axiale Spiel aus der
  Druckrichtung ab (Spiel in der Schicht / quer zu den Schichten).
- Werkzeugkörper für die Boolean-Operationen ragen `TOOL_OVERSHOOT_MM` über die Schnittebene
  hinaus, damit keine Werkzeugfläche koplanar zur Schnittfläche liegt.

### Platzierung

1. Anzahl aus Regel und Flächeninhalt (`max_count` deckelt).
2. Zulässig ist ein Mittelpunkt, wenn der Umkreis des Sockelquerschnitts `min_wall_mm` Abstand zu
   Umriss und Löchern hält (Innen-Offset über das Rand-Distanzfeld, Raster mit
   `PLACEMENT_GRID_CELLS` Zellen an der längeren Seite, dazu der Pol der Unzugänglichkeit als
   Näherung der breitesten Stelle der Mittelachse) und die Zusatzprüfung `extra` zustimmt
   (Haken für die 3D-Tiefenprüfung).
3. Startpunkte per Farthest-Point-Auswahl mit Mindestabstand
   `2 · Umkreisradius + min_spacing_mm`; passen weniger, werden weniger geliefert
   (`PlacementResult::requested` nennt die gewünschte Zahl).
4. Lloyd-Relaxation über die ganze Fläche; ein relaxiertes Ergebnis wird nur übernommen, wenn es
   alle Regeln weiter erfüllt.

Alles ist deterministisch (keine Zufallszahlen, keine Abhängigkeit von Hash-Reihenfolgen).
Manuelle Punkte prüft `check_manual` gegen den exakten gedrehten Sockelumriss und meldet den Grund
(`OutsideFace`, `TooCloseToEdge`, `TooCloseToConnector`, `Rejected`); `nearest_valid` liefert die
nächste zulässige Stelle zum Einrasten.

### Anwendung

`apply_connectors` prüft optional je Verbinder die Tiefe (`depth_clear`: Sockel plus
`min_wall_mm` darf keine andere Fläche des Teils berühren, also keine schrägen Wände oder dünnen
Stellen hinter der Schnittfläche), fasst alle Werkzeuge eines Teils zu einem Netz zusammen und
ruft je Teil **eine** Boolean-Operation auf: Teilzapfen `union(A, Zapfen)` und
`difference(B, Sockel)`, Körperzapfen `difference` auf beiden Teilen plus lose Dübel.

## Konstanten (`consts.rs`)

| Konstante | Wert | Bedeutung |
|---|---|---|
| `DEFAULT_CLEARANCE_MM` / `MAX_CLEARANCE_MM` | 0,2 / 1,0 | Spiel je Seite |
| `DEFAULT_CONNECTOR_SIZE_MM`, `MIN_…`, `MAX_…` | 5 / 2 / 60 | Verbindergröße |
| `DEFAULT_LENGTH_MM`, `MIN_…`, `MAX_…` | 5 / 1,5 / 60 | Eingriffslänge je Seite |
| `DEFAULT_CHAMFER_MM`, `MAX_CHAMFER_FRACTION`, `MIN_STRAIGHT_LENGTH_MM` | 0,5 / 0,6 / 0,5 | Fase, Anteil am Inkreisradius, gerader Rest |
| `MIN_ASPECT`, `MAX_ASPECT` | 0,25 / 4 | Seitenverhältnis Quader |
| `DEFAULT_CYLINDER_SEGMENTS`, `MIN_…`, `MAX_…` | 32 / 8 / 128 | Seiten des Zylinders |
| `DEFAULT_MIN_WALL_MM` | 1,2 | Wand zwischen Sockel und Rand/Loch/Rückseite |
| `DEFAULT_MIN_SPACING_MM` | 2,0 | Material zwischen zwei Sockeln |
| `DEFAULT_AREA_PER_CONNECTOR_CM2` | 4,0 | Fläche je Verbinder |
| `DEFAULT_COVERAGE_PERCENT` | 10 | Verbinderfläche in % |
| `MAX_CONNECTORS_PER_FACE` | 64 | Obergrenze automatische Platzierung |
| `TOOL_OVERSHOOT_MM` | 0,05 | Überstand der Werkzeugkörper |
| `KEEPOUT_START_MM`, `HIT_TOLERANCE_MM` | 0,01 / 1e-9 | Tiefenprüfung |
| `PLACEMENT_GRID_CELLS`, `LLOYD_ITERATIONS` | 96 / 32 | Platzierung |

Die Werte sind Startwerte für FDM mit 0,4-mm-Düse und noch nicht an Probedrucken geeicht.

## Was die Boolean-Bibliothek leisten muss (`BooleanOps`)

- **Eingabe `a`:** ein geschlossenes, außen-orientiertes, indiziertes (verschweißtes) Netz, bis
  etwa 1 Mio. Dreiecke, mit Dreiecksattributen.
- **Eingabe `b`:** ein Netz aus einem oder mehreren geschlossenen **konvexen** Körpern, paarweise
  disjunkt (Abstand ≥ `min_spacing`), je 8 bis etwa 400 Dreiecke. Jeder Körper kreuzt genau eine
  ebene Fläche von `a` (die Schnittfläche), ragt 0,05 mm darüber hinaus (keine koplanaren
  Flächen) und bleibt mindestens `min_wall` vom Rand der Fläche entfernt.
- **Ausgabe:** geschlossen, außen-orientiert, indiziert, mannigfaltig, ohne entartete Dreiecke und
  ohne T-Stöße; bei gleicher Eingabe bitgleich.
- **Attribute:** überlebende Dreiecke von `a` behalten ihr `tri_attr` (auch wenn sie geteilt
  werden), Flächen aus `b` tragen das `tri_attr` von `b`.
- **Lokalität:** Dreiecke von `a`, die das Werkzeug nicht berührt, kommen unverändert zurück
  (keine Neuvernetzung), damit Farben und bemalte Bereiche erhalten bleiben.
- **Genauigkeit:** neue Eckpunkte höchstens 1e-6 mm neben dem exakten Schnitt; `union` ergänzt
  genau das Werkzeugvolumen außerhalb von `a`, `difference` entfernt genau das Volumen innerhalb.
- **Fehler statt falscher Ergebnisse**, wenn das Ergebnis nicht mannigfaltig wäre.

Die Eigenschaftstests in `tests/properties.rs` sind gegen den Trait geschrieben; eine neue
Implementierung lässt sich dort anstelle von `PlanarConvexBoolean` einsetzen.

## Referenzimplementierung `PlanarConvexBoolean`

Nur für Tests und Vorführung, **keine** allgemeine Boolean-Bibliothek. Unterstützt: jede
Zusammenhangskomponente von `b` ist ein geschlossener konvexer Körper, der die Oberfläche von `a`
nur innerhalb einer ebenen Fläche kreuzt und deren Rand nicht berührt. Dann wird der betroffene
Flächenausschnitt um den Werkzeugquerschnitt neu trianguliert (Ear-Clipping mit Löchern, ohne
zusätzliche Punkte) und die passende Werkzeughälfte eingenäht. Alles andere wird als Fehler
gemeldet (`NoContact`, `NonPlanarContact`, `ToolLeavesFace`, `ToolNotConvex`, `Topology`,
`Triangulation`). `a` muss indiziert sein; Dreieckssuppen (rohe STL) funktionieren nicht. Der neu
triangulierte Ausschnitt bekommt ein einziges Attribut (das des ersten Dreiecks im Ausschnitt).

## Grenzen

- Schnittflächen müssen eben sein; verzahnte Schnitte („Interlocking“) sind nicht abgedeckt.
- `Region2` setzt einfache, sich nicht berührende Schleifen voraus (`is_simple()` prüft in O(n²)).
- Die automatische Platzierung rechnet mit dem Umkreis des Sockels; längliche Quader könnten in
  schmalen Flächen enger sitzen, als sie gesetzt werden. Manuelle Punkte werden exakt geprüft.
- Farthest-Point liefert nicht die größtmögliche Anzahl; bei knapper Fläche können weniger
  Verbinder herauskommen, als geometrisch möglich wären.
- Dreiecksecken sind spitz (keine Verrundung); der Zylinder ist ein Vieleck mit Ecken auf dem
  Nennradius, also minimal kleiner als der Nennkreis.
- `triangulate` ist Ear-Clipping in O(n²) bis O(n³) und für Umrisse mit einigen tausend Punkten
  gedacht.
- `check` (schlanke Dichtheitsprüfung) und `solid::extrude_region` (Prisma über einer Fläche mit
  Löchern) entstanden, bevor `splitter-mesh::validate` und `splitter-testkit` da waren. Die Tests
  prüfen die Ergebnisse zusätzlich mit `splitter_mesh::validate::analyze(..).is_clean()`; bei der
  Übernahme kann `check` durch den Validator des Mesh-Crates ersetzt werden.

## Tests und Messung

```
cargo test -p splitter-connectors --release
SPLITTER_PROPTEST_CASES=20000 cargo test -p splitter-connectors --release --test properties
cargo run --release -p splitter-connectors --example large_face -- 2000 125
```

Stand 26.11.2026 auf ObiWan (Release-Build, ein Kern):

- `cargo test`: 18 Unit-Tests, 8 Eigenschaftstests (256 bzw. 128 Fälle), 3 Testkit-Tests grün.
- Härtelauf mit 20000 Fällen je Eigenschaft grün (355 s).
- Großmodell (`large_face 2000 125`): zwei Teile mit je 604 804 Dreiecken, Schnittfläche
  112 cm² mit 2400 Randpunkten und zwei Löchern, 28 Verbinder: Platzierung 0,26 bis 0,32 s,
  Tiefenprüfung plus beide Boolean-Aufrufe 0,62 bis 1,12 s, Ergebnis wasserdicht.

## Lizenzen

- Laufzeit: nur `splitter-mesh` (MIT, dieses Repo).
- Entwicklung/Tests: `proptest` 1.x (MIT OR Apache-2.0) samt dessen Abhängigkeiten,
  `splitter-testkit` (MIT, dieses Repo).
