# splitter-engine

Sidecar `mf-splitter-engine`: JSON-Zeilenprotokoll, Dateiprüfung, Fortschritt,
Abbruch und Ebenenschnitt. Keine Abhängigkeit von Tauri oder katalog-core.

## Protokoll 2 (kompatibel mit Version 1)

`hello` handelt die höchste gemeinsame Version im Bereich **1–2** aus.
`capabilities.formats` ist `["stl", "3mf"]`; zusätzlich werden OBJ-Geometriedateien
als Eingabe gelesen. Die bisherigen Befehle und Ergebnisfelder bleiben erhalten.
Neue Ergebnisfelder haben beim Deserialisieren Defaults, sodass auch alte
Engine-Antworten lesbar bleiben. Rust-Aufrufer, die Protokolltypen als Struct-Literal
bauen, müssen die neuen Felder ergänzen; Wire-Kompatibilität ersetzt keine
Rust-Quellkompatibilität.

Beispiel (jede Nachricht auf einer Zeile):

```json
{"id":1,"cmd":"hello","args":{"protocol":{"min":1,"max":2},"client":"catalog","clientVersion":"0.20.0"}}
{"id":2,"cmd":"cut_plane","args":{"input":"/tmp/source.3mf","outputDir":"/tmp/empty-output","planes":[{"origin":[0,0,5],"normal":[0,0,1]}],"outputFormat":"3mf"}}
```

`input` und `outputDir` müssen absolute Pfade sein; der Ausgabeordner muss bereits
existieren und leer sein. Die Quelldatei wird ausschließlich gelesen. Dateiendungen
werden ohne Beachtung der Groß-/Kleinschreibung erkannt. `outputFormat` (Alias
`output_format`) ist `"3mf"` oder `"stl"`. Ohne Angabe: 3MF für 3MF-Eingaben,
STL für STL/OBJ. Auch STL → 3MF und 3MF → STL sind möglich; STL enthält keine Farben.

Schnittebenen, Maße und Deckelangaben beziehen sich auf **Weltkoordinaten in mm**.
Die Geometrie wird vor dem Schnitt mit der Build-Transformation transformiert;
für 3MF wird sie danach ins Objektkoordinatensystem zurückgeführt. Spiegelungen
korrigieren die Dreiecksorientierung. Build-Transformationen werden beibehalten,
die Teile werden nicht auf das Druckbett abgesenkt.

## 3MF und Bemalung

`splitter-3mf::Document` löst Build-Objekte und ihre Komponenten auf.
`splitter-paint` dekodiert Farb-Bemalung und unterteilt Dreiecke einschließlich
T-Junction-Abgleich. Unbemalte Blätter erben das Filament ihres Volumens bzw.
Objekts. Bambu-/Orca-/Prusa-Dialekte werden anhand der Anwendung/Projektstruktur
ausgewählt. Ungültige Bemalung wird abgelehnt, nicht durch eine Hauptfarbe ersetzt.
Der Kernel übernimmt `tri_attr`; Deckel erhalten `CapAttr::Majority` (nach
Randlänge, bei Gleichstand kleinerer Attributwert). Geschrieben werden explizite
Blattcodes (`paint_color`, bei Prusa `mmu_segmentation`).

`apply_split` erzeugt einmal das vollständige Ergebnis mit gemeinsamen
Herkunftskennungen und korrekten Teilezahlen. Für jede Kombination der
Schnittseiten (`sides`) wird eine `part-NN.3mf` mit allen zugehörigen Objekten
exportiert. Ein ungeschnittenes Objekt erscheint nur in seiner Seitenkombination.
Das Protokoll liefert **einen `parts`-Eintrag je Objektteil**; mehrere Einträge
können denselben Dateinamen nennen. Beim Import/Export Dateien daher deduplizieren.
STL wird wie bisher als eine Datei pro Objektteil geschrieben.

Beim Auswählen einer Ergebnisdatei werden Build-Liste, Objektressourcen,
Objekteinstellungen, Platteninstanzen, Assembly-Referenzen und redundante
Herkunftslisten gefiltert. Leere Platten bleiben erhalten, damit Plattennummern und
Transformationen stabil bleiben. Nicht referenzierte Modell-Unterdateien können
im Archiv verbleiben; sie sind keine Build-Objekte.

