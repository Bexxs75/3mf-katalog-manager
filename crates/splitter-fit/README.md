# splitter-fit

Werkzeug 3 „Fit to printer“ (Phase 4, Forgejo-Issue #7): **Schnittplanung**, damit ein zu
großes Modell in Teile zerlegt wird, die jeweils auf das Druckbett passen – mit nummerierten,
paarweise zugeordneten Schnittflächen (`A12` ↔ `B12`) als Metadaten für Beschriftung und
späteres Zusammenbauen. Reine Bibliothek, `#![forbid(unsafe_code)]`, deterministisch.

Der eigentliche Schnitt (Ebene + Deckel) steckt hinter dem schmalen Trait `Slicer`; die
Produktions-Implementierung kommt aus der Geometrie-Engine (E3). `ReferenceSlicer` ist eine
einfache exakte Implementierung für Tests.

## API

```rust
let spec = PrinterSpec::from_catalog(&catalog_printer)?;      // oder PrinterSpec::rect(..)
let plan: CutPlan = plan_fit(&mesh, &spec, &FitOptions::default(), &ReferenceSlicer)?;
let parts: Vec<Mesh> = execute_plan(&plan, &mesh, &engine_slicer, cap_attr)?;

pub trait Slicer {
    /// (negativ = Seite A hinter der Normalen, positiv = Seite B), beide geschlossen;
    /// Originaldreiecke behalten tri_attr, Deckel bekommen cap_attr.
    fn cut(&self, mesh: &Mesh, plane: &Plane, cap_attr: u32) -> Result<(Mesh, Mesh), CutError>;
}
```

Erweiterung gegenüber dem Auftrag `cut(&Mesh, Plane) -> (Mesh, Mesh)`: `Result` (Schnitt kann
scheitern) und `cap_attr` (der Planer markiert damit die Deckel, um Flächen zu verfolgen; die
Engine kann damit die Deckelfarbe setzen).

**Eingabe**
- `PrinterSpec`: `name`, `kind` (Filament/Harz), `bed` (`Rect { width, depth }` oder
  `Circle { diameter }`), `height`, `margin` (Abstand zu Rand und Sperrbereichen, Standard 2 mm),
  `keep_outs` (Polygone in Bettkoordinaten; ein Quader sperrt sein XY-Rechteck über die volle
  Höhe), `catalog` (Herkunft). Rechteckbett `[0,w]×[0,d]` (Ursprung vorne links), Rundbett um (0,0).
- `FitOptions`: `orientation` (`Fixed` = jedes Teil mit +Z oben, Modell darf nur um Z drehen;
  `Free` = Modell drehen und Teile beliebig hinlegen, bevorzugt auf eine Schnittfläche),
  `cut_mode` (`AxisAligned` / `Arbitrary`), `bed_rotation` (`AxisOnly` = Teil liegt gerade:
  0/90° bzw. eine Hüllkante parallel zur Bettkante; `Free` zusätzlich jedes ganze Grad = diagonal), `min_wall_mm` (Dünnstellen-Grenze, 2 mm), `min_part_mm` (10 mm),
  `max_parts` (64), `samples` (160), `search_orientation`, `weights` (Teile 1.0,
  Schnittfläche 0.3, Dünnstelle 3.0, Höhe 0.05, Mitte 0.01, Schnittfläche-unten-Bonus 0.25).

**Ausgabe `CutPlan`** (serde, camelCase; alles in Originalkoordinaten des Modells)
- `cuts`: Reihenfolge, Knoten, `plane` (Punkt + Normale), Fläche, dünnste Stelle, Anzahl
  dünner Bereiche, erzeugte Flächennummern.
- `nodes`: Baum der Teile (Eltern, Seite A/B, Schnitt, Kinder, Volumen + Schwerpunkt zum
  Wiedererkennen der Komponenten beim Ausführen).
- `parts`: Volumen, Dreiecke, `fits`, `placement` (Oben-Richtung, Rotation + Verschiebung aufs
  Bett, Bettwinkel, Position, Grundfläche, Höhe) – das ist die Vorschau-Information.
- `faces`: je Schnittflächen-Bereich eine Nummer `n` (fortlaufend in Schnittreihenfolge, je
  Schnitt nach Lage sortiert) mit Etiketten `A{n}`/`B{n}`: Teil, Fläche, Ankerpunkt (am weitesten
  vom Rand), Normale, Schreibrichtung rechts/oben (von außen lesbar), Randabstand, Textgröße.
  Wird eine Fläche später erneut geschnitten, trägt jedes Bruchstück dasselbe Etikett.
- `part_count`, `total_cut_area_mm2`, `all_fit`, `score`, `warnings` (dünner Schnitt,
  Teile-Grenze, passt nicht, Schnitt gescheitert).

## Algorithmus

1. Netz bitgenau verschweißen; Kandidaten-Orientierungen: fest = Identität + Drehung um Z auf
   die XY-Hauptachse; frei = Identität + drei Hauptachsen-Rahmen. Die Orientierungen werden
   parallel (Scoped Threads, max. 8 inkl. Vergleichsplan) geplant und danach in fester Reihenfolge verglichen.
2. Rekursiv (Breitensuche, daher stabile Nummern): Passt ein Teil (exakt über die konvexe
   Grundfläche, alle erlaubten Lagen/Winkel, Sperrbereiche, Rand) → Blatt. Sonst je Richtung
   (Achsen; bei `Arbitrary` zusätzlich Hauptachsen + Diagonalen bzw. senkrechte Ebenen alle 15°)
   ein **Querschnittsprofil**: Fläche an ~1-mm-Abständen (Löcher werden abgezogen) und die exakten
   Ausdehnungen beider Hälften. Bewertung je Lage: geschätzte Teilezahl beider Hälften (aus einer
   Kapazitätstabelle des Betts inkl. Diagonale) · Gewicht + normierte Schnittfläche (enge Stellen
   zuerst) + kleiner Mitte-Term. Die besten 8 (gestreut) werden auf **Dünnstellen** geprüft:
   Schnittbereiche (Außenkontur + Löcher) mit Dicke `max(2A/U, 2·r_innen)` < Mindestwand werden
   bestraft. Der Gewinner wird geschnitten; scheitert der Slicer, kommt der nächste Kandidat.
   Hälften werden in zusammenhängende Teile zerlegt; Deckelstücke beider Seiten werden über
   den Schwerpunkt gepaart und nummeriert.
   Bei `Arbitrary` läuft der achsparallele Plan zusätzlich mit; „beliebig“ ist dadurch nach
   Bewertung nie schlechter (Gleichstand → achsparallel).
3. Gesamtbewertung je Orientierung: Teile, Schnittfläche, dünne Schnitte, mittlere Höhe,
   nicht passende Teile (×1000). Bestes Ergebnis; Gleichstand → frühere Orientierung.

Teile werden im freien Modus so hingelegt, dass `Höhe/Bauhöhe − Bonus` minimal ist (Bonus für
eine Schnittfläche unten) – flach und mit ebener Auflage.

## Druckerdaten aus dem Katalog (Mapping, verlustfrei)

Quelle: Katalog-Repo `origin/master` 49bc9a69, `crates/katalog-core/src/db/migrations.rs`
(Spalten per `ALTER TABLE printers ADD COLUMN`), `db/models.rs` (`PrinterRecord`),
`read/manager.rs` (`PrinterDto`, camelCase), `write/printers.rs` (Prüfung 1–2000 mm). Die
Plattenprüfung `src/lib/buildPlateFit.ts` erlaubt ebenfalls Drehen um Z, kein Kippen.

| Katalog (`printers`) | Typ / Einheit | `CatalogPrinter` | `PrinterSpec` |
|---|---|---|---|
| `id` | INTEGER (DTO: String) | `id` | `catalog.id` |
| `name` | TEXT NOT NULL | `name` | `name` |
| `kind` | 'filament' \| 'resin' | `kind` | `kind` |
| `manufacturer`, `model` | TEXT, optional | gleichnamig | `catalog.*` |
| `nozzle_mm` | REAL mm, optional | `nozzle_mm` | `catalog.nozzle_mm` |
| `bed_x_mm` | REAL mm, optional | `bed_x_mm` | `bed = Rect { width }` |
| `bed_y_mm` | REAL mm, optional | `bed_y_mm` | `bed = Rect { depth }` |
| `bed_z_mm` | REAL mm, optional | `bed_z_mm` | `height` |

`CatalogPrinter` deserialisiert das `PrinterDto`-JSON direkt (`units` wird ignoriert);
`from_catalog` → `to_catalog` ist verlustfrei (Test). Fehlt eine Achse, liefert `from_catalog`
`MissingBedSize` (der Katalog überspringt solche Drucker bei der Plattenprüfung ebenso).
**Nicht im Katalog vorhanden:** Sperrbereiche, Bettform (rund), Randabstand – Vorschlag für
den Drucker-Manager: Spalten `bed_shape` ('rect'/'circle') und Tabelle
`printer_keep_outs(printer_id, position, outline_json)`.

Eingebaute Druckervoreinstellungen: **keine** (bewusst weggelassen; Anwender nutzen ihre
Drucker aus dem Katalog, Werte des Drittanbieter-Werkzeugs werden nicht übernommen).

## Messungen (ObiWan, i5-14600K, `--release`, `cargo run --example bench_fit`)

| Modell | Dreiecke | Bett | Teile | Planen | Ausführen |
|---|---|---|---|---|---|
| Säule 1 m mit 3 Taillen, frei | 1 000 000 | 256³ | 4 | 1,7 s | 0,25 s |
| dieselbe, fest/achsparallel | 1 000 000 | 256³ | 4 | 0,7 s | 0,16 s |
| dieselbe, beliebige Ebenen | 1 000 000 | 256³ | 4 | 2,7 s | 0,24 s |
| dieselbe | 1 000 000 | 180³ | 6 | 1,8 s | 0,31 s |
| Hantel 1 m (Hals r = 20) | 225 280 | 256³ | 4 | 0,6 s | 0,10 s |
| Testkit-Torus ×4 (520 mm) | 1 000 000 | 256³ | 6 | 4,1 s | 0,47 s |

Erster Schnitt der Säule jeweils an der engsten Stelle (1257 mm² = π·20²); Hantel nur am Hals.
Gemessen bei Last ~29 (andere Agenten parallel auf ObiWan); Zeiten schwanken entsprechend.

## Tests

`cargo test -p splitter-fit`: 19 Unit-Tests, 17 Ende-zu-Ende-Tests (`tests/plan.rs`, inkl.
2 Proptests mit je 48 Fällen – einmalig mit `PROPTEST_CASES=4000` gelaufen –: zufällige Quader/Betten/Modi, Hanteln bis 1 m) und 5 Tests auf
Testkit-Modellen (`tests/testkit_models.rs`). Geprüft werden für jeden Plan: alle Teile passen
(Ecken nach Platzierung im Bett, Sperrbereiche frei, Höhe), Teile geschlossen, Volumensumme =
Modell, Originaloberfläche vollständig verteilt, Deckelfläche = 2 × Schnittfläche,
Nummern 1..n mit beiden Seiten, Etiketten eindeutig, Normale/Schreibrichtung konsistent,
Anker auf der Schnittebene, Baum konsistent, Determinismus, JSON-Rundreise.

## Grenzen

- `ReferenceSlicer`: nur Schnitte ohne Löcher (Ringquerschnitt → `HolesUnsupported`; der Planer
  weicht auf andere Kandidaten aus, Hohlkörper scheitern mit Warnung). Braucht geschlossenes,
  verschweißtes Netz.
- Dünnstellen werden je getrenntem Schnittbereich erkannt; ein dünner Fortsatz, der im
  Schnitt mit einem dicken Bereich zusammenhängt, zählt nicht als dünn.
- Teilezahl-Schätzung über Begrenzungsquader (untere Schranke); gierige Rekursion, kein
  globales Optimum. Polygon-Sperrbereiche und Rundbett mit Sperrbereichen: Platzsuche
  konservativ (Kandidatenraster).
- Etikett eines erneut geschnittenen Deckels erscheint auf jedem Bruchstück gleich.
- `fixed` + `Arbitrary`: nur senkrechte Ebenen in 15°-Schritten und waagerechte Ebenen.
- `mesh_ops::weld_exact`/`components` doppeln inzwischen `splitter_mesh::weld`/
  `split_components`; Umstieg später (keine Änderung an `splitter-mesh` nötig).

## Abhängigkeiten und Lizenzen

- `splitter-mesh` (Workspace, MIT)
- `serde` 1 (MIT OR Apache-2.0)
- Entwicklung: `proptest` 1 (ohne Standard-Features, wie im Testkit), `serde_json` 1 (je MIT OR Apache-2.0), `splitter-testkit` (Workspace, MIT)
- Transitiv neu im Lockfile: `serde_core`, `serde_derive`, `proc-macro2`, `quote`, `syn`, `itoa`, `memchr`, `zmij` (MIT OR Apache-2.0 bzw. Unlicense/MIT bei `memchr`), `unicode-ident` ((MIT OR Apache-2.0) AND Unicode-3.0)
