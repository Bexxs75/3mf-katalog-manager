# splitter-3mf

3MF vollständig lesen und für gesplittete Teile wieder schreiben, dazu STL- und OBJ-Ausgabe.
Reine Rust-Bibliothek ohne Tauri- oder Katalog-Abhängigkeit, `#![forbid(unsafe_code)]`.

Was eine Datei enthält, bleibt erhalten: jeder Archiv-Eintrag liegt mit seinem Inhalt im
`Package`, und was nicht verändert wird, wird mit identischem Inhalt zurückgeschrieben. Das gilt
auch für Einträge, die dieses Crate nicht kennt.

## Aufbau

| Modul | Aufgabe |
|---|---|
| `package` | ZIP-Container mit Limits lesen und deterministisch schreiben (`Package`, `Entry`) |
| `xml` | eigener, strenger XML-Leser und -Schreiber (kein DTD, keine Entities außer den fünf festen) |
| `model` | ein `.model`-Teil: Objekte, Netze, Komponenten, Build, Metadaten; Unbekanntes als Baum (`ModelPart`) |
| `document` | die ganze Datei (`Document`): Modelle, Projektdaten, aufgelöste Objekte, Schreiben |
| `bambu` | `model_settings.config` (Objekte, Teile, Platten, Zusammenbau-Ansicht), Filamente, Plattenraster, Slice-Daten, PrusaSlicer-Konfiguration |
| `paint` | Bemalung je Dreieck: Art des Attributs, Hauptfarbe, „ganzes Dreieck = Filament n“ |
| `origin` | `splitter:origin`-Eintrag schreiben und lesen (`OriginRecord`, `origin_parts`) |
| `split` | neue Teile in das Projekt schreiben (`write_split`), Herkunft für späteres Zusammenbauen (`read_part_origins`) |
| `export` | STL je Teil, STL-ZIP, OBJ mit Gruppen und Materialdatei |
| `verify` | Vergleich zweier Dokumente, Konsistenzprüfung, Plattenlage |
| `opc`, `json`, `transform`, `limits`, `error` | Hilfen |

## Lesen

```rust
use splitter_3mf::{Document, Limits};

let doc = Document::read(&bytes)?;                 // oder read_with(&bytes, &Limits::…)
doc.structure();                                   // Core | Bambu | Prusa
for b in doc.build_objects()? {                    // ein Eintrag je Build-Item
    // b.object_id, b.name, b.transform (mm), b.plate, b.extruder, b.printable
    let obj = doc.resolve_object(b.object_id)?;    // alle Netze des Objekts, im Objekt-Koordinatensystem, mm
    // obj.mesh: splitter_mesh::Mesh, tri_attr = Filament je Dreieck (1-basiert, 0 = unbekannt)
    // obj.columns: Dreiecks-Attribute der Quelle als Text (paint_color, paint_supports, …)
    // obj.parts: welcher Dreiecksbereich aus welchem Teil stammt; obj.skipped: Modifier u. Ä.
}
doc.filaments();        // Farbe/Material je Filamentplatz
doc.model_settings()?;  // Objekte, Teile, Platten, Zusammenbau-Ansicht (Bambu/Orca)
doc.plate_grid();       // Lage der Platten im Weltkoordinatensystem
doc.sliced_plates()?;   // Druckzeit, Verbrauch je Platte, falls geslict
doc.plate_thumbnail(1); // Plattenbild (PNG)
```

Gelesen wird:

- **3MF Core:** Objekte mit Netz oder Komponenten, Build-Items mit Transformation, Einheit
  (`ModelPart::unit`, aufgelöste Netze sind immer Millimeter), mehrere Objekte, `printable`.
- **Produktions-Erweiterung:** `p:path` an Komponenten und an Build-Items (alte Bambu-Dateien
  legen das ganze Objekt in ein Unter-Modell), `p:UUID` bleibt als Attribut erhalten.
- **Bambu Studio/OrcaSlicer:** `3D/Objects/*.model`, `Metadata/model_settings.config` (Name,
  Filament je Objekt und Teil, Teilart, Platten mit Instanzen, `assemble`),
  `project_settings.config` (Filamentfarben, Druckbett), `slice_info.config`, Plattenbilder.
- **PrusaSlicer:** `Metadata/Slic3r_PE_model.config` (Name, Extruder, Volumen als
  Dreiecksbereiche, Modifier), `Slic3r_PE.config` (Filamentfarben).
- **Material-/Farbgruppen:** `basematerials`, `m:colorgroup` (`ModelPart::material_groups`).
- **Bemalung je Dreieck:** jedes zusätzliche Attribut von `<triangle>` wird als Textspalte
  gelesen (`TriColumn`), also auch `paint_color`, `paint_supports`, `paint_seam`,
  `paint_fuzzy_skin`, `face_property`, `slic3rpe:mmu_segmentation`, `slic3rpe:custom_supports`,
  `pid`/`p1`/`p2`/`p3`. Der Text wird nie verändert.

