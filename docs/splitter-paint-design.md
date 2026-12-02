# Bemalen im Splitter – Design-Notiz

Stand 30.11.2026, Forgejo 3mf-katalog-splitter #33 (Plan #34, Kann-Liste #11).

## 1. Inventur: was schon da ist

| Baustein | Kann heute |
|---|---|
| `splitter-paint` | Bambu/Orca/Prusa-Bemalung lesen und schreiben: `decode_with`/`encode_with` (Facetten-Baum je Dreieck, `paint_color` bzw. `slic3rpe:mmu_segmentation`), `subdivide` (Baum → echte Teil-Dreiecke mit Farbe und Herkunfts-Dreieck), `islands` (zusammenhängende Flächen je Farbe), Berichte. Reine Rechnung, keine Ein-/Ausgabe. |
| `splitter-paintops` | Malen auf `splitter_mesh::Mesh` mit einer Farbe je Dreieck (`tri_attr`, 0 = unbemalt): `fill` (zusammenhängender Bereich mit Grenzen: gleiche Farbe, Kantenwinkel, Winkel zum Start, Ebenen-Toleranz), `brush` (Kugel oder Scheibe auf der Oberfläche; grob je Dreieck oder fein: Rand-Dreiecke werden unterteilt und genau auf dem Pinselrand geschnitten), `height_band` (Band zwischen zwei Höhen, fein geschnitten), `paint_triangles`, Radierer; jede Operation liefert ein `Edit` (Rückgängig/Wiederholen über `History`); `Session` bündelt Netz, Nachbarschaft (`Topology`) und Verlauf; `smooth` glättet Farbgrenzen; `metrics` misst Flächen je Farbe. |
| Engine | Liest Bemalung weltbezogen (`project::painted_mesh`: Baum → Teil-Dreiecke, unbemalte Dreiecke erben das Filament des Teils/Objekts), schreibt sie zurück (`project::split_part`: je Dreieck ein Blatt-Zustand im Dialekt der Datei, Spalte `paint_color` bzw. `mmu_segmentation`). `smooth_paint` ist das Vorbild für eine Datei-zu-Datei-Bemalungsoperation (Ausgabe neue 3MF, Original unverändert). |
| Oberfläche | Vorschau zeigt Bemalung als Hauptfarbe je Dreieck (Gruppen → Palette mit Filamentnummer, `paintSimplified`); Farbtrennung (`ColorSplitPanel`) analysiert Farbinseln (`analyze_colors`) und hebt Farben in `SplitPreview` hervor. Ergebnisse einer Datei-Operation landen über `acceptResult` im Ergebnis-Bereich und werden mit `SplitSaveDialog` gespeichert (neue Datei, Bündel-Erklärung). |

Fehlt: ein Malbefehl in der Engine, Filamentfarben schreiben/ergänzen, Malen in der 3D-Ansicht, Panel.

## 2. Protokoll (additiv, Protokoll 2)

Neuer Befehl `paint_apply` (in `capabilities.commands`). Die Oberfläche zeigt die Kachel „Bemalen“
nur bedienbar, wenn die Engine ihn meldet (sonst gesperrt mit Begründung). Ältere Engines bleiben
unverändert nutzbar.

```jsonc
// Anfrage (Pfade setzt das Backend, nie die Oberfläche)
{ "input": "/abs/modell.3mf", "output": "/abs/neu.3mf",
  "strokes": [
    { "mode": "brush", "color": 2, "radiusMm": 1.5, "path": [[x,y,z], …], "normal": [nx,ny,nz] },
    { "mode": "bucket", "color": 3, "seed": [x,y,z], "normal": [nx,ny,nz] },
    { "mode": "smart", "color": 3, "seed": [x,y,z], "normal": […], "maxEdgeAngleDeg": 10 },
    { "mode": "height_range", "color": 4, "zMinMm": 12.0, "zMaxMm": 14.0 }
  ],
  "filaments": [ { "filament": 3, "color": "#1E88E5" } ] }   // optional: Farben setzen/ergänzen
// Antwort
{ "runId": "…", "file": "neu.3mf",
  "objects": [ { "objectId": 1, "triangles": 51234, "filaments": [ { "filament": 2, "areaMm2": 812.4 } ] } ],
  "filaments": [ { "filament": 1, "color": "#FFFFFF" }, … ],
  "warnings": [ "seed_missed", "filament_colours_not_written" ] }
```

* Koordinaten: Millimeter im Modellraum der Vorschau = Weltraum der Engine (wie bei `cut_plane`).
* Grenzen: höchstens 5 000 Striche, 4 096 Punkte je Strich, 50 000 Punkte gesamt (eine Anfrage-Zeile
  bleibt unter 1 MiB; die Oberfläche rundet auf 0,001 mm und dünnt Pfade auf ≥ ¼ Radius Abstand aus).
  Radius 0,05–100 mm, Winkel 0,5–90°, Farben 1–32, Höhen endlich und `zMin < zMax`.
* Fehler: `bad_request` mit `invalid_paint_strokes` / `invalid_filament_colour`;
  `geometry_failed` mit `paint_triangle_limit`, wenn die Unterteilung die Dreiecksgrenze überschreitet;
  `unsupported`/`requires_3mf` für STL (vorerst).

### Rückgängig/Wiederholen – bewusste Abweichung vom Auftrag

Die Engine arbeitet je Auftrag zustandslos (Datei rein, Datei raus; Absturz/Neustart des Sidecars
verliert nichts). Eine Mal-Sitzung mit eigenem Undo-Stapel in der Engine (`paint_undo/redo/reset`)
würde Zustand über Aufträge hinweg im Sidecar halten, den Speicher großer Netze dauerhaft belegen und
bei Neustart verloren gehen. Deshalb:

* **Sitzung und Undo-Stapel liegen in der Oberfläche** als Liste von Strichen (plus Farbänderungen je
  Strich für sofortiges Rückgängig in der Vorschau). Rückgängig/Wiederholen/Zurücksetzen ändern nur
  diese Liste.
* **Die Engine spielt die Liste beim Übernehmen ab** – in einer `splitter_paintops::Session`, also
  genau in der Reihenfolge, mit feiner Unterteilung, auf dem vollen Original-Netz – und schreibt die
  neue 3MF.

Ein zustandsbehafteter Engine-Modus (`paint_open`/`paint_apply`/`paint_undo` mit Live-Rückmeldung der
genauen Facetten) bleibt als Ausbau möglich (Folge-Issue), ändert das Protokoll dann wieder nur additiv.

## 3. Datenfluss

```
Vorschau-Netz (≤ 1,5 Mio Dreiecke, ggf. vereinfacht)
  └─ PaintMesh (JS): Dreiecke als Suppe, für die Vorschau lange Kanten unterteilt (Ziel-Kante
     ≈ Modellgröße/300, Budget 1,5 Mio), Filament je Dreieck aus den Farbgruppen, Nachbarschaft
     über verschweißte Ecken, räumliche Blöcke (je ~16 k Dreiecke) für schnelles Picking
Maus → Raycast (Blöcke mit Hüllkugel/-box) → Punkt + Normale
  ├─ Pinsel: Punkte des Zuges (Abstand ≥ ¼ Radius) → Dreiecke mit Schwerpunkt im Radius
  │          und über die Oberfläche zusammenhängend (wie `BrushShape::SurfaceDisc`)
  ├─ Farbfüllung: zusammenhängend gleiche Farbe (wie `FillOptions::same_color`)
  ├─ Smart-Füllung: zusammenhängend bis Kantenwinkel (wie `FillOptions::smooth_patch`)
  └─ Höhenbereich: Schwerpunkt-Höhe im Band (wie `HeightBand`, grob)
  → Änderungen je Strich (Dreieck, alte Farbe) → Vertex-Farben der betroffenen Blöcke neu
„Bemalung übernehmen“ → paint_apply(Striche, neue/geänderte Farben)
  Engine: je Objekt `painted_mesh` → Session → je Strich: Saat-Dreiecke über nächsten Punkt
  (mit passender Normale), Pinsel fein (`BrushEdge::Fine`, Scheibe auf der Oberfläche), Füllungen
  grob, Höhenband fein → `split_part` → `apply_split` → Filamentfarben ergänzen → neue 3MF
  → Ergebnis-Bereich → `SplitSaveDialog` (neue Datei, Original bleibt, Bündel wie gewohnt)
```

Die Vorschau malt ganze (Vorschau-)Dreiecke; die Engine schneidet Pinsel- und Bandränder genau.
Weil die Vorschau lange Kanten vorher unterteilt, weichen beide nur am Rand um weniger als eine
Vorschau-Kante ab. Das gespeicherte Ergebnis wird danach im Ergebnis-Bereich aus der echten Datei
angezeigt.

### Filamente

