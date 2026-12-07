# mf-splitter-mcp

MCP-Server (stdio) für den Modell-Splitter des 3MF Katalog Managers. Ein KI-Programm, das der
Benutzer selbst als MCP-Client einrichtet, startet ihn; er verbindet sich über einen lokalen,
authentifizierten Kanal (`crates/splitter-bridge`) mit der laufenden App. Er ist eine dünne
Brücke: Modelle, Prüfungen, Freigaben und Läufe gehören der App.

Die KI kann nur **lesen und vorschlagen**. Freigeben, Ausführen, Speichern und Verwerfen gibt es
nur in der App-Oberfläche; der Kanal hat dafür keine Anfrage.

## Einrichten

1. In der App **Einstellungen → KI-Zugang (MCP)** einschalten (ab Werk aus). Die Einstellungen
   zeigen den Ordner der Verbindung und eine fertige Konfigurationszeile. Das Programm liefert die
   App selbst mit: Beim Einschalten kopiert sie es an einen festen Ort in ihren Datenordner
   (`<App-Datenordner>/mcp/mf-splitter-mcp`, nur für den Benutzer, nur wenn der Inhalt abweicht,
   mit atomarem Ersetzen, ohne einem Symlink zu folgen) und die Zeile nennt diesen Pfad. Ein
   Eintrag im PATH ist nicht nötig; der Einhängepfad eines AppImage wäre dafür unbrauchbar, weil er
   bei jedem Start wechselt. Der Pfad erscheint nur in der Oberfläche, nie in Antworten an die KI.
   Klappt das Kopieren nicht, steht in der Zeile nur `mf-splitter-mcp`, und du legst das Programm
   selbst in den PATH (das geht auch sonst als Alternative, etwa mit der Datei aus dem Bundle).
2. Im Splitter ein Modell öffnen: nur dieses Modell ist für die KI sichtbar.
3. Den Client einrichten (am einfachsten die Zeile aus den Einstellungen kopieren; unten steht sie
   mit dem Programmnamen, `<ordner>` ist der Ordner aus den Einstellungen; ohne `--bridge-dir`
   nimmt das Programm den Ordner der veröffentlichten App):

