# splitter-adapters

Manifold-Adapter für `splitter_connectors::BooleanOps` und
`splitter_repair::UnionKernel`. Keine Änderung an den drei bestehenden Crates.
`manifold` ist standardmäßig **aus**; dann liefern alle Aufrufe
`AdapterError::Unavailable` (beim String-basierten Reparatur-Trait als Text).

## API

```toml
splitter-adapters = { path = "../splitter-adapters", features = ["manifold"] }
```

- `ManifoldAdapter`: zustandslos, `Default`, implementiert beide Traits.
- `BooleanOps::union(&adapter, &a, &b)` / `difference`: `Result<Mesh, AdapterError>`.
- `adapter.try_union_all(&parts)`: typisierte Variante von `UnionKernel::union_all`.
  Zerlegt jedes Teil in kantenverbundene Komponenten und vereinigt diese in stabiler
  Eingabe-/Dreiecksreihenfolge. Leere Liste ergibt ein leeres Netz.
- `apply_connectors(&ManifoldAdapter, …)` verwendet den Adapter direkt.
- `repair_with(&mesh, &RepairOptions { self_intersections: Intersections::Union,
  ..Default::default() }, Some(&ManifoldAdapter))` integriert ihn in die Reparatur.
  Das Reparatur-Crate meldet Kernel-Fehler in seinen Notizen; der Aufrufer muss den
  Reparaturbericht prüfen (es liefert selbst kein `Result`).

Eingaben bleiben unverändert. Indizes, Attributlängen und endliche Koordinaten werden
vor der Konvertierung geprüft. Der Mesh-Validator prüft Eingaben und Ergebnisse auf
Kanten-/Vertex-Mannigfaltigkeit, Orientierung, offene Ränder, degenerierte und doppelte
Dreiecke; fehlerhafte Netze liefern `InvalidMesh`, Kernel-Fehler `Kernel`.
Leere Boolean-Ergebnisse sind gültig. Fehlende Attribute bedeuten Farbe 0; sind beide
Eingaben unbemalt, bleibt auch die Ausgabe ohne Attributarray.

Die Operation verwendet ausschließlich `ManifoldKernel::boolean`. Private `FaceTag`s
pro Quelldreieck trennen dessen Manifold-Herkunftsgruppe auch bei gleicher Farbe von
Nachbardreiecken. Dadurch werden Farbgrenzen und möglichst auch entfernte Originaldreiecke
erhalten. Die Tags werden nicht als Schnittflächen-Metadaten veröffentlicht. Unbekannte
Herkunft in der Kernel-Ausgabe wird als Fehler behandelt.

## Grenzen

- Geschlossene, indizierte, konsistent orientierte Volumenkörper sind Voraussetzung.
  Der Adapter verschweißt oder repariert defekte Eingaben nicht stillschweigend.
- Reparaturziel sind Überschneidungen **zwischen** gültigen geschlossenen Körpern.
  Beliebige Selbstdurchdringungen innerhalb einer einzelnen Schale werden durch den
  vorhandenen Kernel nicht repariert. Der Mesh-Validator ist eine topologische Prüfung,
  kein vollständiger geometrischer Selbstdurchdringungsnachweis. Für solche Eingaben
  muss der Koordinator einen gesonderten Reparaturauftrag vorsehen.
- Negative innere Schalen (Hohlräume) sind keine separat zu vereinigenden positiven
  Körper; `union_all` ist entsprechend dem Trait für außen-orientierte Teile gedacht.
- Keine Garantie gleicher Vertex-/Dreiecksindizes. Manifold darf am Kontakt neu
  triangulieren; die Forderung „möglichst unverändert“ wird durch Herkunftsgruppen
  unterstützt und für entfernte Dreiecke in den Tests geprüft.
- Die Toleranzen und das Entfernen flacher Schalen stammen aus splitter-kernel.
  Der zusätzliche Validator lehnt Dreiecke mit Fläche <= 1e-12 mm² ab.
- Ein Manifold-Run pro Quelldreieck kostet Speicher und Zeit. Millionendreieck-Modelle
  und plattformübergreifende Deterministik sind hier nicht vermessen.

## Tests und lokale Belege (27.11.2026)

`tests/adapters.rs` enthält:

- ohne Feature: `Unavailable` für beide Traits und die typisierte Sammelvereinigung;
- mit Feature: `apply_connectors` auf Testkit-Gitterquader und Zylinder, alle drei Formen
  und beide Zapfenarten, Dichtheit, Volumen inkl. loser Dübel, Attribut-Flächenbilanz,
  entfernte Originaldreiecke und identisches Ergebnis bei Wiederholung;
- analytische Flächenprüfung für jede einzeln gefärbte Dreieckshälfte beim Quaderschnitt;
- Reparatur zweier um (5,4,3) mm versetzter 10-mm-Würfel: Vereinigungsschritt,
  Volumen 1790 mm³, verbleibende Fläche pro Farbe 493 mm², Dichtheit, Determinismus;
- leere/unbemalte Eingaben und Ergebnisse sowie abgelehnte ungültige Eingaben.

Für alle Cargo-Läufe gelten:

```sh
export CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR=/tmp/codex-adapters-target
export CMAKE_BUILD_PARALLEL_LEVEL=2
cargo test -p splitter-adapters --features manifold --release -j 2 --locked
cargo fmt -p splitter-adapters --check
cargo clippy -p splitter-adapters --all-targets --features manifold -j 2 -- -D warnings
```

**Lokaler Status:** Feature-Test und Feature-Clippy blockiert, nicht bestanden:
`Could not resolve host: static.crates.io`. Beim Test fehlte `cc/1.11.3`,
bei Clippy `manifold-csg/0.4.2`; der C++-Build wurde nicht erreicht.
Die Manifold-Implementierung und ihre vier Tests sind daher lokal noch nicht
kompiliert/ausgeführt. Keine Ersatzbibliothek, kein Downgrade, kein Remote-Lauf.
Der Koordinator muss die obigen Befehle auf ObiWan nachholen.

Ohne Feature: `cargo test -p splitter-adapters --no-default-features --release -j 2
--locked` → **1 passed; 0 failed**. Formatprüfung erfolgreich.
Zusätzliches Clippy ohne Feature scheitert an einem bestehenden
`clippy::needless_range_loop` in `splitter-connectors/src/boolean.rs:403`.
Diese Datei liegt außerhalb des Änderungsumfangs und wurde nicht geändert.
`cargo clippy -p splitter-adapters --all-targets --no-default-features --no-deps
-j 2 --locked -- -D warnings` besteht (nur das neue Crate, kein Manifold-Beleg).

Die Workspace-Mitgliedschaft wird bereits durch `members = ["crates/*"]` abgedeckt.
Cargo aktualisierte außerdem den zuvor fehlenden Lockfile-Eintrag für das bereits
vorhandene `splitter-assemble` und sortierte bestehende Workspace-Einträge; keine
Version externer Abhängigkeiten wurde geändert.

## Abhängigkeiten und Lizenzen

Direkt: splitter-mesh, splitter-connectors, splitter-repair, optional splitter-kernel;
Tests: splitter-testkit. Alle Workspace-Crates: MIT. Keine neue externe Abhängigkeit.
Manifold wird nur über das Feature der Engine aktiviert. Deren transitive Lizenzen:
`manifold-csg`/`manifold-csg-sys` MIT OR Apache-2.0, Manifold Apache-2.0,
Clipper2 BSL-1.0; weitere Abhängigkeiten siehe Engine-/Repair-README und
`THIRD-PARTY-LICENSES.md` im Workspace. MIT-kompatibel; dieses Crate verbietet `unsafe`.