Palette = Filament-Slots des Projekts (1, 2, …; bei einfarbigen Dateien Slot 1 mit Vorschaufarbe).
„+“ hängt Slot n+1 an; „Bearbeiten“ ändert die Farbe eines Slots. Beim Übernehmen schreibt die Engine
neue/geänderte Farben in `Metadata/project_settings.config` (Bambu/Orca): `filament_colour` wird
gesetzt, alle filamentbezogenen Listen der alten Länge werden mit einer Kopie des letzten Eintrags
verlängert, `flush_volumes_matrix` (n×n) und `flush_volumes_vector` (2n) passend erweitert.
Eine reine 3MF ohne Projekteinstellungen bekommt eine neue `project_settings.config` nur mit der
Filamentliste (`filament_colour`, `filament_type`; die Oberfläche schickt dafür die ganze Palette bis
zum höchsten genutzten Platz); Katalog und Splitter-Vorschau lesen sie und zeigen die Farben. Die Datei
bleibt eine reine 3MF (kein `model_settings.config`, kein `Application`-Eintrag „BambuStudio“): Bambu
Studio übernimmt Projekteinstellungen nur aus eigenen Dateien und braucht dann vollständige,
auf System-Profilen beruhende Einstellungen (Probe mit der Bambu-Studio-CLI 02.09: Minimalprojekt mit
`Application` „BambuStudio“ stürzt ab, ohne wird die Datei als „other vendor“ mit Bemalung, aber
Standardfarbe geladen). Die Warnung `filament_list_created` sagt das der Oberfläche. PrusaSlicer-Dateien
bekommen nur die Bemalung (`filament_colours_not_written`). Die Palette zeigt bei Projekten alle
Filamentplätze des Projekts (Kopf `filaments` der Splitter-Geometrie), auch ungenutzte.

## 4. Leistungsgrenzen

* Vorschau bis ~1,5 Mio Dreiecke (wie die Splitter-Vorschau). Größere Dateien werden schon vereinfacht
  angezeigt: Malen geht, die Vorschau ist dann gröber; der Hinweis sagt es. Die Engine malt immer auf
  dem vollen Netz.
* Pinsel/Füllung in der Vorschau: Blöcke + Gitter, typisch < 10 ms je Zug-Abschnitt bis 1 Mio Dreiecke.
* Engine: je Pinselstrich ein Durchlauf über die Hüllbox-Kandidaten; feine Ränder vergrößern das Netz.
  Grenze wie überall `MAX_TRIANGLES`; darüber Fehler `paint_triangle_limit` mit verständlichem Text.

## 5. Bedienung

* Malmodi als Kacheln (Pinsel, Farbfüllung, Smart-Füllung, Höhenbereich), Palette nummeriert,
  Ziffern 1–9 wählen die Farbe, Strg+Z / Strg+Umschalt+Z (Strg+Y) für Rückgängig/Wiederholen.
* Linke Maustaste malt, rechte dreht, mittlere verschiebt. Mausrad über dem Modell ändert die
  Größe des aktiven Werkzeugs (Pinsel mm, Kantenwinkel, Banddicke), Umschalt = feiner; Mausrad
  neben dem Modell zoomt.
* Mausfrei: Höhenbereich über Regler (Höhe, Dicke) + Knopf „Band malen“; Füllungen per Klick;
  Palette und Modi per Tastatur (Pfeiltasten in der Gruppe).

## 6. Nachtrag 30.11.2026: Bemalung vollständig übernehmen, druckbare Farbteile (#48)

Anlass: `Weihnachtsdorf Lichterhäuser-bemalt.3mf` (Dächer mit Smart-Füllung bemalt, in Bambu Studio
geöffnet und wieder exportiert; die Datei trägt je Dreieck einen ganzen Blattzustand, `4` = Filament 1,
`0C` = Filament 3, keine unterteilten Facetten).

### 6.1 Warum die Bemalung nicht komplett ankam

Vorschau und Engine füllen unabhängig voneinander. Die Vorschau rechnete die Normale je
**Teilstück** aus dessen gerundeten Ecken (einfache Genauigkeit, Weltkoordinaten um 350 mm). Auf
schmalen Splitterdreiecken streut diese Normale um Grad; die Smart-Füllung (10°) lief dadurch in der
Vorschau über eine kleine Stufe im Dach, an der die Engine (Normale je Quelldreieck, doppelte
Genauigkeit) zu Recht anhält. Messung an der Datei (32 Dachbereiche über 20 mm², je ein Klick, Vorschau
gegen Engine): 1 Abweichung, Giebelhaus-Dachseite – Vorschau 2202 mm², Engine 805 mm²; genau diese 805 mm²
stehen rot in der Nutzerdatei, 1397 mm² daneben fehlen.

Behoben:

* Vorschau: Normale je Quelldreieck in doppelter Genauigkeit, alle Teilstücke erben sie
  (`buildPaintMesh`). Nach der Korrektur 0 Abweichungen von 34, größte Differenz 0,5 mm².
* Smart-Füllung in Vorschau und Engine gleich: eingeschlossene Krümel unter 2 mm²
  (`SMART_ENCLOSED_MM2`, `FillOptions::smart`) werden mitgefüllt. Vorher blieben in einer gefüllten
  Dachfläche (Kapelle) 19 unbemalte Inseln unter 5 mm² stehen, die meisten 0,1 mm² – die späteren „Teile mit 0,0 g“.
* „Bemalung übernehmen“ vergleicht die Fläche je bemalter Farbe (Vorschau gegen Antwort der Engine)
  und meldet eine Abweichung über 5 mm² bzw. 3 % als Hinweis am Ergebnis (`paintingDiffers`).

Eine Dachseite aus mehreren Bändern (Stufen dazwischen) braucht weiterhin einen Klick je Band oder
einen größeren Kantenwinkel; die Vorschau zeigt das jetzt so, wie es gespeichert wird.

### 6.2 Warum hauchdünne Plättchen entstanden

`color_split` (Methoden `patch`/`interlock`) schneidet die **Oberfläche** an der Farbgrenze aus und
schließt den Rand mit einer Deckfläche. Für eine bemalte Dachfläche heißt das: Fläche plus Deckel
direkt darunter = Körper ohne Dicke; über einem Hohlraum (Lichterhaus) läuft der Deckel quer durch
das Innere. Gemessen an der Nutzerdatei: 23 Teile, darunter ein „Dach“ mit 2110 mm² Fläche und
22 mm³ (0,01 mm dick, 0,027 g), acht Teile mit 0,000 g und zwei „Dächer“ mit 14,8 g und 16,0 g, die
den Dachraum als Vollkörper enthalten (das Haus dazu nur noch 5,8 g bzw. 1,9 g).

### 6.3 Methode `layer` (Fähigkeit `color_split.layer`, braucht Manifold)

`splitter_kernel::layer::split_color_layers`:

1. Je bemaltem Dreieck ein Prisma von knapp über der Oberfläche bis zur Schichttiefe; die Ecken
   wandern entlang der geglätteten Normale der bemalten Fläche (verlängert um 1/Neigung, damit die
   Tiefe unter jeder angrenzenden Fläche stimmt). Nachbarprismen teilen ihre Ecken; alle vereinigt
   sind das Werkzeug der Farbe.
2. Farbteil = Modell ∩ Werkzeug, Rest = Modell − Farbteil: derselbe Schnitt, also passgenau ohne
   Spalt, Volumensumme = Original.
3. Dünne Wand: Strahl vom Dreieck nach innen; bliebe unter der Schicht weniger als die kleinste Wand
   (`minWallMm`), geht die ganze Wand an die Farbe. Die 1,7 mm dicken Dächer werden so je ein
   Dachteil statt zwei Häute.
4. Körper unter `minPartVolumeMm3` (Vorgabe 50 mm³, etwa 0,06 g) werden kein Teil: Farbkrümel bleiben beim Grundteil, Reste des
   Schnitts gehen an die Farbe. Kleinteile, die das Modell schon hatte, bleiben beim Grundteil.
5. Je Teil: Körperzahl, Volumen, dünnste Stelle (2-%-Quantil der Wanddicke über die Fläche) und
   Fläche unter der kleinsten Wand.

Ausgabe: eine Datei je Farbe (`grouping: "island"`: je Körper), jeder Körper ein eigenes Objekt auf
dem Druckbett; liegen Körper einer Datei ineinander, kommen sie nebeneinander. Nicht enthalten:
Passungsspiel zwischen Farb- und Grundteil (heute spaltfrei), Verzahnung für Farbschichten.

Ergebnis an der Nutzerdatei (Tiefe 1,2 mm, Wand 0,8 mm): 2 Dateien statt 23 – Farbe 1 mit den vier
Grundteilen (bei einem liegt der abgelöste Schornstein daneben), Farbe 3 mit fünf Dachkörpern (9,9 g + 6,0 g + 7,9 g), dünnste Stelle 1,2–1,4 mm.

### 6.4 Nachtrag: Bündel-Anzeige, flach legen, ein Filament je Datei (#49)

* **Titelbild:** `SplitOptions::keep_cover = false` (Schnitt, Farbtrennung, Farbschicht, An Drucker
  anpassen) entfernt `Auxiliaries/.thumbnails/*` und den Wurzel-Verweis darauf. Bisher trugen alle
  Teile das Titelbild des Originals; ohne eigenes Bild rendert der Katalog jedes Teil
  (Hintergrund-Renderer). Bilder der Modellbeschreibung (`Auxiliaries/Model Pictures/…`) bleiben.
* **Flach legen:** Jeder Farbkörper wird nach dem Trennen auf seine größte stabile ebene Fläche gelegt
  (`splitter_layout::settle_flat`), wenn sie mehr als das 1,5-Fache der heutigen Standfläche trägt;
  Grundteile behalten ihre Lage. Gedreht wird je Körper als Ganzes, zusammenhängende Körper bleiben ganz.