Die Kodierung der Bemalung folgt der Formatbeschreibung von Spike S1
(`spike/S1-bemalungsformat.md`, `spike/splitter-paint/src/tree.rs`). Dieses Crate wertet davon
nur aus, was die Dateiebene braucht: Hauptfarbe eines Dreiecks (`paint::dominant_state`,
`paint::area_shares`) und das Schreiben von „ganzes Dreieck = Filament n“
(`paint::encode_leaf`). Das Zerlegen unterteilter Dreiecke ist Aufgabe des Bemalungs-Crates.

## Schreiben

- `Document::write()` schreibt jede unveränderte Datei des Archivs mit identischem Inhalt
  (Reihenfolge, Kompressionsart und Zeitstempel der Einträge bleiben). Geänderte Modell-Teile
  (`model_mut`, `insert_model`) werden neu erzeugt.
- `Document::write_reserialized()` erzeugt alle Modell- und XML-Teile neu (gleicher Inhalt,
  andere Bytes). Damit prüfen die Tests, dass das Lesen nichts verliert.

### Gesplittete Teile

```rust
use splitter_3mf::{write_split, SplitOptions, SplitPart};

let mut part = SplitPart::new(source_object_id, mesh);   // Netz im Koordinatensystem des Originalobjekts, mm
part.name = None;            // None → „<Original> – Teil n“
part.filament = Some(2);     // None → Filament des Originals
part.plate = None;           // nur bei PlateMode::Keep: eigene Platte
part.columns = vec![];       // Bemalung als Text je Dreieck (optional)
let (bytes, report) = write_split(&doc, &[part /* … */], &SplitOptions::default())?;
```

`SplitOptions`:

- `plate_mode`: `Keep` (Teile bleiben am Platz des Originals), `PerFilament` (je Filament eine
  eigene Platte), `PerPart` (je Teil eine Platte).
