# I2c – `fit_to_printer` / `plan_fit`

Beratender Bericht für die unabhängige Prüfung, keine Merge-/Release-Freigabe.
Auftrag: `/mnt/claude/claudex-runs/splitter/int-b2/SPEC.md`.
Geprüfter SHA256: `9ec186f4ed973a3aceee94af6a7cc1c141205188c3789a9fed91f136bc2015e7`.
Alle Quelländerungen ausschließlich in `/mnt/claude/projekte/3mf-wt-int-b2`.

## Umsetzung

- Beide Befehle im Dispatch und in Capabilities; neue serde-Protokolltypen in
  eigener Datei, ohne Geometrie-Abhängigkeit im Protokoll-Crate.
- Pro Quellobjekt vollständiger Schnittplan mit Ebenen, Baum, nummerierten
  Flächen, Platzierung und `fits` je Teil. Vorschau schreibt nichts.
- GeomKernel/Slicer-Adapter: bei Planung feste Marker, bei Ausführung internierte
  Paare aus Filament und FaceTag. Vor Kernelaufrufen werden diese dekodiert;
  Deckelfarben verwenden die I2a-Randlängenmehrheit. Flächennummern werden anhand
  der geplanten Region zugeordnet; nicht eindeutige/abweichende Geometrie bricht ab.
- Ausführung über `execute_plan`, danach Platzierung aus dem Plan und zusätzliche
  Bett-/Höhen-/Sperrzonenprüfung der tatsächlichen Teile.
- Lokale 3MF-Geometrie bleibt im Quellrahmen; Build-Matrix setzt Originaltransformation
  und neue Bettlage zusammen. Herkunft und Assembly bleiben zum Original passend.
  Einstellungen, Bemalung und Archiveinträge über die bestehende I2a-Pipeline.
- Finale zusammenhängende Deckelregionen werden vermessen und wie I2a eindeutig
  wechselseitig gepaart. Zusätzlich `label`, etwa `A12`. Flächenangaben bleiben
  im Quell-Weltrahmen; `placement` ermöglicht die Umrechnung in den Bettrahmen.
- Globales Teilelimit, validierte Drucker/Optionen, maschinenlesbare Fehler,
  indexbezogene Nicht-Passt-Fehler, Fortschritt, Abbruch und Ausgabebereinigung.
- Schon passend: erfolgreicher Rückgabewert `alreadyFits:true`, `parts:0`, keine Dateien.

## Geänderte Dateien

- `Cargo.lock`: offline aktualisierte direkte Workspace-Abhängigkeiten, keine Versionsänderungen.
- `crates/splitter-engine/Cargo.toml`: Fit-Abhängigkeit, optionaler Adapter,
  Manifold-Feature-Verknüpfung, Testkit.
- `crates/splitter-engine/src/ops_fit_to_printer.rs`: neue vollständige Befehlspipeline.
- `crates/splitter-engine/src/lib.rs`: Modul, Dispatch, Capabilities.
- `crates/splitter-engine/src/jobs.rs`: vier bestehende Ein-/Ausgabehelfer crate-intern sichtbar.
- `crates/splitter-engine/src/caps.rs`: Regionsberechnung für Plan- und Kernel-Flächennummern gemeinsam nutzbar.
- `crates/splitter-engine/src/fit_tests.rs`: neue Ende-zu-Ende-Abnahmen.
- `crates/splitter-engine/src/tests.rs`: neues Testmodul eingebunden.
- `crates/splitter-engine/README.md`: Beispiele, Wire-Vertrag, Fehler, Grenzen, Lizenzen.
- `crates/splitter-engine/FIT-IMPLEMENTATION-REPORT.md`: dieser Bericht.
- `crates/splitter-protocol/src/fit_to_printer.rs`: Argument-/Ergebnistypen und Wire-Test.
- `crates/splitter-protocol/src/lib.rs`: Modul, Re-Export, zwei Befehlsnamen.

## Abweichungen und bewusst übernommene Grenzen

1. **Ausgabeformat:** Einzelauftrag nennt `part-NN.3mf`; die gemeinsame Präambel
   verlangt ausdrücklich STL bei STL-Eingabe. Implementiert ist die Präambel:
   STL → STL, 3MF → 3MF. Kein zusätzliches Formatwahlfeld erfunden.
2. **API-Platzierung:** Entgegen der möglichen Lesart des Auftrags platziert
   `execute_plan` selbst keine Netze. Die Engine übernimmt anschließend die
   `PlannedPart.placement`-Matrix. `SplitPart` hat kein Transformationsfeld;
   daher werden Build-Matrix und redundante Split-Metadaten nach `apply_split`
   angepasst. Originaltransformation/Assembly/Herkunft bleiben erhalten.
3. **Taillensäulen-Fixture:** Im Checkout existiert keine benannte Fixture dafür
   in `splitter-testkit`. Der Abnahmetest erzeugt eine Säule mit zwei Taillen
   mittels dessen vorhandener `models::extrude_polygon`-Funktion.
4. **Randabstand:** `FitOptions` hat kein Randabstandsfeld; er wird unverändert
   aus `PrinterSpec.margin` übernommen. Alle tatsächlichen FitOptions-Defaults
   bleiben erhalten. `minPartMm` wird durch den vorhandenen Planner intern auf
   höchstens ein Viertel der betrachteten Länge begrenzt.
5. **Passt nicht:** Der heuristische Planner beweist keine prinzipielle geometrische
   Unmöglichkeit. Vorschau behält fehlgeschlagene Fits und Schlüssel in Warnungen;
   Ausführung lehnt sie mit Objekt-/Teilindex ab. Bei vorhandenen Sperrzonen kann
   `placement_blocked` zusätzlich von Maßen oder anderen Planungsgrenzen abhängen.
