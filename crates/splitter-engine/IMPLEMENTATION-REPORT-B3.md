# I2d / B3 — Bericht zur unabhängigen Prüfung

Beratender Implementierungsbericht, keine Merge-/Release-Freigabe.

Auftrag: `/mnt/claude/claudex-runs/splitter/int-b3/SPEC.md`.
Vor Beginn verifizierter SHA256:
`6efa3a7a8d30a0e6b32a4fa0b7f3460f8a78376ff127a169c116f32c93bc61c5`.
Quelländerungen ausschließlich im Checkout `/mnt/claude/projekte/3mf-wt-int-b3`.

## Umsetzung

- Vier Protokollbefehle: `check_mesh`, `repair_mesh`, `simplify_mesh`,
  `add_connectors`; Dispatch/Capabilities additiv, Protokoll-Version unverändert.
- Prüfen je Objekt ohne Dateien; Repair mit Hole-Fill/Volumengrenze/Intersections,
  Adapter-Union und Voxel-Rückfall; Simplify mit Prozentziel und Fehlergrenze.
  Assessment, Report, Objektwahl, komplette Projektdatei als Ergebnis.
- Zwei 3MF-Schnittteile mit expliziten I2a-Cap-Daten, validierte gegenseitige
  Paarungen, rekonstruierte Randregionen samt Löchern, automatische oder manuelle
  Platzierung, drei Formen, Partial/Body, Wand-/Abstands-/Tiefenprüfung,
  Manifold-Booleans, separate Dübeldateien, topologische Ergebnisprüfung.
- Bestehende Herkunftsidentitäten bei Eins-zu-eins-Änderungen erhalten;
  Geometrie-Fingerabdruck und redundante XML-Herkunftsdaten aktualisiert.
- Leere Ausgabeordner, `create_new`, Abbruch an Bibliotheksgrenzen und in
  Schreibblöcken, Bereinigung auch nach spätem Abbruch oder Schreibkonflikt.
  Vorhandene Eingabebytes/Fremddateien bleiben erhalten.
- Engine-Feature `manifold` aktiviert Kernel und Adapter gemeinsam. Ohne Feature
  bleibt ein benötigter Union-/Boolean-Kernel ein sichtbarer Fehler.

## Dateien

Neu:

- `crates/splitter-protocol/src/check_mesh.rs`
- `crates/splitter-protocol/src/repair_mesh.rs`
- `crates/splitter-protocol/src/simplify_mesh.rs`
- `crates/splitter-protocol/src/add_connectors.rs`
- `crates/splitter-engine/src/ops_check_mesh.rs`
- `crates/splitter-engine/src/ops_repair_mesh.rs`
- `crates/splitter-engine/src/ops_simplify_mesh.rs`
- `crates/splitter-engine/src/ops_add_connectors.rs`
- `crates/splitter-engine/src/ops_mesh.rs` — gemeinsame E/A, Projekt-/Herkunftserhalt.
- `crates/splitter-engine/src/ops_tests.rs`
- `crates/splitter-engine/IMPLEMENTATION-REPORT-B3.md` — dieser Bericht.

Geändert:

- `Cargo.lock` — offline vier vorhandene Workspace-Abhängigkeiten im Engine-Eintrag.
- `crates/splitter-engine/Cargo.toml` — drei Runtime-Crates, Testkit, Manifold-Feature.
- `crates/splitter-engine/src/lib.rs` — Module, Dispatch, Capabilities.
- `crates/splitter-engine/src/jobs.rs` — vier vorhandene Hilfsfunktionen crate-sichtbar.
- `crates/splitter-engine/src/project.rs` — Farbspalte auch bei leerem `tri_attr`
  mit einem Defaultwert je Dreieck erzeugen. Ursache des durch neue STL-/Repair-
  Tests gefundenen Fehlers `a triangle attribute column has the wrong length`.
- `crates/splitter-engine/src/tests.rs` — Testmodul.
- `crates/splitter-protocol/src/lib.rs` — Module, Re-Exports, Befehlsnamen.
- `crates/splitter-protocol/src/tests.rs` — Defaults, Aliase, strikte Optionen.
- `crates/splitter-engine/README.md` — Verträge, Beispiele, Grenzen, Abhängigkeiten.
- `crates/splitter-connectors/src/boolean.rs` — eine vorhandene Indexschleife
  verhaltensgleich in `iter().enumerate()` geändert, damit der vereinbarte
  Clippy-Befehl die neu eingebundene Abhängigkeit prüfen kann.

## Abweichungen und Grenzen

1. **Deckelpaarung allein aus `splitter:origin` unmöglich:** Dessen implementiertes
   Schema enthält weder Deckelgeometrie noch Cap-Ids/Paarungen. Vor Umsetzung
   offengelegt; `parts[].caps` und `partId` aus dem tatsächlichen I2a-Ergebnis sind
   erforderlich. Fehlende Daten werden abgelehnt. Vorschlag: I2a persistiert die
   vollständigen Deckelmetadaten separat. Koplanar mit Außenflächen verschmolzene
   oder mehrdeutige Deckelregionen werden ebenfalls sichtbar abgelehnt.
2. **Numerische Objekt-Ids:** `apply_split` vergibt neue Ids; Ergebnis-`objectId`
   bezeichnet die Quelle. Bestehende Herkunftsidentitäten bleiben erhalten.
   Mehrfachinstanzen, Modifier und singuläre Transformationen unterliegen den
   bestehenden I2a-Grenzen. Beim Connector-Aufruf bezeichnet eine explizite
   `objectId` die aktuelle Id in der jeweiligen Eingabedatei.
