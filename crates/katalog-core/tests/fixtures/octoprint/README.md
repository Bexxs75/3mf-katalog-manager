# OctoPrint-Fixtures (Prusa MK3S+, OctoPrint 2.0.2)

Echte Antworten aus einem anonymen Druckertest (Eingang 03.12.2026, Firmware 3.14.1), Dateinamen neu durchnummeriert, IP und Benutzer ersetzt.
`files_prusa_mk3s_plus.json` ist auf 5 Einträge gekürzt (Original 25): mit Fehlschlag (`prints.failure`), ohne `prints` (null) und normal.
Hinweise für den späteren Parser: `server` kann 1.x oder 2.x sein; `printer.temperature` enthält die Schlüssel `A` und `P`; der Filter für abgebrochene Drucke (`files_cancelled`) lieferte im Test die komplette Liste, nicht darauf verlassen; `job.filament.tool0.weight` ist null (Gewicht aus Länge berechnen).
Noch kein Parser und kein Test: OctoPrint-Anbindung ist geplant.
