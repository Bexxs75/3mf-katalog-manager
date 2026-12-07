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
- Modifier, Support-Blocker und -Verstärker (Bambu/Orca `modifier_part`,
  `support_blocker`, `support_enforcer`; Prusa `ParameterModifier`,
  `SupportBlocker`, `SupportEnforcer`) ändern nur Einstellungen: Sie werden
  weggelassen, die Teile enthalten nur die druckbare Form. `list_objects`
  zählt sie je Figur in `modifierVolumes`, damit das Fenster darauf hinweist.
- Negativvolumen (`negative_part`, Prusa `NegativeVolume`) werden wie beim
  Drucken abgezogen, je Teil des Objekts für sich (Teile mehrerer Farben
  überlappen sich); `list_objects` zählt sie in `negativeVolumes`. Gelingt
  die Boolesche Operation nicht (oder fehlt Manifold), antwortet die Engine mit
  `geometry_failed` / `negative_volume_failed`. Singuläre Transformationen
  werden mit `singular_transform` abgelehnt.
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

## I2b: Farben analysieren, trennen und glätten

Alle drei Befehle sind ohne Manifold verfügbar und akzeptieren ausschließlich 3MF.
Sie verwenden dieselbe dekodierte, unterteilte Bemalung und Weltkoordinaten in mm
wie `cut_plane`. Analyse und Trennung verwenden **keine Krümel-Umfärbung**: auch
kleine Inseln bleiben erhalten. Unbemalt erbt das Objekt-/Volumenfilament; ohne
Zuordnung gilt Filament 1. Originaldateien werden nie überschrieben.

```json
{"id":3,"cmd":"analyze_colors","args":{"input":"/tmp/source.3mf"}}
{"id":4,"cmd":"color_split","args":{"input":"/tmp/source.3mf","outputDir":"/tmp/empty-output","selection":{"kind":"all"},"method":"patch","inlay_depth_mm":0.8,"merge_inverted":true}}
{"id":5,"cmd":"smooth_paint","args":{"input":"/tmp/source.3mf","output":"/tmp/smooth.3mf","strength":0.5,"max_move_mm":0.8,"method":"taubin"}}
```

`analyze_colors` schreibt nichts. `objects` enthält je Quellobjekt `objectId`,
`islandCount`, `islands` (lokale `islandId`, `filament`, Dreieckzahl, `areaMm2`,
`zRangeMm`), `rating` (`green`, `yellow`, `red`), Gründe als Schlüssel und
Ersparnis-Schätzung `savings`. Die Bibliotheksannahmen gelten: 0,2-mm-Schichten,
PLA 1,24 g/cm³, 20 €/kg, 90 Sekunden und 300 mm³ Spülung je Wechsel, 40 mm³
Turm je Mehrfarbschicht, 0,8-mm-Haut, 15 % Füllung, 8 mm³/s Volumenstrom.
`before`/`after` nennen Wechsel, Sekunden, Gesamtfilament/Abfall in Gramm und
Kosten; dazu Platten und Einsparungen. Bei fehlender gültiger einfarbiger
Partition ist `savings: null` mit `savings_unavailable`, statt eine falsche
Null-Wechsel-Prognose für gemischte Teile auszugeben. Die Ampel ist die
Bibliotheksheuristik und keine Garantie der Druckbarkeit.

`color_split` unterstützt folgende `selection`-Formen (Default `all`):

```json
{"kind":"all"}
{"kind":"color","filament":2}
{"kind":"island","island":{"objectId":7,"islandId":0}}
{"kind":"islands","islands":[{"objectId":7,"islandId":0},{"objectId":9,"islandId":3}]}
```

Inselkennungen gelten für dieselbe unveränderte Eingabe; sie sind objektbezogen.
Eine Farbauswahl betrifft alle Objekte. Nicht ausgewählte Flächen bleiben als
Restteil erhalten, einschließlich nicht ausgewählter Objekte. Leere Listen und
unbekannte Kennungen/Farben werden abgelehnt. `method` unterstützt nur `patch`;
auch `interlock` wird mit `unsupported` / `color_split_method` abgewiesen.
`inlayDepthMm` (Alias `inlay_depth_mm`) ist endlich und ≥ 0, Default 0,8;
`mergeInverted` (Alias `merge_inverted`) ist standardmäßig true.