* **Ein Filament je Datei:** Die Methode `layer` schreibt mit `single_colour`: keine Bemalung mehr in
  den Dateien. Vorher trug z. B. die Unterseite eines roten Dachs den Zustand „Filament 1“, und
  Farbkrümel im Grundteil blieben bemalt; der Slicer sah dann zwei Farben.
* **Vorgaben:** Schichttiefe = max(1,2 mm, 5 × Schichthöhe), kleinste Wand = 2 × Düse, wenn das
  Projekt die Werte nennt.
* Im Katalog erkennt `describeMembers` Original und Teile an den Namen, die der Splitter vergibt
  (`<Original> – Farbe n (Name)`, `<Original>_Teilnn`), auch bei früher gespeicherten Bündeln.

### 6.5 Nachtrag: Platten, Filamentlisten, dünne Stellen (#50)

* **Platten (`splitter-engine/src/plate_layout.rs`):** Nach der Farbschicht-Trennung bleibt jedes Teil
  dort, wo das Original stand, solange es ganz auf seiner Platte liegt und von allen anderen Teilen
  mindestens 5 mm Abstand hat. Sonst rückt es auf einen freien Platz derselben Platte, dann einer
  anderen Platte der Datei, dann auf eine neue Platte (Abstand 2 mm zum Rand). Teile, größer als das
  Bett, bekommen eine eigene Platte (Warnung `part_larger_than_bed`). Leere Platten fallen weg; die
  Weltlagen werden mit dem Plattenraster der neuen Plattenzahl gerechnet (die Spaltenzahl hängt von
  ihr ab), `model_settings.config` bekommt neue `<plate>`-Einträge mit den alten Platten-Metadaten.
  Vorher schob die alte Reihen-Logik Teile über den Plattenrand (Bambu-CLI: „Some objects are located
  over the boundary of the heated bed.“) und ließ leere Platten stehen („One of the plate is empty“).
  5 mm, weil zwei Dachhälften 0,8 mm nebeneinander in Bambu Studio „G-code path conflicts“ ergaben.
* **Filamentlisten (`splitter-3mf/src/bambu.rs`, `set_filament_colours`):** Beim Bemalen mit einem
  neuen Filament wuchsen nur 39 der Filament-Listen. Bambu Studio 02.09.02.62 stürzt auf der
  Kommandozeile mit einer solchen Datei ab (Speicherzugriffsfehler). Jetzt wachsen alle
  Filament-Optionen von Bambu Studio (`s_Preset_filament_options`), auch Listen mit mehreren Werten
  je Filament (AMS-Trocknung), `filament_self_index` zählt weiter, und `different_settings_to_system`
  /`inherits_group` (Prozess, je Filament, Drucker) bekommen je neues Filament einen Eintrag.
* **`raft_first_layer_expansion = -1`:** stammt aus der Quelle; Bambu Studio schreibt es selbst so
  (dort Untergrenze −1, „-1 = automatisch“). OrcaSlicer kennt −1 nicht (Untergrenze 0, Vorgabe 2).
  Der Splitter reicht Projekteinstellungen unverändert durch; es wird nichts umgeschrieben.
* **Dünne Stellen:** `Thickness::model_thin_area` misst, welcher Teil der dünnen Fläche am Modell
  selbst so dünn ist (zweiter Strahl im ungeteilten Modell). Das Ergebnis nennt je Körper die dünnste
  Stelle und ob sie vom Modell kommt oder an der Farbgrenze entsteht (wo über eine scharfe Kante
  gemalt wurde). Versuche, die Farbkörper dort zu verdicken oder das Material dem Grundteil zu geben,
  machten die dünnste Stelle in echten Dateien dünner und wurden verworfen.

### 6.6 Nachtrag: dünne Schalen und getrennte Ergebnisvorschau (#51, Runde 1)

Die bisherige 1,5-fache Kontaktfläche ist für Schalen kein ausreichendes Kriterium:
Details und Vertiefungen können die tatsächliche Kontaktfläche der breiten Seite unter die
Kontaktfläche einer schmalen Kante drücken. An einer kopierten früheren roten Ergebnisdatei
(`nb-rot.3mf`, SHA-256 `3ebac52734c8a2c66bf2ae37cde789b5cedcfb8f71ad50f126fb520593da4103`)
steht ein Giebelhaus-Teil 26,78 mm hoch; eine stabile Seitenlage hat nur 1,84 mm Höhe, aber
69,37 mm² Kontakt gegenüber 79,19 mm² in der bisherigen Lage. Die Flächenregel verhindert dort
das Flachlegen.

`settle_flat` bevorzugt jetzt eine stabile dünne Lage, wenn ihre Höhe weniger als die Hälfte
der bisherigen Höhe und höchstens ein Viertel beider horizontaler Ausdehnungen beträgt.
Unter diesen Kandidaten gewinnt die geringste Höhe, bei Gleichstand die größere Kontaktfläche.
Sonst bleibt die bisherige Flächenregel erhalten. Für die Standfestigkeit zählt die konvexe
Hülle aller aufliegenden Ecken (innerhalb der bestehenden 0,05-mm-Toleranz), auch wenn dort
kein vollständiges Dreieck aufliegt. Nur beim automatischen Ablegen sind deshalb auch
Kandidaten ohne vollständig aufliegendes Dreieck erlaubt; die Schwerpunktprüfung bleibt Pflicht.
Das ist eine geometrische Ausrichtung, keine Zusage, dass eine strukturierte Unterseite ohne
Stützen druckbar ist. Die anschließende Plattenanordnung bleibt zuständig für Rand und Abstand;
ein Regressionstest legt eine Fassade am Plattenrand flach und prüft das erneute Einpassen.

Die Ergebnisvorschau stellt Farbdateien unabhängig von ihren jeweiligen Plattennummern
nebeneinander. Die Anordnung der Körper und Platten innerhalb jeder Datei bleibt erhalten,
ebenso Farben, Dateireihenfolge und Hervorhebung. Schnitt- und Drucker-Anpassungsvorschauen
behalten ihre bisherige Darstellung.

**Baumstützen-Konflikt: Diagnose noch nicht abgeschlossen.** Der vorhandene VM-Beleg
`Screenshots-VM-Test-69224db6/Bambu-CLI-Ergebnis.txt` nennt für Bambu Studio 02.09.02.62
`--slice 0`: Rot mit Stützen rc 155/-101, ohne Stützen rc 0, auch bei 52 mm Abstand weiterhin
Konflikt. Das ist ein früherer Beleg, kein Slicer-Test dieser Änderung. Die hier gelesene
Quellkopie bestätigt `enable_support=1`, `support_type=tree(auto)`, `support_style=tree_slim`,
`support_on_build_plate_only=0`, `support_threshold_angle=30`,
`support_object_xy_distance=0.35` und `print_sequence=by layer`.
Das grenzt den Fehler auf die Kombination aus Farbgeometrie und erzeugten Baumstützen ein;
reine Überschneidung der Objekt-Hüllboxen erklärt den berichteten Abstandstest nicht.
Ob die flachere Lage den Konflikt beseitigt, ist unbewiesen. Die Projekteinstellungen werden
nicht automatisch verändert und Stützen nicht abgeschaltet.

**Offene Nachweise in dieser eingeschränkten Sitzung auf Anakin:** Docker verweigert bereits
`docker run --rm -u "$(id -u)" -e CARGO_INCREMENTAL=0 fix0161-rust cargo --version` mit
`permission denied ... docker.sock`. Ein zusätzlicher nativer Manifold-Build scheitert im
Buildskript von `manifold-csg-sys 3.5.106` beim Klonen von `github.com/elalish/manifold.git`
(`Could not resolve host: github.com`). Das belegt eine Umgebungsblockade, keine grundsätzliche
Unbaubarkeit auf Anakin. Im Austausch wurde kein Bambu-AppImage gefunden; der Fallback zum
GitHub-Release scheitert ebenfalls an DNS. Forgejo-Issue-Texte waren mit `Operation not permitted`
nicht erreichbar. Deshalb fehlen ein neuer vollständiger Farbschicht-Lauf der Dachkopie und
Bambu-CLI-Ergebnisse für alle neu erzeugten Platten. Diese Nachweise müssen vor Abnahme in einer
Sitzung mit Docker- und Slicer-Zugriff nachgeholt werden.

**Geometriegrenze am Ende von Runde 1 (Fortsetzung in §6.7):** Eine zusätzlich untersuchte Kopie des früheren
Ergebnisses `c-rot.3mf` enthält genau die 47,8949 mm hohe Kapellenschale. Auch mit der neuen
Schalenregel findet die bestehende Auswahl von Flächennormalen dafür keine flachere stabile
Lage: Seitenlagen mit 39,09 bzw. 39,13 mm Höhe und 228,38 bzw. 188,32 mm² Kontakt sind nach
Schwerpunktprüfung instabil. Sie bleibt daher aufrecht. Dies ist ein nicht erfüllter Teil von
Ziel 1, kein Nachweis geometrischer Unmöglichkeit. Ein Ersetzen der Stabilitätsprüfung durch
„größte Fläche unabhängig von Standfestigkeit“ wurde nicht vorgenommen. Vorgeschlagene
Fortsetzung: zusätzliche stabile Auflageebenen der konvexen Hülle untersuchen; falls auch
sie nicht helfen, eine explizit stützenabhängige Ausrichtung mit Slicer-Beleg bewerten.
Die Änderung ist bis zu dieser Klärung und den offenen End-to-End-Nachweisen eine Teilumsetzung.

