# splitter-assemble

Setzt die Teile eines gesplitteten (farbgetrennten) Modells wieder zu **einem Mehrfarbmodell**
zusammen (Werkzeug „Zusammenbauen“, Phase 7, Forgejo-Issue #10). Reine Bibliothek, kein Tauri,
kein `katalog-core`, `#![forbid(unsafe_code)]` über die Workspace-Lints.

Einheiten: Millimeter, rechtshändig, Z oben, Dreiecke außen-orientiert (wie `splitter-mesh`).

## Überblick

| Weg | Funktion | Wofür |
|---|---|---|
| 1. Nach Position | `assemble_by_origin` | Teile aus dem eigenen Splitter (Metadatum `splitter:origin`) |
| 2. Nach Schnittflächen | `propose_arrangement` | Teile ohne Metadaten (fremde Dateien), auch gemischt mit Weg 1 |
| 3. Von Hand | `ManualSession` | „Fläche A von Teil 1 an Fläche B von Teil 2“, Drehen/Schieben, Einrasten, Rückgängig |
| 4. Ergebnis | `build` | ein Mesh mit Farbindex je Herkunftsteil, getrennte Körper oder verschweißt, Prüfung |

Alle Wege liefern `Vec<Option<Transform>>` (Platzierung je Teil, `None` = nicht platziert); `build`
nimmt genau das entgegen. `analyze_fit` prüft jede Platzierung auf Kontakt, Lücken und Überlappung.

## Eingabe: `Part`

```rust
pub struct Part {
    pub mesh: Mesh,                              // Teil-Koordinaten (objektlokal), mm
    pub name: String,
    pub original_transform: Option<Transform>,   // Teil -> Rahmen des Originalmodells
    pub source_object: Option<String>,           // Kennung des Split-Auftrags ("model")
    pub plate: Option<u32>,                      // Platte in der Datei (nur Information)
    pub filament: Option<u32>,                   // Filament-/Farbindex, 1-basiert
    pub part_id: Option<String>,                 // Kennung des Teils ("part")
    pub piece: Option<(u32, u32)>,               // (index, count), index 0-basiert
}
```

`Part::new(name, mesh)` für Teile ohne Metadaten, `Part::with_origin(name, mesh, &origin)` für Teile
mit Metadatum (liefert zusätzlich `false`, wenn das Metadatum ungültig ist oder nicht mehr zum Mesh passt; dann ist
`original_transform` leer und das Teil läuft über Weg 2). Sobald `splitter-3mf` steht, füllt jenes
Crate diese Struktur; die Felder sind bewusst schmal gehalten.

`Transform { m: [[f64; 3]; 3], t: [f64; 3] }` ist `p -> m * p + t`; `Transform::from_rows12` /
`to_rows12` wandeln in die 12 Zahlen des Metadatums.

## Metadatenformat `splitter:origin` (Version 1) — für Agent I verbindlich

Der Splitter schreibt **je erzeugtem Teil-Objekt** einen Eintrag mit dem Schlüssel
`splitter:origin` (Konstante `ORIGIN_KEY`); der Wert ist ein JSON-Objekt in einer Zeile:

```json
{"v":1,"model":"3f6c0b9e-7a41-4d55-9f0e-0c8a2f1b77aa","part":"p2","index":2,"count":5,
 "transform":[1,0,0,12.5, 0,1,0,-3.25, 0,0,1,40],
 "source_object":"Drache","filament":3,
 "check":{"triangles":18244,"bbox":[-21.5,-10.0,0.0,18.25,14.5,36.0]}}
```

| Feld | Typ | Pflicht | Bedeutung |
|---|---|---|---|
| `v` | Ganzzahl | ja | Formatversion (Hauptversion). Leser lehnen `v` > 1 ab (`OriginError::UnsupportedVersion`), `v` = 0 ist ungültig. |
| `model` | Text | ja | Kennung des Split-Auftrags; **gleich für alle Teile eines Laufs**, verschieden zwischen Läufen (UUID oder Hash aus Quelldatei + Zeit). Nicht leer. |
| `part` | Text | ja | Kennung des Teils, eindeutig innerhalb von `model`. Nicht leer. |
| `index`, `count` | Ganzzahl | ja | 0-basierte Nummer des Teils und Gesamtzahl der Teile des Laufs (`index < count`). Daraus werden fehlende Teile erkannt. |
| `transform` | 12 Zahlen | ja | Affine Abbildung **Teil-Koordinaten → Koordinaten des Originalmodells**, zeilenweise 3×4: `[m00,m01,m02,tx, m10,m11,m12,ty, m20,m21,m22,tz]`, also `p_orig = M · p_teil + t`. Millimeter. Starr (Drehung + Verschiebung); Spiegelung und Skalierung werden gelesen, aber gewarnt. |
| `source_object` | Text | nein | Name des Quellobjekts in der Ursprungsdatei (nur Anzeige). |
| `filament` | Ganzzahl | nein | Filament-/Farbindex des Teils, 1-basiert. |
| `check` | Objekt | empfohlen | Fingerabdruck des Meshes, für das der Eintrag geschrieben wurde: `triangles` (Anzahl) und `bbox` = `[min_x,min_y,min_z,max_x,max_y,max_z]` in Teil-Koordinaten. |

Regeln:

- **„Teil-Koordinaten“ sind die Vertex-Koordinaten des Objekts, wie sie in der Datei stehen**, vor
  jeder Build-/Platten-Transformation. Wo das Teil auf der Platte liegt, ist für das Metadatum
  gleichgültig; der Slicer darf das Objekt verschieben und drehen, solange er die Vertices nicht
  umrechnet.
- Legt der Splitter das Teil neu ab (z. B. Schnittfläche nach unten, auf Z = 0), schreibt er in
  `transform` die **Umkehrung** dieser Ablage. Bleibt das Teil an Ort und Stelle, ist `transform` die
  Einheitsabbildung `[1,0,0,0, 0,1,0,0, 0,0,1,0]`.
- `check` schützt vor veralteten Einträgen: backt ein Programm eine Platzierung in die Vertices ein
  oder vereinfacht das Netz, passt der Fingerabdruck nicht mehr (Dreieckszahl ungleich oder Bounding
  Box weiter als 0,01 % der größten Ausdehnung daneben). Der Leser verwirft dann die Transformation
  (`Part::with_origin` liefert `false`) und das Teil wird über die Schnittflächen zugeordnet.
- Unbekannte Felder werden überlesen. Neue optionale Felder erhöhen `v` nicht; eine Änderung der
  Bedeutung vorhandener Felder erhöht `v`.
- Zahlen als normale JSON-Zahlen mit voller Genauigkeit (kürzeste eindeutig rückwandelbare
  Darstellung; `serde_json` mit `float_roundtrip` liest sie bitgenau zurück — per Eigenschaftstest
  belegt).
- Ablageort in der 3MF (Vorschlag, Entscheidung bei Agent I): in der Kern-Spezifikation als
  `<metadatagroup><metadata name="splitter:origin">…</metadata></metadatagroup>` am `<object>`
  (Namensraum-Präfix `splitter` im `<model>` deklarieren) **und** für Bambu-/Orca-Projekte zusätzlich
  als `<metadata key="splitter:origin" value="…"/>` am zugehörigen `<object>` bzw. `<part>` in
  `Metadata/model_settings.config`, weil diese Slicer fremde Kern-Metadaten beim Speichern nicht
  sicher erhalten. Der JSON-Text ist in beiden Fällen derselbe (XML-Zeichen maskieren).

API dazu: `Origin::for_part(model, part, index, count, &transform, &mesh)` erzeugt den Eintrag samt
Fingerabdruck, `to_json()` schreibt, `Origin::parse(&str)` liest und prüft (endliche Zahlen,
nicht-singuläre Matrix, gültige Version, `index < count`, nicht-leere Kennungen,
Filament ≥ 1 und geordnete Bounding-Box-Grenzen), `matches_mesh(&mesh)` prüft den
Fingerabdruck.

## 1. Automatisch nach Position

```rust
let asm = assemble_by_origin(&parts, &Tolerance::default());
// asm.transforms : Vec<Option<Transform>>   Teil -> Originalrahmen
// asm.fit        : FitReport                Kontakt/Lücke/Überlappung je Teilepaar
// asm.warnings   : Vec<Warning>
```

`Tolerance { contact: 0.05, max_gap: 1.0, max_overlap: 0.05 }` (mm). Je Teilepaar meldet
`PairReport` die Kontaktfläche (gegenüberliegende Flächen näher als `contact`), die Lückenfläche
(parallel gegenüber, weiter als `contact`, bis `max_gap`), die größte Lücke und die größte
Eindringtiefe. Warnungen (`Warning`, als Enum für die Oberfläche übersetzbar):

`MissingOrigin`, `MixedModels` (Teile mehrerer Split-Läufe; nur die größte Gruppe wird gesetzt),
`DuplicatePiece` (gleicher Index oder gleiche Teilkennung; erstes Teil bleibt), `MissingPieces` (aus `index`/`count`), `Mirrored`, `NonRigid`, `Gap`, `Overlap`,
`Isolated` (Teil berührt kein anderes), `Unplaced`, außerdem aus `build`: `OpenMesh`,
`WeldIncomplete`, `WeldFellBack`, und aus Weg 2: `AmbiguousRotation`.

Kein Fehlalarm bei Teilen, die sich nur an einer Kante berühren, und bei dünnen Zwischenteilen
(der Raum zwischen zwei Teilen gilt nicht als Lücke, wenn ein drittes Teil ihn füllt).

## 2. Schnittflächen automatisch zuordnen

```rust
let prop = propose_arrangement(&parts, None, &MatchOptions::default());
// oder gemischt: Teile mit Metadatum bleiben fest, der Rest wird angelegt
let prop = propose_arrangement(&parts, Some(&asm.transforms), &MatchOptions::default());
```

Ablauf:

1. **Ebene Flächen je Teil** (`extract_planar_faces`): zusammenhängende koplanare Dreiecke mit
   Normale, Schwerpunkt, Fläche, Umfang, Hauptträgheitsmomenten und **Randschleifen** (außen und
   Löcher). Erst strenger Durchlauf, dann Nachwachsen gegen die ausgeglichene Ebene mit einer
   Schichtdicke, die sich an der gemessenen Ebenheit orientiert: exakte Daten behalten exakte
   Konturen, verrauschte Deckel zerfallen nicht an Splitterdreiecken.
2. **Vorfilter** auf Fläche, Umfang und Trägheitsmomente (`area_rel_tol`, Standard 10 %).
3. **Registrierung** je Kandidatenpaar (`register_faces`): Normalen antiparallel, Konturen in der
   Ebene zur Deckung bringen — Abtastung nach Bogenlänge (128 Punkte), Prokrustes über alle
   zyklischen Verschiebungen für die Startwerte, ICP Punkt-zu-Punkt und danach Punkt-zu-Gerade,
   zum Schluss Feinabgleich auf gegenseitig nächste Eckpunkte (liefert bei Teilen aus demselben
   Netz die exakte Lage). **Löcher in der Fläche (Verbinder-Bohrungen und Zapfenfüße) dienen als
   Marker**: ihre Schwerpunkte liefern zusätzliche Startwinkel und gehen in die Bewertung ein, damit
   auch runde Querschnitte eindeutig werden.
4. **Anordnung**: Paare nach Güte (dann Fläche) absteigend; jede Fläche wird nur einmal verwendet;
   vor jedem Zusammenfügen Kollisionsprüfung der beiden Teilgruppen; Paare zwischen bereits
   verbundenen Teilen zählen als Bestätigung (Schleifenschluss) oder als Widerspruch.

Ergebnis `Proposal`:

- `transforms` — Platzierung je Teil im Rahmen des Ankerteils (größtes nicht gespiegeltes Teil,
  bekommt exakt die Identität) bzw. im Rahmen der vorgegebenen festen Teile.
- `steps` — **Reihenfolge der Zusammensetzung**: Teil, Gegenstück, die beiden Flächen, Güte,
  Abweichung, mitbewegte Teile. Schritte aus verworfenen, unverbundenen Gruppen werden entfernt;
  die Reihenfolge enthält nur tatsächlich platzierte Teile.
- `quality` — **Gütezahl 0…1**: Mittel der Schrittgüten × Anteil platzierter Teile.
  Schrittgüte = `exp(−½·(rms/match_tol)²) · (kleinere/größere Fläche) · 0,8^(Marker ohne Partner)`;
  `rms` ist die symmetrische Konturabweichung in mm (plus Marker-Abweichung), `match_tol` 0,2 mm.
  Deckungsgleiche Flächen ergeben 1,0; bei 0,2 mm mittlerer Abweichung etwa 0,6 (Standardgrenze
  `min_quality`).
- `conflicts` — `FaceTaken` (Fläche schon vergeben, mit Güte der verworfenen Alternative),
  `Collision` (Körper würden sich durchdringen), `Inconsistent` (widerspricht der Anordnung),
  `MirroredPart` (passt nur gespiegelt).
- `confirmations`, `unplaced`, `warnings`, `faces`, `candidates` (alle Kandidaten, bester zuerst).

Spiegelung: `register_faces` prüft zusätzlich die gespiegelte Hypothese. Ein gespiegeltes Teil wird
als Konflikt gemeldet und nicht platziert; mit `allow_mirror: true` wird es mit spiegelnder
Transformation gesetzt (Warnung `Mirrored`, `build` dreht dann den Umlaufsinn).

## 3. Von Hand

```rust
let mut s = ManualSession::new(&parts, FaceOptions::default());
let fixed  = s.pick_face(0, picked_triangle_of_part_0).unwrap();   // FaceRef
let moving = s.pick_face(1, picked_triangle_of_part_1).unwrap();
let r = s.mate(&MateRequest::new(moving, fixed))?;                  // Einrasten auf Kontur
s.rotate(1, 15.0)?;        // um die Flächennormale drehen (Grad)
s.slide(1, [0.5, 0.0])?;   // in der Flächenebene schieben (mm, Achsen der festen Fläche)
s.set_gap(1, 0.2)?;        // Abstand der Flächen
s.undo(); s.redo();
let placements = s.transforms();
let result = s.build(&BuildOptions::default());
```

- `faces(part)` listet die wählbaren ebenen Flächen, `pick_face(part, dreieck)` liefert die Fläche
  unter einem angeklickten Dreieck (auch kleine, die nicht in der Liste standen).
- `MateRequest { moving, fixed, rotation_deg, offset, gap, snap }`, `Snap::None` (genau wie
  angegeben), `Snap::Angle(schritt)` (Winkelraster) oder `Snap::Contour` (Konturen registrieren; von
  mehreren gleich guten Lösungen die dem angegebenen Winkel nächste; passt nichts, bleibt es bei der
  freien Lage und `snapped` ist `false`).
- `MateResult` gibt die neue Transformation, alle mitbewegten Teile, den wirksamen Winkel/Versatz
  und die Passgüte zurück. Teile, die an das bewegte Teil angelegt wurden, wandern mit.
- `set_transform` setzt ein Teil frei, `check(&tol)` prüft Lücken/Überlappung, `undo`/`redo` über
  alle Änderungen. Fehler: `SamePart`, `Cycle`, `NotMated`, `UnknownPart`, `UnknownFace`.
- `mate_transform(a, b, winkel, versatz, abstand, gespiegelt)` ist die zugrunde liegende
  geschlossene Formel, falls die Oberfläche eine Vorschau während des Ziehens rechnen will.

## 4. Ergebnis

```rust
let out = build(&parts, &transforms, &BuildOptions {
    mode: BodyMode::SeparateBodies,   // oder WeldSeams
    color: ColorBy::Filament,         // PartIndex | KeepAttributes
    ..Default::default()
});
// out.mesh       ein Mesh, tri_attr = Farbindex je Dreieck
// out.tri_part   Herkunftsteil je Dreieck
// out.bodies     je Teil: Dreiecksbereich, Farbe, Volumen, Topologie
// out.topology, out.is_watertight(), out.volume, out.area, out.fit, out.warnings
```

- **`SeparateBodies`** (Standard, Ziel für den Mehrfarbdruck): jedes Teil bleibt ein geschlossener
  Körper im selben Objekt; `bodies[i].triangles` ist der Dreiecksbereich, den `splitter-3mf` als
  Körper/Farbgruppe schreiben kann.
- **`WeldSeams`**: Nahtflächen werden entfernt, die Teile zu einer Hülle vernäht; die Farben der
  Außenflächen bleiben. Schritte: Eckpunkte über Teile hinweg zusammenfassen (engstes Paar zuerst,
  nie zwei Eckpunkte desselben Teils), deckungsgleiche ebene Nahtflächen mit gleicher Kontur
  entfernen (beliebige Triangulierung beider Seiten), identische gegenläufige Dreiecke entfernen
  (nicht ebene Nähte), Reste bereinigen, T-Stöße an den Nahträndern durch Teilen der angrenzenden
  Dreiecke schließen. Wird das Ergebnis nicht wasserdicht, fällt `build` auf getrennte Körper zurück
  (`fallback_to_bodies`, Warnungen `WeldIncomplete` + `WeldFellBack`).
- Farbindex: `Filament` nimmt `Part::filament`, sonst Teilnummer + 1; `PartIndex` immer Teilnummer +
  1; `KeepAttributes` lässt vorhandene `tri_attr` ≠ 0 der Teile stehen (bereits mehrfarbige Teile).
- Prüfung: Topologie je Körper und gesamt (offene, nicht-mannigfaltige, gegenläufige Kanten),
  Volumen, Fläche, optional `check_fit` (Lücken/Überlappung wie oben). Spiegelnde Platzierungen
  drehen den Umlaufsinn, damit die Hülle außen-orientiert bleibt.

## Weitere Bausteine

`bvh::Bvh` (nächster Punkt, Innen-Test per Strahlparität mit Mehrheitsentscheid), `topo` (Verschweißen
von Eckpunkten, Kantenstatistik, Fläche), `math` (Vektoren, `Transform`). `refslice` enthält einen
**Referenz-Slicer** (Ebenenschnitt mit Deckel, Ohrenabschneiden mit Löchern) und prozedurale
Referenzmodelle (Quader, Ikosphäre, asymmetrischer „Blob“, Torus, L-Winkel, Hohlkasten). Das ist
Testinfrastruktur, nicht der Produkt-Slicer. Die zusätzlichen Integrationstests in
`tests/workspace.rs` verwenden unabhängig davon `splitter-testkit` und den
`ReferenceSlicer` aus `splitter-fit`.

## Grenzen

- **Automatische Flächenzuordnung nur für ebene Schnittflächen mit 1:1-Kontur.** Farbtrennungen,
  die der Farbgrenze folgen, haben in der Regel nicht ebene Nähte: dafür ist Weg 1 (Metadatum) da.
  Nicht ebene Nähte ohne Metadatum werden nicht erkannt.
- **Versetzte Schnitte (T-Stöße)**: Liegt einer ganzen Schnittfläche auf der anderen Seite eine in
  zwei Teile geschnittene Fläche gegenüber, findet Weg 2 das Paar nicht (die Teilflächen einzeln
  passen nicht zur ganzen). Rasterschnitte, bei denen jede Ebene durch alle Teile geht, sind 1:1 und
  funktionieren. Für T-Stöße: Weg 1 oder Weg 3. Gleiches gilt für `WeldSeams` (dann Rückfall auf
  getrennte Körper).
- **Mehrdeutigkeit ist grundsätzlich**: Kongruente Flächen (Quaderstücke, runde Querschnitte ohne
  Marker) lassen mehrere gültige Anordnungen zu. Gemeldet wird das über `symmetry_order` /
  `AmbiguousRotation` und über `FaceTaken`-Konflikte mit gleicher Güte; entschieden wird nach Güte,
  dann Fläche. Ebene Außenflächen des Originals sind von Schnittflächen nicht unterscheidbar.
  Insbesondere sind bei geraden Prismen äußere Stirnflächen und Schnittflächen kongruent.
  Ohne Metadaten sind deshalb weder exakte ursprüngliche Anordnung noch Spiegelungserkennung
  allgemein garantierbar; eine hohe Güte beweist Konturpassung, nicht die ursprüngliche Lage.
  Der exakte Fremdteil-Nachweis nutzt eine asymmetrische, sich verjüngende Testkit-Extrusion.
- Kleine Flächen: Standardmäßig zählen nur Flächen ≥ 4 mm², ≥ 0,2 % der Teiloberfläche und ≥ 2 % der
  größten ebenen Fläche des Teils (sonst passen Facetten grober Rundungen zufällig aufeinander).
  Kleine Nebenschnittflächen neben einer großen fallen damit heraus; einstellbar in `FaceOptions`.
- Verbinder: Zapfen und Bohrung haben wegen des Spiels unterschiedliche Lochkonturen. Als Marker
  genügt der Schwerpunkt; verschweißt wird eine solche Naht nicht (Lochzahl/Kontur ungleich →
  getrennte Körper). Ob Zapfen und Bohrung ineinander passen, prüft nur `analyze_fit` (Überlappung).
- Überlappungsprüfung ist stichprobenbasiert (Eckpunkte und Dreiecksmitten gegen das andere Teil):
  sehr dünne Durchdringungen zwischen den Stichproben können unbemerkt bleiben. Der Innen-Test setzt
  geschlossene Teile voraus (offene Teile → Warnung `OpenMesh`).
- Abstände gelten für starre Platzierungen; nicht starre Metadaten (Skalierung) werden gewarnt, die
  Prüfwerte sind dann nur Näherungen.
- Verrauschte Teile (z. B. nach Export mit gerundeten Koordinaten) brauchen gelockerte
  `FaceOptions` (`dist_tol`, `angle_tol_deg`); verschweißen lässt sich so ein Ergebnis in der Regel
  nicht (Rückfall auf getrennte Körper).
- Rechenzeit der Kollisionsprüfung wächst mit der Zahl der Teilepaare; für sehr viele Teile ist
  `check_collisions: false` vorgesehen.

## Tests und Messung

- `cargo test -p splitter-assemble --release` — Modultests, Ende-zu-Ende-Tests
  (`tests/assemble.rs`) und Eigenschaftstests (`tests/prop.rs`, proptest): Referenzmodelle per
  Referenz-Slicer zerlegen, zufällig verstreuen, per Metadatum bzw. per Flächenzuordnung wieder
  zusammensetzen → deckungsgleich mit dem Original (Hausdorff-Abstand), Volumen- und
  Flächenbilanz; dazu Rauschen, Teilverlust, Spiegelung.
- `cargo run --release -p splitter-assemble --example bench -- 8 3` — Zeitmessung mit 1,3 Mio.
  Dreiecken.

Zusätzliche Belege in `tests/workspace.rs` (je Eigenschaft 24 Fälle, ohne verworfene Schnitte):

- Testkit-Gitterquader, Ikosphäre und L-Form → `splitter-fit::ReferenceSlicer` → zufällige
  Platzierungen → JSON-Metadaten → Original. Prüfung von Volumen, Oberfläche/Vertex-Abstand,
  Wasserdichtigkeit und Herkunftsfarben; Verschweißen ausdrücklich **ohne Rückfall**.
- Gespiegelte Platzierungen und fehlendes Teil mit Metadaten.
- Fremdteile mit unterscheidbaren Konturen: exakte Registrierung, Reihenfolge, Güte,
  wiederholt identisches Ergebnis, Koordinatenrauschen bis 0,002 mm und Spiegelung mit/ohne Freigabe.
- Ungültige direkt konstruierte Metadaten, Fingerabdruck-Toleranz, doppelte Teilkennungen
  und Ausschluss nicht platzierter Gruppen aus der Zusammensetzungsreihenfolge.

Lokale Abschlussprüfung (Anakin, 26.11.2026):

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-assemble-target cargo fmt -p splitter-assemble --check
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-assemble-target cargo clippy -p splitter-assemble --all-targets -j 2 --locked -- -D warnings
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-assemble-target cargo test -p splitter-assemble --release -j 2 --locked
```

Ergebnis: Formatcheck ohne Ausgabe (Exit 0), Clippy `Finished dev profile` (Exit 0).
Release-Test: **46 bestanden, 0 fehlgeschlagen, 0 ignoriert**:

```text
test result: ok. 21 passed; 0 failed; 0 ignored  (Modultests)
test result: ok. 12 passed; 0 failed; 0 ignored  (assemble)
test result: ok. 7 passed; 0 failed; 0 ignored   (prop)
test result: ok. 6 passed; 0 failed; 0 ignored   (workspace)
test result: ok. 0 passed; 0 failed; 0 ignored   (Doc-tests)
```

Die Wiederholung auf ObiWan bleibt beim Koordinator. Die Millionen-Dreieck-Messung wurde in
diesem Auftrag nicht ausgeführt; aus dem vorhandenen Benchmark-Beispiel wird kein Messergebnis
abgeleitet. Kein Remote-Zugriff oder Issue-Kommentar in diesem Auftrag.

## Abhängigkeiten und Lizenzen

| Crate | Zweck | Lizenz |
|---|---|---|
| `splitter-mesh` (Workspace) | Mesh-Typ | MIT |
| `serde` (mit `derive`) | `splitter:origin` lesen/schreiben | MIT OR Apache-2.0 |
| `serde_json` (mit `float_roundtrip`) | JSON, bitgenaue Zahlen | MIT OR Apache-2.0 |
| `splitter-testkit` (Workspace, nur Tests) | Gemeinsame Referenzmodelle und Topologieprüfung | MIT |
| `splitter-fit` (Workspace, nur Tests) | Unabhängiger Referenz-Slicer | MIT |
| `proptest` (nur Tests) | Eigenschaftstests | MIT OR Apache-2.0 |

Transitive Abhängigkeiten von `serde`/`serde_json` (`serde_derive`, `proc-macro2`, `quote`, `syn`,
`unicode-ident`, `itoa`, `ryu`, `memchr`) stehen alle unter MIT OR Apache-2.0 (`unicode-ident`
zusätzlich Unicode-3.0 für die Datentabellen).

## Wünsche an `splitter-mesh`

Dieses Crate bringt vorerst eigene Kopien mit von: Vektor-/Transformationsrechnung, Verschweißen,
Kantenstatistik, BVH. Sobald der Kern das anbietet, können `math`, `topo` und `bvh` hier entfallen.
`splitter-mesh` selbst wurde nicht geändert.