Projekteinstellungen, Filamentpalette, unbekannte Archiveinträge und Titelbilder
unter `Auxiliaries/` bleiben erhalten. Namen, Build-Transformationen und
Plattenzuordnung der Quellobjekte werden übernommen. Die API vergibt **neue
Objekt-Ids**: die Quell-Id steht im Protokollfeld `objectId`, im `model`-Schlüssel
des `splitter:origin`-Records (`<runId>/<source-id>`) und in
`Metadata/modell_splitter.json`. `OriginRecord.source_object` enthält gemäß
Bibliothekskonvention den Quellnamen, nicht die numerische Id. `origin_parts`
liest die Herkunft aus den resultierenden Objekten.

Die Bibliothek entfernt veraltete Plattenbilder, Paket-Thumbnails und Slice-Daten
wie G-Code, Schichtprofile und Bereichseinstellungen. Diese würden nach dem Schnitt
falsche Geometrie beschreiben; dies ist die dokumentierte `splitter-3mf`-Konvention.

## Schnittflächen und Kennungen

`CutPlaneResult.runId` kennzeichnet den Lauf. `CutPartInfo` ergänzt:

- `partId`: eindeutige, innerhalb des Laufs stabile Kennung.
- `objectId`: numerische Quell-Objekt-Id bei 3MF, sonst `null`.
- `caps`: getrennte, kantenverbundene Deckelgebiete aus `CutTree`/`FaceTag`.
  Jedes Gebiet trägt `capId`, den nullbasierten `plane`-Index, `areaMm2`,
  flächengewichtetes `centroid`, äußere Einheitsnormale `normal` und `pair`.
- `pair`: `{partId, capId}` der Gegenfläche oder `null`, wenn keine eindeutige
  Gegenfläche existiert. Paarungen sind wechselseitig.

`triangles` und `watertight` existierten bereits und bleiben unverändert.
Flächen und Schwerpunkte werden aus den **finalen** Dreiecken berechnet, auch
wenn spätere Schnitte eine frühere Deckelfläche teilen. Paarung erfolgt innerhalb
des Quellobjekts anhand Ebene, Fläche, Schwerpunkt und entgegengesetzter Normale
(relativer Toleranzwert 1e-8). Mehrdeutige oder nicht deckungsgleiche Regionen
werden nicht willkürlich gepaart. Protokoll-Ids gelten für den Lauf; sie sind
nicht identisch mit den lokalen `p0`, `p1`, … der Herkunftsrecords.

## Abbruch, Fehler und Grenzen

Fortschrittsstufen: `read`, `cut`, `write`. Abbruch wird zwischen Objekten,
Bibliotheksaufrufen und Schreibblöcken geprüft. Die synchronen Bibliotheksaufrufe
selbst sind nicht unterbrechbar. Bei Abbruch oder Schreibfehler werden alle vom
Lauf angelegten Ausgabedateien entfernt, auch wenn der Abbruch erst nach der
letzten Datei ankommt. Fremde Dateien werden dank `create_new` nicht überschrieben.
Schlägt die Bereinigung fehl, meldet `output_cleanup_failed` die verbleibenden
Dateinamen in `params.files` (keine absoluten Pfade).

Bewusste Einschränkungen gegenüber dem Auftrag:

- Wiederholte Build-Instanzen derselben Objekt-Id werden mit `unsupported` /
  `multiple_object_instances` abgelehnt. Die Bibliothek ersetzt alle Instanzen
  durch dieselben Teilnetze; unterschiedlich transformierte Instanzen benötigen
  eine Erweiterung der instanzbezogenen Schreib-API. Auch identische Instanzen
  werden derzeit abgelehnt, damit `partId` und Dateizuordnung eindeutig bleiben.
- Modifier/Negativvolumen/Support-Blocker werden mit `project_modifiers`
  abgelehnt, statt still verloren zu gehen. Singuläre Transformationen werden
  mit `singular_transform` abgelehnt.
- Support-/Naht-/Fuzzy-Skin-Bemalung wird nicht auf neue Dreiecke übertragen;
  dieser Auftrag behandelt Farb-Bemalung.