Jedes Bibliotheksteil wird als `part-NN.3mf` ausgegeben. Mehrere Quellobjekte
oder getrennte Körper können mehrere Teile derselben Farbe ergeben. Jedes
Teil enthält seine Projektdaten und Herkunft nach der I2a-Schreibkonvention.
`parts` liefert Datei, `partId`, Quell-`objectId`, Filament, `mixed`, Inseln,
Schnittkennungen, Dreiecke, Volumen, ursprüngliche Außenfläche und Wasserdichtheit.
`cuts` ist die Colorsplit-Entsprechung zu `caps`/`pair`: `cutId`, `partA`,
`partsB`, Schnittart, Planarität und Faltungsindikator. Kennungen enthalten
Lauf und Quellobjekt; alle Gegenparteien referenzieren Einträge desselben
Ergebnisses. Ein Schnitt kann mehrere Gegenparteien haben.

Vor dem Schreiben werden `check_partition().is_exact()`, Wasserdichtheit und
positive Volumina geprüft: jedes Außendreieck genau einmal mit unveränderter
Farbe/Position; Schnittdreiecke paarweise gegenläufig; relative Volumen- und
Farbflächenfehler < 1e-9. Fehler: `geometry_failed` / `invalid_color_partition`.
Weniger als zwei Ergebnisteile: `nothing_to_cut`. Die zusätzlichen Schnittflächen
werden nicht in die Außenflächenbilanz eingerechnet. Gefaltete/nichtplanare
Schnittflächen und nicht vollständig geometrisch geprüfte Einleger bleiben
sichtbare Warnungen; die topologische Prüfung beweist keine Kollisionsfreiheit.

`merge_inverted` und Teil-Auswahl können **mehrfarbige Restteile** ergeben;
diese werden mit `mixed` und `mixed_parts` gemeldet, ihre Bemalung bleibt erhalten.
Damit ist die Forderung „jede Farbe genau einem einfarbigen Teil“ nur für
geeignete vollständige Farbtrennungen erfüllbar. Es wird keine Farbe gelöscht,
um diese Aussage künstlich herzustellen.

`smooth_paint` schreibt eine neue 3MF an den absoluten `output`-Pfad, dessen
Elternordner existieren muss. `strength` liegt in [0,1], Default 0,5; 0 ist ein
Geometrie-No-op. `maxMoveMm` (Alias `max_move_mm`) ist endlich und > 0, Default
0,8. `method`: `laplace` (Default) oder `taubin`. Stärke skaliert die
Bibliotheksfaktoren λ=0,5 und μ=−0,53; Bandbreite = `maxMoveMm / 0.8`.
`maxMoveMm` begrenzt wie in paintops die geglättete Zwischenkurve **vor** dem
Flächenausgleich, nicht garantiert die endgültige Farbgrenze. Für eine harte
Grenze der finalen Farbverschiebung wäre eine Erweiterung von paintops nötig.
Die Flächenbilanz bleibt eingeschaltet. Nach der Operation: wasserdicht,
relativer Gesamtflächen-/Volumenfehler ≤ 1e-9, Farbflächenfehler je Farbe ≤
2e-3 der ursprünglichen Gesamtfläche; sonst `smoothing_balance_failed`.
`objects` im Ergebnis nennt die Messwerte und die finale Randlänge.

Fortschritt: `read`, `analyze_colors` / `color_split` / `smooth_paint`, `write`.
Abbruch wird zwischen Bibliotheksaufrufen und Schreibblöcken geprüft. Bei Fehler
werden nur vom Auftrag erzeugte Dateien entfernt; `create_new` schützt fremde
Dateien. Analyse-/Ergebnisdaten über dem Zeilenlimit werden vor Ausgabe/Export
mit `result_too_large` abgelehnt. Die I2a-Grenzen für Instanzen, Modifier,
Objekt-Ids, Thumbnails und andere Malattribute gelten weiterhin, auch beim
Glätten: die bestehende `apply_split`-API erzeugt neue Objekt-Ids und Herkunft.
Die synchronen Geometrieaufrufe sind nicht intern abbrechbar; sehr kleine
Glättungsbänder können viel Speicher benötigen. Keine Großmodell-Abnahme hier.