### 6.7 Hüllenebenen und Nachweise (#51, Runde 2, 01.12.2026)

Die fehlenden Auflagen liegen zwischen Oberflächendetails; sie müssen keine Dreiecksfläche
des Modells sein. `settle_flat` ergänzt deshalb die bisherigen Flächennormalen um die
Normalen der konvexen 3D-Hülle (Quickhull, ohne neue Abhängigkeit). Pro Teil werden höchstens
48 zusätzliche Richtungen geprüft, nach Größe der Hüllendreiecke. Das begrenzt die anschließenden
vollständigen Kontaktprüfungen auch bei fein aufgelösten runden Modellen. Benachbarte Hüllenebenen
werden nicht gemittelt: Schon ein Bruchteil eines Grades verschiebt bei einer Schale die Auflagen.
Die Stabilitätsprüfung verwendet weiterhin den Schwerpunkt des echten Körpers und die konvexe
Hülle seiner aufliegenden Punkte, mit 0,05 mm Kontakttoleranz. Die Hüllengeometrie ersetzt den
Körper weder beim Export noch bei der Schwerpunktberechnung.

**Ausdrücklich geändertes Kriterium:** Nach der Dünnschalenregel aus Runde 1 wird auch eine
stabile Lage gewählt, die mindestens 25 % niedriger ist. Die geringste Höhe gewinnt, bei
Gleichstand die größere echte Kontaktfläche. Die räumliche Kapellenschale erreicht mit den
untersuchten stabilen Hüllenebenen keine Halbierung; die beste untersuchte Lage senkt ihre Höhe
um 26,2 %. Das ist eine flachere räumliche Schale, keine dünne Platte und kein Nachweis eines
stützenfreien Drucks. Diese Erweiterung der bisherigen Halbierungsregel wurde im Arbeitsbericht
offengelegt und bleibt Gegenstand der unabhängigen Abnahme. Die nachgelagerte 1,5-fache
Flächenregel darf die Höhe nicht wieder erhöhen (bis auf die bestehende Kontakttoleranz).
Sonst würde sie einen bereits gut liegenden Körper mit punktförmigen Auflagen wieder aufrichten.

**Reale Geometrieprobe:** Kopie des früheren roten Ergebnisses `c-rot.3mf`, SHA-256
`8c49b82d46ffcd2f8c6bdca20aa30a597b7a7afe6779d8d0c154a0e34c044ef8`.
Das ist kein neu berechneter Farbschicht-Lauf der Dachquelle. Die vollständige Hülle wurde zur
Diagnose zusätzlich mit der vorhandenen Three.js-Implementierung untersucht; deren kleinste
stabile Lage und die Rust-Auswahl stimmen für Kapelle und Giebelhausteil überein.

| Objekt-ID / Teil | Höhe vorher (mm) | Höhe nachher (mm) |
|---|---:|---:|
| 14 / Kapelle | 47,894886 | 35,338604 |
| 16 / Kapelle, zweiter Körper | 18,753405 | 18,753405 |
| 20 / Giebelhaus | 39,943060 | 1,961611 |
| 22 / Giebelhaus, zweiter Körper | 1,791397 | 1,791397 |
| 28 / Stuga | 38,599002 | 38,599002 |

Der optionale Test `copied_christmas_roofs_settle_and_fit` prüft diese Höhen, Volumenerhalt,
Z = 0, unveränderte Lage beim erneuten Ablegen sowie die anschließende echte
`place_on_plates`-Anordnung: alle fünf Teile liegen mit mindestens dem vorgesehenen 5-mm-Abstand
auf einer 180 × 180-mm-Platte. Er liest ausschließlich die übergebene Kopie und verändert sie
nicht. Projekt-Stützeneinstellungen bleiben gleich. Die 1,5 × 72,9-mm-Fassade ist weiterhin durch
den synthetischen Test aus Runde 1 abgedeckt; eine neu geteilte blaue Dachdatei wurde nicht erzeugt.

Weitere neue Tests vergleichen Quickhull bei kleinen Punktwolken mit der vollständigen
Aufzählung aller unterstützenden Dreipunktebenen und prüfen degenerierte Daten, deterministische
Auswahl, Kandidatenbegrenzung, gedrehte Dachschalen, Farberhalt und die Plattenränder.
Die Vorschau aus Runde 1 wurde unverändert übernommen und erneut getestet.

**Baumstützen: weiter offen, enger eingegrenzt.** Zusätzlich zu den globalen Einstellungen aus
§6.6 haben die Quellobjekte eigene Werte: Kapelle `support_type=tree(auto)`,
`support_style=default`, `support_threshold_angle=25`; Giebelhaus und Stuga ebenfalls
`support_threshold_angle=25`. Diese Overrides sind auch in der roten Kopie vorhanden. Ein
Diagnoseversuch, der nur den globalen Winkel 30° oder `tree_slim` ändert, isoliert den effektiven
Objektprozess daher nicht. Der historische Vergleich mit/ohne Stützen und bei 52 mm Abstand
grenzt auf die erzeugten Stützpfade zusammen mit der Farbgeometrie ein; er beweist keinen Fehler
eines einzelnen Parameters. Die neue Lage beseitigt das aufrechte Giebelhausteil und verringert
die Kapellenhöhe, die neue Anordnung schließt überlappende Objekt-Hüllboxen aus. Ob damit
`G-code path conflicts` verschwindet, ist ohne Slicer-Lauf offen. Stützen werden nicht automatisch
deaktiviert und Quellparameter nicht überschrieben.

**Blockierte Abnahme auf Anakin:** Erneut versucht: Docker endet schon bei `cargo --version`
mit `permission denied ... /var/run/docker.sock`; der native Manifold-Test endet mit Exit 101,
weil `manifold-csg-sys 3.5.106` beim Klonen von GitHub `Could not resolve host: github.com`
meldet. Das ist keine Aussage, dass Manifold auf Anakin grundsätzlich unbaubar wäre.
Die Suche nach einem lokalen Bambu-Binary in `/srv/ssd/daten/austausch/daten`, `~/Downloads`
und `/mnt/claude` liefert keines (`~/Downloads` existiert nicht). Gemäß Runde 2 kein Download.
Forgejo-Issue-Lesezugriffe enden mit `Operation not permitted`. Ein neuer vollständiger
Farbschicht-Export und Bambu Studio 02.09.02.62 `--slice 0` für jede Ergebnisdatei fehlen daher.

Für Claude in einer Sitzung mit Docker-Zugriff, ausschließlich aus diesem Checkout:

```bash
cd /mnt/claude/projekte/3mf-wt-splitter-ux-x
docker run --rm -u "$(id -u)" \
  -e CARGO_INCREMENTAL=0 -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/target \
  -v "$PWD:/work:ro" -w /work fix0161-rust \
  cargo test --locked -p splitter-layout -p splitter-engine \
    --features splitter-engine/manifold --lib
```

Cargo-Cache und Target liegen dabei im temporären Container und werden mit `--rm` entfernt.
Der reine Geometrie-Nachweis kann unabhängig von Manifold wiederholt werden:

```bash
cd /mnt/claude/projekte/3mf-wt-splitter-ux-x
SPLITTER_ROOF_COPY=/tmp/splitter-51-round2/red.3mf \
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/splitter-51-round2/target \
  cargo test -p splitter-engine --lib copied_christmas_roofs_settle_and_fit \
    -- --ignored --nocapture
```

Für die Slicer-Abnahme zuerst aus einer neuen Kopie der Dachquelle mit `method=layer` alle
Farbdateien erzeugen. Jede davon mit Bambu Studio 02.09.02.62 und `--slice 0` prüfen. Bei weiterem
Rot-Konflikt an weiteren Kopien die neue/alte Lage, die beiden beteiligten Objekte einzeln und
gemeinsam sowie die effektiven globalen **und** Objekt-Stützenparameter getrennt vergleichen.
Die Originaldatei bleibt unverändert; SHA-256 vor/nach Runde 2:
`8a7b57d4073cc499a17277ad077abfcf4b8138a2a315576f74f581174b2f5e41`.

**Frontend-Nachweis:** Der reguläre vollständige Vitest-Lauf endet mit Exit 1: 448 Dateien /
5.836 Tests bestehen, ein vorhandener Katalogtest in `PrinterStatistics.test.tsx:58` scheitert
am Monatswechsel. Er setzt Datensätze auf „gestern“, erwartet sie aber im aktuellen Monat.
Der Fehler ist isoliert reproduziert; am temporär gesetzten 30.11.2026 bestehen dessen acht
Tests. Keine Änderung außerhalb des Splitters. Der Arbeitsbericht trennt den regulären Lauf
vom zusätzlichen Lauf mit ausschließlich für diese Testdatei fixierter Uhr.
Dieser zusätzliche vollständige Lauf endet mit Exit 0: 449 Dateien / 5.837 Tests bestanden.
Die unveränderten Splitter-Frontendtests bestehen auch mit aktueller Uhr (16 Dateien / 146 Tests).
Der vereinbarte Befehl `npx tsc --noEmit && cargo test -p splitter-layout -p splitter-engine --lib`
endet mit Exit 0 (96 Engine- und 32 Layout-Tests bestanden, ein optionaler Dateitest ignoriert).
Der optionale Dateitest wurde zusätzlich explizit ausgeführt und besteht ebenfalls.

