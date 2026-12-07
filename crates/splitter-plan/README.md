# splitter-plan

Typisiertes KI-Plan-Schema des Splitters (Issue #55, Phase 0b). Eine KI darf nur einen `AiPlan`
einreichen; er wird mit `parse_plan` (strikt, `deny_unknown_fields`) gelesen, mit `validate` gegen
die dem Katalog bekannten Handles und Modellgrenzen geprüft und erst nach Freigabe durch den User
mit `map_plan` auf die Anfrage-Typen der Engine (`splitter-protocol`) abgebildet.

- `lib.rs`: DTO (Handles, `UntrustedText`, Schritte `cut`, `fit`, `connectors`, `repair`,
  `color_split`) und alle Grenzen in `limits`.
- `validate.rs`: semantische Prüfung (Wertebereiche, Schrittzahl, Ebenen müssen das Modell
  schneiden, nur erlaubte Handles). Ablehnen statt Klemmen; Meldungen enthalten keine Werte aus dem Plan.
- `map.rs`: Plan -> `EngineOp` (typisierte Engine-Argumente); Pfade, Druckerprofil und frühere Läufe
  löst ein `HandleResolver` des Katalogs auf.
- `schema.rs`: handgeschriebenes JSON-Schema aus denselben Grenzen; die Tests gleichen es mit den
  Typen ab (Felder, Enum-Werte, Grenzen).