Neue direkte Abhängigkeiten: `splitter-colorsplit`, `splitter-paintops`, optional
`splitter-adapters`, dev `splitter-testkit` (alle Workspace, MIT). Das Engine-
Feature `manifold` aktiviert Kernel und Adapter; der Colorsplit-Patch selbst
verwendet keine Boolean-Operation. Release-Pakete müssen laut Integrationsplan
weiterhin mit Manifold gebaut werden. Ein Feature-Test der Adapteranbindung
ist für den Koordinator unter `--features manifold` vorhanden.
## `plan_fit` und `fit_to_printer` (I2c)

```json
{"id":3,"cmd":"plan_fit","args":{"input":"/tmp/source.3mf","printer":{"name":"Werkstatt","kind":"filament","bed":{"shape":"rect","width":220,"depth":220},"height":250,"margin":2,"keepOuts":[],"catalog":null},"options":{}}}
{"id":4,"cmd":"fit_to_printer","args":{"input":"/tmp/source.3mf","outputDir":"/tmp/empty-output","printer":{"name":"Delta","kind":"filament","bed":{"shape":"circle","diameter":200},"height":250,"margin":2,"keepOuts":[{"outline":[[60,60],[90,60],[90,90],[60,90]]}],"catalog":null},"options":{"maxParts":64}}}
```

`printer` ist unverändert das JSON von `splitter_fit::PrinterSpec`; `options`
entspricht `FitOptions`. Fehlende Optionsfelder verwenden dessen Defaults
(freie Ausrichtung, freie Bettdrehung, Schnittflächenbonus 0,25, max. 64 Teile).
Der Randabstand steht in **`printer.margin`**, nicht in `FitOptions`.
Rechteckbetten beginnen bei (0,0), Rundbetten sind um (0,0) zentriert.
`maxParts` gilt über alle Objekte; erlaubt sind 1 bis zum Protokollmaximum.
`samples` ist auf 2–4096 begrenzt, `minPartMm` muss positiv sein; Wandstärke und
Gewichte müssen endlich und nicht negativ sein.

Die Antwort enthält `runId`, `alreadyFits`, `parts` (Anzahl geschriebener Teile),
`plans` und `files`. `plans` enthält pro Quellobjekt `{objectId, plan}`; `plan`
ist das vollständige `CutPlan`-JSON mit Ebenen, Baum, geplanten Teilen,
`fits`/`placement` je Teil sowie nummerierten Flächen und Labels.
Die Vorschau schreibt keine Dateien und braucht keinen Ausgabeordner. Nicht
passende Teile bleiben in der Vorschau mit `fits:false` sichtbar; die Ausführung
lehnt sie ab. Wenn alle Objekte ohne Schnitt passen, lautet die erfolgreiche
Antwort `alreadyFits:true`, `parts:0`, `files:[]` (kein `NothingToCut`-Fehler).

Die Ausführung schreibt **eine Datei pro Teil**, 3MF für 3MF-Eingaben und STL
für STL-Eingaben, jeweils `part-NN.3mf` bzw. `part-NN.stl` gemäß I2-Präambel.
`files` enthält Dateiname, Teil-/Quellobjekt-Id, Volumen, Dreieckszahl,
Dichtheitsprüfung, Bett-Bounding-Box, `placement` und `caps`. Deckel haben
zusätzlich `label` (`A12`/`B12`); die Paarung entspricht I2a (nur eindeutige,
deckungsgleiche finale Regionen). Flächennummern gelten innerhalb des Quellobjekts.
Deckelkoordinaten und Plan liegen in **Quell-Weltkoordinaten vor Platzierung**.
`placement` ist die 12-elementige 3MF-Matrix von dort zum Bett; so können auch
Deckelschwerpunkte und Normalen eindeutig in die Vorschau transformiert werden.

