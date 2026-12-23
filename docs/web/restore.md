# Restore a catalog on the web server

POST /api/backup/restore accepts JSON containing "token" (from the checked
backup upload) and "password" (confirmed again in this request). It requires
KATALOG_WRITE=1, an authenticated session, the same-origin/CSRF checks and
a token owned by that session. Backup settings do not change server configuration.

Restore closes writer admission and lets existing jobs cancel cooperatively.
Readers remain available while writers drain, file-operation recovery finishes,
the incoming copy is prepared by the core, and the old catalog is backed up.
Each barrier wait has a 30-second deadline; on timeout admission reopens and
the catalog is not replaced. Unresolved filesystem intents and pending uploads
reject the operation. Discard pending uploads explicitly before retrying;
imported upload records are retired with the old catalog, without deleting files.

Automatic backups are stored in `<db-dir>/backups/restore-<id>.db` and .zip.
The ZIP uses the normal catalog export format and is checked with the existing
upload validation before exchange. If it cannot be restored (including the
existing 256 MiB database limit), restoreBackupInvalid rejects the replacement.
The identifier starts with the hexadecimal Unix timestamp and includes random
bytes. The previous catalog also remains as `<db-dir>/.bak-<id>`. These backups
have no automatic retention policy. Backups contain catalog data, not model files.

The short exclusive window closes readers, closes the original writer, renames
the databases, initializes empty filesystem/upload journals, and revokes all
sessions. No validation, migration or export runs in this window.

A successful response is {"restored":true,"restart":true}. The server requests
a graceful transport shutdown: it stops accepting connections and drains the
response before the main process returns. A disconnected requester does not
cancel a restore already started. The supplied Compose file uses
restart: unless-stopped. **Without a restart policy, start the server manually
after restoring.** Clients must log in again after restart. A failure after the
durable replacement intent also leaves admission closed and requests restart.

web-restore.json is stored at the reserved path beside the authentication file.
Startup resolves it under the catalog instance lock, before opening the database
or recovering filesystem/upload journals:

| Durable phase | Recovery |
| --- | --- |
| Prepared | Keep the old catalog, or put .bak back if the first rename already happened. |
| OldMoved | Put a copy of .bak back, even if the new database rename already happened. Use the automatic database snapshot if .bak is unavailable but `.restore-new-<id>` is still there; if both are missing, the start stops. A catalog found in its place is kept as `.restore-discarded-<id>`. |
| Installed | Keep the new catalog and finish initializing both empty journals. If the image was changed meanwhile, the normal start then upgrades an older schema after a backup. |

The journal is removed only after the directory changes are synced.
Recovery retains .bak and the automatic backup so it can itself be interrupted.
Malformed or inaccessible recovery state stops startup with restoreRecoveryFailed;
it must not be bypassed by creating an empty catalog.

The journal records the file name of the catalog, and the id in the names of `.bak-<id>`
and `.restore-new-<id>` ties it to the folder; at least one of them must still be there. If KATALOG_DB names
another catalog or folder at the next start, the server stops with restoreRecoveryFailed, changes
nothing and names the catalog to start with. Journals of earlier versions have no
name: they are finished only where the target is certain, otherwise the log says what to
do. Leftover SQLite files (`-journal`, `-wal`, `-shm`) next to the catalog also stop a rollback.
Apart from the prepared copy `.restore-new-<id>`, the recovery overwrites and deletes no catalog file.

# Katalog auf dem Webserver einspielen

POST /api/backup/restore erwartet JSON mit "token" aus der geprüften
Sicherungsdatei und dem erneut bestätigten "password". Schreibmodus, gültige
Sitzung, Origin-/CSRF-Prüfung und ein Token derselben Sitzung sind erforderlich.
Einstellungen aus der Sicherung verändern die Serverkonfiguration nicht.

Während des Drainierens bleiben Leser zugelassen. Laufende Jobs brechen
kooperativ ab. Jede Barrier-Wartephase hat 30 Sekunden Zeit; bei Überschreitung
öffnet die Zulassung wieder, ohne den Katalog auszutauschen. Ungeklärte
Dateioperationen und offene Uploads verhindern das Einspielen. Offene Uploads
müssen ausdrücklich verworfen werden. Bereits importierte Dateien bleiben erhalten.

Vor dem Austausch entstehen eine Datenbanksicherung und eine erneut einspielbare
ZIP-Datei unter `<db-dir>/backups/restore-<id>`. Der alte Katalog bleibt zusätzlich
als `<db-dir>/.bak-<id>` erhalten. Es gibt keine automatische Aufbewahrungsfrist.
Modelldateien sind nicht Teil dieser Sicherungen. Die Rückfallsicherung durchläuft
vor dem Austausch dieselbe Prüfung wie ein Upload. Verletzt sie die bestehenden
Grenzen (insbesondere 256 MiB Datenbankgröße) oder Pfadregeln, verhindert
restoreBackupInvalid den Austausch.

Nach erfolgreichem Austausch widerruft der Server alle Sitzungen und beendet sich
kontrolliert, nachdem laufende Antworten abgeschlossen wurden. Compose verwendet
restart: unless-stopped. **Ohne Restart-Policy muss der Server nach dem
Einspielen manuell gestartet werden.** Anschließend ist eine neue Anmeldung nötig.
Ein abgebrochener Browserrequest beendet den bereits gestarteten Austausch nicht.

Das Journal web-restore.json liegt neben der Authentifizierungsdatei. Beim Start
wird es unter der Instanzsperre vor dem Öffnen der Datenbank aufgelöst: Prepared
und OldMoved führen zum alten Katalog zurück, Installed stellt den neuen
Katalog mit leeren Datei- und Upload-Journalen fertig. Auch ein unterbrochener
Recovery-Lauf kann wiederholt werden. Ungültiger Recovery-Zustand verhindert den
Start mit dem Code restoreRecoveryFailed.

Das Journal enthält den Dateinamen des Katalogs, und die Kennung in den Namen von
`.bak-<id>` und `.restore-new-<id>` bindet es an den Ordner; eine der beiden muss noch da sein. Nennt
KATALOG_DB beim nächsten Start einen anderen Katalog oder Ordner, bricht der Server mit
restoreRecoveryFailed ab, verändert nichts und nennt den Katalog, mit dem zu starten ist. Journale
früherer Versionen haben keinen Namen: Sie werden nur abgeschlossen, wo das Ziel
sicher ist; sonst steht im Log, was zu tun ist. Auch übrig gebliebene SQLite-Dateien
(`-journal`, `-wal`, `-shm`) neben dem Katalog verhindern das Zurückholen. Liegt beim Zurückholen
schon ein Katalog da, bleibt er als `.restore-discarded-<id>` erhalten. Hat inzwischen das Image
gewechselt, aktualisiert der normale Start ein älteres Schema danach mit Sicherung. Außer der
vorbereiteten Kopie `.restore-new-<id>` überschreibt und löscht die Recovery keine Katalogdatei.