3. **Dateiformat:** Reparatur/Vereinfachung liefern immer eine vollständige
   `part-01.3mf`, auch bei STL-Eingabe. Der konkrete B3-Auftrag fordert 3MF und hat
   hier Vorrang vor dem allgemeinen STL-Ausgabesatz der Präambel. Nicht ausgewählte
   Objekte bleiben enthalten. Body erzeugt eine zusätzliche 3MF je losem Dübel.
4. **Volumenbilanz:** Mit Spiel >0 ist das Sockelvolumen größer als das
   Zapfenvolumen. Die analytische Gleichheit ±Zapfenvolumen ist nur ohne Spiel
   erfüllbar; die Feature-Abnahme verwendet deshalb Spiel 0.
5. **Dübelherkunft:** Lose Dübel erhalten eine eigene Herkunftsgruppe und erben
   Projekt/Palette/Transformation von A. Sie bleiben in Zusammenbaulage. A und B
   behalten ihre vorherigen Herkunftsidentitäten. Alte Cap-Metadaten sind nach
   der Geometrieänderung nicht erneut verwendbar.
6. **Kleine zusätzliche Änderungen:** Gemeinsamer Farbwriter-Fix in `project.rs`
   und Clippy-Iterator-Korrektur in `splitter-connectors` waren für die konkreten
   neuen Pfade bzw. den vereinbarten Nachweis notwendig, keine Neugestaltung.
7. Repair kann unvollständige Ergebnisse mit Assessment liefern. Verbleibende
   Selbstdurchdringungen setzen `risky`. Voxel übernimmt Farben näherungsweise;
   Simplify schützt Farbgrenzen, muss das Prozentziel aber nicht erreichen.
   Die Selbstdurchdringungsprüfung ignoriert koplanare Überlappungen und ist kein
   vollständiger geometrischer Beweis. `watertight` ist topologisch gemeint.
8. Bibliotheksaufrufe sind synchron; Abbruch erfolgt an deren Grenzen. Encoding
   sammelt Ausgabebytes vor dem Schreiben. Kein Großmodell-/Peak-RAM-Nachweis.

## Blockierte und unterlassene Aktionen

- Feature-Test tatsächlich versucht, Exit 101, bevor der Manifold/C++-Bau beginnt:

  ```sh
  CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-b3-manifold-target cargo test -p splitter-engine -p splitter-protocol --features splitter-engine/manifold --release -j 2 --locked --offline
  ```

  ```text
  error: failed to download `manifold-csg v0.4.2`
  Caused by:
    attempting to make an HTTP request, but --offline was specified
  ```

  Beleg: `/tmp/b3-manifold.log`. Die beiden `#[cfg(feature = "manifold")]`-
  Engine-Abnahmetests sind daher **nicht lokal kompiliert oder ausgeführt**:
  I2a-Würfelschnitt → Partial/Body inkl. analytischer Volumenbilanz und
  Dateirücklesen; Repair-Union überlappender Würfel (1790 mm³).
  Koordinator muss diese mit Feature auf ObiWan nachholen; Release-Manifold ist
  weiterhin Pflicht. Kein Ersatzbackend eingebaut.
- Keine durch ein Tool verweigerte Datei-/Shell-Aktion, keine erhöhten Rechte.
- Kein Commit, Push, Tag, Merge, Release, Remote-Aufruf oder externe Nachricht.
- Keine Änderungen an Original-Checkouts, Tauri-Quellen, Frontend, katalog-core
  oder Vault. Clippy verwendet gemäß `.cargo/config.toml` lediglich ignorierte
  Build-Artefakte unter `src-tauri/target`.
- Nicht geprüft: Katalog-/Tauri-Gesamtbuild, Slicer/VMs, reale Sammlungsdateien,
  Release-Paketbau und plattformübergreifendes Verhalten.

## Abschließender vereinbarter Nachweis

Nach den letzten Quell-/Teständerungen nacheinander, exakt die beauftragten Befehle:

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-b3-target cargo test -p splitter-engine -p splitter-protocol --release -j 2 --locked
cargo fmt -p splitter-engine -p splitter-protocol --check
cargo clippy -p splitter-engine -p splitter-protocol --all-targets -j 2 -- -D warnings
```

Alle drei Exitcodes **0**. Original-Auszug:

```text
Finished `release` profile [optimized] target(s) in 56.91s
splitter-engine library: 35 passed; 0 failed; 0 ignored
splitter-engine binary:   0 passed; 0 failed; 0 ignored
engine/client tests:     10 passed; 0 failed; 0 ignored
splitter-protocol:       12 passed; 0 failed; 1 ignored
Doc-tests (beide Crates): 0 passed; 0 failed
fmt --check: keine Ausgabe
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.71s
```

**57 bestanden, 0 fehlgeschlagen, 1 ignoriert.** Der ignorierte Test ist der
bestehende Generator `regenerate_message_key_list`. Kein Manifold-Nachweis darin.
`git diff --check` ebenfalls ohne Ausgabe, Exit 0.

Vollständige lokale Belege:

- `/tmp/b3-proof-test.log`, `/tmp/b3-proof-test.exit`
- `/tmp/b3-proof-fmt.log`, `/tmp/b3-proof-fmt.exit`
- `/tmp/b3-proof-clippy.log`, `/tmp/b3-proof-clippy.exit`
- `/tmp/b3-manifold.log` (blockierter Feature-Versuch).

Zwischenläufe fanden und behoben: Testfeld `.kind` statt `.code`, den oben
beschriebenen Farbspaltenfehler bei unbemalten Netzen und den bestehenden
Connector-Clippy-Befund. Der finale sequenzielle Lauf ist der maßgebliche Beleg.
Der Testcache `/tmp/codex-b3-target` bleibt zur unabhängigen Prüfung verfügbar.
