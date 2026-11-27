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
