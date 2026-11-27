# I2a – Umsetzungsbericht für unabhängige Prüfung

Auftrag: `/mnt/claude/claudex-runs/splitter/int-a/SPEC.md`.
SHA256 vor Arbeitsbeginn geprüft:
`c7c390cafd8640bf53190f49118fc02a81f560739adc2bb67b4541f3d6dcff5c`.
Arbeitsverzeichnis ausschließlich `/mnt/claude/projekte/3mf-wt-int-a`.
Bericht ist beratend, keine Merge-/Release-Freigabe.

## Ergebnis

Direkte 3MF-Pipeline mit Farbunterteilung, Weltkoordinaten-Schnitt, 3MF/STL-Ausgabe,
OBJ-Eingabe, run-/part-/cap-Ids, final vermessenen Deckelgebieten und wechselseitigen
Paarungen. Mehrere Objekte derselben Schnittseitenkombination stehen in einer
Ergebnisdatei; das Protokoll hat einen Datensatz je Objektteil. Ausgabe wird bei
Abbruch/Fehler bereinigt, Eingaben bleiben unverändert. Protokollbereich 1–2,
Capabilities `formats: ["stl", "3mf"]`.

## Geänderte Dateien

Funktionale Änderungen und Dokumentation:

- `Cargo.lock` – offline um zwei bereits vorhandene Workspace-Abhängigkeiten erweitert.
- `crates/splitter-engine/Cargo.toml` – splitter-3mf und splitter-paint.
- `crates/splitter-engine/src/jobs.rs` – Ein-/Ausgabe, Objektpipeline, Kennungen, Bereinigung.
- `crates/splitter-engine/src/geometry.rs` – Kernel-Tags und Teilkennungen durchreichen.
- `crates/splitter-engine/src/caps.rs` – neu: zusammenhängende Deckelregionen, Maße, Paarung.
- `crates/splitter-engine/src/project.rs` – neu: Bemalung, Transformationen, Auswahl der Ergebnisobjekte.
- `crates/splitter-engine/src/lib.rs` – Module und Format-Capabilities.
- `crates/splitter-engine/src/tests.rs` – neues Testmodul eingebunden.
- `crates/splitter-engine/src/project_tests.rs` – neu: 11 Pipeline-/Regressionsprüfungen.
- `crates/splitter-engine/tests/client.rs` – echter Client handelt v2 aus, Format-Capabilities geprüft.
- `crates/splitter-protocol/src/lib.rs` – additive v2-Felder und Ausgabeformat.
- `crates/splitter-protocol/src/tests.rs` – Wire-Shape, v1-Defaults und Versionsaushandlung.
- `crates/splitter-engine/README.md` – neu: Vertrag, Beispiele, Dateikonvention, Grenzen, Lizenzen.
- `crates/splitter-engine/IMPLEMENTATION-REPORT.md` – dieser Bericht.

Zusätzlich ausschließlich durch die vereinbarte Formatprüfung normalisiert:

- `crates/splitter-engine/src/main.rs`
- `crates/splitter-engine/src/mesh_io.rs`
- `crates/splitter-protocol/src/client.rs`

Auch die funktional geänderten vorhandenen Rust-Dateien wurden mit `cargo fmt`
formatiert. Keine Änderungen an anderen splitter-Crates, Tauri-Quellen, Frontend
oder katalog-core.

## Abschließender Beleg

