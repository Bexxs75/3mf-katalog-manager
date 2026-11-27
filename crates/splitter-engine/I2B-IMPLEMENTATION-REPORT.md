# I2b – Bericht zur unabhängigen Prüfung

Beratender Umsetzungsbericht, keine Merge-/Release-Freigabe.
Auftrag: `/mnt/claude/claudex-runs/splitter/int-b1/SPEC.md`.
SHA256 vor Beginn geprüft: `4bdb345d8aba03d17d35db33510313db283dd4901c6ec746f4b4d51337856722`.
Alle Quellpfade wurden relativ zu `/mnt/claude/projekte/3mf-wt-int-b1` aufgelöst.

## Umsetzung

- `analyze_colors`: objektbezogene Inseln, Fläche/Z-Bereich/Filament, Ampel,
  maschinenlesbare Gründe, Schätzung aus colorsplit. Keine Dateien.
- `color_split`: Patch, Default-Einlegetiefe 0,8 mm, invertierte Inseln optional
  zusammenführen (Default an), alle Farben/eine Farbe/objektbezogene Insel/Liste.
  `part-NN.3mf`, echte Bemalung, Filament, Projektmetadaten, Herkunft und
  Colorsplit-Paarungen (`cutId`, `partA`, `partsB`). Prüfung vor Export durch
  `check_partition` sowie positive Volumina/Wasserdichtheit.
- `smooth_paint`: Laplace/Taubin, Stärke und Bewegungsparameter, neue 3MF,
  Flächen-/Volumen-/Farbflächenbilanz, finale Randlängen im Ergebnis.
- Ein Job, Fortschritt, Abbruch an Bibliotheksgrenzen und Schreibblöcken,
  exklusive Dateierzeugung, Bereinigung bei Fehler/Abbruch. Ergebnis-Zeilenlimit.
- Engine-Feature `manifold` aktiviert `splitter-kernel/manifold` und
  `splitter-adapters/manifold`. Der Patch-Algorithmus benötigt kein Boolean.

## Dateien

Geändert:

- `Cargo.lock`: offline vier lokale Engine-Abhängigkeiten ergänzt.
- `crates/splitter-engine/Cargo.toml`: Bibliotheken, Feature und Testkit.
- `crates/splitter-engine/src/lib.rs`: Module, Dispatch, Capabilities, minimale Ergänzungen.
- `crates/splitter-engine/src/jobs.rs`: vier bestehende Helfer `pub(crate)` zugänglich gemacht.
- `crates/splitter-engine/src/tests.rs`: neues Testmodul eingebunden.
- `crates/splitter-engine/README.md`: Beispiele, Ergebnisvertrag, Fehler, Grenzen, Lizenzen.
- `crates/splitter-protocol/src/lib.rs`: neue Module, Re-Exports, Befehlsnamen.

Neu:

- `crates/splitter-engine/src/ops_colorsplit.rs`
- `crates/splitter-engine/src/ops_smooth_paint.rs`
- `crates/splitter-engine/src/color_tests.rs`
- `crates/splitter-engine/tests/colors.rs`
- `crates/splitter-protocol/src/colorsplit.rs`
- `crates/splitter-protocol/src/smooth_paint.rs`
- `crates/splitter-engine/I2B-IMPLEMENTATION-REPORT.md`

## Prüfungen

Abschließende Befehle, nacheinander und unverändert:

```sh
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/codex-b1-target cargo test -p splitter-engine -p splitter-protocol --release -j 2 --locked
cargo fmt -p splitter-engine -p splitter-protocol --check
cargo clippy -p splitter-engine -p splitter-protocol --all-targets -j 2 -- -D warnings
```

Belege: `/tmp/b1-proof-test.log`, `/tmp/b1-proof-fmt.log`,
`/tmp/b1-proof-clippy.log`, `/tmp/b1-proof-status.txt`.
Alle drei Exitcodes **0**, zusätzlich `git diff --check` ohne Befund.

```text
Finished `release` profile [optimized] target(s) in 1m 03s
splitter-engine library: 38 passed; 0 failed
splitter-engine binary: 0 passed; 0 failed
client integration: 10 passed; 0 failed
colors sidecar integration: 1 passed; 0 failed
splitter-protocol: 13 passed; 0 failed; 1 ignored
Doc-tests splitter_engine / splitter_protocol: jeweils 0 passed; 0 failed
fmt --check: keine Ausgabe
Finished `dev` profile [unoptimized + debuginfo] target(s) in 11.51s
```

Insgesamt **62 bestanden, 0 fehlgeschlagen, 1 ignoriert**. Der ignorierte Test
ist der vorhandene Generator `regenerate_message_key_list`. Der Manifold-Test
ist ohne Feature nicht kompiliert und nicht in dieser Zahl enthalten.
Zwischenläufe waren ebenfalls grün; der finale Lauf enthält alle oben genannten
Tests. Keine Feature-/VM-Abnahme aus diesen Ergebnissen ableiten.

