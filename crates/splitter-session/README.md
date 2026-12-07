# splitter-session

Lebenszyklus der Splitter-Ergebnisse (Issue #56, Phase 0c der KI-Schnittstelle). Ohne Tauri,
ohne Katalog, ohne Netz; der Katalog (`src-tauri/src/commands/splitter.rs`) bindet es an seine
Befehle, eine spätere MCP-Brücke nutzt dieselben Bausteine.

- `store.rs`: `SessionStore` – Sitzungen (Ausgabeordner eines Laufs) bleiben, solange eine
  Vorschau, ein Vorschlag, ein Auftrag oder ein Speichern sie angeheftet hat (`SessionPin`,
  RAII). Verdrängt wird nur Unangeheftetes (älteste zuerst; zwei unangeheftete bleiben wie
  bisher); `discard` einer angehefteten Sitzung wird nach dem letzten Leser ausgeführt. Sind alle
  Sitzungen angeheftet und das Limit erreicht, gibt `reserve` `AllPinned` zurück
  (Fehlercode `splitterSessionsPinned`), statt etwas zu löschen.
- `jobs.rs`: `JobRegistry` – jeder Auftrag hat ein eigenes Abbruch-Token. Das Zeilenprotokoll
  bricht per Anfrage-ID ab und jeder Auftrag startet einen eigenen Engine-Prozess, daher wirkt
  der Abbruch auch in der Engine nur auf diesen Auftrag.
- `handles.rs`: `HandleRegistry` – undurchsichtige Handles (128 Bit Zufall, 32 Hex-Zeichen) mit
  Ablauf (injizierte Uhr), widerrufbarem Geltungsbereich (Verbindung) und Bindung an die
  `CatalogGeneration`; Auflösung unterscheidet `Unknown`, `Expired`, `Stale` ohne Pfade/Werte.
- `approval.rs`: `ApprovalBinding` – Inhalts-Hash der Eingabe, aufgelöstes PrinterSpec, Objekte,
  Verbinder-Eingaben, normalisierte Parameter, Katalog-Generation; `verify_before_run` bzw.
  `verify_and_materialize` (prüft beim Kopieren, der Lauf liest die Kopie).
- `resolver.rs`: `ApprovedResolver`, der `HandleResolver` von `splitter-plan` auf einer Freigabe.

Sperren: jede Struktur hat genau einen Mutex; keiner wird gehalten, während ein anderer genommen
oder ein Rückruf (Ordner löschen) ausgeführt wird. Die Verschränkungstests
(`tests/interleaving.rs`) ordnen Threads über Kanäle und Barrieren, nie über Wartezeiten.