6. **R3/I2a:** Keine persistente Mesh-Sitzung, keine Beschriftungsprägung in Geometrie.
   Labels sind Ergebnisdaten. Bei später fragmentierten, nicht deckungsgleichen
   Gegenflächen bleibt `pair:null`, wie I2a. Nummern sind pro Quellobjekt vergeben.
7. **Bestehende Projektgrenzen:** Mehrfachinstanzen, Modifier und singuläre
   Transformationen werden sichtbar abgelehnt. Farb-Bemalung bleibt erhalten;
   andere Malattribute, Slice-Daten und Thumbnails unterliegen den I2a-Konventionen.
8. **Kernel:** Der Produktionspfad nutzt für diese reine Ebenenschnittoperation
   den eigenen `GeomKernel`. Es gibt keine Boolean-Operation. Manifold ist als
   Engine-Feature auf Kernel und Adapter verdrahtet; derselbe Slicer-Adapter hat
   einen zusätzlichen `#[cfg(feature = "manifold")]`-Test.
9. **Abbruch:** Kontrollen an E/A- und Slicer-Grenzen; interne Profil-/Orientierungssuchen
   des Fit-Crates können erst am nächsten solchen Kontrollpunkt abbrechen.

## Blockierte/verweigerte und unterlassene Aktionen

Keine Werkzeug-Verweigerung, keine erhöhten Rechte beantragt. Keine Commits,
Pushes, Tags, Veröffentlichung oder Remote-/Forgejo-Aktion. Original-Checkouts
nur für ausdrücklich genannte Plan-/Regeldokumente gelesen, nie bearbeitet.
Keine Vault-Änderung und kein API-Schlüssel verwendet.

Der Feature-Test für Manifold ist gemäß Präambel für den Koordinator auf ObiWan
vorgesehen und lokal nicht ausgeführt (C++-Bau benötigt dort verfügbare Umgebung /
Netz). Der Standardbeleg verifiziert daher nicht den Manifold-Feature-Bau.
Keine Slicer-GUI-/VM-Abnahme oder Prüfung echter Nutzerdaten.

Die unveränderten fmt-/clippy-Befehle verwenden gegebenenfalls das bestehende
`src-tauri/target` für ignorierte Build-Artefakte; Tauri-Quellen bleiben unverändert.

## Abschließender Prüfbeleg

Für den finalen Rust-Stand nacheinander ausgeführt, unverändert zum Auftrag:

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-b2-target cargo test -p splitter-engine -p splitter-protocol --release -j 2 --locked
cargo fmt -p splitter-engine -p splitter-protocol --check
cargo clippy -p splitter-engine -p splitter-protocol --all-targets -j 2 -- -D warnings
```

Alle drei Exitcodes: **0**.

```text
Finished `release` profile [optimized] target(s) in 36.19s
splitter-engine library: test result: ok. 33 passed; 0 failed; 0 ignored
splitter-engine binary:  test result: ok.  0 passed; 0 failed; 0 ignored
engine/client:          test result: ok. 10 passed; 0 failed; 0 ignored
splitter-protocol:      test result: ok. 12 passed; 0 failed; 1 ignored
Doc-tests splitter_engine:   0 passed; 0 failed
Doc-tests splitter_protocol: 0 passed; 0 failed
fmt --check: keine Ausgabe
Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.01s
```

**55 bestanden, 0 fehlgeschlagen, 1 ignoriert.** Ignoriert ist der bestehende
Generator `regenerate_message_key_list`. Vollständige lokale Ausgaben:
`/tmp/b2-proof-test.log`, `/tmp/b2-proof-fmt.log`, `/tmp/b2-proof-clippy.log`.
`git diff --check` ohne Befund.

Neue Prüfungen decken ab:

- 2×1×1-Quader: Vorschau ohne Dateien, zwei STL-Teile, Volumensumme, Wasserdichtheit,
  Bettlage, eindeutige reziproke Deckelpaare und unveränderte Quelldatei.
- Rundbett und rechteckiges Bett mit Eck-Sperrzone, tatsächliche Geometrie innerhalb
  der Bettgrenze bzw. außerhalb der Sperrzone, 3MF-Roundtrip und Herkunft.
- Unterteilte Zweifarbbemalung: ursprüngliche Außenflächen pro Farbe erhalten;
  neue Deckelflächen ausgeschlossen, Quelltransformation und zusätzliche Archiveinträge.
- `alreadyFits`, ungültige Maße, vollständig gesperrtes Bett, Teilelimit,
  nicht passendes Teil mit Index und Preview-Fitstatus.
- Taillensäule mit mehreren Schnitten, Volumenbilanz und geschlossene Teile.
- Abbruch beim Schreiben mit vollständigem Entfernen eigener Ausgaben.
- Standard-FitOptions, zwei Objekte, freie Ausrichtung: Rotation als Build-Matrix,
  Netz weiterhin im lokalen Quellrahmen.
- Protokoll: fehlende Optionsfelder, Vorschau ohne Ausgabeordner, Ergebnis-Wire-Shape.

Zwischenläufe: falsche Testhelfer-Aufrufe von `Document::read` korrigiert; Testannahme
zu `minPartMm` korrigiert, da der vorhandene Planner diesen Wert relativ zur
Teillänge begrenzt. Der abschließende Lauf oben enthält sämtliche Korrekturen.
Nach diesem Lauf wurden ausschließlich README und dieser Bericht ergänzt.