Neue Prüfungen: Würfelhälften, Kugel mit Insel, zackige Testkit-Kugel;
Wasserdichtheit und Volumensumme; Farbe und Außenfläche; 3MF-Roundtrip und
Herkunft; unveränderte Eingabe; objektbezogene Einzel-/Listen-/Farbauswahl;
Bambu-Projekt mit Filament-Override, Platten, Spiegelung/Skalierung und
Projekteinstellungen; bereits getrennte einfarbige Objekte; offene Netze;
unerlaubte Methode, ungültige Parameter und unbekannte IDs; Abbruch vor
Berechnung sowie nach dem Schreiben; Schreibkonflikt ohne Fremddateiverlust;
Laplace und Taubin mit erhaltener Fläche/Volumen und kürzerem Rand;
Null-Stärke; Protokoll-Defaults/Aliase; alle drei Befehle über den echten Sidecar.

## Abweichungen und vorgeschlagene Fortsetzung

1. **Einfarbigkeit und Auswahl:** `merge_inverted=true` sowie die Auswahl einzelner
   Inseln können absichtlich mehrfarbige Restteile erzeugen. Forderung „jede Farbe
   genau einem einfarbigen Teil“ ist damit nicht allgemein erfüllbar. Umsetzung
   bewahrt Farbe, meldet `mixed`/`mixed_parts` und gibt keine Einfarb-Ersparnis für
   solche Partitionen vor (`savings: null`). Mehrere Objekte oder getrennte Körper
   können mehrere Teile derselben Farbe ergeben. Empfehlung: diesen Bibliotheks-
   vertrag im UI zeigen; eine dateiübergreifende Ein-Farbe-ein-Teil-Regel wäre eine
   gesonderte Gruppierungsentscheidung, keine stille Geometrieänderung.
2. **Bewegungsgrenze:** paintops begrenzt die Zwischenkurve vor dem Flächenausgleich.
   `max_move_mm` wird auf diese Bibliotheksoption abgebildet; eine harte Schranke
   für die endgültige Farbgrenze wird nicht behauptet. Empfehlung bei striktem
   Endabstandsvertrag: paintops um finale Abstandsmessung/Begrenzung erweitern.
3. **Farbflächen:** Keine automatische Krümel-Umfärbung; die Default-Heuristik
   `merge_crumbs` wurde bewusst deaktiviert, um die geforderte Farbflächenbilanz
   und stabile Analyse-/Auswahlkennungen zu erhalten. Neue Schnittflächen zählen
   nicht zur erhaltenen Außenfläche.
4. **Geometrische Garantie:** Topologische Geschlossenheit und exakte Bilanz
   beweisen keine Selbstschnitt-/Kollisionsfreiheit gekrümmter Deckel. Bibliotheks-
   warnungen bleiben sichtbar; offene Partitionen und Teile mit nichtpositivem
   Volumen werden abgewiesen. Sehr dünne positive Teile sind damit nicht automatisch
   als druckbar bestätigt. Keine erfundene Boolean-Fallback-Methode.
5. **I2a-Schreibvertrag:** `apply_split` erzeugt neue Objekt-Ids, Herkunft und
   entfernt veraltete Slice-/Thumbnail-Daten. Auch beim Glätten wird diese API
   verwendet. Quell-Ids im Ergebnis/Herkunft, Transformationen/Projekt-/Filament-
   daten bleiben gemäß I2a erhalten. Wiederholte Instanzen, Modifier und singuläre
   Transformationen bleiben sichtbare Ablehnungen. Andere Malattribute werden
   nicht übertragen. Vollständige Original-ID-/Thumbnail-/Attributerhaltung
   benötigt Erweiterungen der gemeinsamen Schreibpipeline.
6. **Keine Sitzung:** Wie I2a liefert der Auftrag Dateien und Paarungskennungen,
   keinen neuen dauerhaften Geometriespeicher. Bibliotheksaufrufe selbst sind
   synchron und nicht intern abbrechbar.

## Blockierte/unterlassene Aktionen und Risiken

- Keine Commits, Pushes, Veröffentlichungen, Tags oder externen Nachrichten.
- Keine Änderungen an Original-Checkouts, Vault, Tauri-Quellen, Frontend oder
  katalog-core. Plan-/Regeldateien außerhalb dieses Checkouts nur gelesen.
- Keine erhöhten Rechte beantragt, keine Werkzeugaktion verweigert.
- Manifold-C++-Bau/Feature-Test gemäß Preamble hier nicht ausgeführt. Ein
  `#[cfg(feature = "manifold")]`-Test prüft die Adapteranbindung mit echter Union;
  der Koordinator muss ihn auf ObiWan ausführen und Release-Features absichern.
- Keine realen Nutzerdateien, VM-/Slicer-Abnahme, Großmodelle/Peak-RAM oder
  Gesamt-Katalog-/Tauri-Build geprüft. Sehr kleine Glättungsbänder können hohe
  Speicherlast auslösen; die Dreieckgrenze wird nach dem synchronen Aufruf geprüft.
- Laut Preamble sind lokale Prüfergebnisse wegen bekannten Anakin-RAM-Problemen
  auf ObiWan unabhängig zu wiederholen.
- Clippy verwendet unverändert `.cargo/config.toml` (`src-tauri/target`) für
  ignorierte Build-Artefakte; keine Tauri-Quelldateien wurden geändert.
- Der eigene `/tmp/codex-b1-target` bleibt für die unabhängige Prüfung verfügbar;
  nach Integration entfernen. Kein Wissensgraph erzeugt: gezielte Quellensuche
  genügte gemäß graphify-Skill, im Checkout lag kein vorhandener Graph.