`execute_plan` selbst liefert unplatzierte Netze. Die Engine übernimmt die
geplante Bettlage anschließend, prüft sie gegen Drucker und Sperrzonen und
speichert bei 3MF die zusammengesetzte Build-Transformation. Die Netzkoordinaten
bleiben im lokalen Quellrahmen; Herkunft und Assembly-Ansicht bleiben auf das
Original bezogen. `Metadata/modell_splitter.json` erhält die neue Platzierung.
STL enthält die bereits transformierten Koordinaten. Die Teile liegen auf
separaten Dateien/virtuellen Betten; es findet kein gemeinsames Nesting statt.

Planung und Ausführung verwenden einen `GeomKernel`-zu-`Slicer`-Adapter für den
eigenen Ebenenkernel. Bei der Planung sind Attribute reine Flächenmarker; bei der
Ausführung transportiert eine interne Tabelle Farben und `FaceTag` getrennt.
Deckel verwenden `CapAttr::Majority` wie I2a. Keine Boolean-Operation erforderlich.
Das Engine-Feature `manifold` aktiviert Kernel und `splitter-adapters`; für
Release-Pakete bleibt es Pflicht. Ein zusätzlicher Test prüft denselben Adapter
mit Manifold, wenn das Feature gebaut wird.

Fortschrittsstufen: `read`, `plan`, `cut`, `write`. Abbruch wird zusätzlich vor
jedem Slicer-Aufruf geprüft; längere Profil-/Orientierungssuchen im Planner sind
nicht unterbrechbar. Bei Abbruch oder Schreibfehler werden eigene Ausgaben
entfernt; `create_new` schützt fremde Dateien.

Fehler verwenden bestehende Codes plus maschinenlesbare `detail`-Schlüssel:

- `bad_request`: `invalid_printer`, `invalid_printer_dimensions`,
  `invalid_keep_out`, `invalid_fit_options`, `missing_output_dir`.
- `bad_request` / `placement_blocked`: kein nutzbarer Bettbereich.
- `too_many_parts`: globales Limit oder Planner-Teilelimit erreicht.
- `geometry_failed` / `part_does_not_fit` bzw. `placement_blocked`:
  nicht platzierbares Teil, mit `params.objectId` und nullbasiertem `params.part`.
- `geometry_failed` / `plan_failed`, `execute_plan_failed`:
  Planfehler oder Ausführung stimmt nicht mit Vorschau überein.
  Vorschauwarnungen verwenden `cut_failed` bzw. `no_cut_candidate`.

Die I2a-Grenzen für Mehrfachinstanzen, Modifier, Farb-Bemalung und Projekt-Export
bleiben bestehen. Sperrzonen werden konservativ über die Platzierungslogik des
Fit-Crates geprüft; ein fehlgeschlagener Plan beweist keine geometrische
Unmöglichkeit aller denkbaren Schnitte. Eine Meldung `placement_blocked` bei
vorhandenen Sperrzonen unterscheidet nicht beweisbar zwischen Sperrzone und einer
zusätzlichen Maß-/Mindestteil-Beschränkung.

Neue Workspace-Abhängigkeiten: `splitter-fit`, optional `splitter-adapters`,
für Tests `splitter-testkit` (alle MIT). Keine neue externe Bibliothek.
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