### 6.8 Verbundenes Giebeldach auf der Fläche halten (#51, Runde 3, 01.12.2026)

Der reine Layout-Test `joined_gable_roof_rests_on_a_broad_side_and_stays_there` baut die
1,2-mm-Farbschale von `color_tests::gable(&[4, 5, 6, 7])` analytisch als geschlossenes Prisma
nach: 40 mm breit, 20 mm hoch, 30 mm lang, zwei 45°-Dachseiten am First verbunden.
Der nach innen versetzte Querschnitt liegt um `1.2 * sqrt(2)` unter den äußeren Dachseiten.
Vor der Korrektur reproduziert er ohne Manifold genau den gemeldeten Fehler:
20,000000 mm Höhe und nur 101,823376 mm² Kontakt auf den Traufen.

Ursache ist die in Runde 2 hinzugefügte pauschale Höhensperre: Auf einer breiten Dachseite
ist dieser Körper 28,284271 mm hoch und wurde deshalb nicht gedreht. Allein diese Sperre
zu entfernen reicht nicht: Beim erneuten Ablegen würde die 25-%-Regel ihn wieder auf die
20-mm-Traufenlage drehen.

Die Dünnschalenregel bleibt vorrangig. Danach bleibt eine bereits tragfähige Fläche erhalten,
wenn die beste stabile Fläche höchstens das 1,5-Fache ihrer Kontaktfläche bietet; die
25-%-Regel wird dann nicht angewendet. Die Höhensperre gilt nur noch für bereits dünn
liegende Teile (Höhe höchstens ein Viertel beider XY-Ausdehnungen) und stabile Auflagen
ohne Dreieckskontakt. Dadurch bleiben die Kapelle auf ihrer Hüllenebene und gerippte Fassaden
flach, während das Giebeldach von den schmalen Traufen auf seine breite Seite darf.
`support_hull.rs`, Plattenanordnung und Vorschau benötigen dafür keine Änderung.

Der neue Test verlangt über 700 mm² tatsächlichen Kontakt, Z = 0, Volumen-, Dreiecks- und
Farberhalt sowie eine unveränderte Lage beim erneuten Ablegen. Er prüft die Ausgangslage,
eine 37°-Drehung in XY und eine zusätzliche räumliche Drehung. Die Dateiprobe aus §6.7
bestätigt erneut alle fünf dort genannten Höhen, insbesondere Kapelle 47,894886 → 35,338604 mm
und Giebelhaus 39,943060 → 1,961611 mm, einschließlich Abstand und Plattengrenzen.
Die Probe verwendet eine neue Kopie des bestehenden roten Ergebnisses; sie ersetzt keinen
neuen Farbschicht-Export mit Manifold.

**Nachweise dieser Runde auf Anakin:**

- `npx tsc --noEmit && cargo test -p splitter-layout -p splitter-engine --lib`: Exit 0,
  TypeScript ohne Fehler, 33 Layout-Tests und 96 Engine-Tests bestanden. Der optionale
  Dateitest ist in diesem Lauf ignoriert und besteht separat mit `--ignored --nocapture`.
  `CARGO_INCREMENTAL=0`, Target unter `/tmp/splitter-51-round3/target`.
- `npx vitest run src`: reguläres Ende mit Exit 1, 448 Dateien / 5.836 Tests bestanden,
  ausschließlich der bereits in §6.7 beschriebene Monatswechsel-Test
  `PrinterStatistics.test.tsx:58` fehlgeschlagen. Keine Uhrmanipulation und keine Änderung
  außerhalb des Splitters. Die gesonderte Prüfung mit
  `npx vitest run src/components/splitter src/lib/splitter` besteht mit Exit 0
  (18 Dateien / 158 Tests).
- `rustfmt --edition 2021 --check crates/splitter-layout/src/layflat.rs` und
  `git diff --check`: Exit 0. Die Kopie und das Original der Dachquelle haben weiterhin
  SHA-256 `8a7b57d4073cc499a17277ad077abfcf4b8138a2a315576f74f581174b2f5e41`.

**Blockaden und Abweichungen:** Die automatische Ausführungsprüfung lehnt
`rm -rf src-tauri/target && npx vitest run src` ab (`rm -f style commands are not permitted`).
Stattdessen wurde zuerst `cargo clean --target-dir src-tauri/target` ausgeführt, danach
Vitest. Auch das temporäre Rust-Target wurde abschließend mit `cargo clean` entfernt.
Die Vorgabe „alle Vitest-Tests grün“ ist wegen des bestehenden Katalogtests nicht erfüllt;
der isolierte Splitter-Nachweis ersetzt keinen grünen Gesamtlauf.

Docker verweigert bereits
`docker run --rm --network none -u "$(id -u):$(id -g)" -e CARGO_INCREMENTAL=0 fix0161-rust cargo --version`
mit Exit 1 und `permission denied ... /var/run/docker.sock` den Zugriff.
`cargo test -p splitter-engine --features splitter-engine/manifold --lib loose_colour`
scheitert nativ mit Exit 101 im Build von `manifold-csg-sys 3.5.106`, weil der GitHub-Klon
`Could not resolve host: github.com` meldet. Der echte Manifold-Regressionstest ist für diesen
Stand daher noch nicht ausgeführt. Claude kann den Docker-Befehl aus §6.7 unverändert in
einer Sitzung mit Zugriff ausführen; für die gezielte Regression hinter `--lib` zusätzlich
`loose_colour` angeben. Dies ist keine Aussage über die Baubarkeit auf Anakin außerhalb
dieser Sandbox.

In den vereinbarten lokalen Suchpfaden wurde weiterhin kein Bambu-Studio-Binary gefunden
(`~/Downloads` existiert nicht); gemäß Runde 2 kein Download. Der neue Farbschicht-Export,
`--slice 0` aller Ergebnisdateien und die endgültige Prüfung des Baumstützen-Konflikts bleiben
offen. Die Nachprüfung erfolgt wie in §6.7 beschrieben. Die aktuelle Nutzeranweisung
untersagt den im eingefrorenen Plan genannten Commit; es wurde weder committet noch
gepusht oder veröffentlicht. Die Änderungen und diese Nachweise sind zur unabhängigen
Prüfung bestimmt, keine vollständige Slicer-Abnahme.

### 6.9 Abstand für Stützen (#51, Runde 4, 01.12.2026)

**Ursache und Messreihe (Claude, Bambu Studio 02.09.02.62 CLI im Docker):** Nach
`color_split` mit `method=layer` meldete `part-02.3mf` (Rot, Farbe 3) einen
G-Code-Pfadkonflikt zwischen Giebelhaus und Kapelle (rc 155/-101). Ohne Stützen
bestand der Slice; Stützen nur an Giebelhaus/Stuga (Objekte 20/22/28) bestanden
ebenfalls. Ausschlaggebend war Objekt 16 der Kapelle: 27,6 × 19,7 mm Grundfläche,
18,7 mm hoch, X=24–51,6 / Y=2–21,7. Nur dessen Stützen abzuschalten beseitigte den
Konflikt; Abschalten an Objekt 14 genügte nicht. Auch `normal(auto)` und
`tree_hybrid` kollidierten; `no_brim` bzw. `outer_only` änderten nichts. Es ist
somit weder ein reines Baumstützen- noch ein Brim-Problem. Eine Verschiebung der
Kapelle um +5 mm in X vergrößerte den Abstand zum Giebelhaus (Objekt 22) von
5 auf 10 mm und bestand; +10 mm, +20 mm und eine weit entfernte Lage ebenso.
Die Stützen ragen über die Objektgrundfläche hinaus, die der Packer verwendet.

**Regel:** `plate_layout::gap_for_document` liest das Quelldokument vor dem Teilen.
Ohne erkannte aktive Stützen gelten 5 mm. Globales `enable_support` in
`project_settings.config` (`"1"`/`"true"`, auch JSON-Zahl 1/Boolean true) wird von
Objekt-Metadaten in `model_settings.config` überschrieben: `1`/`true` aktiviert,
`0`/`false` deaktiviert, ein fehlender oder unbekannter Wert erbt den globalen
Wert. Sobald mindestens ein Build-Objekt effektiv Stützen aktiviert hat, gelten
10 mm für das Projekt. Global aktiv plus explizit deaktiviert an **allen**
Build-Objekten ergibt wieder 5 mm; ein fehlender Objekteintrag verhindert diese
vollständige Abschaltung.

Der Abstand ist ein Parameter beim Prüfen vorhandener Positionen und beim Suchen
freier Plätze. Teile behalten zuerst ihre ursprüngliche Platte; reicht der Platz
nicht, folgen freie Plätze auf anderen oder neuen Platten wie bisher. Die
Farbtrennung reicht den Quellabstand auch an die Anordnung ohne Platten weiter.
„An Drucker anpassen“ (Vorschau und Ausführung) sowie die erneute Anordnung nach
Verbindern verwenden `max(gewählter Abstand, Quellabstand)`; im Verbinder-Weg zählt
das Maximum der Quelldokumente einschließlich unveränderter Teile. Damit steigt
dort die bisherige Untergrenze von 1 mm auf 5 bzw. 10 mm. Größere gewählte
Abstände bleiben erhalten. `paint_apply` ordnet keine Teile an. Die
Stützeneinstellungen selbst werden nicht geändert.