**Claude Desktop** (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "mf-katalog-splitter": {
      "command": "mf-splitter-mcp",
      "args": ["--bridge-dir", "<ordner>"]
    }
  }
}
```

**Claude Code:**

```sh
claude mcp add mf-katalog-splitter -- mf-splitter-mcp --bridge-dir <ordner>
```

**Andere Clients:** Programm `mf-splitter-mcp` mit Transport stdio starten, Argumente wie oben.
Statt `--bridge-dir` geht auch die Umgebungsvariable `MFK_SPLITTER_BRIDGE_DIR`.
Protokollversionen: 2025-06-18, 2025-03-26, 2024-11-05.

Läuft die App nicht oder ist der Zugang aus, liefert der Server trotzdem die Werkzeugliste;
jeder Aufruf antwortet dann mit `not_running`. Nach einem Neustart der App oder Aus/Ein verbindet
er sich beim nächsten Aufruf neu; Vorschläge der alten Verbindung sind dann verworfen.

## Werkzeuge

| Werkzeug | Wirkung |
|---|---|
| `describe_model` | Maße (Weltkoordinaten, mm, Z oben), Figuren, Filamente, Netzzustand; mit Drucker-Handle Passt-/Schnittvorschlag. Liefert Handles für Modell und Drucker (nur Bettform und Höhe). |
| `check_mesh` | Netzprüfung des angebotenen Modells. |
| `propose_cut`, `propose_fit`, `propose_connectors`, `propose_repair`, `propose_color_split` | Plan mit genau einem Schritt dieser Art. Streng geprüft (`splitter-plan`), nie zurechtgerückt; danach wartet er in der App auf Freigabe. Liefert ein Vorschlags-Handle. |
| `get_proposal_status` | Zustand des eigenen Vorschlags, nach dem Lauf Kennzahlen der Teile und bei einem Schnitt ein Lauf-Handle für `propose_connectors`. |
| `cancel_proposal` | Eigenen Vorschlag zurückziehen oder seinen Lauf abbrechen. |

Namen, Beschreibungen und Schemata sind feste Texte des Programms; nichts davon wird aus
Modelldaten gebaut. Objekt- und Filamentnamen in Antworten stammen aus der Modelldatei und sind
als nicht vertrauenswürdige Daten gekennzeichnet. Fehler nennen Code, Feld und Grund, nie einen
eingegebenen Wert.

## Sicherheitsmodell

- **Nur lokal, kein TCP.** Linux/macOS: Unix-Socket in einem privaten Ordner (0700), Socket 0600.
  Windows: benannte Pipe mit zufälligem Namen, DACL nur für die SID des Benutzers, entfernte
  Clients abgewiesen (`PIPE_REJECT_REMOTE_CLIENTS`).
- **Sitzungsschlüssel:** 256 Bit, bei jedem Einschalten neu, in einer Tokendatei (0600, nur
  Besitzer, kein Symlink); Vergleich in konstanter Zeit. Beide Seiten prüfen, dass die Gegenseite
  derselbe Benutzer ist.
- **Keine Pfade:** Modelle, Drucker, Läufe und Vorschläge sind zufällige Handles, gebunden an
  die Verbindung, die sie bekam.
- **Widerruf:** Ausschalten, App-Ende, Trennen oder Leerlauf sperren zuerst den Zugang, verwerfen
  dann offene Vorschläge und Freigaben, widerrufen Handles, schließen Verbindungen, brechen Läufe
  ab und entfernen Socket und Tokendatei. Vor dem Start eines freigegebenen Laufs und vor dem
  Veröffentlichen eines Ergebnisses wird der Zugang erneut geprüft; die Freigabe bindet Modell
  (Hash direkt vor dem Lauf), Drucker, Schritt und Ausgabeziel.
- **Freigabe nur auf das Gezeigte:** Die App zeigt vor der Freigabe, getrennt vom Text der KI,
  was sie selbst ermittelt hat (Modellname, aufgelöster Drucker mit Bett, Höhe, Rand und
  Sperrzonen, alle Schritte, Zielobjekte). Die Freigabe trägt den Fingerabdruck dieser Anzeige;
  weicht der Stand beim Klick ab (z. B. Drucker geändert), wird sie mit
  `splitterAiReviewChanged` abgewiesen und der Vorschlag erneut gezeigt. Ausgeführt wird mit
  genau der gezeigten Druckerangabe.
- **Private Arbeitsordner:** Der Arbeitsordner des Splitters im Cache der App und alle Auftrags-
  und Ergebnisordner sind 0700, Modellkopien 0600 (unabhängig von der umask); ein Link oder ein
  fremder, offener Ordner wird abgewiesen. Unter Windows gelten die Rechte des Benutzerprofils
  (`%LOCALAPPDATA%`). Auftragsordner, die ein Absturz zurückließ, werden beim ersten Splitter-Aufruf
  der App und beim Einschalten entfernt; laufende Aufträge (gesperrte Besitzerdatei) bleiben.
- **Begrenzte Kopien:** Der Auftrag wird vor dem Kopieren angemeldet; Kopieren und Hashen enden an
  der Eingabegrenze der Engine (gezählt werden gelesene Bytes), nach 10 min oder beim Abbruch bzw.
  Ausschalten; Teilkopien werden entfernt.
- **Schreibfrist:** Eine Antwort muss in 30 s abgeholt sein, sonst wird die Verbindung getrennt
  und wie jede andere aufgeräumt (Linux/macOS zusätzlich `SO_SNDTIMEO`).
- **Grenze:** Das schützt **nicht** vor schädlichen Programmen, die unter demselben Benutzerkonto
  laufen: Sie können die Tokendatei lesen, wie sie auch den Katalog selbst lesen können.
- Was die KI liest, geht an den Anbieter des KI-Programms.

## Grenzen

| Grenze | Wert |
|---|---|
| Verbindungen gleichzeitig | 2 |
| Anfrage (Kanal) | 256 KiB |
| Antwort (Kanal) | 8 MiB |
| Nachricht auf stdin | 1 MiB |
| Hello nach Verbindungsaufbau | 5 s |
| Leerlauf bis zur Trennung | 30 min (pausiert während eines Laufs) |
| Antwort abholen | 30 s |
| Modellkopie | Eingabegrenze der Engine (4 GiB), 10 min |
| Anfragen | 30 auf einmal, dann 1 pro Sekunde |
| offene Vorschläge | 8 je Verbindung, 32 insgesamt |
| Schritte je Vorschlag | 1 |

## Tests

```sh
cargo test -p mf-splitter-mcp -p splitter-bridge
# Ende-zu-Ende mit echter Engine:
MFK_SPLITTER_ENGINE=<mf-splitter-engine> MCP_E2E_MODEL=<modell.3mf> \
  MCP_E2E_TRANSCRIPT=<datei> cargo test -p mf-splitter-mcp --test e2e
```