**Schräge Verbinder** (Fähigkeit `connector_tilt` in `capabilities.features`):
`"axis":"tilted"` neigt Zapfen und Dübel (nicht die Leiste) für dünne, schräg
wachsende Teile. Ohne `tiltDeg` folgt die Achse dem Teil: Richtung von der Mitte
des Querschnitts von A eine Lochtiefe (plus Wand) vor der Fläche zur Mitte des
Querschnitts von B dahinter, höchstens 45° zur Normalen. Mit `"tiltDeg": 0…45`
gilt dieser Winkel, die Richtung folgt dem Teil. Passt ein Loch so nicht, probiert
die Engine weitere Neigungen (5°-Schritte, 15°-Richtungen, die nächstliegenden
zuerst) und nimmt die erste, bei der alle Löcher die Wand in beiden Teilen
einhalten; sonst `connector_collision`. Die Körper sind geschert: Querschnitte
bleiben parallel zur Schnittfläche, in Neigungsrichtung um `1/cos` gestreckt, so
dass Durchmesser und Spiel quer zur Achse dem Nennmaß entsprechen; die Wand der
Tiefenprüfung wird ebenso um `1/cos` vergrößert. `lengthMm` bleibt die Tiefe
entlang der Normalen. Ältere Engines kennen die Felder nicht (unbekannte Felder
werden abgelehnt) – Aufrufer senden sie nur, wenn die Fähigkeit gemeldet ist.
`plan_connectors` liefert je Paar zusätzlich `tiltDeg` (0 = senkrecht) und bei
schrägen Verbindern `axis` (Einheitsvektor von A nach B, Modellkoordinaten).
Ungültiger Winkel: `invalid_connector_tilt`.

Anwendung ausschließlich über `ManifoldAdapter`/`BooleanOps`. Ergebnis:
`parts: [{file, objectId, dowel, watertight, volumeMm3}]`.
`part-01.3mf` = A, `part-02.3mf` = B, bei `body` je Verbinder eine zusätzliche
`part-NN.3mf` mit losem Dübel. Dübel bilden eine eigene Herkunftsgruppe, erben
Projekt/Farbpalette/Transformation von A und bleiben in Zusammenbaulage. Beide
Teile und alle Dübel werden vor dem Schreiben topologisch geprüft.

Fehler: `cap_pairs_required`, `cap_not_found`, `cap_pair_mismatch`,
`cap_geometry_mismatch`, `connector_object_ambiguous`, `connector_face_too_small`,
`connector_collision`, `connector_boolean_failed`, `invalid_connector_tilt`,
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

## `describe_model`: Modell beschreiben ("Wo teilen?")

Rein lesend (schreibt nichts, hält keinen Zustand, kein Pfad in der Antwort). Argumente
(`DescribeModelArgs`, strikt, unbekannte Felder werden abgelehnt): `input`, optional `objectId`,
optional `target` (typisiertes Zielbett: `bed` als `rect {widthMm, depthMm}` oder
`circle {diameterMm}`, `heightMm`, `marginMm`, `keepOuts`) und `timeLimitMs` (Standard 30 000, höchstens
300 000). Das Zielbett wird in dasselbe `PrinterSpec` übersetzt, das `plan_fit` benutzt; die Passung
prüft `splitter_fit::fit::fit_points` in den Achsen-Ausrichtungen Z, X, Y mit freier Bettdrehung.

Antwort (`DescribeModelResult`, nur typisierte Felder): Maße und Bounding-Box in Weltkoordinaten (je Objekt
und gesamt), Dreiecke, Körper (lose Schalen), Volumen geschlossener Körper, Wasserdichtigkeit und
Zähler aus derselben Prüfung wie `check_mesh`, Filamente (Fläche/Dreiecke, Farbe und Name aus dem
Projekt; der Name ist nicht vertrauenswürdiger Text), Passung auf das Ziel und rechnerische
Schnittvorschläge. Vorschläge kommen nur aus der Bounding-Box: je nicht passendem Objekt und Achse
gleich weit auseinanderliegende Ebenen (aufrecht), die Teile höchstens in Bettgröße ergeben, gleiche
Eingabe gleiche Ausgabe; sie sind direkt `cut_plane`-Ebenen. Mehr als 16 nötige Ebenen werden
abgeschnitten (`complete: false`). `omitted: ["thin_spots"]`: dünne Stellen fehlen bewusst, es gibt keine
billige Kernel-Funktion dafür.

Grenzen: Eingabegröße und Dreieckszahl wie alle Operationen, höchstens 256 aufgelistete Objekte
(Summen zählen alle analysierten), Zeitbudget stoppt nur den Beginn weiterer Objekte (das erste wird
immer analysiert; `complete: false`, `objectsSkipped`), Antwort passt in eine Protokollzeile.