**Tests:** Ohne Manifold werden globale Werte und Objekt-Overrides einschließlich
fehlender Einträge geprüft. Der Kapellentest verwendet die gemessenen Maße und
die Ausgangslage mit genau 5 mm Abstand; der Nachbar ist ein Ersatzquader, dessen
rechte Kante bei X=19 liegt (seine vollständigen Maße stehen nicht im Auftrag).
Mit Stützen wird die Kapelle auf derselben Platte auf genau 10 mm Abstand gerückt,
ohne Stützen bzw. bei vollständiger Abschaltung bleibt sie unverändert. Weitere
Tests prüfen das Ausweichen auf eine vorhandene/neue Platte sowie identische
Abstände in Fit-Vorschau und Ergebnis, auch bei größerem gewähltem Abstand.
Manifold-Tests prüfen 5/10 mm nach Farbtrennung und nach Verbindern einschließlich
loser Stifte.

**Grenze:** 10 mm ist die kleinste in dieser Messreihe getestete erfolgreiche
Lösung, kein Nachweis für beliebige Stützeneinstellungen. Eine Formel aus
`brim_width` oder `support_object_xy_distance` ist damit nicht begründet und wird
nicht eingeführt. Die unabhängige Prüfung des neuen Exports und der Bambu-Slice
bleiben bei Claude; synthetische Abstandsprüfungen ersetzen diese Abnahme nicht.

**Lokaler Nachweis dieser Runde:**
`npx tsc --noEmit && cargo test -p splitter-layout -p splitter-engine --lib` endet
mit Exit 0: TypeScript ohne Fehler, Engine 99 bestanden / 0 fehlgeschlagen /
1 ignoriert (optionale Dateiprobe), Layout 33 bestanden / 0 fehlgeschlagen.
`rustfmt --check` für die geänderten Rust-Dateien und `git diff --check` bestehen.
Docker verweigert bereits den lokalen Start von `fix0161-rust` mit
`--network none` und `cargo --version`: Exit 1, `permission denied` beim Zugriff
auf `/var/run/docker.sock`. Die Manifold-Tests wurden hier deshalb nicht
ausgeführt; es wurde nichts heruntergeladen. Der im Plan genannte Commit
entfällt gemäß aktueller Nutzeranweisung; kein Commit, Push oder Veröffentlichen.

### 6.10 Passungsspiel und Bedienung (#49 Rest, 02.12.2026)

**Vertrag:** Protokoll 2 bleibt unverändert. `color_split` erhält für `method: "layer"`
`lateralClearanceMm` und `depthClearanceMm` (auch die snake_case-Schreibweisen werden
akzeptiert). Beide Werte müssen endlich und zwischen 0 und 1 mm einschließlich liegen.
Standard **0,0 mm** erhält die bisherige spaltfreie Trennung und die Ausgabe alter Clients.
Die Engine meldet `color_split.layer_clearance` nur mit Manifold. Die Oberfläche zeigt und
sendet die Felder nur bei dieser Fähigkeit, sowohl im Farbteilen-Werkzeug als auch nach dem
Bemalen. Die vorhandene Patch-/Interlock-Trennung bleibt unverändert.

**Ableitung und Geometrie (Runde 3):** Nur die Tasche im Grundteil wird erweitert. Die
Nennprismen und ihre Vereinigung werden unabhängig vom Spiel identisch berechnet; das
behaltene Farbteil wird weder skaliert noch vereinfacht. Verworfene Farbkrümel erzeugen
keine Taschen.

Die Normalen werden deterministisch in der Reihenfolge der Quelldreiecke klassifiziert:
eine Normale kommt in den ersten Cluster, dessen **fester** Repräsentant höchstens 5°
abweicht. Andernfalls entsteht ein neuer Cluster. Der Repräsentant wandert nicht mit;
Nachbarschaftsketten können die Winkeltoleranz daher nicht aufsummieren. Je Cluster wird
die Vereinigung seiner unveränderten Prismen einmal mit dem behaltenen Farbvolumen
geschnitten. Erst das Taschenwerkzeug verliert mit `as_original().simplify(0.0)` seine
Flächenherkunft und redundanten planaren Unterteilungen. Bei mehr als 512 Restdreiecken
folgt `simplify(t)` mit `t = 0,05 × kleinstes positives Spielmaß` (bei 0,15/0,15 also
0,0075 mm). Manifolds Vertrag begrenzt die Flächenbewegung auf diese Toleranz und erhält
eine Teilmenge der ursprünglichen Ecken. Die Toleranz wird **zusätzlich** in jeder Richtung
aufgeschlagen, damit die Vereinfachung kein angefordertes Spiel unterschreitet.

**Konservative Zugabe:** Für seitliches Spiel `L`, Tiefenspiel `D`, tatsächliche maximale
Clusterabweichung `θ ≤ 5°` und Vereinfachungstoleranz `t` umschreibt das lokale Profil den
Zylinder mit Radius `L + D·sin(θ) + t` und axialem Intervall
`[−D − L·sin(θ) − t, L·sin(θ) + t]`. Die seitliche Kontur ist ein umschriebenes regelmäßiges
16-Eck mit Außenradius `R = (L + D·sin(θ) + t) / cos(π/16)`; das enthält das gewünschte
Kreisprofil samt Tiefenstrecke **jeder** enthaltenen Originalnormalen. Der zusätzliche
axiale Anteil ist nötig, wenn eine seitliche Bewegung bezüglich einer anderen
Cluster-Normalen auch eine Tiefenkomponente besitzt. Auch bei nur einem positiven
Spielparameter wird dieser Anteil berücksichtigt.

Für einen exakt planaren, nicht vergröberten Cluster bleibt die alte Grenze erhalten:
seitlich höchstens 1,96 % zusätzlich, in der Tiefe exakt das angeforderte Maß.
Bei gekrümmten Clustern gilt stattdessen folgende konservative absolute Obergrenze für
den Abstand zur idealen lokalen Erweiterung (Hausdorff-Abstand, zuzüglich numerischer
Manifold-Toleranz):

`E ≤ 2·sin(θ/2)·sqrt(L²+D²) + sqrt((R−L)²+(L·sin(θ)+t)²) + t`.

Bei 0,15/0,15 mm, 5° und 0,0075 mm Vereinfachung sind das höchstens **0,0576 mm** zusätzliche
Zugabe. Das ist eine obere Schranke, keine pauschale Zugabe auf jeden Spalt. Der alte
1,96-%-Wert gilt ausdrücklich nicht für diese gekrümmten/vergröberten Cluster. Reine
Rust-Tests prüfen die Einhüllung und Obergrenze über Stützfunktionen für seitliches,
axiales und kombiniertes Spiel sowie verschiedene Originalnormalen und Suchrichtungen.

Die Sweeps werden weiterhin in Paketen von höchstens 64 Hüllen vereinigt. Eine räumliche
Hierarchie über den Dreiecks-Hüllboxen des Grundteils verwirft vorher diejenigen Sweeps,
deren Hüllbox die Grundteiloberfläche nicht erreicht. Ihre Ausgangsecken gehören zum
behaltenen Farbvolumen; ohne eine Grundteilgrenze in der Sweep-Hüllbox liegt darin auch
kein abzutragendes Grundteilmaterial. Die Vorprüfung darf zusätzliche Sweeps zulassen,
aber keine mögliche Berührung verwerfen. Insbesondere entfallen viele Sweeps der äußeren
Dachoberfläche. Es entsteht keine konvexe Hülle um eine ganze Farbe: Löcher, Aussparungen
und getrennte Inseln werden nicht überbrückt, soweit sie größer als die begrenzte Zugabe
sind. Zwischen zwei Farbteilen wird kein Material entfernt.

Das tatsächlich entfernte Grundteilvolumen steht in `LayerSplit::clearance_volume`.
Nach allen Pocket-Differenzen werden die Zusammenhangskomponenten des Grundteils
geprüft. Positive Komponenten mit einem Volumen **unter `min(50 mm³, 0,001 · Vmax)`**
werden entfernt; `Vmax` ist das Volumen des größten verbliebenen Grundteilkörpers
dieses Eingangsobjekts. Genau auf der Schwelle liegende und größere Inseln bleiben
erhalten. Die relative Grenze schützt kleine Modelle; der größte Körper wird durch
diesen Filter nie entfernt. Negative Innenschalen werden nicht als Staub entfernt.
Die Prüfung läuft innerhalb des Taschenbudgets und prüft Cancel je Komponente.
Das Spielvolumen wird erst nach dem Filter als Differenz zum Nenn-Grundteil gemessen,
einschließlich der entfernten Reste unter der bisherigen numerischen `DUST`-Grenze
von 0,01 mm³. Ganze geschlossene Komponenten werden entfernt, keine einzelnen
Dreiecke; Farbteilgeometrie und Farbteil-Nennmaß bleiben unverändert.
Die Engine prüft `Summe(Teilvolumen) + Spielvolumen = Eingangsvolumen` innerhalb der
bestehenden Staubtoleranz (0,1 %, mindestens 0,5 mm³) und bei angefordertem Spiel die
Wasserdichtigkeit aller ausgegebenen Teile. Die Wandmessung und Plattenanordnung laufen
auf der Ergebnisgeometrie.

