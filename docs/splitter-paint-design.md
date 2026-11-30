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