Die folgenden Befehle liefen abschließend **nacheinander**, unverändert gegenüber
dem vereinbarten Prüfauftrag:

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-int-a-target cargo test -p splitter-engine -p splitter-protocol --release -j 2 --locked
cargo fmt -p splitter-engine -p splitter-protocol --check
cargo clippy -p splitter-engine -p splitter-protocol --all-targets -j 2 -- -D warnings
```

Alle drei Exitcodes: **0**.

```text
Finished `release` profile [optimized] target(s) in 0.12s
splitter-engine library:  test result: ok. 26 passed; 0 failed; 0 ignored
splitter-engine binary:   test result: ok.  0 passed; 0 failed; 0 ignored
engine/client integration:test result: ok. 10 passed; 0 failed; 0 ignored
splitter-protocol:        test result: ok. 11 passed; 0 failed; 1 ignored
Doc-tests splitter_engine:   0 passed; 0 failed
Doc-tests splitter_protocol: 0 passed; 0 failed
fmt --check: keine Ausgabe
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.69s
```

Insgesamt **47 bestanden, 0 fehlgeschlagen, 1 ignoriert**. Der ignorierte Test ist
der vorhandene Generator `regenerate_message_key_list`.

Vollständige lokale Belege:
`/tmp/int-a-proof-test.log`, `/tmp/int-a-proof-fmt.log`,
`/tmp/int-a-proof-clippy.log`, `/tmp/int-a-proof-status.txt`.
`git diff --check` ebenfalls ohne Befund.

Zwischenläufe: Compiler-/Testfehler während der Umsetzung behoben. Ein
Transformationstest verglich Fließkommawerte zu streng; korrigiert auf 1e-8.
Ein überlappender Zwischenlauf scheiterte beim Doc-Test an einem fehlenden
Build-Artefakt. Der abschließende sequenzielle Lauf oben hat dieses Problem nicht.

## Abweichungen und vorgeschlagene Fortsetzung

1. **Objekt-Ids / Thumbnails:** Die 3MF-Schreib-API erzeugt neue Objekt-Ids und
   entfernt veraltete Plattenbilder/Paket-Thumbnails/Slice-Daten. Übernommen wird
   diese Bibliothekskonvention. Quell-Ids sind über `objectId`, Herkunfts-`model`
   und `Metadata/modell_splitter.json` zuordenbar. Titelbilder in `Auxiliaries/`
   bleiben erhalten. `OriginRecord.source_object` ist der Quellname, nicht die Id.
2. **Instanzen:** Wiederholte Build-Instanzen derselben Id werden sichtbar mit
   `multiple_object_instances` abgelehnt, auch identische. Für volle Unterstützung
   braucht die Schreib-API instanzbezogene Quellreferenzen und Teilnetze; es wird
   kein falscher gemeinsamer Schnitt auf unterschiedliche Transformationen angewandt.
3. **Modifier:** Aufgelöste Modifier/Negativvolumen/Support-Blocker führen zu
   `project_modifiers`, statt unbemerkt wegzufallen. Deren Erhaltung benötigt eine
   gesonderte Schnitt-/Schreibregel. Singuläre Transformationen werden ebenfalls
   sichtbar abgelehnt.
4. **Farbflächenbilanz:** Gemessen wird die erhaltene Außenfläche. Neue Deckel
   erhöhen zwangsläufig die Gesamtfläche; deren Maße und Paarung sind separat
   geprüft. Support-/Naht-/Fuzzy-Skin-Malattribute werden nicht übertragen.
5. **Dateigruppierung:** Pro Seitenkombination eine 3MF, pro Objektteil ein
   Protokolldatensatz. Verbraucher müssen Dateinamen deduplizieren. Bei STL bleibt
   es bei einer Datei je Objektteil. Leere Platten und unreferenzierte Modell-
   Unterdateien können im Archiv bleiben, um Plattennummern stabil zu halten.
6. **Geerbte Adaptergrenzen:** Der Kernel deckelt weiterhin immer und separiert
   nicht nach `separatePieces`; diese Optionen wurden nicht neu implementiert.
   Ergebnisfeld `capped` meldet das tatsächliche Verhalten. Kein persistenter
   Mesh-Sitzungsspeicher hinzugefügt; geliefert wird der beauftragte Ergebnisvertrag.

Paarung verwendet finalen Flächeninhalt, Schwerpunkt, Ebene und entgegengesetzte
Normale innerhalb desselben Quellobjekts. Nicht eindeutige Paarungen bleiben `null`.
Bibliotheksaufrufe sind synchron; Abbruch erfolgt an deren Grenzen und während
der Dateischreibblöcke, nicht innerhalb von ZIP-Verarbeitung/Subdivision/Kernel.

## Blockierte/unterlassene Aktionen und Integrationsrisiken

- Keine vom Werkzeug verweigerten Aktionen. Keine erhöhten Rechte angefordert.
- Keine Commits, Pushes, Tags, Veröffentlichungen, Nachrichten oder Remote-Aktionen.
- Original-Checkouts nur für die ausdrücklich benannten Plan-/Regeldateien gelesen;
  keine Original-Quellen geändert. Kein Vault-Schreibzugriff.
- Der vereinbarte Clippy-Befehl nutzt laut bestehender `.cargo/config.toml`
  `src-tauri/target` für ignorierte Build-Artefakte; keine Tauri-Quelldatei geändert.
- **Koordinator muss Tauri anpassen:** Struct-Literal `CutPlaneArgs` in
  `src-tauri/src/commands/splitter.rs:217` braucht `output_format`; `CutPartInfo`
  im Testhelfer `src-tauri/src/commands/splitter/tests.rs:48` braucht die neuen
  Felder. Die alten Literale kompilieren mit den erweiterten Rust-Typen nicht.
  Zusätzlich direkte 3MF-Eingabe und deduplizierten Dateiimport anschließen.
- Nicht geprüft: gesamter Katalog-/Tauri-Build, VMs/Slicer-Öffnung,
  reale Nutzersammlung, große Modelle/Peak-RAM. Es wurden keine Nutzerdaten verwendet.
- Der eigene Test-Cache `/tmp/codex-int-a-target` bleibt für die unabhängige Prüfung
  verfügbar und kann nach der Integration gelöscht werden.