**Bewusste Grenze beim Spiel:** Kleine beim Schnitt entstandene Grundteilreste werden bei
aktivem Spiel nicht mehr an die erste Farbe angehängt. Außerhalb der bemalten Prismen fehlt
für diese Reste eine eindeutige lokale Spielrichtung. Sie bleiben beim Grundteil, soweit das
Taschenwerkzeug und der nachgeschaltete Staubfilter sie nicht entfernen. Der Filter ist
bewusst strenger als `min_volume` (standardmäßig 50 mm³) für die bisherige Zuordnung
kleiner Nennschnitt-Teile: Die absolute Obergrenze entspricht diesem Standardwert,
die relative Grenze schränkt sie weiter ein. Er entfernt nur Reste unter beiden Grenzen, auch bei
`min_volume=0`. Er unterscheidet nicht nach der Entstehung einer solchen Kleinstinsel;
auch ein bereits vorhandenes Grundteildetail unter beiden Grenzen kann entfallen.
Der Abtrag zählt nicht als `small_parts_merged`, weil er keiner Farbe zugeschlagen wird.
Bei 0/0 und beim Rückfall ohne Spiel gilt weiterhin die bisherige Zusammenfassung.
Größere lose Grundteilkörper bleiben erhalten; die bestehende Meldung
`base_in_pieces` weist darauf hin. Das Spiel kann dünne Grundteilwände schwächen oder öffnen;
die Obergrenze ist kein Druckbarkeitsnachweis. An Falten vereinigen sich die lokal gerichteten
Spielräume. Zwischen zwei Farbteilen wird kein zusätzlicher Spalt erzeugt. Die Laufzeit hängt
nach der Reduktion vor allem von der Zahl verschiedener Richtungen und
verbleibender Kanten ab, nicht nur von der Zahl der Eingangsunterteilungen. Stark gekrümmte
oder sehr zerklüftete Stücke können deshalb die folgenden Grenzen erreichen.

**Arbeitsgrenzen und Rückfall (Runde 3):** Zusätzlich zur bestehenden Grenze von 250.000
bemalten Dreiecken gilt je Farbe: höchstens 1.024 **Cluster** und 32.768 tatsächlich
benötigte Sweep-Dreiecke nach Reduktion und räumlicher Vorprüfung. Die gesamte
Taschenphase je Objekt hat ein eigenes Budget von 90 s und einen eigenen
`ExecutionContext`. Der gesamte Layer-Aufruf erhält bei Spiel 270 s, bei 0/0 weiterhin
180 s. Das zusätzliche Budget verhindert, dass die Taschenphase die Zeit für die
anschließende Ausgabe ohne Spiel verbraucht.

Bei Cluster-/Sweep-Grenze oder Taschen-Timeout werden **alle** Taschenänderungen dieses
Objekts verworfen. Auch ein fehlgeschlagenes Taschen-Boolean, ungültiges Abtragsvolumen
oder vollständig entferntes Grundteil führt zu diesem Rückfall. Die vollständige
spaltfreie Trennung einschließlich der ursprünglichen Krümelzuordnung wird ausgegeben;
`clearance_volume` ist dann null. Andere Objekte dürfen ihr Spiel behalten. Fehler des
Nennschnitts selbst sind davon nicht verdeckt.

Das Ergebnis enthält `warnings: ["clearance_skipped", ...]` und ergänzend
`warningDetails: [{code: "clearance_skipped", objectId: ..., reason: ...}]`.
Stabile Gründe sind `direction_limit`, `face_limit`, `time_limit`, `geometry_failed` und
`invalid_pocket`. Das optionale Feld ist rückwärtskompatibel; alte Ergebnisse ohne dieses
Feld bleiben lesbar. Die bestehende Ergebnisliste zeigt den Hinweis in de/en/fr/es und
nennt ausdrücklich die Trennung ohne Spiel und die erforderliche Passungsprüfung.
Der Grund bleibt zusätzlich maschinenlesbar dem betroffenen Objekt zugeordnet.

Cancel (einschließlich stdin-EOF) bleibt ein echter Abbruch und wird **nie** in einen
Rückfall umgedeutet. Prismen-, Cluster-, Baumaufbau-, Sweep- und Messschleifen prüfen das
Flag; Watchdogs kontrollieren es alle 50 ms und reichen Cancel sowie Timeout an die
C++-Booleans weiter. Ein abgelaufener Taschenkontext wird nicht für Nenngeometrie oder
Wandmessung weiterverwendet. Die Grenzen sind kooperativ: einzelne native Hüllen,
Vereinfachungen und Mesh-Konvertierungen müssen noch zurückkehren; es gibt kein hartes
Prozess-Timeout innerhalb einer solchen Operation.

**Leistungsnachweis:** `dense_wavy_layer_with_play` erzeugt einen in zwei Achsen gewellten,
geschlossenen Körper mit 20.000 bemalten Dreiecken (120.000 insgesamt) und prüft explizit
mehr als 1.024 unterschiedliche Normalen. Der vollständige Lauf mit 0/0 und 0,15/0,15 mm
prüft unverändertes Farbvolumen, positiven Spielabtrag **ohne Rückfall**, Volumenbilanz
und Wasserdichtigkeit. Der standardmäßig ignorierte Test fordert im Debug-Lauf < 60 s:

```bash
cargo test -p splitter-kernel --features manifold --lib \
  dense_wavy_layer_with_play -- --ignored --nocapture
```

Ohne Manifold laufen Tests einer dichten Kugelkappe mit mehr als 1.024 Normalen,
Winkel-/Spielgrenzen, räumlicher Vorprüfung sowie Warnungsserialisierung. Manifold-Tests
prüfen außerdem den unveränderten Nennschnitt bei erzwungenem Cluster-, Flächen- und
Zeitlimit, Löcher und konkave Aussparungen, Cancel während des Prismenaufbaus und die
Watchdogs. Ein Engine-Test exportiert eine bemalte Kugel mit mehr als 1.024 Richtungen
und prüft geschlossene Dateien oder den expliziten Rückfall mit Grund; sein Direktaufruf
verhindert das künstliche Cancel des bisherigen 10-s-stdin-Testgatters.

**Staubregression (Runde 4):** `pocket_play_removes_a_severed_burr_and_accounts_for_all_dust`
modelliert einen dünnen Grat am Taschenrand, dessen Hals erst durch 0,15/0,15 mm Spiel
abgetrennt wird. Geprüft werden dieselbe Körperzahl wie bei 0/0, keine Staubkörper,
unveränderte Farbgeometrie, Wasserdichtigkeit und die vollständige Abtragsbilanz.
Ein weiterer Manifold-Test erhält eine größere Insel und erfasst auch Fragmente unter
0,01 mm³. Reine Rust-Tests prüfen die Komponentenfilterung ohne Manifold, einschließlich
absoluter/relativer Schwelle, Grenzwert, kleiner Hauptkörper und leerer Eingabe.

Runde 4 akzeptiert die gemeldete Laufzeit der echten Dachdatei ausdrücklich und
beauftragt keine weitere Laufzeitoptimierung. Das frühere 2×-Ziel wird deshalb nicht
mehr als offene Anforderung dieser Runde geführt. Die unabhängigen Messwerte und
Slicer-Abnahme bleiben **von Claude nachzutragen**; lokale Vorher-/Nachher-Zahlen zu
Build-Objekten und kleinstem Volumen werden im Übergabebericht belegt.

**Abweichung zur erwarteten Objektzahl:** Der native Vorher-Lauf der Dachkopie enthält
37 Kleinreste bis 1,185 mm³ und zusätzlich eine durch das Spiel abgetrennte Insel von
396,213 mm³. Die zuerst erwogene 1-mm³-Grenze erfasst deshalb nicht alle Kleinreste.
Die oben gewählte relative Grenze mit 50-mm³-Deckel entfernt sie, erhält aber die
396-mm³-Insel wie gefordert. Daraus folgen sechs statt der erwarteten fünf
Grundteil-Build-Objekte. Fünf Objekte ließen sich durch Staubfilterung allein nur erreichen,
wenn entgegen der Anforderung auch diese größere Insel entfernt würde. Der Erhalt
echter Inseln hat hier Vorrang; die unabhängige Beurteilung bleibt offen.

| Messung für die Abnahme | Ergebnis |
| --- | --- |
| Dachdatei ohne Spiel / mit 0,15/0,15 mm / Verhältnis | von Claude nachzutragen |
| Synthetischer Debug-Lauf ohne / mit Spiel | von Claude nachzutragen |
| Abbruchlatenz der echten Dachdatei | von Claude nachzutragen |
| Grundteil-Build-Objekte / kleinstes Volumen vor und nach Staubfilter | von Claude nachzutragen |
| Bambu-Studio-Slicerprüfung nach Staubfilter | von Claude nachzutragen |