- `SplitOptions::plate_per_colour()` = `PerFilament` + `single_colour`: **je Farbe eine eigene
  Druckplatte, einfarbige Teile** ohne Farbbemalung (Anforderung aus Issue #1).
- `paint_from_tri_attr`: `mesh.tri_attr` wird als Farbbemalung geschrieben, wo es vom Filament
  des Teils abweicht.
- `drop_to_bed`, `keep_source`, `name_pattern`, `gap`, `thumbnails` (`Remove` oder
  `Replace(Vec<(Platte, PNG)>)`).

Was dabei mit dem Original passiert:

- Gesplittete Objekte werden durch je ein Objekt pro Teil ersetzt. Nicht gesplittete Objekte
  bleiben unverändert, auch auf ihrer Platte.
- Bambu/Orca: je Teil ein eigenes `3D/Objects/teil_<id>.model`, Verweis mit `p:path`,
  Beziehungen in `3D/_rels/3dmodel.model.rels`; `model_settings.config` bekommt Objekt- und
  Teil-Einträge (Name, Filament, Druckeinstellungen des Originals), die Plattenliste wird neu
  geschrieben (fortlaufende Nummern, eindeutige `identify_id`), die Zusammenbau-Ansicht
  (`assemble`) zeigt die Teile an ihrer Originalposition. Verschiebt sich das Plattenraster,
  wandern die unveränderten Objekte mit ihrer Platte mit.
- PrusaSlicer: Netze im Wurzelmodell, `Slic3r_PE_model.config` passend neu.
- Entfernt wird, was die alten Objekte nach Reihenfolge oder Plattennummer beschreibt und sonst
  falsch wäre: Plattenbilder und Paket-Thumbnail samt Beziehungen (Titelbilder unter
  `Auxiliaries/` bleiben, sie zeigen das Modell, nicht eine Platte), Verweise auf nie
  vorhandenen G-Code, geslicter G-Code,
  `plate_N.json`, die Platten in `slice_info.config`, `cut_information.xml`,
  Schichthöhenprofile, Bereichs-Einstellungen, eigener G-Code je Schicht. Die Liste steht in
  `SplitReport::removed_entries`.
- Alles andere bleibt Byte für Byte: Projekteinstellungen, Filamente, `Auxiliaries/…`,
  unbekannte Einträge.

**`splitter:origin` (Format Version 1, festgelegt in `splitter-assemble/README.md`):** jedes
neue Teil-Objekt trägt einen JSON-Eintrag mit `v`, `model`, `part`, `index`, `count`,
`transform`, `source_object`, `filament` und `check` (Dreieckszahl, Bounding Box des Netzes in
mm). Ablage: im Wurzelmodell als `<metadatagroup><metadata name="splitter:origin"
preserve="1">…</metadata></metadatagroup>` am `<object>` (Präfix `splitter` =
`urn:x-modell-splitter:3mf:origin:1`, kein `requiredextensions`, andere Programme überlesen
es) und bei Bambu/Orca zusätzlich als `<metadata key="splitter:origin" value="…"/>` am Objekt in
`model_settings.config`. Festlegungen dieses Crates:

- `model` = `<Lauf-Kennung>/<Id des Quellobjekts>`: alle Teile eines Quellobjekts bilden eine
  Gruppe; werden in einem Lauf zwei Objekte geteilt, entstehen zwei Gruppen.
  Lauf-Kennung: `SplitOptions::run_id` oder deterministisch (FNV-1a über die Quelldatei und
  die Teilnetze, als UUID geschrieben); gleiche Eingabe ergibt dieselbe Datei.
- `part` = `p<index>`, `index` 0-basiert in Reihenfolge der Teile je Quellobjekt.
- `transform` = Einheitsabbildung, weil die Teilnetze im Koordinatensystem des Quellobjekts
  geschrieben werden; wo das Teil auf der Platte steht, sagt das Build-Item.
- `check` wird aus dem Netz in Millimetern berechnet (bei anderer Modell-Einheit also nach
  der Umrechnung, wie `resolve_object` es liefert).
- Wird ein Teil erneut geteilt, wird der alte Eintrag nicht übernommen.

Lesen: `origin::origin_parts(&doc)` liefert je Build-Objekt Name, Netz, Platte, Filament, den
Eintrag als Text (`raw`, für `splitter_assemble::Origin::parse`) und geprüft (`record`), sowie
den Fundort (Modell zuerst, sonst `model_settings.config`). Das reicht, um
`splitter_assemble::Part::with_origin` zu füllen.

**Was das Speichern im Slicer übersteht** (geprüft mit Bambu Studio 02.09.01.70,
`--export-3mf`, 6 geteilte Dateien): Bambu Studio verwirft die Einträge am Objekt, den
Schlüssel in `model_settings.config` und `Metadata/modell_splitter.json`, behält aber
Metadaten auf Modellebene. Deshalb stehen alle Einträge zusätzlich als JSON-Liste in
`<metadata name="splitter:origins">` des Wurzelmodells. `origin_parts` ordnet sie Objekten ohne
eigenen Eintrag über den Fingerabdruck zu (die Objekt-Ids ändert Bambu beim Speichern); passen
mehrere Einträge, wird nur zugeordnet, wenn sie austauschbar sind (gleiche Gruppe, gleiche
Transformation). Ergebnis nach dem Neuspeichern: alle 14 Teile der 6 Dateien gefunden,
`splitter_assemble::Origin::parse` und `Part::with_origin` nehmen sie an,
`assemble_by_origin` setzt alle. OrcaSlicer ist nicht geprüft (nicht installiert).
PrusaSlicer bekommt den Eintrag nur im Modell (nicht in `Slic3r_PE_model.config`, dort wären
unbekannte Schlüssel Druckeinstellungen).

**Originalposition für das Zusammenbauen:** `Metadata/modell_splitter.json` enthält je
Teil-Instanz Herkunftsobjekt, Teilnummer, Filament, Platte, aktuelle Transformation und die
Transformation an der Originalposition. Bambu Studio und OrcaSlicer werfen unbekannte Einträge
beim Speichern weg; deshalb steht die Originalposition zusätzlich in der Zusammenbau-Ansicht,
die das Speichern im Slicer übersteht. `read_part_origins` liest beides (erst den eigenen
Eintrag, sonst die Zusammenbau-Ansicht).

## Ausgabe STL und OBJ

`export::stl_files` (je Teil eine Datei, sichere und eindeutige Dateinamen), `export::stl_zip`
(alle Teile in einem ZIP), `export::obj` (eine Datei, `o`-Gruppe je Teil, `usemtl filament_<n>`)
und `export::mtl` (Material je Filament mit dessen Farbe). Die Netzformate selbst kommen aus
`splitter-mesh`.

## Sicherheit

- ZIP: Obergrenzen für Archivgröße, Zahl der Einträge, Größe je Eintrag und gesamt,
  Kompressionsverhältnis; die angegebene Größe wird nicht geglaubt, gelesen wird durch eine
  harte Kappe. Verschlüsselte Einträge und Symlinks werden abgelehnt.
- Pfade: absolute Namen, `..`, `.`, Backslash, Laufwerksbuchstaben und Steuerzeichen werden
  beim Lesen **und** Schreiben abgelehnt. Es wird nie etwas auf die Platte entpackt.
- Doppelte Einträge: bei Teilen, die ausgewertet werden (`.model`, `.rels`, `.config`, `.xml`,
  `.json`), ein Fehler; bei anderen (Bilder, Anhänge) bleibt der erste, die übrigen stehen in
  `Package::skipped_duplicates`.
- XML: `<!DOCTYPE` und jede andere `<!…>`-Deklaration sind ein Fehler, damit gibt es weder
  externe Entities (XXE) noch Entity-Expansion. Verschachtelungstiefe und Knotenzahl sind
  begrenzt, ebenso Ecken, Dreiecke und die Vervielfachung über Komponenten; Zyklen in
  Komponenten sind ein Fehler.
- Fehler statt Absturz: jede Eingabe ergibt `Ok` oder `Err(Error)`.
- `Limits::default()` reicht für sehr große Projekte, `Limits::small()` für Tests und kleine
  Dateien.

## Prüfwerkzeuge

| Werkzeug | Zweck |
|---|---|
| `examples/corpus.rs` | Roundtrip und Split-Test über einen Ordner echter Dateien, Bericht als TSV |
| `examples/inspect.rs` | zeigt, was aus einer Datei gelesen wird, und wo eine neu erzeugte Kopie abweicht |
| `examples/summary.rs` | eine Zeile je Datei (Objekte, Dreiecke, Platten), zum Vergleich mit einem Slicer |
| `examples/resave_check.rs` | vergleicht geschriebene Dateien mit dem, was ein Slicer daraus neu speichert |
| `tools/katalog-gegenlesen/` | liest geschriebene Dateien mit dem Katalog-Parser (`katalog-core`) gegen |
| `tools/bambu-oeffnungstest.sh` | Öffnungstest mit der Bambu-Studio-Kommandozeile, ohne Fenster |

## Messungen (ObiWan, 26.11.2026, Release-Build)

Sammlung des Users (Kopie, 457 Dateien, 7,6 GB, 529 Mio. Dreiecke), `examples/corpus.rs`
mit `--split`: je Datei unverändert schreiben (Byte-Vergleich), alles neu erzeugen
(Inhaltsvergleich, aufgelöste Objekte gleich), dann das erste Objekt zweimal teilen
(`Keep` und `plate_per_colour`), Ergebnis lesen, Konsistenz, Plattenlage, Dreiecks-Multimenge
gegen das Original, `splitter:origin` mit passendem Fingerabdruck, `Auxiliaries/` und
Projekteinstellungen unverändert.

| Lauf | Ergebnis | Dauer | Spitzen-RAM |
|---|---|---|---|
| Sammlung, 4 parallel | **457/457 ohne Abweichung** | 1791 s | 22,4 GB (4 Dateien gleichzeitig, darunter die größten) |
| größte Datei allein lesen (438 MB, 30,4 Mio. Dreiecke, Bambu) | ok | 9,3 s | 3,5 GB |
| größte Datei, alle Prüfungen oben | ok | 466 s | 9,5 GB |

Median je Datei: Lesen 82 ms, alle Prüfungen 3,5 s. Die Prüfungen halten Original,
Neuerzeugung und zwei Split-Ergebnisse gleichzeitig im Speicher; ein einzelner
`write_split` braucht nur einen Teil davon (nicht getrennt gemessen).
Gegenprobe mit `splitter-assemble` (Arbeitsstand dessen Worktrees): 80 von 80 geteilten
Dateien, `Origin::parse` + `Part::with_origin` + `assemble_by_origin` setzen alle Teile.

## Abhängigkeiten und Lizenzen

| Crate | Zweck | Lizenz |
|---|---|---|
| `zip` (nur `deflate-flate2`) | ZIP lesen/schreiben | MIT |
| `flate2` (`rust_backend`, miniz_oxide) | Deflate | MIT OR Apache-2.0 |
| `splitter-mesh` | Netz | MIT (Workspace) |
| `proptest` (nur Tests) | Eigenschaftstests | MIT OR Apache-2.0 |

Alle übrigen (transitiven) Abhängigkeiten laut `cargo tree -e normal`: MIT bzw. wahlweise
MIT/Apache-2.0 (teils zusätzlich 0BSD, Zlib, Unlicense, CC0, Unicode-3.0); nichts
Copyleft.

## Grenzen

- OrcaSlicer- und PrusaSlicer-Öffnungstest nicht gemacht (nicht installiert); Bambu Studio
  02.09 öffnet und speichert geteilte Dateien (6/6).
- PrusaSlicer behält beim Speichern keine fremden Metadaten; dort hilft nur der Fingerabdruck
  bzw. das Zusammenbauen über Schnittflächen.
- Unterteilte Bemalung (`paint_color` mit Unterbaum) wird als Text unverändert mitgegeben; das
  Aufteilen bemalter Dreiecke beim Schnitt ist Aufgabe des Bemalungs-Crates.
- Einheiten außer Millimeter: Fingerabdruck in mm nach Umrechnung.