- Wie beim bisherigen Kernel-Adapter werden `cap: false` und `separatePieces`
  akzeptiert, aber nicht umgesetzt: der Kernel deckelt immer und lässt getrennte
  Körper einer Seite in einem Teilnetz. `capped` meldet das tatsächliche Verhalten.
- Es wird kein dauerhafter Mesh-Sitzungsspeicher für spätere Befehle eingeführt.
  Dieser Auftrag ergänzt den Ergebnisvertrag; Folgeoperationen können die Dateien
  und Herkunftsrecords laden.

Die Farbflächen-Abnahme misst die ursprüngliche Außenfläche, ohne neue Deckel.
Eine Gleichheit der gesamten Oberfläche einschließlich Deckeln wäre geometrisch
unmöglich. Deckelflächen und Paarungen werden separat geprüft.

## Prüfungen und Lizenzen

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-int-a-target cargo test -p splitter-engine -p splitter-protocol --release -j 2 --locked
cargo fmt -p splitter-engine -p splitter-protocol --check
cargo clippy -p splitter-engine -p splitter-protocol --all-targets -j 2 -- -D warnings
```

Tests: bestehende STL-/Protokoll-/Clientfälle; unterteilte Zweifarbbemalung mit
Flächenbilanz; Bambu-Mehrobjektprojekt mit Einstellungen, Namen, Transformationen,
Filamenten und Herkunft; getrennte Deckelgebiete; erneuter Schnitt eines Deckels;
Spiegelung/Skalierung; ungeschnittenes Nebenobjekt; Formatwahl; Abbruch und
Schreibkonflikt mit Bereinigung; unveränderte Eingabebytes; v1-Kompatibilität.

Crate: MIT. Neue direkte Abhängigkeiten: ausschließlich Workspace-Crates
`splitter-3mf` (MIT) und `splitter-paint` (MIT). Vorhanden: `splitter-protocol`,
`splitter-kernel`, `splitter-mesh` (MIT), `serde`/`serde_json`/`sha2` (MIT/Apache-2.0).
Die Abhängigkeiten des 3MF-/Kernel-Crates dokumentieren deren eigene READMEs.

## I2d: Prüfen, Reparieren, Vereinfachen

Alle drei Befehle lesen STL/3MF über dieselbe Projekt-/Bemalungspipeline wie
`cut_plane`. `objectId` (Alias `object_id`) wählt ein Build-Objekt; ohne Angabe
werden alle bearbeitet. Bei STL ist die Objekt-Id 1. Ein unbekanntes Objekt wird
abgelehnt. Fehlerdetails sind Schlüssel, keine Pfade oder Bibliotheksfehlermeldungen.

```json
{"id":10,"cmd":"check_mesh","args":{"input":"/tmp/source.3mf"}}
{"id":11,"cmd":"repair_mesh","args":{"input":"/tmp/source.3mf","outputDir":"/tmp/repair","hole_fill":"all","min_part_volume":0.1,"intersections":"union_then_voxel"}}
{"id":12,"cmd":"simplify_mesh","args":{"input":"/tmp/source.3mf","outputDir":"/tmp/simple","keepPercent":50,"max_error":0.05,"object_id":1}}
```

- `check_mesh` schreibt keine Dateien. `objects: [{objectId, report}]` enthält den
  vollständigen `splitter_repair::CheckReport` mit dessen **snake_case**-Schlüsseln:
  `holes`, `duplicate_faces`, `nonmanifold_edges`, `nonmanifold_vertices`,
  `flipped_faces`, `orientation_conflicts`, `parts`, `self_intersections`,
  `watertight` usw. Findings enthalten Anzahl und begrenzte Positionslisten.
- `repair_mesh` verwendet `repair_with` und `ManifoldAdapter`. `holeFill` / `hole_fill`:
  `none`, `small` (bis 100 Kanten), `all` (Default). `minPartVolume` /
  `min_part_volume`: nichtnegative mm³ oder null. `intersections`: `keep`, `union`,
  `voxel`, `union_then_voxel` (Default). Voxelparameter entsprechen den Defaults des
  Repair-Crates. Ohne Feature wird ein benötigter Union-Kernel als
  `unsupported` / `manifold_unavailable` gemeldet, nicht durch Voxel versteckt.
- `simplify_mesh`: `keepPercent` / `keep_percent` in (0,100], optional `maxError` /
  `max_error` in mm, nichtnegativ. Farbgrenzen bleiben geschützt. Prozent ist ein
  Ziel: Topologie, Farbgrenzen oder Fehlergrenze können eine stärkere Reduktion
  verhindern (`report.simplification.stopped_early`). Ein vorher wasserdichtes Netz
  darf nicht offen zurückgegeben werden.

Reparatur und Vereinfachung schreiben **eine `part-01.3mf` mit dem vollständigen
Projekt**, auch für STL-Eingaben (gemäß dem konkreten I2d-Auftrag). Nicht ausgewählte
Objekte bleiben enthalten. Ergebnis: `{files, objects: [{objectId, assessment,
report}]}`. Reparatur liefert die originale `Assessment`, Vor-/Nachprüfung und
Schritte. Vereinfachung liefert Volumina, prozentuale Änderung, Dreieckszahlen,
`watertight_after`, `risky` (offen oder >5 % Volumenänderung), Hinweise sowie den
originalen SimplifyReport und die Nachprüfung. Berichtsfelder der Bibliothek sind
snake_case; die Protokollhülle ist camelCase. Reparatur kann unvollständig bleiben:
`watertight_after`, `risky`, `notes` und die Nachprüfung müssen ausgewertet werden.

Die Schreib-API erzeugt neue numerische Objekt-Ids. `objectId` nennt die Quell-Id.
Vorhandene `splitter:origin`-Identitäten (`model`, `part`, Transformation) bleiben
bei Eins-zu-eins-Änderungen erhalten; der Geometrie-Fingerabdruck wird aktualisiert,
einschließlich Modell-/Slicer-Metadaten und Herkunftssammlung. Für zuvor ungeteilte
Objekte erzeugt die Bibliothek Herkunftseinträge. Projektdaten, Transformationen und
Farb-Bemalung folgen den oben beschriebenen I2a-Konventionen; veraltete Slice-Daten
werden entfernt.

## I2d: Verbinder auf zwei Schnittteilen

`add_connectors` erwartet exakt zwei 3MF-Dateien und je Teil `partId` plus `caps`
aus dem **zugehörigen `cut_plane`-Ergebnis**. Falls eine Datei mehrere Build-Objekte
enthält, ist `objectId` erforderlich (die aktuelle Id in der Ergebnisdatei, nicht
die Quell-Id des früheren Schnitts). `pairs` benennt Gegenflächen wechselseitig.
Die Metadaten werden gegen die tatsächlichen ebenen, zusammenhängenden Flächen
geprüft: Fläche, Schwerpunkt, Normale und Umriss einschließlich Löchern.

Beispielargumente (die `caps`-Arrays vollständig aus `cut_plane` übernehmen):

```json
{
  "parts": [
    {"input":"/tmp/cut/part-01.3mf","partId":"RUN/1/leaf-0","caps":[]},
    {"input":"/tmp/cut/part-02.3mf","partId":"RUN/1/leaf-1","caps":[]}
  ],
  "outputDir":"/tmp/connected",
  "pairs":[{"capA":"CAP-A","capB":"CAP-B"}],
  "spec":{"shape":"cylinder","peg":"partial","sizeMm":5,"lengthMm":5,
          "clearanceMm":0.2,"chamferMm":0.5,"segments":32,"aspect":1},
  "count":{"kind":"area","cm2":4},
  "minWallMm":1.2,"minSpacingMm":2
}
```

Die leeren `caps` im Schema-Beispiel sind Platzhalter und werden als Eingabe
abgelehnt. Formen: `triangular_prism`, `cylinder`, `cuboid`; Zapfen:
`partial`, `body`. `sizeMm`, `lengthMm`, `clearanceMm` sind Pflicht,
`aspect` ist standardmäßig 1, `chamferMm` 0, `segments` 32. Größenbereiche validiert
`splitter-connectors::ConnectorSpec`. Das Spiel ist hier gleichmäßig in allen
Richtungen. Anzahl: `{"kind":"fixed","count":2}`, `{"kind":"area","cm2":4}`
(Default) oder `{"kind":"coverage","percent":10}`. Maximal 64 Verbinder pro
Flächenpaar und insgesamt maximal 256 Ausgabeteile.

Ohne `positions` wird automatisch nach Fläche platziert. Manuell:
`{"capA":"CAP-A","capB":"CAP-B","positions":[{"pos":[0,0],"rotation":0}]}`.
Koordinaten sind mm im deterministischen `Frame::from_normal` von Teil A:
Ursprung = Deckelschwerpunkt, n = äußere Deckelnormale; Hilfsachse = Weltachse mit
kleinstem Betrag der Normalkomponente, u = normiert(Hilfsachse × n), v = n × u.
Drehung in Radiant. Leere manuelle Listen, doppelte Cap-Paare und Kollisionen sind
Fehler. Die automatische Platzierung darf die angefragte Anzahl nicht still
unterschreiten. Tiefenprüfung erfolgt bei der Anwendung gegen die aktuellen Teile.

Anwendung ausschließlich über `ManifoldAdapter`/`BooleanOps`. Ergebnis:
`parts: [{file, objectId, dowel, watertight, volumeMm3}]`.
`part-01.3mf` = A, `part-02.3mf` = B, bei `body` je Verbinder eine zusätzliche
`part-NN.3mf` mit losem Dübel. Dübel bilden eine eigene Herkunftsgruppe, erben
Projekt/Farbpalette/Transformation von A und bleiben in Zusammenbaulage. Beide
Teile und alle Dübel werden vor dem Schreiben topologisch geprüft.

Fehler: `cap_pairs_required`, `cap_not_found`, `cap_pair_mismatch`,
`cap_geometry_mismatch`, `connector_object_ambiguous`, `connector_face_too_small`,
`connector_collision`, `connector_boolean_failed`,
`connector_input_not_watertight`, `connector_result_not_watertight`; ohne Backend
`unsupported` / `manifold_unavailable`. Fehlende/unbekannte Argumente liefern
`bad_request` mit `invalid_arguments`.

**Datenformat-Grenze:** Die vorhandenen `splitter:origin`-Records enthalten keine
Deckelgeometrie und keine `cap_id`-Paarungen. Eine Rekonstruktion nur daraus ist
nicht implementierbar. Deshalb ist der Weg mit expliziten I2a-`caps` Pflicht.
Vorschlag für die Integration: I2a speichert zusätzlich die vollständigen
Deckelmetadaten. Geometrisch nicht eindeutig rekonstruierbare Deckel (z.B. mit
angrenzenden koplanaren Außenflächen verschmolzen) werden abgelehnt. Nach einer
Verbinderoperation sind die alten Cap-Daten nicht mehr gültig.

Ein Spiel >0 entfernt mehr Sockelvolumen als das hinzugefügte Zapfenvolumen.
Eine exakt ausgeglichene Volumenbilanz ist deshalb nur bei Spiel 0 zu erwarten;
die Manifold-Abnahme prüft diesen Fall analytisch.

Fortschritt: `read`, `check` bzw. `process`/`connectors`, `write`.
Abbruch wird an Bibliotheksgrenzen und während des Schreibens geprüft. Alle neuen
Dateien werden bei Fehler/Abbruch entfernt; fremde Dateien bleiben erhalten.
Bibliotheksaufrufe selbst sind synchron und nicht unterbrechbar. Die geometrische
Selbstdurchdringungsprüfung des Repair-Crates ist grob (koplanare Überlappung kann
unentdeckt bleiben); `watertight` bedeutet topologisch geschlossen, nicht frei von
jeder Selbstdurchdringung. Voxel können Details und Farbgrenzen verschieben.

Zusätzliche direkte Abhängigkeiten: `splitter-repair` (Serde-Berichte),
`splitter-connectors`, `splitter-adapters`; Testabhängigkeit `splitter-testkit`.
Alle MIT, bestehende Workspace-Crates, keine neue externe Version.
Feature `splitter-engine/manifold` aktiviert `splitter-kernel/manifold` und
`splitter-adapters/manifold`; für Release-Pakete Pflicht. Die neuen Feature-Tests
stehen in `src/ops_tests.rs`; lokal fehlt `manifold-csg 0.4.2`, daher muss der
Koordinator sie mit `--features splitter-engine/manifold` auf ObiWan ausführen.