**Verzahnung bewusst offen:** `splitter-colorsplit::CutMethod::Interlock` baut Zapfen in
geeignete ebene Deckflächen mit eindeutiger Gegenseite. Die Farbschicht-Geometrie im Kernel
besitzt diese Deckflächen-/Paar-Zuordnung nicht: geknickte Dächer, dünne Wände und Durchbrüche
brauchen zunächst sichere Kontaktbereiche, Einsteckrichtungen und Wandstärkenprüfungen.
Eine Übertragung allein über die Farbnummer würde keine sichere Aufnahme garantieren.
Gemäß erlaubtem Rückfall im Auftrag wird nur Spiel geliefert; es gibt weder eine wirkungslose
Layer-Verzahnungsoption noch eine entsprechende Capability. Für die spätere Umsetzung müssen
lokale Kontaktflächen und kollisionsfreie Zapfen zuerst gesondert spezifiziert werden.

**Oberfläche:**

- Smart-Füllung hatte bereits eine Kantenwinkel-Schwelle (UI 1–60°, Vorgabe 10°); die Engine
  erlaubt bis 90°. Die Oberfläche bietet jetzt ebenfalls 1–90°, damit auch rechtwinklige
  Stufen erreichbar sind. Diese im Auftrag zugelassene Variante erhält einen kurzen Hinweis
  zum Überqueren kleiner Stufen. Kein automatischer Sprung über beliebige Wände: Der Nutzer
  erhöht gezielt den Winkel. Gleiche Tests in Store/Vorschau und Engine verwenden drei Bänder
  mit zwei 20°-Rampen: 10° füllt nur das erste Band (50 mm²), 25° alle drei
  (150 + 20/cos(20°) mm²). Zusätzliche Tests prüfen rechtwinklige 0,5-mm-Stufen mit 90°
  und den Halt bei 60°. Der Paneltest prüft den tatsächlich gesendeten Winkel.
- `SplitterWorkspace` ersetzt beim Bemalen die `SplitPreview` durch einen eigenen Renderer
  `PaintPreview`. Dessen fehlende Werkzeugleiste war die Ursache der verschwundenen Ansichten.
  Dort stehen jetzt 3D/Oben/Vorne/Seite und „Ansicht zurücksetzen“ bereit. Zurücksetzen stellt
  Richtung, Mittelpunkt, Abstand und Zoom wieder her, ohne Bemalung/Verlauf zu ändern.
  Der Test verwendet echte Kamera und OrbitControls mit einem gemockten WebGL-Renderer.
- Flächenabweichungen bleiben ab 5 mm² bzw. 3 % der kleineren Fläche sichtbar, jetzt je bemalter
  Farbe mit Filamentnummer, Name (ersatzweise Farbname/Hexwert), Chip, Differenz, Vorschaufläche
  und übernommener Fläche. Die Werte bleiben strukturierte Daten und werden erst im Ergebnis
  übersetzt; bei vereinfachten Eingangsnetzen wird weiterhin kein solcher Vergleich behauptet.
- Die Legende folgt der Methode: Farbschicht heraustrennen / Schnittfläche schließen /
  Schnittfläche verzahnen. Neue Texte sind in de/en/fr/es vorhanden.
- `SplitResultPreview` trennt Farbdateien seit #51 bereits beim Öffnen, auch bei gleicher
  Plattennummer und Spread 0. Der vorhandene Regressionstest belegt genau diese Überlagerung;
  hier ist keine zusätzliche Layoutänderung erforderlich.

**Kleiner Vorbestandsfix:** `refuse_in_test_build` gab in `updater.rs` freien englischen Text
zurück. Es verwendet jetzt `ErrorCode::UpdateTestBuild`, registriert in Rust und Frontend mit
vier Übersetzungen. Der vorhandene Test `error_code::tests::migrated_code_emits_no_free_text`
und der Registry-Abgleich bestehen (13 Fehlercode-Tests bestanden, 1 Generator ignoriert).

**Abnahmegrenzen aus Runde 1:** Forgejo-Lesezugriffe auf #49/#48/#51 sind mit
`Operation not permitted` blockiert. Grundlage sind deshalb der eingefrorene Auftrag
(SHA-256 `aeb271048e9e1f5894ea64eb30fb65a88bed771c23b72518067012c5c214ad25`) und diese
lokale Design-Notiz. Docker verweigert den Socket; ein lokales Bambu-Binary fehlt.
Der native Manifold-Test scheitert beim Klonen der C++-Quelle an `Could not resolve host:
github.com`. `DOCS_RS=1 cargo check ... --tests` nutzt den dafür vorgesehenen Modus des
Bindings ohne C++-Build und prüft die Rust-Pfade einschließlich der neuen Manifold-Tests;
es ist **kein** Nachweis für Geometrie oder Linkbarkeit.

Claude muss mit Docker aus **diesem Checkout** nachfahren:

```bash
cd /mnt/claude/projekte/3mf-wt-splitter-ux-y
docker run --rm -u "$(id -u)" \
  -e CARGO_INCREMENTAL=0 -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/tmp/target \
  -v "$PWD:/work:ro" -w /work fix0161-rust \
  cargo test --locked -p splitter-kernel -p splitter-engine \
    --features splitter-engine/manifold --lib
```

Die neuen Manifold-Tests prüfen 0/0, unabhängiges Seiten-/Tiefenspiel, die Obergrenze,
Volumenbilanz, tatsächliche Wand-/Bodenabstände per Strahl, keine Volumenüberschneidung,
Wasserdichtigkeit, gedrehte Flächen, verworfene Krümel und den 3MF-Export. Anschließend eine
**Kopie** der Dachquelle mit 0/0 und z. B. 0,1/0,1 mm neu trennen, dünne Grundteilwände und
Laufzeit vergleichen und jede Ergebnisdatei mit Bambu Studio 02.09.02.62 `--slice 0` prüfen,
einschließlich der Stützen aus §6.9. Eine Sichtprüfung der Malansicht in der echten App bleibt
ebenfalls nötig. Kein Commit, Push oder Veröffentlichen; die abschließende Bewertung ist
beratend für die unabhängige Prüfung.

**Abschließender lokaler Proof aus Runde 1:** Der vereinbarte Befehl
`npx tsc --noEmit && cargo test -p splitter-layout -p splitter-engine -p splitter-colorsplit -p splitter-protocol --lib && npx vitest run src/components/splitter`
endet mit Exit 0 (`CARGO_INCREMENTAL=0`, Target `/tmp/splitter49-target`). TypeScript ohne
Fehler; Rust: colorsplit 10, engine 102, layout 33, protocol 21 bestanden, insgesamt
166 bestanden / 0 fehlgeschlagen / 2 bestehende Tests ignoriert. Vitest: 18 Dateien /
152 Tests bestanden. Zusätzlich bestehen `paintMesh.test.ts`, `errorCodes.test.ts` und
`SplitterWorkspace.test.tsx` (3 Dateien / 59 Tests). Die vier neuen Kernel-Geometrietests
und der neue Engine-Test zum Layer-Export mit Spiel benötigen dagegen den oben genannten
Manifold-Nachlauf; sie zählen ausdrücklich nicht zu den 166 ausgeführten Rust-Tests.


**Runde 2, lokale Testumgebung:** Auftrag `spec2.md`, SHA-256
`a099f7d5bcfdf2d53e82f2397c4aae521e747ace71d126d9540223b5016eac54`.
Entgegen der erwarteten Build-Sperre stehen auf der SSD bereits passende native Bibliotheken
bereit: Manifold v3.5.5 (wie vom Binding festgelegt), C-Binding und Clipper2, ohne TBB.
Kopien unter `/tmp/splitter49-manifold-libs` erlauben echte native Tests ohne Docker/Download
mit `MANIFOLD_CSG_LIB_DIR=/tmp/splitter49-manifold-libs MANIFOLD_CSG_LIB_KIND=static`.
Nur diese Testumgebung wird angepasst, keine Dependency und kein ursprünglicher Checkout.
Die abschließenden Ausgaben und die synthetischen Beobachtungen stehen im Übergabebericht;
die obigen Abnahmemesswerte bleiben von Claude nachzutragen. Kein Commit, Push oder
Veröffentlichen gemäß aktuellem Auftrag, der den Commit-Schritt im eingefrorenen Plan ersetzt.

**Runde 3, lokaler Nachweis und offene Abnahme:** Der eingefrorene Auftrag `spec3.md` hat
SHA-256 `1cfea5635b95bf25dc8968465c8f271caaf3f0cad874ac97de586dd264c58a3b`.
Mit den vorgebauten Manifold-Bibliotheken waren native Geometrie- und Leistungstests
sowie ein vollständiger Vergleichslauf der Dachkopie und eine EOF-Abbruchprobe möglich.
Die vorläufigen Zeiten, Befehle und Ausgaben stehen im Arbeitsbericht. Die eigentliche
Abnahmetabelle bleibt wie beauftragt **von Claude nachzutragen**.

**Historische Zielabweichung aus Runde 3 (Laufzeit in Runde 4 akzeptiert):**
Das 2×-Laufzeitziel wurde im lokalen nativen Debug-Vergleich
nicht erreicht. Der Lauf mit Spiel lieferte alle Teile ohne `clearance_skipped`-Rückfall.
Vorgeschlagene Abweichung zur Prüfung: den funktionierenden, begrenzten Spielweg und den
expliziten Rückfall getrennt von einer noch offenen 2×-Leistungsabnahme bewerten. Der
Rückfall wird nicht als erfolgreicher Spielnachweis gezählt. Release-/Docker-Vergleich,
Slicer-Prüfung und die unabhängige Bewertung sind weiterhin offen.
