# 3MF Katalog Manager

🇬🇧 **English:** [README in English](README.md)

[![Neueste Version](https://img.shields.io/github/v/release/Bexxs75/3mf-katalog-manager?label=Version&color=ff7a5c)](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest) [![CI](https://img.shields.io/github/actions/workflow/status/Bexxs75/3mf-katalog-manager/ci-checks.yml?branch=master&label=CI)](https://github.com/Bexxs75/3mf-katalog-manager/actions/workflows/ci-checks.yml) [![Downloads](https://img.shields.io/github/downloads/Bexxs75/3mf-katalog-manager/total?color=4cc38a)](https://github.com/Bexxs75/3mf-katalog-manager/releases) [![Plattformen](https://img.shields.io/badge/Plattformen-Windows%20%7C%20macOS%20%7C%20Linux-555)](#download) [![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Discord](https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/abfVNfFqu3)

**Deine 3MF-, STL- und STEP-Sammlung wächst? Der 3MF Katalog Manager katalogisiert deine vorhandenen Ordner, findet jedes Modell in Sekunden, zeigt es in 3D und verbindet deine Dateien mit Filament, Druckwarteschlange und Druckprotokoll. Alles bleibt auf deinem Rechner: kein Konto, keine Cloud.**

![Demo: Katalog durchsuchen, Modell mit Slicer-Daten öffnen, Material Manager mit AMS-Fächern, Printer Manager, Abgleich mit der Festplatte](docs/assets/demo.gif)

- **100 % lokal** — keine Anmeldung, keine Cloud, kein Tracking. Deine Dateien bleiben, wo sie sind.
- **Deine vorhandenen Ordner, durchsuchbar** — Ordner importieren, automatische Tags, echte 3D-Vorschau und Slicer-Daten (Gewicht, Filament je Platte).
- **Mehr als ein Dateibrowser** — Filament- und Resin-Lager mit AMS-Fächern, Druckwarteschlange, Druckprotokoll und optionale Anbindung von Klipper-Druckern.

Kostenlos und Open Source (MIT) · Windows, macOS, Linux · Deutsch, Englisch, Spanisch, Französisch · [Webseite](https://3mfkatalog.de) · [Benutzerhandbuch](docs/benutzerhandbuch/BENUTZERHANDBUCH.md)

## Download

[![Download für Windows](https://img.shields.io/badge/Download-Windows-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/#download) [![Download für macOS](https://img.shields.io/badge/Download-macOS-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/#download) [![Download für Linux](https://img.shields.io/badge/Download-Linux%20AppImage-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/#download)

Die Knöpfe öffnen den Download-Bereich der Webseite, dort gibt es immer die neueste Version. Alle Dateien und Prüfsummen: [neueste Version](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest).

Ab v0.16.0 gibt es einen Download pro System: Windows `.msi`, macOS `.dmg` (Intel und Apple Silicon), Linux `.AppImage`. Die STEP-Vorschau ist immer enthalten; der Download ist dadurch größer als das bisherige Standardpaket. Dateinamen haben keinen `-STEP`-Zusatz.

## Screenshots

| | |
|---|---|
| **Katalog mit der immer sichtbaren Auswahlleiste** | **Modell-Detailseite mit echten Dateifarben** |
| ![Katalog in der Kachelansicht](docs/assets/readme/de/catalog.webp) | ![Modell-Detailseite mit Dateifarben und Plattenleiste](docs/assets/readme/de/model-detail.webp) |
| **Material Manager mit gruppierten Spulen** | **Drucker und AMS-Fächer** |
| ![Material Manager mit gruppierten Spulen](docs/assets/readme/de/material-manager.webp) | ![Drucker mit AMS-Fächern](docs/assets/readme/de/printers-ams.webp) |
| **Quellordner: Downloads auf neue Modelle prüfen** | **Abgleich mit der Festplatte: umbenannte und verschobene Dateien** |
| ![Dialog „Quellordner“](docs/assets/readme/de/source-folders.webp) | ![Dialog „Abgleich mit der Festplatte“](docs/assets/readme/de/disk-sync.webp) |
| **Bündel** | **Druckdaten aus dem Slicer** |
| ![Bündel-Kacheln mit Varianten und Teilen als eine Kachel](docs/assets/readme/de/bundles.webp) | ![Karte „Druckdaten“ mit Zeit, Gewicht und Material je Platte](docs/assets/readme/de/print-data.webp) |
| **Filter nach Druckdaten** | **Druckstatistik** |
| ![Filterleiste mit Zieldrucker, Düse, Schichthöhe, Druckzeit und Farbe](docs/assets/readme/de/print-data-filters.webp) | ![Druckstatistik mit Drucken pro Monat, Fehlerursachen und Material](docs/assets/readme/de/print-statistics.webp) |

## Was die App kann

- **Modelle finden und ordnen** — Dateien oder ganze Ordner importieren, automatische Tags, Suche, Ordner, Sammlungen, Favoriten, Duplikaterkennung, Papierkorb.
- **Aus dem Katalog entfernen / Katalog zurücksetzen** — Modelle oder Ordner entfernen oder den Katalog leeren, ohne Dateien auf der Festplatte zu ändern.
- **Dateien und Metadaten verstehen** — 3D-Vorschau für 3MF, STL, OBJ (und STEP) mit den echten Dateifarben aus Projekten von Bambu Studio, OrcaSlicer und MakerWorld, Maße, Volumen, Druckplatten, Filamentverbrauch und Gewicht aus OrcaSlicer/Bambu Studio; auch G-Code-Dateien werden auf ihre Druckdaten gelesen.
- **Bündel** — Varianten oder Teile eines Modells als eine Karte im Katalog mit eigenem Bereich; Bündel-Vorschläge werden nur angeboten, nie von selbst angewendet.
- **Druckdaten und Filter** — Druckzeit, Filament und Gewicht je Platte, Zieldrucker, Schichthöhe, Düse und (wo die Datei sie nennt) Temperaturen aus 3MF- und G-Code-Dateien; den Katalog danach filtern und Platten in einer Plattenübersicht vergleichen. Was eine Datei nicht nennt, wird als fehlend angezeigt, nie geschätzt.
- **G-Code- und Resin-Dateien** — `.gcode`/`.bgcode` und Resin-Slicer-Dateien lassen sich als eigene Einträge in den Katalog aufnehmen; Resin-Dateien werden nur katalogisiert (keine Vorschau).
- **Öffnen mit** — eine Modelldatei in der App ansehen, ohne sie zu importieren, und auf Wunsch in den Katalog aufnehmen.
- **Filament und Resin verwalten** — Spulen und Resin-Flaschen mit Bestand, Lagerort und Preis (gleiche Spulen gruppiert, bis zu vier Farben pro Spule), Drucker mit AMS-/MMU-Fächern, „Reicht das Filament?“ je Modell.
- **Drucke planen und dokumentieren** — Warteschlange, Druckstatus, Druckprotokoll mit Fotos, geschätzte Materialkosten, mit einem Klick im Slicer öffnen.
- **Drucker anbinden** — optional und nur lesend: Klipper/Moonraker-Drucker melden den Filamentverbrauch, du bestätigst, dann wird abgebucht. Drucker mit Anmeldung funktionieren mit einem API-Schlüssel. Der Druckverlauf zeigt je Druck das Ergebnis und einen optionalen Fehlergrund, eine Statistik-Karte fasst Drucke, Erfolgsquote, Filament und Fehlerursachen zusammen. OctoPrint und Bambu Lab sind geplant.
- **Den Katalog im Gleichschritt mit deinen Dateien halten** — der Abgleich mit der Festplatte erkennt umbenannte und verschobene Dateien und Ordner; Ordner in der App umbenennen und löschen, mehrere Modelle auf einmal verschieben und mit Strg/Cmd+Z zurücknehmen.
- **Neue Downloads einsammeln** — Quellordner wie Downloads einrichten, auf neue Modelle prüfen und die gewählten Dateien in den Katalog verschieben.
- **Begleitdateien und Druckbett-Prüfung** — Bilder, PDFs, Text- und CAD-Dateien an ein Modell hängen. Bei FreeCAD (`.fcstd`) und SolidCraft (`.sc`) erscheint das eingebettete Vorschaubild, sofern vorhanden. Die Detailansicht zeigt, ob ein Modell auf jeden deiner Drucker passt, und der Filter „Passt auf“ grenzt den Katalog ein.
- **Sicher und lokal** — Katalog-Sicherung als ZIP, Archive werden sicher entpackt, Content Security Policy, keine Cloud.
- **Docker (experimentell)** — auch als Container mit Browser-Desktop erhältlich, im Wartungsmodus (nur Fehler- und Sicherheitskorrekturen): siehe [Docker im Wiki](https://wiki.3mfkatalog.de/docker/overview/).

<details>
<summary><b>Alle Funktionen im Detail</b></summary>

- **3MF-, STL-, OBJ- und STEP-Parsing** — 3MF (OPC-Container-Entpackung inkl. eingebettetem Thumbnail), ASCII-/Binär-STL und OBJ jeweils mit 3D-Vorschau; STEP-Dateien (`.stp`/`.step`) werden über Open CASCADE gelesen und liefern 3D-Vorschau, Abmessungen, Volumen und Körperzahl. Ab v0.16.0 gibt es für jede Plattform (Linux/Windows/macOS) einen Download mit enthaltener STEP-Vorschau — siehe [Downloads](#downloads-1).
- **Automatische Metadaten-Extraktion** — Abmessungen, Volumen, Objektanzahl, Material (sofern in der 3MF vorhanden)
- **Automatische Hashtag-Generierung** — Vorschläge aus Dateiname, Geometrie-Merkmalen und Slicer-Profildaten, vom Nutzer editierbar
- **3D-Live-Vorschau** — three.js-Rendering direkt aus der Mesh-Geometrie, wenn kein eingebettetes Thumbnail vorhanden ist
- **Tag- und Ordnerverwaltung**, Suche und Filterung
- **Import** einzelner Dateien oder ganzer Ordner (inkl. Unterordner) per Dialog oder Drag & Drop, über ein gemeinsames Dropdown-Menü in der Kopfzeile
- **Komfort-Ansicht** — alternative, deutlich lesbarere Oberfläche (größere Schrift, Grafiken und Bedienelemente) neben der bestehenden kompakten Ansicht, umschaltbar im Einstellungen-Panel; Favorit-Kennzeichnung je Modell in beiden Ansichten
- **In Slicer öffnen** — beliebig viele selbst hinterlegte Slicer-Programme (herstellerunabhängig) direkt aus dem Katalog heraus starten
- **Mehrsprachige Oberfläche** — Deutsch, Englisch, Spanisch, Französisch, umschaltbar zur Laufzeit
- **Hell-/Dunkel-Theme** mit System-Erkennung und manueller Auswahl, persistiert lokal
- **Material Manager** — eigenständige Verwaltung deiner Filamentspulen (Material, Hersteller, Farbe, Lagerort, Durchmesser, Ursprungs-/Restgewicht, Preis) mit Autocomplete für Material/Hersteller/Lagerort, unabhängig vom Modell-Katalog; umschaltbar zwischen Karten-Dashboard (Bestandsbalken, Statusfarbe) und sortierbarer Inventarliste, inkl. Statistik-Leiste und Status-Filter; beim Neuanlegen lassen sich mehrere identische Spulen auf einmal erfassen (jede mit eigenem, unabhängig verfolgtem Restbestand); „＋ Nachkaufen“ auf der Karte bzw. „＋“ in der Listenzeile legt 1 bis 20 neue, volle Spulen mit denselben Daten an; ein Doppelklick auf Karte oder Zeile öffnet das Bearbeiten-Formular; Restgewichte auf 0,1 g genau; Spulenbild per Klick oder Drag & Drop (PNG, JPG oder WebP bis 5 MB); Spulen ohne Bild zeigen in der Liste ein Spulen-Symbol in ihrer Farbe
- **Resin im Lager** — der Umschalter „Filament | Resin“ oben im Material Manager wechselt zu deinen Resin-Flaschen: Mengen in ml, eigene Kennzahlen („Flaschen gesamt“), Vorschläge für Resin-Material und -Hersteller, „− Verbrauch“ zum Abbuchen verbrauchter Milliliter und Nachkaufen wie bei Spulen; neue Einträge bekommen die Art des gewählten Bereichs. Resin kommt nie in ein Filament-Fach, sondern nur in die Harzwanne eines Resin-Druckers, und zählt nicht bei „Reicht das Filament?“ und der Materialkosten-Schätzung.
- **Drucker & AMS-Fächer** — im Printer Manager Drucker und ihre Mehrfarbeinheiten (Bambu AMS, AMS lite, AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro, Spulenhalter oder eigene mit frei wählbarer Fachanzahl) anlegen und Spulen per Drag & Drop oder Klick in die Fächer legen. Jeder neue Drucker bekommt automatisch einen Spulenhalter, sodass auch Drucker ohne AMS sofort eine Spule aufnehmen. Spulen im Drucker erscheinen getrennt vom Lager in einer eigenen Spalte; beim Herausnehmen kehren sie automatisch an ihren Stammplatz zurück. Spulen haben einen echten Farbwert (Palette oder Hex) zusätzlich zum Farbnamen.
- **Resin-Drucker** — beim Anlegen eines Druckers wählst du „Filament“ oder „Resin“. Ein Resin-Drucker bekommt statt des Spulenhalters eine feste Harzwanne für eine Flasche; du setzt sie per Ziehen oder über das Menü der Wanne ein, siehst Farbe und Rest in ml und buchst mit „− Verbrauch“ ab.
- **Reicht das Filament?** — für geslicete 3MF-Dateien vergleicht die Detailseite den Filamentbedarf mit deinen Spulen (Material und ähnliche Farbe) und zeigt, ob er reicht, nur mit Spulenwechsel reicht oder wie viel fehlt – samt passender Spule und ob sie im Drucker steckt. Die Druck-Warteschlange zeigt den Status je Eintrag und berücksichtigt den Gesamtbedarf.
- **Werkzeuge** — Abschnitt in der Seitenleiste mit Warteschlange, „Zuletzt angesehen“, „Neu hinzugefügt“, „Favoriten“ (alle mit Herz markierten Modelle), „Duplikate“ und Aufräum-Vorschlägen, jeweils mit Anzahl; die Ansichten filtern den Katalog und lassen sich mit Ordnern, Tags und Suche kombinieren.
- **Druckeranbindung** — optional (standardmäßig aus): Klipper/Moonraker-Drucker im Heimnetz melden den Filamentverbrauch fertiger und abgebrochener Drucke; nach deiner Bestätigung wird er von der Spule abgebucht, auf Wunsch mit Druckprotokoll-Eintrag. Nur lesend, nur selbst eingetragene Adressen im Heimnetz. Siehe [Getestete Drucker](#getestete-drucker); Ergebnisse für weitere Drucker sammelt die [Testseite](https://3mfkatalog.de/druckertest.html).
- **Katalog-Erweiterungen** — Druckstatus-Toggle + Gewicht pro Modell (echter Wert aus dem Slicer, falls die 3mf bereits gesliced wurde, sonst grobe Schätzung aus Volumen × Materialdichte), Sortierung nach "Zuletzt angesehen", NEU-Badge für kürzlich importierte Modelle, automatische Erkennung exakter Datei-Duplikate beim Import per Inhalts-Hash
- **Filamentverbrauch aus dem Slicer** — liest den in OrcaSlicer/Bambu Studio gesliceten Filamentverbrauch (`Metadata/slice_info.config`) mit aus: reales Gewicht statt Schätzung, Aufschlüsselung pro Druckplatte und Filament (Typ, Farbe, Gramm, Meter) auf der Modell-Detailseite; Button "Metadaten neu einlesen" holt die Werte nachträglich, wenn eine bereits katalogisierte Datei in OrcaSlicer/Bambu Studio nachgesliced wurde
- **Materialkosten-Schätzung** — bei Modellen mit echtem Slicer-Filamentverbrauch zusätzlich eine geschätzte Materialkosten-Summe auf der Detailseite, berechnet aus Verbrauch und den Preisen passender Spulen im Material Manager
- **Druckprotokoll** — zusätzlich zum Druckstatus-Toggle ein Protokoll mehrerer Druckversuche pro Modell (Datum, Notiz, Foto), unabhängig vom Druckstatus
- **Katalog-Backup** — kompletter Katalog (Datenbank + Einstellungen) als ZIP exportierbar und wieder importierbar, mit automatischer Sicherung der bestehenden Datenbank vor jedem Import
- **Archive direkt entpacken** — einzeln importierte oder hineingezogene Archive (`.zip`, `.7z`, `.rar`, `.tar`, `.tar.gz`/`.tgz`, `.tar.bz2`, `.tar.xz`, `.tar.zst`) werden nach Rückfrage in einen Unterordner entpackt und die enthaltenen Modelle katalogisiert. Zielordner, Umgang mit bereits vorhandenen Ordnern und das Löschen des Original-Archivs entscheidest du im Dialog; nichts wird überschrieben. Aus Sicherheitsgründen werden Programme, Skripte und Verknüpfungen aus Archiven nie entpackt. Passwortgeschützte und mehrteilige Archive werden erkannt, aber nicht entpackt.
- **Modell-Thumbnails** — Raster-Ansicht zeigt ein echtes Bild pro Modell (eigenes Upload, eingebettetes 3MF-Thumbnail oder automatisch aus der 3D-Live-Vorschau erzeugter Snapshot), zusätzlich pro Modell eine Quelle als Link hinterlegbar
- **Warteschlange** — geordnete, per Drag & Drop sortierbare Liste ("als Nächstes drucken") in eigener Sidebar-Sektion, automatisches Entfernen beim Markieren als gedruckt
- **Aufräum-Vorschläge** — manuell auslösbarer Katalog-Scan findet verwaiste Dateipfade und Bestands-Duplikate, Bereinigung per Auswahl-Dialog
- **Modell-Detailseite** — vollflächige Ansicht (Doppelklick auf ein Modell) mit großer 3D-Vorschau, allen Metadaten und Druckplatten-Anzahl bei Bambu-Studio-/OrcaSlicer-Dateien; eigene Dreh-Steuerelemente (Auto-Rotation + 15°-Schritt-Buttons) zusätzlich zum freien Maus-Ziehen
- **Papierkorb** — gelöschte Modelle bleiben 7 Tage wiederherstellbar statt sofort entfernt zu werden, eigene Ansicht mit Mengen-Badge
- **Mehrfachauswahl** — Checkboxen in der Katalogübersicht, "Alle auswählen", Aktionsleiste für Warteschlange/Sammlung/Druckstatus/Tags/Löschen über mehrere Modelle gleichzeitig
- **Tastaturkürzel** — `/` fokussiert die Suche, Pfeiltasten navigieren räumlich im Raster (Hoch/Runter springt zur nächsten Zeile), Leertaste schaltet die Mehrfachauswahl-Checkbox um, Entf/Rücktaste öffnet bei aktiver Mehrfachauswahl die Löschen-Bestätigung
- **Umbenennen** — Modelle direkt per Kontextmenü umbenennen; die Dateiendung bleibt dabei fest
- **Automatische Slicer-Erkennung** — durchsucht beim Start bekannte Installationsorte (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura auf Linux/Windows) und ergänzt Treffer automatisch; manuelles Hinzufügen für Custom-Forks bleibt möglich
- **Bevorzugte Ansicht** — Einstellung, ob Katalog und Detailseite standardmäßig das eingebettete Datei-Bild oder eine gerenderte 3D-Ansicht zeigen; fehlende Schnappschüsse werden bei Bedarf automatisch im Hintergrund nachgerendert
- **Sammlungen** — dritter Organisationsmechanismus neben Ordnern und Tags: mehrere Modelle explizit zu einem Projekt zusammenfassen, mit manuell festlegbarer Reihenfolge (Drag & Drop); Erstellung über Mehrfachauswahl
- **Eigenes App-Icon** — isometrischer 3D-Druck-Layer-Würfel in den echten App-Akzentfarben
- **Content-Security-Policy** aktiv (kein `csp: null`), Quell-URL-Felder und "In Slicer öffnen" serverseitig validiert

</details>

## Kompatibilität

| Bereich | Stand |
|---|---|
| Windows (`.msi`) | verfügbar, unsigniert |
| macOS, Intel und Apple Silicon (`.dmg`) | verfügbar, unsigniert |
| Linux (`.AppImage`) | verfügbar |
| 3MF, STL, OBJ | Katalog und 3D-Vorschau |
| STEP (`.stp`/`.step`) | Katalog und 3D-Vorschau (ab v0.16.0 enthalten) |
| G-Code (`.gcode`/`.bgcode`) | Katalog und Druckdaten; eingebettetes Vorschaubild, wenn die Datei eins hat |
| Resin-Dateien (`.ctb`, `.goo`, `.sl1` u. a.) | nur Katalog, keine Vorschau |
| OrcaSlicer / Bambu Studio 3MF | Filamentverbrauch und Gewicht je Platte unterstützt |
| Im Slicer öffnen | Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura werden erkannt, weitere lassen sich eintragen |
| Klipper / Moonraker | verfügbar; [weitere Druckermodelle gesucht](https://3mfkatalog.de/druckertest.html) |
| OctoPrint | geplant |
| Bambu Lab (LAN) | geplant, hängt von einem Test an echten Druckern ab |
| PrusaLink | später geplant |
| Sprachen | Deutsch, Englisch, Spanisch, Französisch |

### Getestete Drucker

| Drucker | System | Geprüft | Ergebnis |
|---|---|---|---|
| Sovol SV08 | Klipper ab Werk | Druckliste und Verbrauch, Abbuchen von der Spule in der App | ✅ Im Alltag bestätigt |
| Anycubic Kobra S1 mit ACE Pro / ACE Pro 2 | Rinkhals | Druckliste und Verbrauch, Abbuchen von der Spule, Zuordnung der Dateinamen zum Modell; abgebrochene Drucke werden mit der tatsächlichen Menge abgebucht; zwei Geräte parallel | ✅ Im Dauereinsatz bestätigt (2 Geräte) |
| Qidi Smart 3 | Klipper ab Werk | Druckliste und Verbrauch lesbar; die Uhr des Druckers ging falsch | 🟡 Ab v0.15.0 |
| Creality K2 Plus (mit CFS) | Creality-Klipper 1.1.6.1, gerootet | Druckliste und Verbrauch lesbar; Material und Gewicht liefert der Slicer nicht, die Spule wird von Hand gewählt | ☑️ Testbericht geprüft |
| Qidi Q1 Pro | Klipper ab Werk (Moonraker 0.7.1) | Druckliste und Verbrauch lesbar; Material und Gewicht liefert der Slicer (QIDISlicer) | ☑️ Testbericht geprüft |
| Anycubic Kobra 3 V2 | Klipper mit Rinkhals | Druckliste und Verbrauch lesbar; Material (PETG) und Gewicht kommen aus den Slicer-Daten; der Drucker meldet ein ACE-Modul, geprüft wurde nur ein Druck mit einem Farbeintrag | ☑️ Testbericht geprüft |
| Prusa MK3S+ | OctoPrint 2.0.2 (Firmware 3.14.1) | Antworten von OctoPrint liegen vor (Zustand, Auftrag, Dateiliste mit Filamentlänge und Zählern). Die App kann OctoPrint noch nicht, die Anbindung ist geplant | ☑️ Testbericht geprüft |
| Flashforge Adventurer 5M Pro | Klipper (Forge-X-Mod, Moonraker-API 1.4, Version als „?“ gemeldet) | Druckliste und Verbrauch ohne Anmeldung lesbar; der abgebrochene Druck zählt als Teildruck. Mit der App selbst nicht probiert | ☑️ Testbericht geprüft |
| Prusa MK4S | PrusaLink 2.0.0 (Firmware 9.2.0) | PrusaLink-Antworten liegen vor (Zustand, Fortschritt, Restzeit, Dateiname). Sie enthalten weder Filamentlänge noch Gewicht, und der Auftrag ist nach dem Druck weg. Die App kann noch nicht mit PrusaLink sprechen, die Anbindung ist geplant | ☑️ Testbericht geprüft |

*Im Alltag bestätigt*: mit der App am eigenen Drucker ausprobiert. *Im Dauereinsatz bestätigt*: von Nutzern über längere Zeit im Alltag eingesetzt und zurückgemeldet. *Testbericht geprüft*: die Daten aus dem anonymen [Testformular](https://3mfkatalog.de/druckertest.html) passen, ein Praxistest fehlt noch. Dein Drucker fehlt? Mit deinem Test kommt er dazu.

## Ist die Installation sicher?

Windows und macOS zeigen beim ersten Start eine Warnung, weil die Pakete **nicht signiert** sind: Die Zertifikate dafür kosten jedes Jahr Geld, das kann ein kostenloses Hobbyprojekt noch nicht tragen. Die Warnung bedeutet „unbekannter Herausgeber“, nicht, dass etwas Schädliches gefunden wurde.

Was du selbst prüfen kannst:

- **Open Source:** Jede Version wird aus dem öffentlichen Quellcode von [GitHub-Actions-Workflows](https://github.com/Bexxs75/3mf-katalog-manager/tree/master/.github/workflows) gebaut. Der Quellstand jeder Version ist das passende Tag, z. B. [v0.15.0](https://github.com/Bexxs75/3mf-katalog-manager/tree/v0.15.0).
- **Prüfsummen:** Jede Version enthält `SHA256SUMS.txt`. Vergleiche sie mit dem Hash deines Downloads:
  - Windows (PowerShell): `Get-FileHash .\3MF-Katalog-Manager-<version>-Windows-x64.msi -Algorithm SHA256`
  - macOS: `shasum -a 256 3MF-Katalog-Manager-<version>-macOS-universal.dmg`
  - Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`
- **Trotzdem starten:** Windows-SmartScreen: „Weitere Informationen“ → „Trotzdem ausführen“. macOS: Rechtsklick auf die App → „Öffnen“; ab macOS 15: Systemeinstellungen → Datenschutz & Sicherheit → „Trotzdem öffnen“.
- **Nur lokal:** Die App arbeitet offline. Online geht sie nur, um auf GitHub nach einer neuen Version zu sehen, um sie herunterzuladen, wenn du aktualisierst, und, wenn du es einschaltest, um mit Druckern im Heimnetz zu sprechen. Außerdem fragt die Thingiverse-Suche (standardmäßig aus, mit deinem eigenen API-Schlüssel) Thingiverse ab, wenn du sie einschaltest und benutzt.
- **Virenscanner** wie Avast oder AVG blockieren neue, nicht signierte Programme manchmal vorsorglich. Stell die Datei aus der Quarantäne wieder her und trag den Installationsordner als Ausnahme ein; vorher kannst du die Datei bei [VirusTotal](https://www.virustotal.com) prüfen.
- **Deinstallieren** entfernt das Programm, Katalog, Einstellungen und Logs bleiben aber absichtlich erhalten. Welche Ordner du löschen musst, um alles zu entfernen, steht im [Benutzerhandbuch](docs/benutzerhandbuch/BENUTZERHANDBUCH.md#deinstallieren).

## Updates

Ab v0.15.0 prüft die App beim Start auf Updates und kann sie unter Windows, macOS und der Linux-AppImage selbst installieren. „Jetzt aktualisieren“ lädt das Update-Paket herunter und prüft die Update-Signatur des Projekts (das ist keine Code-Signatur des Installers, siehe oben). „Neu starten und installieren“ sichert zuerst deine Katalog-Datenbank (die letzten 3 Sicherungen bleiben erhalten, in `update-backups` im Datenordner der App) und installiert dann das Update. Bei Linux-`.deb`/`.rpm`-Installationen erscheint stattdessen der Knopf „Zur Download-Seite“, weil sich nur die AppImage selbst ersetzen kann.

Installationen von 0.14 oder älter müssen einmal von Hand aktualisiert werden – lade die aktuelle Version von der [Webseite](https://3mfkatalog.de/#download) oder dem [neuesten Release](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest) herunter; ab 0.15.0 aktualisiert sich die App dann selbst. Details, auch zum Wiederherstellen einer Sicherung: [Benutzerhandbuch](docs/benutzerhandbuch/BENUTZERHANDBUCH.md#aktualisieren).

## Hilfe und Dokumentation

- [Benutzerhandbuch](docs/benutzerhandbuch/BENUTZERHANDBUCH.md) (DE + EN), Schritt für Schritt mit Bildern
- [Webseite](https://3mfkatalog.de) mit FAQ
- [Discord](https://discord.gg/abfVNfFqu3) für Fragen und Ideen
- Fehler: in der App Einstellungen → Info → **Fehler melden** (auf Wunsch mit anonymisierter Logdatei); oder [Issue anlegen](https://github.com/Bexxs75/3mf-katalog-manager/issues/new/choose), auf Discord fragen oder das [Formular „Fehler melden“](https://3mfkatalog.de/fehler-melden.html) nutzen

## Mitmachen

Hilfe ist willkommen, und nicht nur beim Code: [Teste die nächste Version vorab](https://3mfkatalog.de/vorab-testen.html) (eigener Katalog, berührt deine Installation nicht; ein Testassistent führt dich durch), teste deinen Drucker auf der [Testseite](https://3mfkatalog.de/druckertest.html), prüfe eine Übersetzung, probier die Installation auf deinem System aus oder melde einen Fehler. Siehe [CONTRIBUTING.md](CONTRIBUTING.md), Issues mit dem Label [good first issue](https://github.com/Bexxs75/3mf-katalog-manager/labels/good%20first%20issue) und die [Übersetzungsanleitung](docs/TRANSLATING.md).

## Unterstützen

Der 3MF Katalog Manager ist kostenlos, Open Source und braucht kein Konto. Wenn er dir Zeit spart, kannst du die Entwicklung freiwillig unterstützen. Für die Nutzung der App ist das nie nötig.

[![Auf Ko-fi unterstützen](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/thebexxs)

## Stand und Roadmap

Dieses Projekt befindet sich in aktiver Entwicklung. Der lokale Katalog (Import, Parsing, Tagging, Suche, 3D-Vorschau, Mehrsprachigkeit, Theming) und "In Slicer öffnen" sind funktionsfähig. Folgendes ist noch **nicht** umgesetzt:

- **Cloud-Anbindung** (Google Drive u. a.): war vorhanden, wurde aber wieder entfernt — zu instabil/fehleranfällig für den Alltagsgebrauch. Wird bei Gelegenheit sauber neu konzipiert, siehe CHANGELOG
- **"In Slicer öffnen" bei manuell hinzugefügten Slicern unter macOS**: für automatisch erkannte Slicer (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura) funktioniert das Öffnen zuverlässig, da die Erkennung bereits die richtige, direkt ausführbare Programmdatei innerhalb des `.app`-Bundles findet. Bei manuell hinzugefügten Slicern muss im Dateidialog gezielt diese Datei ausgewählt werden, nicht das `.app`-Bundle selbst
- **Code-Signing**: die macOS-`.dmg`- und Windows-`.msi`-Pakete sind unsigniert (kein Apple-Developer- bzw. Windows-Code-Signing-Zertifikat) — beim ersten Start warnen Gatekeeper bzw. SmartScreen entsprechend

Die öffentliche [Roadmap](https://github.com/users/Bexxs75/projects/1/views/1?groupedBy%5BcolumnId%5D=416999698) zeigt, was als Nächstes kommt.

## Tech-Stack

- **Framework:** Tauri 2 (Rust-Backend, WebView-Frontend)
- **Frontend:** React 19, TypeScript, Tailwind CSS, Vite
- **3D-Rendering:** three.js
- **Datenbank:** SQLite (`rusqlite`)

## Entwicklung

Voraussetzungen: Node.js, Rust-Toolchain (`cargo`), sowie die [Tauri-Systemabhängigkeiten](https://tauri.app/start/prerequisites/) für dein Betriebssystem. Für die standardmäßig aktivierte STEP-Vorschau wird zusätzlich Open CASCADE 7.8 oder 7.9 als dynamische Systembibliothek einschließlich Entwicklungsdateien benötigt.

```bash
npm install
npm run tauri dev
```

Ohne OCCT beziehungsweise für eine Fassung ohne STEP-Vorschau:

```bash
npm run tauri dev -- -- --no-default-features
# oder: npm run tauri build -- -- --no-default-features
```

Backend-Tests:

```bash
cd src-tauri
cargo test
```

Produktions-Build (Typprüfung + Vite-Build):

```bash
npm run build
```

## Projektstruktur

```
src/               React-Frontend (Komponenten, i18n, Hooks, Typen)
src-tauri/         Rust-Backend (Tauri-Commands, DB, Parser für 3MF/STL/OBJ/STEP, Tagging)
docs/              Zusätzliche Dokumentation
```

## Lizenz

Der Anwendungscode steht unter MIT — siehe [LICENSE](LICENSE). Die optionale STEP-Vorschau bindet Open CASCADE dynamisch unter LGPL-2.1 mit Open-CASCADE-Ausnahme ein. Details, Lizenztexte und Quellenhinweise stehen in [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

### Webserver: Netzbindung und Proxy

**Große 3MF-Dateien im Web.** Überschreitet eine 3MF beim Entpacken das Limit
(`KATALOG_IMPORT_MAX_UNPACKED_MB`, maximal 1024 MiB) oder enthält sie zu viele
Punkte oder Dreiecke, speichert der Katalog Größe, Hash und, soweit vorhanden,
Vorschaubild, Plattenzahl und Druckdaten aus kleinen Einträgen. Maße, Volumen
und Objektzahl bleiben unbekannt. Das Original kann heruntergeladen werden.
3D-Vorschau und STL-Konvertierung sind für diese Einträge nicht verfügbar.
Die Dateigrenze für die komprimierte 3MF und die Grenze von 10.000 ZIP-Einträgen
gelten weiterhin. Für STL/OBJ bleiben es höchstens 512 MiB.

**Netzbindung und Proxy (Deutsch).** Ist `KATALOG_BIND` keine Loopback-Adresse, ist `KATALOG_ALLOWED_HOSTS` Pflicht, und der Server startet sonst nicht (Schutz vor DNS-Rebinding); alle Namen und `Host:Port`, unter denen Browser den Server erreichen, eintragen. Der Server begrenzt Verbindungen auf 32 pro Client-Adresse (IPv6: pro /64) zusätzlich zu insgesamt 256. `KATALOG_TRUST_PROXY=1` lässt den Server `X-Forwarded-For` und `X-Forwarded-Proto` glauben, aber nur von direkten Peers aus `KATALOG_TRUSTED_PROXIES` (kommagetrennte IPs, CIDR-Netze oder Hostnamen, IPv4 und IPv6, z. B. `172.18.0.5,::1,node64-app`; `/0` wird abgelehnt; für Bereiche breiter als /24 (IPv4) bzw. /64 (IPv6) schreibt der Server eine Warnung ins Log). **`KATALOG_TRUSTED_PROXIES` ist bei `KATALOG_TRUST_PROXY=1` Pflicht: ohne gültige Liste startet der Server nicht.** Header jedes anderen Peers werden verworfen, dieser Peer gilt mit seiner eigenen Adresse. Der Proxy muss die Verbindungsadresse an `X-Forwarded-For` anhängen; der Server liest die Kette von rechts und nimmt die erste Adresse, die nicht selbst ein vertrauenswürdiger Proxy ist, als Client – links vom Client gefälschte Einträge werden nie benutzt. Vertrauenswürdige Proxys sind von der Pro-Adresse-Verbindungsgrenze ausgenommen (für sie gilt nur das globale Limit), alle anderen Peers behalten sie. **Nur die feste Adresse des Proxys eintragen (`/32` bei IPv4, `/128` bei IPv6), kein ganzes Netz.** Jeder, der aus einem vertrauten Bereich verbinden kann, setzt `X-Forwarded-For` frei; ein breiter Bereich wie das Compose-Subnetz `172.18.0.0/16` wird deshalb ausdrücklich NICHT empfohlen: Ein Angreifer in diesem Bereich bekommt pro Anfrage eine neue „Client-Adresse“ und umgeht die Anmeldesperre pro Client (es bleiben nur das globale Limit von 100 Anfragen pro Minute und die zwei gleichzeitigen Passwortprüfungen). Aus demselben Grund Port 8080 nicht veröffentlichen (den `ports:`-Eintrag des Servers in der `docker-compose.yml` entfernen), wenn nur ein davorstehender Proxy den Zugang bildet. Beispiel (Docker, Caddy/nginx im selben Compose-Netz; dem Proxy mit `ipv4_address:` in der Compose-Datei eine feste Adresse geben, hier `172.18.0.5`): `KATALOG_TRUST_PROXY=1`, `KATALOG_TRUSTED_PROXIES=172.18.0.5/32`, `KATALOG_ALLOWED_HOSTS=katalog.example`, in nginx `proxy_set_header X-Forwarded-For $remote_addr; proxy_set_header X-Forwarded-Proto $scheme;` (Caddy `reverse_proxy` setzt beides standardmäßig).

### Optionale Dateiverwaltung im Web (Stufe 7, Server)

**Warnung:** `KATALOG_FILE_OPS=1` erlaubt dem Webserver, Dateien umzubenennen,
zu verschieben und zu löschen. Standard ist aus. Erforderlich sind
`KATALOG_WRITE=1`, Anmeldung und explizite `KATALOG_ALLOWED_HOSTS`. Die
Browseroberfläche folgt separat. Nur im Heimnetz/VPN betreiben; regelmäßige
externe Sicherungen anlegen. Desktop und Webserver niemals parallel auf derselben
Datenbank betreiben. Auch späteres Öffnen derselben DB im Desktop ist relevant:
**Die Desktop-App entfernt Papierkorbeinträge beim Start nach 7 Tagen**
(`purge_expired_trash_on_startup`); Web- und Desktop-Papierkorb nicht mischen.

Dateiwurzeln und `/models` müssen schreibbar sein (Volumes **nicht `:ro`**).
Der Serverbenutzer braucht passende Eigentümer-/Verzeichnisrechte; Docker
`PUID`/`PGID` passend setzen. Hochgeladene Dateien gehören dem Serverbenutzer.
Rename bewahrt Inode, Rechte und Zeitstempel. Jede Wurzel bekommt einen privaten
Papierkorb `<Wurzel>/.katalog-papierkorb/` (0700), der im Web **nie automatisch
geleert** wird. Startprüfungen verweigern überlappende Wurzeln, geschützte
DB-/Auth-/Static-Verzeichnisse und unbeschreibbare oder inkompatible Dateisysteme.
`renameat2(RENAME_NOREPLACE)` muss unterstützt sein; manche NAS/SMB/NFS-Systeme
sind ungeeignet. Verschieben geht nur innerhalb derselben Wurzel und desselben
Dateisystems, ohne Kopierausweg. Beim Ordnerverschieben wandern auch nicht
katalogisierte Inhalte mit. Restore überschreibt nichts und legt fehlende
Elternordner nicht an. `list_trash`/`list_folders` enthalten weiterhin absolute
Pfadfelder als bestehende API-Ausnahme.

Destruktive Befehle teilen instanzweite Grenzen: jeweils 200 Dateien je 10 Minuten
und `KATALOG_FILE_OPS_DAILY_LIMIT=2000` je rollenden 24 Stunden, getrennt für
Papierkorb und endgültige Entfernung (einschließlich DB-only-Entfernung).
Reservierte Versuche zählen konservativ auch bei späterem Fehler.
Papierkorbleerung startet höchstens einmal je Minute; Snapshot-Blöcke folgen
frühestens alle 2 Sekunden. Nach 20 Sekunden werden keine weiteren Dateien eines
Aufrufs begonnen. Endgültiges Löschen und Papierkorb-Leeren verlangen nach der Anmeldung beim ersten
Mal das Passwort; danach genügt bis zum Abmelden der Bestätigungsknopf.
Logout/Passwortwechsel stoppt vor der nächsten Datei; gestartete Arbeit wird beendet.
Zählregeln: Das Entfernen eines Ordners aus dem Katalog zählt höchstens ein volles
Fenster (200 je 10 Minuten bzw. die Tagesgrenze), egal wie viele Modelle er enthält;
große Ordner bleiben entfernbar. Ein einzelner Stapel über der Fenstergrenze wird mit
422 `limit_exceeded` (ohne `Retry-After`) abgelehnt. Blöcke der Papierkorbleerung
zählen nur gegen die Tagesgrenze, nicht gegen den 10-Minuten-Topf des einzelnen
endgültigen Löschens. `remove_files_from_catalog` wirkt auch ohne `KATALOG_FILE_OPS`:
Es unterliegt denselben Grenzen (200 je 10 Minuten, Tagesgrenze) und löst Sicherungen
aus, kann also mit 429 oder mit 503 `backup_failed` scheitern (zu wenig Platz:
Datenbankgröße + 64 MiB; `<db-Ordner>/backups` nicht 0700 bzw. nicht im Besitz des
Serverbenutzers; fremde `web-fileops-*.db` dort). Die Sicherungen liegen in
`<db-Ordner>/backups/`.

Vor destruktiven Änderungen liegen SQLite-Sicherungen in `<db-Ordner>/backups/`:
eine je **UTC-Kalendertag**, 7 Tage behalten; zusätzliche Ereignissicherungen vor
Papierkorbleerung und Katalogentfernung, 5 behalten, mindestens 10 Minuten Abstand.
Ohne betroffene Katalogeinträge wird keine Sicherung erzeugt; auch das Entfernen
eines leeren Ordners wird gesichert. Freier Platz muss für die
DB plus 64 MiB Reserve reichen; Dateien haben Modus 0600. Sicherungsfehler
verhindern die Änderung (`backup_failed`). Dies ersetzt keine externen Backups.

Nach einem unklaren Journalzustand bleiben Dateioperationen blockiert
(`restart_required`), Lesen und Metadatenbearbeitung bleiben möglich.
Admin prüft die betroffene Operation anhand der **opId** und des lokalen Journals
`web-fsops.json` manuell. Erst danach einmalig mit
`KATALOG_FILE_OPS_ACK=<opId[,<opId>…]>` neu starten und die Variable wieder entfernen.
ACK ist keine automatische Reparatur; ohne bestätigte Klärung bleibt die Sperre
über Neustarts erhalten. Reiner Lesemodus verweigert den Start bei offenem Journal.

Alte Upload-Journale können importierte oder gerade importierende Einträge ohne
`fileId` enthalten. Sind Uploads dabei deaktiviert, verweigert der Server den Start,
weil die Zuordnung nicht sicher rekonstruiert werden kann. Für die Recovery einmalig
die ursprüngliche Upload-Konfiguration einschließlich `KATALOG_UPLOAD_DIR` aktivieren.
