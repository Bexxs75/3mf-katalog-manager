# Changelog

🇩🇪 **Deutsch:** [Deutsche Fassung weiter unten](#changelog-deutsch)

All notable changes to this project are documented here.
Format based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/), versioning follows [Semantic Versioning](https://semver.org/).

Versioned retroactively on 2026-09-12: the project ran entirely under the scaffold version number `0.1.0` until then, without marked milestones. The following version boundaries were drawn afterward based on development days and natural feature completions (each at a documentation commit); none of them was actually tagged or released live at the time.

## [Unreleased]

### Added

- **Model splitter, AI access (MCP), optional and off by default:** "Settings → AI access (MCP)" lets an AI program you set up yourself as an MCP client (for example Claude Desktop or Claude Code) work with the model opened in the splitter through the new helper program `mf-splitter-mcp`. The AI can read the model's measurements, figures, filaments and mesh health and propose one step at a time (cut, fit to printer, connectors, repair, separate by colour). Every proposal is checked strictly and waits in the splitter as "Suggestion from AI is waiting"; nothing runs before you approve it there, and saving stays with you. The AI sees no file paths and no printer names. The connection is local only (a private socket, on Windows a named pipe for your user), with a new key each time it is switched on; switching off or closing the app ends it and drops every open proposal. It does not protect against harmful programs running under your own user account.
- **Model splitter, "Where to split?":** a new card at the top of the splitter's sidebar measures the model and works out whether it fits the print bed of the printer chosen in the splitter, in one line that opens into the details (size, bodies, triangles, filaments, and how many millimetres are missing in the best position). If it does not fit, it suggests cutting planes per axis, which you can tick or untick; "Use planes" enters them in "Straight cut", and nothing is split before "Split". The card remembers whether you opened it, and for a file with several figures it follows the chosen figures. Computed from the sizes alone, without AI; if measuring fails, the rest of the splitter keeps working.
- **Abrasive filament warning:** a printer can now get a "Nozzle material" in the Printer Manager (unknown, brass, hardened steel, tungsten carbide, ruby; "unknown" is the default and never warns). When a model's file names abrasive filament (carbon or glass fiber such as PLA-CF, PA-GF, or glow-in-the-dark) and a printer has a brass nozzle, the model's detail view says so in a note next to the print bed check ("Filament and nozzle"). It is only a hint, nothing is blocked, and it goes by the filament type stored in the file; wood and metal fills are not flagged. The printer templates do not fill in a nozzle material. Catalog schema 70 (one new column with the default "unknown"); a catalog opened by an older version keeps working but that version does not show the material. Works in the web version as well.
- **Printer Manager, printer photo:** a printer can get its own photo ("Choose photo…" in its header; PNG, JPEG or WebP up to 5 MB, shrunk to at most 640 px and stored in the catalog, so it is part of backups and restores). The list shows it as a 44 px picture next to the name, the detail view larger; without a photo a neutral symbol of the printer kind is shown. "Remove image" deletes it after a short confirmation. No manufacturer pictures are included. Catalog schema 69 (one new column); a catalog opened by an older version keeps working but that version does not show the photos. Works in the web version as well.
- **Optional picture packs (mechanism):** manufacturer pictures for the printer templates can now come as a separate, optional "picture pack" that you install on request under Settings → Services → Add-ons ("Look for available packs", "Install", "Remove"). A pack is a signed ZIP with a manifest and WebP pictures (long edge at most 640 px); it is checked with the same key as updates, validated strictly (flat file names, WebP only, hashes, size limits against zip bombs) and installed atomically into the app's data folder, so a failed install leaves nothing behind. A picture is shown only when its manifest names the rights holder's credit line, the terms of the permission with date and a source; Settings → Info → About the app lists these credits. Nothing is downloaded on its own and no picture is ever loaded from a manufacturer's server; the web version has no packs. The order stays: own photo, pack picture, symbol. No manufacturer pictures are included and none is offered yet; this release only brings the mechanism, tested with a made-up placeholder pack. Translated into German, English, Spanish and French.
- **Printer Manager, templates:** the list now shows the source of the chosen template (shortened domain, a link) and, in German, the remark of the check. "Add printer" saves the printer, its details and the suggested units in one backend step; if any part is refused, nothing is created (before, a failed second step could leave a printer without its details).
- **Settings → Info → About the app:** trademark notice ("Manufacturer and product names are trademarks of their respective owners. Product images shown (if any) belong to their respective rights holders.") and an "Image credits" section (source, license, change note "resized"), which currently says that no licensed images are included.
- **Printer Manager:** new Bambu AMS 3P template (7 slots). Existing printers, units and loaded spools stay as they are.

- Printer Manager, printer templates: "Add printer" now offers a searchable list of checked printer templates (53 filament, 21 resin printers), grouped by type and manufacturer. A template fills in name, type, manufacturer, model, build volume and bed shape, and adds the matching default unit where the source names exactly one (for example CFS for Creality K2, MMU3 for Prusa MK4S, AMS 3H for Bambu H3C). "Custom printer (no template)" stays the default, and everything can be changed afterwards. No manufacturer pictures.
- Bundles of a split model: the panel and the detail page show the members as small picture cards instead of a list of file names, the original apart from the parts, the parts in colour order ("Colour 1 (White)", "Colour 3 (Red)", "Part 7") with colour chip, weight and number of bodies; the side panel shows nine parts and "Show all". Parts saved from the splitter no longer carry the cover picture of the whole model, so the catalog renders each part; parts split earlier show their own rendered view too. Colour parts ("Printable colour parts") lie flat on the bed: a roof side that stood at the roof pitch now lies on its broad side, joined solids stay whole. Each colour file prints in its one filament (no leftover paint), and depth and smallest wall start from the project's nozzle and layer height when it names them.
- Model splitter, paint: painting a plain 3MF without a slicer filament list now writes the palette into the file (a new filament list), so the result, the catalog's 3D view and picture show the painted colours. Bambu Studio does not take this list over from files of other programs; the result says so. On Bambu Studio / OrcaSlicer projects the palette now starts with the project's own filament colours, also for slots no triangle uses yet. "Show in catalog" opens the newly saved file, the model picker shows the file type of every model, and counts read "1 part" / "1 model".
- Test builds of unreleased branches are built with their own identifier (`tools/build-test-bundle.sh`): own catalog and settings, no start-menu entry, no automatic updates, and a visible "test version" strip. They can no longer touch the real catalog.
- Model splitter add-on (frame): a new "Add-ons" section in the settings installs, updates and removes the optional splitter package (downloaded only on click, signature-checked, with progress and cancel). Once installed, the model context menu offers "Split …", which opens a window that starts the splitter and shows its version; the splitting tools follow later. Without the package the catalog looks and behaves exactly as before.
- Model splitter, plane cut: "Split …" now opens the "Split model" window with a 3D preview and the tools as tabs. The plane cut works: one or more planes along X, Y or Z, placed with a slider or in millimetres and tilted if needed; the preview shows the planes, the resulting parts (optionally pulled apart) and the cut outline. The cut faces are closed so every part is printable. The result lists the parts with size and volume; chosen parts are saved as new catalog models next to the original (by default linked with it as a "parts" bundle, the original file is never changed) or exported as 3MF or STL. Progress and cancel are shown while the parts are computed. "Separate by colour", "Fit to printer" and "Connectors" already show their settings and follow in a later version.
- Model splitter, connectors: the kind is chosen from three pictures (peg on the part, loose dowel, ridge with groove), the fit as loose, normal or tight (0.3 / 0.2 / 0.1 mm), and the size is taken from the cut faces; all other values are under "Advanced". Connectors go onto all cut faces of all parts in one run, and the result keeps every part. Before anything is calculated the preview shows where the connectors will sit, and a face that is too small is reported right away. The result picture has an "Add connectors" button.
- Model splitter, fit to printer with connectors in one go: "Add connectors automatically" (kind and fit as in the connector step, size from the cut faces) sets connectors on every cut face and then lays the parts on the print bed again. Pegs and ridges never point into the bed: they go onto the part whose face points up, otherwise that part is laid down another way. Before anything is cut, the preview shows the plan on the model (every part in its colour, the cut planes and the connectors) with a summary such as "4 parts, 6 connectors"; a plan that does not work with connectors (face too small, socket breaks through, part no longer fits the bed) is reported right away. After a fit without connectors, the connector step is no longer locked.
- Model splitter, new layout: the splitter works on one model. It comes from "Open in splitter" in the catalog or from "Choose a model from the catalog", a small dialog with search and pictures that works with the keyboard; there is no model list next to it any more. The 3D view takes almost the whole area, and every control sits in a fixed sidebar on the right: the model (name, size, triangles, "Change model"), the tools as tiles that are always visible (straight cut, separate by colour, fit to printer, connectors, check & repair; a tool that cannot be used now is greyed out and says why), the settings of the chosen tool with the rarely needed values under "Advanced", and the main button at the bottom. The 3D view shows a one-line hint for the tool, undo and redo for the plane, the view buttons, an "All / A / B" switch that shows only one side of the plane, and after a calculation the way back and the export. Narrow windows stack the sidebar below the 3D view.
- Model splitter, 3D view: the preview and the result now stand on the same grid floor with soft contact shadow as the model detail view, with the same lighting; it follows the light/dark theme, sits under the lowest part (also when parts are pulled apart) and is wide enough for the dashed print-bed outline. Parts A and B now use clearer colours (orange and blue, lighter variants in the dark theme, different in lightness as well as hue), and the grid keeps the cell size and fade-out of the detail view even when a print bed is shown.
- Model splitter, separate by colour: the parts carry the filament of the original with its colour and name from the project (list of colours, result list, 3D view of the result, saved 3MF). Small colour islands below a chosen area can take the neighbouring colour instead of becoming parts of their own, and each colour shows how many tiny islands it has. "Interlock" can now be chosen where the splitter supports it: on flat faces between exactly two parts a key grows out of one part into a socket in the other (height and clearance adjustable). "Join the parts with pins" goes straight on to the connectors after separating, on the flat cut faces between two parts.
- Model splitter, memory: when the system ends the splitter engine during a cut because memory ran out (signal, out-of-memory killer, failed allocation), the window now says "Not enough memory for this model" with advice (more memory, a simpler model, a single figure) instead of "could not be started or does not respond". On Linux the window also warns before the cut when the model (about 420 bytes per triangle) would take more than 80 % of the free memory.
- Model splitter, figure list: each figure now shows the real triangle count of the file (counted by the engine), not the simplified one of the 3D view. With an older engine the view's count stays, marked "about … triangles in the preview".
- Model splitter, slicer projects with extra volumes: Bambu Studio, Orca and PrusaSlicer projects with modifiers, support blockers/enforcers or negative volumes can now be cut, fitted and checked instead of failing with "This version of the model splitter cannot do that yet". Negative volumes (for example recesses for magnets) are taken away from each part as the slicer does when printing; modifiers and support blockers/enforcers are left out, and the window says how many. If a negative volume cannot be taken away, the message names it and the way out.

### Fixed

- Model splitter, colour layers: parts no longer lie over the plate border or on top of each other. They stay where the original stood when they fit, otherwise they move to free room on their plate, another plate or a new one; empty plates are left out.
- Model splitter, paint: adding a filament now grows every per-filament list of a Bambu project. Bambu Studio's command line crashed on such files.
- Model splitter, colour layers: the thin-wall hint names the bodies and says whether the model itself is that thin or the colour border causes it.
- Model splitter, separate by colour: sculpted figures whose shells touch along an edge, or that contain inner walls without volume, no longer stop with "The model could not be processed". The shells are separated where they touch (nothing moves) and walls without volume are dropped. Pieces that still cannot be cut stay as they were and print in their main colour, flat colour areas without thickness are left out, and the result says so. A painted model with holes right at the colour borders now gets its own message with the remedy ("Check & repair" first). Every part file now holds only its own part instead of the meshes of all parts.

### Fixed

- Docker web guide (reverse proxy): a host name or port missing from `KATALOG_ALLOWED_HOSTS` is answered with 421 "Host not allowed", not with 403 as the guide said; the troubleshooting section now covers this case.

## [0.19.4] - 2026-11-29
### Changed
- Trash (desktop): after "Restore all", entries that could not be restored are listed with the reason (for example "file missing"); for a missing file the note points to "Delete permanently" in the detail panel (which also deletes this entry's companion files in the trash). The note only covers entries that are still in the trash.
- The folder trash dialog now says that the model count includes the models in subfolders.
- Docker web guide (reverse proxy): `tls internal` for a LAN-only name in Caddy, and the port belongs in `KATALOG_ALLOWED_HOSTS` when the proxy does not listen on 443.
### Fixed
- After "Move to …" or dropping models on a folder, the moved models no longer stay selected (a following "Move to trash" would have taken them along).

## [0.19.3] - 2026-11-29

### Changed

- Docker web guide: the STEP preview section now notes that Docker inside an LXC container (e.g. Proxmox) needs Landlock enabled in the host kernel and not blocked by a seccomp profile; otherwise only the STEP preview stays off.
- Web server (Docker): with `KATALOG_TRUST_PROXY=1`, the container's own health check no longer triggers the start-up warning "Proxy-Header von 127.0.0.1 ignoriert" (it sends a forwarded-for header from the loopback address itself). Requests from other addresses, and from loopback to other paths, are still reported.
- Docker web guide (reverse proxy): the host-name variant now sits with step 1 and uses the neutral example name `caddy`; a note explains that the name cannot be resolved for up to 30 seconds when the catalog starts before the proxy (warning in the log, 403 on sign-in; `depends_on` avoids it).

### Fixed

- Web and desktop: after "Sync with disk", the highlight of the newly found files and folders works again. It was blocked by the security policy of the page and is now applied without an inline style element.
- Web: when an upload is rejected because it exceeds a server limit (too many triangles or vertices, too large unpacked), the message now says so instead of "The file could not be read". The server log also records the parser's reason and the file name (`import` target) for every rejected upload, so a rejected file can be diagnosed. This does not by itself make a rejected file importable: the cause of a Bambu Studio 3MF being rejected is not established yet. This also covers a binary or ASCII STL over the triangle limit and a 3MF whose component nesting is too deep. The standalone server now writes warnings and errors to stderr (`docker compose logs`); before, these log lines went nowhere.
- The trash question in the context menu uses the singular for one model ("1 Modell" / "1 model") in all four languages.
- The log message "could not harden file permissions" is no longer filed under `startup`, because it is also raised from the removal and backup paths.

## [0.19.2] - 2026-11-28

### Added

- Web server (Docker): `KATALOG_TRUSTED_PROXIES` accepts host names as well as IP addresses and CIDR ranges, for example a Compose service name. Names are resolved again every 30 seconds, with at most 16 addresses per name; a name that cannot be resolved trusts nothing and is reported with a warning. At start-up the server warns when an entry lies in the loopback range 127.0.0.0/8 (a transposed 127/172). Once per sender address, the log notes that proxy headers from an untrusted address are being ignored. The "Origin not allowed" error text now names KATALOG_TRUST_PROXY and KATALOG_TRUSTED_PROXIES. The Docker web guide (reverse proxy) is extended accordingly.
- Web: when the interface crashes, the error text is now written to the browser console (F12), and the crash page says so (it used to refer to "the log", but nothing was written).

### Changed

- The tick box from 20 models on now also applies to the trash in the context menu, the folder trash dialog and the web trash.
- If the catalog is too large for the automatic backup before "Remove from catalog" (database over 256 MiB, which could not be restored), nothing is removed and a notice explains why.

### Fixed

- The clean-up rule for the automatic backups before removal (newest 3) now deletes only exactly the file names it generated itself, never other ZIP files in the folder.
- Web: if a later block fails when trashing a folder with more than 200 models, the models already moved still get "Undo" and the notice stays visible.
- In the context menu's trash dialog, the lock during an import had no effect (the button was enabled); it now works.

## [0.19.1] - 2026-11-28

### Added

- Moving models to the trash can be undone: after "Move to trash" (one model, a selection, with the keyboard, from the context menu, or a whole folder) the notice offers "Undo", and Ctrl+Z (Cmd+Z on macOS) does the same. Exactly these models come back to their folders, with tags, collections, bundle, print log and companion files. If some cannot come back, the notice says how many did and why the rest did not; a model whose old name is taken in the meantime comes back under a new name in the desktop app. Works in the web interface as well.
- The trash of the desktop app has "Restore all", which brings back everything in the trash at once.
- Before "Remove from catalog" removes 20 or more models at once (models, a selection or a folder), the desktop app now backs up the whole catalog automatically and tells you afterwards where the backup is; it can be restored under Settings → Maintenance. The newest three of these backups are kept. If the backup cannot be written, nothing is removed.
- Web server (Docker): unknown `KATALOG_*` environment variables, such as a misspelt `KATALOG_TRUSTED_PROXY`, are now reported at start-up with a warning and a suggestion ("Meinst du KATALOG_TRUST_PROXY?"); so are an empty or invalid `KATALOG_TRUST_PROXY` and `KATALOG_TRUSTED_PROXIES` set without `KATALOG_TRUST_PROXY=1`. Before, such names were ignored silently and sign-in behind an HTTPS proxy failed at the Origin check. The server still starts. The Docker web guide has a complete reverse-proxy example with troubleshooting.
- The disk comparison no longer stops when a catalog folder was deleted or is not connected: the other folders are still compared, and the dialog lists the folder under "Not synced". You can skip it or remove it with its models from the catalog (the models go to the trash; for a folder that merely looks unplugged, such as a USB stick, a second confirmation is needed).

### Changed

- Deleting and removing ask more carefully: the dialogs highlight the number of models, say that models stay in the trash for 7 days, and from 20 models a tick box is required. "Remove from catalog" names what is lost for good (tags, print log, collection memberships) and that the files on disk stay unchanged. Deleting a bundle asks the same way.

### Fixed

- Ctrl+A in a folder selects only the models of that folder, no longer those of its subfolders.
- Preview images that were missing after removing a model are requested again (at most three tries per image). A verbose log (Settings → Info → Verbose log) records the requests for diagnosis.

## [0.19.0] - 2026-11-26

### Added

- The printer connection works in the web interface too: the server asks the printers (only addresses on its printer allowlist), and the web app shows status, test, new prints and history like the desktop app.
- In the web interface, source folders can be chosen from the folders the server shares (read-only browsing, relative paths only), listed, removed and checked at start. A chosen folder can now be imported: its files are copied into the catalog with a progress view and a cancel button, files already in the catalog are skipped and the source stays unchanged.
- The web API can upload, inspect and discard catalog backups in private temporary storage. Preview reports include migration needs and path warnings. Checked backups can be applied with a confirmed password, an automatic recovery backup, crash recovery and a controlled server restart. In the browser, Settings → Maintenance → Back up the catalog has "Restore a backup …": choose the ZIP, enter the password, read the check report (migration, path warnings, ignored settings), confirm with the password again and wait for the server to restart; then sign in again. Needs write access. The Spanish and French texts have not been checked by native speakers.
- In the web interface a folder can be moved to the trash: its right-click menu has "Move to trash …" with the same confirmation as the desktop app. The models go to the trash one by one (large folders in blocks of 200 with a progress line) and can be restored individually; missing folders are created again. Unlike the desktop app, the web interface leaves the folders on the server's disk and only removes their catalog entries.
- The web image now has a health check: `katalog-server health` asks the server's own `/api/health` (exit code 0 or 1), and the Dockerfile `HEALTHCHECK` and the Compose example use it, so `docker ps` shows whether the server is healthy.
- In the web interface a file or folder move can be undone again (toast button and Ctrl+Z), like on the desktop.
- In the web interface the folder list now marks folders that no longer exist on disk (as the desktop app does). The check is bounded, never follows links and skips roots that look unmounted.
- Uploads in the web interface can now be tar archives (tar, tar.gz, tar.bz2, tar.xz, tar.zst) with the same limits as ZIP and 7z; unsafe entries such as links and paths leaving the folder are skipped. RAR stays a desktop feature.
- In the web interface "Save as STL" downloads a binary STL of a 3MF or OBJ model (whole model or one plate), made by the same writer as the desktop app.
- The web server can show STEP files in the 3D view and read their dimensions on "Rescan" when it is built with the `step-preview` feature (Open CASCADE linked dynamically). Each STEP file is read by a separate, limited helper process of the server (memory, CPU time and a time limit; no network and no influence on other processes; it can read only that file and the system libraries and change no file at all), so a damaged file cannot affect the server; at most two run at once, further requests get "try again shortly". The read restriction uses Linux Landlock: where the kernel or the container does not offer it, the server keeps the STEP preview off and says so in its log. Built without the feature, the server reports the preview as unavailable as before.
- "Save as STL" can now write ASCII STL as well as binary. The dialog has a "Format" choice (binary stays the default; ASCII is about 4–5 times larger) that also applies to "each part as its own file" and to plate export; the web download takes `format=ascii` (limited to 250,000 triangles, a quarter of the binary limit, to keep the server's memory use the same).
- The web interface can now compare the catalog with the disk and clean it up (needs write mode and `KATALOG_FILE_OPS=1`): the disk report has a preview and applies the selected new files, missing models and orphaned companion files in blocks of at most 10 rows with a progress line and "Cancel" (it stops after the running block). The server re-checks every row against the disk before it acts. Removing only takes catalog entries out (to the catalog trash) after an explicit confirmation and counts against the daily limit; no file is moved or deleted. Entries it cannot judge (below a link, unreachable root) are listed as "unclear", display only. "Check catalog for problems" works in the web interface with a one-click removal for a fully deleted folder, and "Rename with date" works there too. The optional check after the server start (Settings, off by default, once per start) only reports unless automatic taking over is switched on; then it adds at most 200 new files per start and never removes entries. The Spanish and French texts have not been checked by native speakers.
- A bundle can now hold a single file, and a whole bundle can be moved to another folder: drag it onto a folder or use "Move to" (F6 also works while only the bundle's card is open) (#23, #27).
- On import, the source URL is filled in automatically when a Makerworld file carries a purely numeric model ID (no network access; other ID shapes give no link) (#30).

### Changed

- The web server now logs a warning at start when `KATALOG_TRUSTED_PROXIES` contains a range wider than /24 (IPv4) or /64 (IPv6), and the documentation recommends only the proxy's fixed address (`/32`, IPv6 `/128`) instead of the whole Docker network and no published port 8080 behind a proxy. Anyone who can connect from a trusted range sets `X-Forwarded-For` freely and so bypasses the per-client login lock (only the global limit and the two password checks remain). The lock itself is unchanged.
- The web trash recognizes desktop trash entries and can permanently remove their files and companions. Restoring them remains a desktop action.
- The web image now contains the STEP preview: it is built on Debian trixie with Open CASCADE 7.8.1 from Debian (LGPL 2.1 with the Open CASCADE exception, linked dynamically; license files and source references are in the image under `/usr/share/doc/occt-runtime/`). It needs Linux Landlock, which Docker's default seccomp profile allows; without it the preview stays off and the log says so. The run-time base is now `debian:trixie-slim` instead of distroless, and the download grows from about 17 MB to about 69 MB (sum of the compressed layers). amd64 only for now.
- The web viewer now asks the server whether it can render STEP files before it shows the "no 3D preview" note, so STEP files show their 3D view in an image that has the preview.

- Desktop and web refuse concurrent operation on the same catalog. `KATALOG_LOCK=off` disables the instance lock for SMB/NFS setups managed by the operator.
- On Linux the startup error message (for example "catalog already in use") now also appears when `zenity` is missing: the app falls back to `kdialog` or `xmessage` and always prints the message to stderr.

- The update component was brought up to date, so the update packages are handled by a current archive library. The dependency audit no longer needs exceptions for it.
- Tests now cover the web "What's new" window: no window on the first start, the window after a version change, and a marker that never moves backwards.
- Renaming, moving, trash, folders, companion files, disk comparison, catalog removal, export, source folders and backup restore of the desktop app now run on the same shared core as the web version (#20). Nothing changes visibly: the behaviour was recorded with test scenarios against the old code and matches it byte for byte; the desktop tests now run on Windows and macOS in the CI as well.
- Web server hardening: removing 50 or more catalog entries in one call (and removing a folder that holds entries) asks for the password; imports keep to the tag limit for automatically derived tags; tags, collections and spool images have quotas (5000 tags, 100 per model, 500 collections, 10,000 models per collection, 200 MB of spool images); list calls past a row limit are refused; stored password hashes with excessive Argon2 parameters are refused; the server sends CORP, COOP and Permissions-Policy headers; `KATALOG_BIND` with port 0 is refused. The web server now also needs `KATALOG_TRUSTED_PROXIES` whenever `KATALOG_TRUST_PROXY` is on and refuses to start without a valid list: forwarded headers are believed only from those proxies, and the X-Forwarded-For chain is read from the right.
- The generated first password of the web server is no longer printed in the log: it is written to `web-initial-password.txt` next to the password file (mode 0600), and the log names only the path. The file is removed as soon as the password is changed or a chosen password is set.
- The web printer connection test only answers "not reachable" for every network failure (refused, filtered, reset, not a Moonraker; the detail goes to the server log) and is limited to 10 tests per minute per session (HTTP 429 with a retry hint). The printer network path also refuses the link-local ranges (169.254.0.0/16, fe80::/10) and the server's own port, accepts only real PNG thumbnails, bounds hostname lookups with a time limit, refuses Moonraker history pages with more entries than requested and collects at most 1000 jobs per printer and pass.
- The web image now carries `LICENSE` and `THIRD-PARTY-LICENSES.md` and OCI labels (checked in the image smoke test); the CI workflows run with least privilege and a Dependabot configuration was added; the `cookie` library was updated (RUSTSEC-2026-0594). The texts of the settings counter now say that changes are counted since opening the settings.

### Fixed

- Tar uploads (tar, tar.gz, tar.bz2, tar.xz, tar.zst) can no longer make the server use hundreds of MiB for one entry name: GNU long-name and PAX extension headers above 64 KiB and entry paths above 4096 bytes are rejected before they are buffered ("archive needs more memory than allowed"). Normal long paths and PAX headers still work (#76).
- On the web, several catalogs in one folder no longer clear each other's backup previews at start, backup checks no longer look at source folders outside the shared folders (nor at any file, folder, trash or companion path outside them, except to refuse paths in the protected data folders), and the printer pages share the read limit of the other manager lists (busy answers ask to retry).
- On the web, applying a checked backup now keeps to the same limit as the check: paths in the backup outside the shared folders are no longer looked up on the disk (before, a path on an unreachable network drive could hold up the server while it waited with the catalog locked), and the check and the restore reach the same verdict for the same file.
- Restoring from the web trash recreates missing parent folders and reconnects their catalog entries, including after an interrupted restore. Name conflicts remain errors.
- A file without any displayable geometry (for example a sliced package that only contains G-code) is no longer logged as an error when its preview is requested; it is logged as information.
- The settings search finds the close-to-tray option under the term "Tray" as well.
- The window remembers its size and its maximized state across restarts, and starts maximized under GNOME/Wayland as configured (the window was small there before).
- On the web, after a backup has been restored, imports and the search for new files wait a moment (the message says so, HTTP 409) until the server has filled in the file checksums again; before, an import of the same source folder copied every known file a second time. Renaming or moving files during that time is safe.
- Dragging a file out of the catalog into other programs works on Linux again: Bambu Studio, OrcaSlicer and simple editors now accept the file (the address is percent-encoded correctly, also for names with umlauts, and the data stays available after the mouse is released). Tested with Bambu Studio and OrcaSlicer on GNOME and KDE (Wayland) and with Bambu Studio on KDE X11; see the known limitations (#25).
- In a narrow sidebar the name of a missing folder stays readable and its "missing" badge is shown completely or not at all (#29). The disk comparison labels new folders as "Folder" instead of "File" (#28).
- On the web, "Save as STL" no longer loses the downloaded file silently in the dialog, a server folder import no longer opens the result dialog twice, and the backup download button and its note wrap instead of being clipped. Import progress reads "x of y".

### Known limitations

- On GNOME (Wayland), the window does not get keyboard focus after "Open" in the tray icon's menu: the compositor's focus-stealing prevention blocks it. The order of unminimize, show and set-focus is correct; a fix would need xdg-activation. Click into the window to continue.
- Dragging into OrcaSlicer on GNOME (Wayland): in the test VM OrcaSlicer took no drop from synthetic input (it works on GNOME X11 and KDE); not yet confirmed with a real mouse. If it fails, use an X11 session or the file manager.
- In Settings, the header count and the "Changed" marker compare with the value when Settings was opened, not with the default.
- The window remembers its size and maximized state, not its position: a restored position could leave the title bar off screen after a monitor was removed.
- Dragging out on Linux: if the mouse is released immediately, the drag can still start (about 1 of 3 attempts in the measurement); after a cancel by a GTK3 target the window has frozen in the tests (3 reproductions, not measured again). Both are accepted for 0.19.0.
- Tar uploads: sparse tar archives (GNU sparse) are refused as not supported, and an archive whose PAX `size` record differs from the size in the entry header is reported as damaged.
- Web printer connection test: it only reports "not reachable" and is limited to 10 tests per minute per session; a remaining timing difference of the test is documented and accepted.
- Reverse proxy operators: set `KATALOG_TRUSTED_PROXIES` to the proxy's fixed address or a small fixed proxy subnet (`/32`, IPv6 `/128`) and do not publish port 8080 behind the proxy; every client that can connect from a trusted range can set `X-Forwarded-For` freely and bypass the per-client login lock.
- Web: the per-session write throttle slows down only slightly; a stricter limit follows in 0.19.1 (#90).

## [0.18.7] - 2026-11-22

### Fixed

- "Minimize to tray" works again: closing the window hid it, but the settings close handler then destroyed it and quit the app (version 0.18.5 and later).
- Ctrl+A in the log preview of the problem report now selects only the log text instead of the whole window.

## [0.18.6] - 2026-11-22

### Fixed

- The What’s new window appears again after an update: version 0.18.5 shipped without its bundled release notes, so the window stayed empty and the version marker was not advanced.

## [0.18.5] - 2026-11-22

### Changed

- Desktop interface preferences are stored in `ui-settings.json` in the app data folder, with automatic migration from the WebView and compatible catalog backups. Web preferences remain in each browser’s localStorage, independently of other users, devices and server write permissions; there is no settings migration or server settings file in the web version. Desktop theme, language and density retain a synchronous startup cache; preview crash guards remain local. Other desktop preferences are not mirrored back, so their browser fallback may be outdated.

- Update installation first flushes queued preferences with a short deadline. Forced exit or a timed-out flush may still lose the last change. Startup uses local fallback values after a three-second settings deadline; incompatible schemas retain those local values without backend writes. Authoritative backend snapshots clear absent boot-cache keys. Newer settings schemas remain untouched and write-protected; oversized unknown fields in the current schema no longer block all writes.

- New app icon.

- Consistent wording and accessibility cleanup: "Remove from catalog" keeps the file, "Move to trash" removes it, and "Delete" is left to collections and tags. The slicer action reads "Open in slicer" in German as well ("Im Slicer öffnen"), the disk comparison is called "Sync with disk" everywhere, the header title and the Printer Manager and Material Manager labels are translated, and the help dialog lists F5, F2 and the sidebar keys with a corrected sorting tip. Enter now submits the restock popover, the printer slot popup is a labelled group instead of a menu, the three view buttons report their pressed state, the two copy buttons on a Thingiverse page are told apart for screen readers, and the emojis in the detail panel are gone. The web folder dialogs take their texts from the regular language files.

## [0.18.4] - 2026-11-18

### Changed

- Preview images that versions before 0.16 rendered with the earlier, flatter lighting are rendered again once, so models imported long ago get the same contrast as new ones. This happens once when the catalog next opens in write mode; custom and embedded images are preserved.
- When editing a filament spool, apply nozzle and bed temperatures to every spool in its group with a checkbox enabled by default. Only the four temperature values are copied, including cleared values.

## [0.18.3] - 2026-11-17

### Added

- **White color scheme:** the original light palette is selectable again as “White”, alongside System, Sand, Slate and Dark. Existing Sand settings and the System behavior stay unchanged.
- **What’s new:** after an update, a one-time window presents the bundled release notes in your UI language. Reopen it from Settings → Info → Version and updates or beside Keyboard tips. Startup questions appear one at a time.

## [0.18.2] - 2026-11-17

### Added

- Optional nozzle and bed temperature ranges per filament spool, with validation and nozzle temperatures in the inventory table.

## [0.18.1] - 2026-11-16

### Changed

- **Color schemes: "Light" is now "Sand", and there is a new scheme "Slate":** the former light scheme is replaced by "Sand", a warmer, slightly darker tone with stronger contrast between text, panels and borders. The stored value stays `light`, so an existing "Light" setting simply shows Sand. "Slate" (German "Schiefer") is a new warm mid-dark grey scheme that you can only choose by hand: "System" still follows the operating system between Sand and Dark and never switches to Slate. The choice in Settings is now System, Sand, Slate, Dark. The window background at startup matches each scheme (Sand, Slate, Dark), so no wrong-colored flash appears before the interface loads. An unknown stored color-scheme value now falls back to "System". The new names are in all four languages (de/en/es/fr; Spanish and French were written by the model and not checked by native speakers).

- **Color schemes, contrast:** text on the soft accent background (accent color on accent-soft) now reaches at least 4.5:1 (WCAG AA) in Sand and Slate; the automated contrast test checks this pair.

## [0.18.0] - 2026-11-14

### Added

- **Printer Manager:** new Bambu AMS 3H template (9 slots, for the Bambu Lab H3C).

- The details panel (models and bundles) can be resized at its left edge with the mouse or keyboard; its width is remembered.

- **STEP parts (stage A):** a STEP file with several bodies is now split into one mesh per body instead of one mesh for the whole file; the splitting rules live outside the STEP feature and are covered by the standard tests. In the viewer of a cataloged STEP file a collapsible "Parts (n)" list appears: a checkbox per part shows or hides it, hovering or focusing a row tints that part in the picture, the name selects it and shows its size, "Show all" brings everything back, and the arrow keys move between the checkboxes (a screen reader hears "Part 3 of 12, shown"). The same list offers "Save Part n as STL", "Save shown parts as STL" and "Save each part as its own file …"; the last one asks for a folder and writes files named `<name>_Teil<N>.stl` without overwriting anything. All of it uses the existing `export_model_as_stl` command with the scopes `parts` and the new `eachPart`; no new command and no change to the database. Files with more than 256 bodies show the 256th entry as one collective part "Further parts". A file with a single body, files opened from outside the catalog and the small preview show no list. The STEP code itself (OCCT) is not built in the automated tests and was only compiled and read, not run, for this change. New texts in German, English, Spanish and French (Spanish and French were written by the model and not checked by native speakers).
- **Dragging into other programs (experimental, not accepted on any system):** the opt-in switch remains off by default. Cards, list rows and the detail page now offer a drag handle for 3MF/STL/OBJ, including selected files; STEP points to STL export. Native dragging ignores drops into the catalog window. Each drag gets separate temporary copies under a private app/instance directory; a later drag does not delete earlier copies. A click alone does not start copying; moving more than four pixels with the left button held starts the drag. Startup and exit collect only orphaned, unlocked own instance folders older than the shared 24-hour retention limit, with preview and normal apps separated. No three-system slicer probe has passed: before release the owner must accept Windows/macOS/Linux (X11 and Wayland) results, or remove/hide this feature. See `docs/ABNAHME-0180.md`. No database change.
- **Slicer reports (groundwork):** a slicer can now tell the program about a finished file: `<program> --report-sliced <file>` (as a post-processing script of PrusaSlicer, SuperSlicer, OrcaSlicer, Bambu Studio or Creality Print; the slicer appends the path, and the final file name is taken from `SLIC3R_PP_OUTPUT_NAME`). The call opens no window and no database: it reads the file the same limited way as the G-code reader (nothing is executed), writes one small note (at most 64 KiB, atomically, readable only by you) into the folder `slicer-inbox` of the app data and ends at once, while the program is open or closed. The program takes the notes over at its start, when it is started a second time, and when the window asks; they land in a new table `slicer_reports` (database step 63), the same file reported twice counts once, notes older than 30 days or beyond 200 are dropped, and a symbolic link or damaged note is ignored. Every note is treated as untrusted: the path in it is shown but never opened before you decide. Nothing is imported, moved or assigned by itself. A failed call leaves one line of reason that Settings shows.
- **Slicer reports (interface):** Settings → Slicers & services has a switch "Report sliced files automatically" (off by default) with one copyable command line per slicer, a two-step instruction, a test report and the warning "The program path has changed" with "Create command lines again" (an AppImage is recognised by the file you started). A notice and the list "New slicer files" show each report with name, time, weight, material, slicer, path and the suggested catalog model, marked sure or unsure (the existing name matching). "Assign" remembers the link, "Choose another model" and "Dismiss" are there too, and "Also add to the catalog (moves the file)" is a separate tick with a warning. The printer connection prefers a confirmed report over guessing from the name, and G-code or resin entries of the catalog are no longer candidates for a print, so a print can no longer be booked to the G-code entry instead of the model. Backups carry the reports and check them on restore. New texts in German, English, Spanish and French (the Spanish and French texts are machine-made and not yet checked by native speakers). Desktop only; not checked with real slicers yet.
- **Print statistics (interface):** the printer manager now has a "Statistics" card below the printer's details. Choose "All printers" or one printer and the period (30 days, 12 months, all). It shows the number of prints with succeeded / cancelled / failed, the success rate, total print time and filament in grams (confirmed prints only, with the number of prints without grams), prints per month (per 5 days for 30 days) as bars with an equivalent table (switch "Chart / Table"), the failure reasons (your own reason and what the printer reported, with "No reason given" as its own row), grams per material and, for all printers, a table per printer. The card says since when prints are counted (the first printer connection), points out when only the newest 5000 prints are included, shows an empty state with a pointer to the connection, and in the web version says that the server does not query printers. States are told apart by label and pattern, not by colour alone; chart and table are reachable by keyboard and a screen reader hears the result after each change. Months and days follow the computer's time zone. New texts in German, English, Spanish and French (Spanish and French were written by the model and not checked by native speakers). No new command and no change to the database.
- **Print statistics, groundwork:** the new read command `get_print_statistics` returns the print rows of all printers (or one) for the coming statistics view: every state, newest first, at most 5000 rows with a flag when more exist, grams only for confirmed prints, plus the start of the earliest printer connection. It is read-only and also available in the web version (which shows only what the database already holds). Nothing visible changes yet.
- **Bundles on the catalog cards (interface, first step):** a bundle of variants or parts can be shown as one card in the grid, in the list and in the folder views. The card has the size of a single card, shows the number ("3 variants", "3 parts · 1 of 3 printed", "2 of 3 variants" when a filter hides a member) and the title model's picture; in the list an arrow button unfolds the members. Clicking opens the title model; the checkbox selects all members. The search also finds a bundle by its name, and the cards are sorted among the files (by bundle name, summed size, earliest import and so on). The new switch "Show bundles as one card" in the filter bar is **on** by default and appears once a bundle exists (without bundles nothing changes); with it off every file keeps its own card, marked "Part of ...". The choice is remembered. In the trash a file says "was part of bundle ...", also in its detail panel. Tool views and collections list files only. The Spanish and French texts have not been checked by native speakers.
- **Bundles, create and dissolve (interface):** selected files can now be bundled: in the selection bar's "More" menu (and the right-click menu of a file) "Bundle …" opens a dialog for the name (pre-filled with the title model's name), the kind (variants or parts), the order (drag the grip, or use the arrow buttons or the arrow keys on the grip), a label for each member and the title model; "Add to bundle …" appends the selection to an existing bundle, "Edit bundle …" changes name, kind, order and labels of a selected bundle, and "Remove from bundle" takes files out (a bundle left with one model is dissolved). A file that is in another bundle switches only after you confirm it; identical files are marked. "Dissolve bundle" keeps all files and offers "Undo" (also Ctrl+Z), which restores name, kind, order and labels. Delete on a whole bundle card asks first: "Only dissolve the bundle" (preselected) or "Move all n models to the trash". The right-click menu of a bundle card works on all its members ("Mark all 3 as printed", queue, favorites). Screen readers hear "2 bundles, 7 models selected". Not in this step: suggestions, dragging whole bundles. The Spanish and French texts have not been checked by native speakers.
- **Bundle panel and detail page (interface):** clicking a bundle card now opens a bundle panel on the right instead of the title model's panel: the picture, name and kind, a list of all members (label, file name, type, size, print time, print status; a click opens that member's detail page), the combined values (size, tags as the union of all members, "mixed" when the licenses differ, "x of y printed"; for parts also volume, print time, weight and material as sums, marked "at least" when a member lacks the value; for variants time and weight stay with each variant) and "Apply to all n members": mark as printed or not printed, favorite, add a tag, set the license. "Add to queue …" asks "Which variant?" for variants (the card's right-click menu offers the same) and queues all parts at once. Tags, license and the rest stay with each file; the bundle stores nothing of it. The detail page of a file in a bundle shows a switch between the variants, or a parts list with the totals, and a "Bundle" section with jump rows, "Edit bundle …" and "Remove from bundle"; focus lands on the open entry after a switch. In the web version the same views are read-only unless the session may edit. The web version's own "Move to trash" button now asks the bundle delete choice first, like the desktop Delete button. The Spanish and French texts have not been checked by native speakers.
- **Bundle suggestions (interface):** the app now points out files that probably belong together, but never bundles anything by itself. Two signals count: files of one platform model (for example MakerWorld) with different profile ids are offered as variants; files with the same name stem in the same folder (endings such as "Part 1", "_v2", "(2)" or closing digits are ignored) are offered with the kind left open. After an import or a catalog sync a quiet notice ("n suggestions for bundling found") appears with "View" and "Later"; the entry "Bundle suggestions" in the sidebar's tools section opens the same dialog at any time. The dialog shows each group with its reason, the files, a name and a kind (required for similar names, which are not ticked at first); "Bundle selected" creates the ticked bundles. "Do not suggest" hides a group for good (listed under "No longer suggested" with "Suggest again"), and a switch turns the notice after import and sync off. Both choices are kept only in this browser or app profile, not in the catalog. Not offered where the session may not edit. The Spanish and French texts have not been checked by native speakers.
- **Error messages in your language:** more messages now appear in the chosen language (German, English, Spanish, French): slicer path and model file checks, extracting archives into an unapproved or missing folder, opening a non-web address, the outdated log preview, a missing or not yet downloaded update, too many files in the rename by date, and invalid names in a backup. The Spanish and French texts have not been checked by native speakers.
- **Open with, view only:** a model file that the system hands to the app and that is not in the catalog now opens a dialog "View only" with the 3D view, the name and the size; the file is neither changed nor moved. "Add to catalog" starts the normal import (the same job as a dropped file, into the selected folder) and is switched off while an import runs. Several files open a list that says how many are already cataloged and imports only the new ones; a single cataloged file opens its detail page. The program still receives such files only from the command line or a second start; the file association follows. New texts in German, English, Spanish and French (Spanish and French were written by the model and not checked by native speakers).
- **Open with, file association:** the installer now announces the app as an additional program ("Open with") for `.3mf`, `.stl`, `.obj`, `.step` and `.stp` files, as viewer with the lowest rank, so it never takes over as the default program; the Preview variant announces the same types under its own name. The user guide explains how to set the default program on Windows, macOS and Linux (the AppImage registers nothing by itself). Not tested on Windows and macOS: only the configuration and a test of the file list exist.
- **Open with, groundwork:** model files passed to the app (command line, a second start while the app runs, the macOS "Open with" event) are now collected by the backend and passed to the window as requests: already cataloged files (found by path or content hash) as catalog hits, all others as view-only sources identified by an id instead of a path. The second start still only brings the window forward. The view-only dialog and the file association follow in later steps, so nothing visible changes yet.
- **G-code files (first step):** `.gcode` and `.bgcode` files can be added to the catalog as entries of their own file type, one by one (Import, Files, or dropped), and are found again by rescan and duplicate check. They are never taken in by a folder, archive or source folder run, and an archive with a model plus a G-code file still hands its pictures to the model. The catalog database gets schema version 56 (the two new file types `gcode` and `resin`); a backup that holds G-code entries cannot be restored by an older version.
- **G-code print data:** for `.gcode` (text) and `.bgcode` (binary) files the app now reads what the slicer wrote into the file: estimated print time, filament use per filament (length and weight), layer height, nozzle diameter, nozzle and bed temperature, filament types and colors, target printer, slicer name and version, and the preview picture (PNG). Seen in output of PrusaSlicer (text and binary), OrcaSlicer, Bambu Studio, Creality Print and CuraEngine. Only the first and the last 256 KiB of a text file are read, never the whole file. Nothing is calculated or guessed: values the slicer did not write, or placeholders (Cura writes `;TIME:6666` and `;Filament used: 0m` until its interface fills them in), stay unknown, and a file without a slicer line is marked "not recognized". Previews in JPG or QOI format are not shown. A damaged binary file is marked as unreadable and keeps its entry. "Rescan metadata" reads the values for entries added earlier; entries without values count as "not read yet". The Spanish and French error texts have not been checked by native speakers.
- **G-code in the catalog (interface):** `.gcode` and `.bgcode` entries now have their own look. The card shows a "G-Code" or "bgcode" badge, the embedded preview picture if the file has one (otherwise a quiet placeholder "No preview") and print time, weight and material as far as the file states them. The detail view and the panel show the "Print data (from slicer)" card instead of the 3D viewer, with a note "No 3D preview for G-code"; there is no "Open in slicer", no size or fit-to-bed section and no 3D snapshot for them. A file without slicer information is marked "No print data recognised" (never "not sliced"). The filter bar gets "File type: All, Models, G-code" as soon as the catalog holds G-code. "Is there enough filament?" works on the usage of a G-code file like on a 3MF. If a file only states lengths and no weight (CuraEngine), the card says "Length known, weight unknown"; there is no weight, no cost and no filament check for it. Cubic centimetres are not shown. The Spanish and French texts of this feature have not been checked by native speakers.
- **Print data from 3MF files:** the detail view has a new card "Print data (from slicer)". For sliced files it shows weight, material and filament usage per plate, plus the total of all plates, and the print time per plate and in total where the file states it. Shared settings are target printer, bed type, layer height and nozzle diameter; bed and nozzle temperature appear only where the file gives them (the file kinds supported so far, from Bambu Studio, OrcaSlicer and Creality Print, contain no temperatures). A value the file does not give is shown as a dash with the note "Not found in the file"; nothing is estimated by the app. The card also appears in the compact detail panel, with a plate selector when the file has several plates.
- **Print data:** the card tells four cases apart by the content of the file: print data present; "No print data" (a chip on the card: the file has no slicer results, for example a project that was saved without slicing); "No slicer print data recognised."; and "The slicer data of this file could not be read." For a file without print data the card still shows the project settings (target printer, bed type, layer height, nozzle) when the file has them. A file imported before this feature shows that its print data has not been read yet.
- **PrusaSlicer projects:** a PrusaSlicer 3MF project that was saved without slicing is now recognised. Its card shows "No print data" and the project settings (printer model, layer height, nozzle); the bed type is not stated in such files and shows a dash, and no temperatures or print time are shown. Because the reading changed, files read earlier count as "not read yet": use "Read all unread 3MF files" in the settings, or select them and use "Read print data" in the "More" menu.
- **Read print data afterwards:** "Rescan metadata" reads the new values for a single model. In Settings, Catalog, "Read print data" with "Read all unread files" reads every 3MF or G-code file that was not read yet (3MF sliced or not, from any slicer), and the selection bar has "Read print data" in its "More" menu for the selected files. The read shows its progress, can be cancelled (it stops after the current file and keeps what was read), pauses while an import is running and reports files that could not be read. The files themselves are never changed.
- **Filter by print data:** the filter bar has five new buttons, **Target printer**, **Nozzle**, **Layer height**, **Print time** (in steps) and **Color** (any or all of the chosen colors), each with the values found in the catalog and the number of files without that value. A file that lacks the value of an active filter is neither a match nor a non-match: a line above the models says how many are hidden, offers to show them (marked "Value missing") and, when some of them were never read, how many and a button to the place where they can be read. While such a filter is active, the cards show target printer, print time, layer height, nozzle and color dots. A missing value is never shown as 0. Colors are read from the sliced filaments and, for Bambu and Orca projects without slice data, from the project; PrusaSlicer files have none yet.
- **Plate overview:** a dialog that lists every plate of a 3MF file with name, objects, print time and weight, as a table or tiles, optionally with the plate pictures and with a total that says "at least" when a plate lacks a value. It opens from the print data card, the context menu and, while a print data filter is active, from the cards. The object count and the pictures are read from the file when it opens; if the file is missing, the catalog values stay.
- **Duplicates:** the sidebar view "Duplicates" now shows the duplicates as groups. You choose one entry to keep per group (the oldest by default, with buttons for the oldest or newest of every group), and "Remove deselected …" puts the others in the app trash after a confirmation. Tags and print log of the removed models are not transferred to the kept one. The view ignores the filters of the catalog view.
- **Update notice:** after an update, or after a manual install that upgraded the catalog database, a dialog tells you once what happened and how to go back: the version and database schema before and after, the name, date and size of the backup copy, the folder it is in (with a button to open it), a button to download the previous version where it is known, and the steps to put the copy back. It also says what going back costs (entries and changes since the update are lost). If the backup could not be made, the dialog says so and gives no steps. In the container version it only names the backup file and its folder. The app does not restore the copy itself. "Understood" or Escape closes it for this version and schema. The Spanish and French texts of this dialog have not been checked by native speakers.
- **Drop onto a folder:** files and folders dragged from the file manager onto a folder in the sidebar are moved into that folder (like "Import, Files"); a dropped folder becomes a subfolder with its structure. The folder under the pointer is framed and says where the files go. A missing folder and the catalog folder itself are no targets: nothing is imported, a message says why. Dropped beside the tree, files stay where they are, as before. Archives in such a drop suggest the folder for extraction. The Spanish and French texts have not been checked by native speakers.
- **Disk sync, copies:** copies of models that are already in the catalog stay unticked in the sync dialog, as before. What you do not tick is now remembered (path and size) and is no longer offered or read again at the next sync, which saves time with large files; the message after applying names how many copies were remembered. A remembered copy is offered again when its original is gone from the catalog or the file changes its size. In Settings, Disk sync, "N remembered copies" opens the list (with the model each is a copy of) and "Reset" forgets them all. Applying is now also possible with nothing ticked when copies are listed; that is how you decline them. A backup restore checks the new table like the other lists.
- **Save as STL:** 3MF, OBJ and STEP models can be saved as a binary STL, from the right-click menu of a model, the detail page and the detail panel (not for STL files, not in the web version, not in a container). A dialog lets you choose everything or one plate of a 3MF with several plates, and says that colors and materials are not stored in STL and that positions follow the build plate. The save dialog suggests the folder of the model; if that folder is gone, the one used last. An existing file is never overwritten, even if you confirm it in the system dialog, and the model itself is never the target. Nothing is moved and nothing is added to the catalog; if the file lands in the catalog folder, the message points to "Sync with disk". STEP needs a build with the STEP preview, otherwise the entry is shown disabled with a hint. Choosing single parts and one file per part follows with the parts list. Spanish and French texts were written by the model, not checked by native speakers.
- **Thingiverse search (experimental):** an optional area "Thingiverse" in the bar on the left, off by default (Settings → Slicers & services → Thingiverse; switching it on shows a dialog about what is sent where). You enter an API key of your own (the program contains none and there is no server of ours); it is checked with one request, stored on this computer only and never shown again (only a mask with the last four characters). The area searches Thingiverse on request (never while typing), shows hits with preview and author (Thingiverse only knows the license in the detail view, so the hit list says "License: see details"), a detail page (large image, license, description as plain text, tags for viewing) and the buttons "Open on Thingiverse" and "Copy link". It never downloads files and never writes into the catalog or to Thingiverse; results and preview images stay in memory for ten minutes at most. The app limits itself to one request per second and 60 per five minutes, keeps an approximate daily count (warning from 800, stop at 1000) and shows a clear banner for each failure (no connection, key refused, blocked by Thingiverse's protection service, too many requests with a countdown, daily allowance used up, model gone). Desktop and the desktop container only, not the web version. Experimental: it is not yet confirmed that Thingiverse permits this use. The interface was tested against the real service on 4 November 2026 (user, search, detail, images). The Spanish and French texts were written by the model, not checked by native speakers.
- **Closing the window:** Settings, General has a new choice "When the window is closed": "Quit the program" (the default, as before) or "Minimize to the notification area" (on macOS: the menu bar). With the second choice, closing the window only hides it; imports and the printer connection keep running, and the icon opens the window again (menu: Open, Quit; starting the program a second time also brings it back). Nothing changes unless you choose it. If the icon cannot be created, the program quits on close as before and Settings says so; the app does not try again until the next start. On Linux the icon needs support from the desktop (for example the AppIndicator extension on GNOME), which the settings page notes; without it the hidden window is only reachable by starting the program again, then switch back to "Quit". Not offered in the container version or the web version. The menu texts follow the interface language. The Spanish and French texts were written by the model, not checked by native speakers.
- **Windows installer (NSIS), preview only:** release candidates (pre-release versions) and test versions now also contain a second Windows installer, `…-Windows-x64-Setup.exe`, next to the MSI. It installs for the current user without administrator rights, offers the languages German, English, Spanish and French, and its uninstaller has a box "Delete the application data", off by default (the catalog database is only removed if you tick it; model files are never touched). The MSI stays as it is, an installed MSI is still updated by the MSI, and stable releases remain MSI only for now. Before switching between MSI and NSIS in either direction, uninstall the other variant under Windows Settings → Apps; parallel installation can create two entries without a warning. Silent NSIS setup (`/S`) does not delete user data. Windows displays the MSI version of preview `0.18.0-2` as `0.18.0.2`. The Windows VM test confirmed installation, launch and silent uninstallation; interactive data deletion and updates remain unverified. NSIS uninstallation now removes its own saved installation-path registry key so a later MSI does not reuse that path. Preview file-association names and descriptions now carry “(Preview)” to separate them from normal builds; the fixes still need a Windows build and VM retest. Also: the Linux build now looks into the finished AppImage for the tray library and writes the result to the log as a warning (the build never fails because of it). The Spanish and French installer texts come from the installer's own language files.
- **Bundles, groundwork (not visible yet):** the program can now store bundles of models (variants of one model, or the parts of a multi-part model). Seven new commands read the list and create, rename, change the kind of, fill, empty, label and dissolve a bundle, in the desktop program and in the web version (there with the right to edit metadata). The interface does not use them yet. Bundling only groups catalog entries: it never moves, renames or deletes a file, and tags, license and print status stay with each model. The new error messages are available in German, English, Spanish and French; the Spanish and French texts have not been checked by native speakers.
- **Printer connection, API key (Klipper/Moonraker):** a printer that asks for a login can now be connected: the field "API key" in the printer's connection (Printer Manager) is active. It is sent to the printer as the header `X-Api-Key` with every request and only to the address you entered. After saving, the field stays empty and shows "Key saved" with "Replace" and "Remove"; the key itself is never shown again. It is stored in the catalog database on this computer only and is removed from every backup ZIP, update copy and the catalog sent to the web version; after restoring a backup you enter it again. A changed address does not take the old key along. A printer that answers "Login required" now points to the key field, and a refused key shows "The API key was rejected" and pauses the connection until you test again. The button "Sync now" is now called "Connect now". The key goes unencrypted through your home network. Catalog database: schema 59 (one new column); catalogs written by this development build cannot be opened by older versions. Spanish and French texts were written by the model and not checked by native speakers.
- **Printer connection, prints without usage and older history (Klipper/Moonraker):** a print that used no filament (cancelled right at the start, printer shut down before it extruded) was dropped so far; it is now taken over as history, marked "no usage" in the printer's list, and never offered for deduction. The button "Include older history" in the printer's connection takes over the prints from before the connection (the last 2000 at most) in the same way, so later statistics can count them; nothing of it is deducted or offered. Prints with usage behave as before. The database gets three columns for this (schema 61): the reason of an early end and a note, which come with the next step, and the mark "closed by the program"; backups check them. Texts in German, English, Spanish and French.
- **Printer history: result and reason of a print that ended early:** in the "New prints" dialog every cancelled or failed print has an optional field "Reason" (nine reasons such as adhesion, nozzle clogged, filament, power or network outage, or "Other" with a short note of up to 200 characters). Nothing is preselected and nothing is required; the reason is saved just before you confirm or ignore the print. The printer's list of recent prints gets the columns "Result" (succeeded, cancelled, failed; a printer error or an interruption is named next to "failed", any other status is shown with the text the printer sent) and "Reason", and a pencil button sets, changes or clears the reason afterwards, for every state of the print (desktop app only; the web version only shows it). The status the printer reported is in the tooltip and read out by screen readers. A reason set by you overrides the grouping: "stopped on purpose" stays cancelled, every other reason counts as failed. Prints the program closed itself are marked "no usage" or "older history", and a note says they do not count towards the limit of 500 open prints. A long history scrolls inside its card and is shown 100 rows at a time. New command `set_printer_job_failure` (desktop only, like confirming); no database change. The Spanish and French texts were written by the model and have not been checked by native speakers.
- **What do you print with?:** a new choice between Filament, Resin and Both. A new installation asks once on the first start; an existing installation only gets a small notice ("Choose now" or "Close") and keeps showing everything until you choose. You can change it any time in Settings, General. With Filament the resin switch and the resin printers are hidden; with Resin the stock shows resin only, the spool check ("Is there enough filament?") and the cost estimate are hidden; Both is as before and the default. Nothing is deleted: hidden data stays in the catalog and returns when you change the choice. The browser version shows the choice but changes it only in the desktop app.
- **Companion files, more formats:** besides pictures, PDF and text, a model can now keep FreeCAD files (`.fcstd`), OpenSCAD (`.scad`), DXF, CSV, Word (`.docx`) and OpenDocument text (`.odt`) as companion files, added with "Add …" in the app or uploaded in the web version. These files are stored and handed back, never opened by the program: the app offers "Show in file manager" instead of "Open", and the web version offers the download (always as an opaque attachment). The content must match the extension (a ZIP container for `.fcstd`, `.docx` and `.odt`, valid text for the others); STEP, SVG, archives, macro formats and scripts stay refused. **Changed behavior:** when an archive is imported, files of these formats inside it used to be left in the extracted folder and are now taken over as companion files of the model if they pass the same rules (the summary counts them as assigned). The catalog database moves to schema 60 on the first start of this version (one table is rebuilt, all entries stay); a server or Docker web build must be started from the same version. "Show in file manager" for all companion files now selects the file itself.
- **Resin files in the catalog:** resin slicer files (`.ctb`, `.cbddlp`, `.goo`, `.pwmx`, `.pwms`, `.sl1`) can be added to the catalog as entries of their own file type, one by one (Import, Files, or dropped), and are found again by rescan and duplicate check; a folder, archive or source-folder run does not take them in by itself, and project files of resin slicers (`.lys`, `.chitubox`, `.voxl`) are not taken in at all. Nothing of their content is read: the entry has name, size, folder, tags, notes and the trash like any other file. The card shows the ending as a badge ("CTB", "GOO" …) on a placeholder; the detail page and panel say "Resin files are only catalogued so far" instead of a 3D view and offer no "Open in slicer", size or fit data. The file type filter gets "Resin", and "Fits on printer" lists only the printers that the chosen print technology shows. In the web version these files can be uploaded; an `.sl1` must be a ZIP container, the other endings only have to be no executable or script, and none of them is ever opened or unpacked. Print time, layer height and preview images of resin files follow later. The Spanish and French texts of this feature have not been checked by native speakers.
- **Printer Manager, new unit type "Bambu AMS 2 Pro":** the unit list of a printer now offers "Bambu AMS 2 Pro" next to AMS, AMS lite and the others (4 slots, counted 0 to 3 together with the other AMS units, at most four per printer). The catalog gets a small update for this (schema step 62); **no existing unit is converted**, because the program cannot know whether you own an AMS or an AMS 2 Pro. Who has an AMS 2 Pro opens the unit with "Edit" and picks the new field "Type": it works only between AMS, AMS lite and AMS 2 Pro, and slots, loaded spools and the name stay as they are (the name can be changed in the same dialog). The same works in the web version (command `update_unit`, still in the class of the other unit changes). This is bookkeeping only: the program still does not talk to Bambu printers. A backup that contains an AMS 2 Pro unit cannot be restored by an older version of the program. The Spanish and French texts have not been checked by native speakers.

### Changed

- Cards can now be dragged straight out of the window into a slicer, file manager or the desktop when "Drag files out of the catalog" is on; the separate drag handles on cards and in the list are gone (the detail page keeps its handle). Linux: dropping into Bambu Studio, OrcaSlicer and text editors now works, also for names with spaces or umlauts.

- The drag-out handle now has its own arrow-out-of-a-frame icon and tooltip; both card drag grips have explanatory tooltips.

- **Settings, width and wrapping:** the panel is 480 px wide when docked from 1280 px window width and 440 px from 1000 to 1279 px. Below 1000 px, it lies over the view (480 px, at most the free width minus 32 px; below 600 px over the full width); on the detail page and in the other main views it always does. The rule lives in one place (`src/lib/settingsLayout.ts`); the settings have their own style classes, the detail panel's shared overlay is unchanged. Inner padding is 20 px, 16 px below 600 px. Buttons grow with multi-line labels instead of having a fixed height, button pairs stack when they do not fit side by side, and the catalog folder and slicer paths wrap and can be selected instead of ending in an ellipsis. The five tabs wrap onto a second row when they do not fit.

- **Settings, operation by keyboard and screen reader:** removing a slicer from the list is now a real button named "Remove <slicer> from the slicer list" (it was a click-only icon before), and the default slicer is chosen with a radio group "Default slicer" with one named option per slicer. After a removal the focus moves to the next entry, or to the add button when the last one went. Color scheme, display density, model preview, detail panel and language are now named radio groups (arrow keys switch, the selection also shows a check mark, not only a color); the old "Preferred view" is now called "Model preview". The click areas of the slicer list are at least 32 x 32 px (44 px with a touch pointer). The switch component can now point to an explanatory text for screen readers.
- **Settings, reliable states:** a setting that is still loading now says "Loading setting …", and one that cannot be read shows "The setting could not be loaded." with a "Reload" button instead of silently disappearing or showing a guessed value (Thingiverse, window closing, start menu, automatic tagging, slicer reports, verbose logging, dragging into other programs, the version in the web build). While a change is written the switch is locked and "Saving change …" appears; a failed write is announced as an alert. The dragging switch can no longer start several writes at once. The block list of automatic tags is no longer dimmed while automatic tagging is off, and a note says it can still be edited. Error text uses the error colour everywhere.
- **Settings, dragging into other programs easier to find:** the experimental switch now sits in its own section "Passing files on" (with an "Experimental" label) at the top of Settings → Slicers & services, with a help text on what is handed over. Under Windows a fixed note is shown, also while the switch is off: a slicer running as administrator blocks dropping from the normally started program, so start it without administrator rights; "Dropping does not work?" unfolds a five-step guide. The old sentence "not yet accepted on any system" is replaced by "Experimental: whether dropping works depends on the operating system and the target program." It stays one switch. New texts in German, English, Spanish and French (Spanish and French written by the model, not checked by native speakers). The manual lists the switch.

- **Settings, new structure:** Settings now has five tabs in the order General, Catalog, Slicers & services, Maintenance and Info (the browser version has no "Slicers & services"; in the container that tab says "Local slicers and file handover are not available in the container." and offers printers and Thingiverse). Each tab is divided into titled sections: General has Appearance, Language, Controls, Printing method and App behavior (browser: Printers instead of App behavior); Catalog has Storage location, Source folders, On import, Sync the catalog folder, Automatic tags and Print data; Slicers & services has Passing files on, Installed slicers, Messages from the slicer, Printers and Thingiverse (the two experimental areas carry an "Experimental" badge); Maintenance has Check the catalog, Back up and restore and Reset the catalog (set apart in red; the browser has only "Back up the catalog"); Info has Version and updates, Preview versions, Help and troubleshooting, App data and logs and About the app. "Keyboard shortcuts and tips" moved from Info to Controls, the printers pointer to Slicers & services, the preview-version switch from the update box to its own section. Panel title is a level-2 heading, sections are level-3 headings, and the capitalized small headings are gone. Under Storage location "Hand files over to other programs →" jumps to the drag-out section. Switches keep their behavior; only their place changed. New texts in German, English, Spanish and French (Spanish and French written by the model and not checked by native speakers).
- **Settings, direct entries and focus:** places in the app that point into the settings now name a section: the source-folder check without folders opens Catalog → Source folders, "open in slicer" without a slicer opens Slicers & services → Installed slicers, the Thingiverse area opens Thingiverse, the print-data notice opens Print data, and the print-method reminder opens Printing method. The panel switches to the right tab, scrolls to the section and puts the focus on its heading. Opened normally, the panel shows the tab used last in this session (General the first time); every tab starts at its top; closing returns the focus to what opened it. Laid over a view (no room beside the catalog) the settings now behave as a modal window: focus stays inside, the background cannot be used, and Escape closes a confirmation first and then the settings.
- **Settings, clearer words:** each verb now means one thing. "Check" finds problems ("Check for missing files and duplicates …"), "Sync" compares the file system with the catalog ("Sync catalog folders at start"), "Search" looks for new files in source folders ("Look for new files at start", "Search source folders for new files") and "Reset" is only used for resetting the whole catalog. The two "offer again" buttons say what they do ("Offer remembered copies again", "Offer declined files again") and add that the files come back at the next sync or source folder search; the buttons of the backup are "Back up catalog …", "Restore catalog from backup …" (with the confirmation "Replace catalog") and, in the browser, "Download catalog backup". "Read missing print data", "Receive reports of sliced files", "Change location …" and "Add slicer …" follow, and the user guide now uses the same names. In Spanish the slicer is "laminador" throughout the settings.
- **Settings, one pattern for on/off:** single-key shortcuts, sync at start, the source folder search at start and the prerelease versions are switches like the other on/off settings; the prerelease switch still moves only after the warning is confirmed. Each switch is tied to its explanation, so "Take over new files and detected renames automatically" says at the switch that it needs the sync at start.
- **Settings, shorter notes:** the long notes about remembered copies, the web backup and a failed download are now short visible texts with expandable details ("How are copies recognised?", "Requirements for restoring", "Download failed?"). The browser backup writes out "Another download is possible after 30 seconds." during its pause and does not claim that a backup was created. The Thingiverse key note appears where a backup is restored instead of in the normal settings.
- **Settings, browser and container:** without write access the page now says "You only have read access to this catalog." next to the locked controls instead of only in a tooltip; the print method shows as an information line in the browser, and in the container the catalog path is marked as a path inside the container.
- **Settings, blocked tags:** the message "The blocked tags could not be loaded." is now red, announced by screen readers and has a "Reload" button.

- **Web file names:** new names reject the Windows device names `CONIN$` and `CONOUT$`, including extensions and case variants. Generated trash names replace trailing dots and spaces with underscores, also for companion files.

- **Review preparation:** local scripts generate a four-language translation review sheet and a read-only tag inventory from an owner-provided catalog copy. No new tag translations are added without that copy and owner review. ES/FR review remains pending. Existing alias merging can discard alias colors; back up before any future dictionary expansion. Web operator notes now cover initial-password logs and hard-link limits.

- **Printer connection, more robust (Klipper/Moonraker):** the connection now tells apart why a printer does not answer (too slow, connection refused, connection broken off, Moonraker restarting after a proxy error) instead of one "not reachable". A request that failed in a way that usually passes is repeated up to twice within the same check, one printer may take 45 seconds at most (a history page 10, the first request 5), and up to four printers are asked side by side instead of one after the other. A printer that is switched off no longer shows a red error: it first shows "Reconnecting" (grey), then "Not reachable since ...", and only after 24 hours without success an error; problems you have to fix (login, history switched off, address) stay red at once. After repeated failures the printer is asked less often (every 10 minutes after two failures, every 30 minutes after four); "Connect now" and a successful connection test skip the wait. Four new error texts (de/en/es/fr; Spanish and French were written by the model and not checked by native speakers). Catalog database: schema 58 (two new columns for the failure counter, slot 57 is reserved); catalogs written by this development build cannot be opened by older versions. A restored backup starts with the counter reset.
- **Detail view:** the former "Filament usage" block is part of the new "Print data" card (material, filament usage per plate, material cost check). The hint "No usage given." now appears only when the file has no slicer data and its print data has not been read.
- **Rescan metadata:** reading a file no longer holds up the app for other actions while the file is being read.
- **Backup:** restoring a backup now also checks the new print data tables; a backup with damaged print data is rejected with a message instead of being restored.
- **Backups and exports:** the Thingiverse key is never part of a backup ZIP, an update backup copy or the catalog handed to the web version; a key found in a backup that is restored is ignored, and the key of this computer (with the switch) is kept when a backup is restored; the restore dialog and the Thingiverse settings say so.
- **Catalog database:** the catalog database gets two new tables for print data (schema version 53, and one more column for the filament colors in version 54) and a table for the remembered copies of the disk sync (version 55); older catalogs are upgraded automatically (a copy is saved first). The web server needs a catalog that the desktop app has upgraded first, so start the desktop app once after the update.
- The Spanish and French texts of this feature have not been checked by native speakers.
- **Catalog database, bundles:** the catalog database gets two new tables for bundles of models (variants of one model, or the parts of a multi-part model; schema version 57). They are empty and unused until the bundle feature follows; no existing table is changed and no file is touched. A bundle that falls below two models (a model deleted for good, removed from the catalog, a folder or the whole catalog removed) is dissolved with it. Restoring a backup checks the new tables too. As with every schema step, a version that does not know the tables cannot open the upgraded catalog: the copy made before the upgrade is the way back.
- **Web version, messages:** the messages of the web server (sign-in, password change, downloads, "Open in slicer", busy and error answers) now follow the interface language instead of always appearing in German. Server errors no longer carry texts from the database or the operating system, and a download of a file that is no longer on disk answers with "File not found" instead of a system message.
- **Web version, messages (rest):** rejected input of the web version (invalid color, amount, count, name too long, unknown entry, tag and printer checks, too many IDs, files that are too large or of an unsupported type, comparison with the disk) now also follows the interface language. The same checks on the desktop show their messages in all languages as well.
- The Spanish and French texts of these messages have not been checked by native speakers.
- **Backup warning:** the warning shown when the backup before a database upgrade failed is now part of the update notice dialog instead of a separate banner.
- **Thingiverse key guide and images:** the guide "How to get a key" now follows the real steps (platform "Desktop App", app name with letters, numbers and spaces only, tick the MakerBot API terms, copy the "App Token" and not the Client Secret) and no longer says it is unchecked. Preview images no longer count in the daily counter or in the 60-per-five-minutes window: they come from Thingiverse's image servers, need no key and have a limit of their own (ten per second, 300 per five minutes). Hits now use the small preview picture of the API instead of the original file, which was often over the 512 KiB size limit. The Spanish and French texts have not been checked by native speakers.
- **Restoring a backup keeps the Thingiverse key:** the key of this computer (and the switch) now stays when you restore a backup, instead of being deleted. A key is still never part of a backup, and one found in a restored file is ignored. The restore dialog, the Thingiverse settings and the manual say: "Your Thingiverse key stays on this computer and is not contained in any backup."

### Fixed

- The settings gear is highlighted only while settings are open.
- Selection checkboxes keep their 16 px appearance and position with a 28 × 28 px click area.
- Model selection explains when only the first 50 matches are shown.
- Cancelling the folder dialog after New folder ends silently; creation errors are translated.
- Material units with nine slots wrap their slots below the name when space is limited, keeping the name readable and actions accessible.
- Window close behavior radios use the custom accent-colored indicator so the selected option is visible on macOS.
- The update notice uses the last recorded app version when available, with schema inference as a fallback; version recording starts with this build.

- Settings overlays close after a click on the dimmed area, ignore drags from the panel and clicks behind an open confirmation, and restore focus to the opener.
- Print-bed overshoots use unrounded dimensions and display one decimal place when needed, as does the model size.
- Printing-method radio cards draw an accent-colored selected dot in both light and dark themes, including macOS.
- Favorite hearts in compact and comfort grids use 18 px icons with click targets of at least 24 × 24 px.
- Settings radios, checkboxes and switches show an accent-colored 2 px focus ring with a 2 px offset.

- Linux: dragging files out accepts names with spaces and umlauts; Windows/Linux/macOS: a drag no longer starts when the mouse button has already been released.

- Settings: switches and the "When the window is closed" choice no longer lose the keyboard focus while they save (the focus used to fall back to the catalog).

- Multi-plate 3MF print-bed checks and printer filters now use stored dimensions per plate. Legacy entries can be updated with a metadata rescan; uncertain multi-plate sizes stay visible in the filter. The detail size shows the largest plate instead of the workspace extent.
- **VM acceptance fixes:** Settings dock from exactly 1000 px; catalog controls stay inside their workspace. The overlay covers the application height with a dimmed background. Radios use the project accent and panel controls have a contrasting focus ring. Model titles and paths wrap, comfort actions scroll in short windows, and drag handles no longer overlap favorites. Source-folder setup hints expire after six seconds, count/action rows wrap cleanly, version information is left-aligned, and revised French instructions use “vous”.

- **Settings fixes:** Open confirmations keep focus and Escape priority when resizing between docked and overlay layouts; closing returns focus to the original opener. Keyboard navigation includes disclosure summaries. Reload progress and errors remain visible with the last confirmed value and another retry. Unsaved Thingiverse keys survive tab changes until Settings closes. Re-offer actions wrap at narrow widths. Forced overlays use 480 px even at window widths of 1000–1279 px, limited by the available space.

- **Bundle panel:** matches the model panel width in each display density; long names no longer widen it.
- **Web:** “Open in slicer” with Bambu Studio now works on macOS (Bambu Studio only understands `bambustudioopen://` there); added a note about the trust prompt and Network plug-in.

- The selected view (grid, folder, list) is retained after a restart or signing in again. It is remembered per browser or app.
- **Slicer reports, "Choose another model":** the model list opened behind the dialog and could not be clicked. The model and spool pickers now sit above dialogs.
- **Printer connection changed during a query:** if the printer's address was changed, or its connection removed and made again, while a printer query (regular pass or "include older history") was still under way, the answer of the old printer could be written to the new connection. The answer is now dropped when the connection's type, address or creation time differs from what the query started with. No change to the database.
- **Bundles (Undo):** "Undo" after dissolving a bundle now brings back every former member, including models that are in the trash at that moment, with their place and label. Before, those members were silently lost. Members whose file was deleted for good in the meantime, or that joined another bundle, stay out; the notice then says how many models could not come back. The bundle is restored in one step in the backend (the existing `create_bundle` command takes the new optional arguments `labels` and `restore`, also in the web version); if fewer than two members can come back, nothing changes. New notice text in German, English, Spanish and French (Spanish and French were written by the model and not checked by native speakers). No new command and no change to the database.
- **Review fixes (tray, STL export, open with, Thingiverse key):** without the system library for the notification-area icon (Linux) the app now checks for it beforehand and keeps "quit" instead of ending the program; the STL export on file systems without hard links never replaces an existing file any more (the target is created exclusively and copied into); up to 64 files handed over at once keep valid ids (a full list refuses further files instead of silently invalidating earlier ones); removing or switching off the Thingiverse key while a key test is still running is no longer undone by the late answer.
- **Slicers (Linux AppImage):** A slicer started from the AppImage no longer inherits the AppImage's own `APPDIR`, `APPIMAGE`, `ARGV0` and `OWD` variables. Start scripts that resolve their libraries relative to `APPDIR` (for example the one of the `orca-slicer-unstable-bin` package) looked in the app's folder and failed with "error while loading shared libraries".
- **Import:** Cancelling the file dialog of "Import → Files…" no longer opens an empty import window with 0 items. This happened where the app uses the zenity dialog (the container version, Linux without a desktop portal).
- **Tag menu:** the menu of an automatic tag ("Remove and do not assign automatically again") no longer closes by itself when it is opened right after the model's tag suggestions have loaded.
- **Slicers:** Registering a slicer that is already registered (for example the same program chosen again or reached through a link) no longer fails with a database error; the existing entry is kept.
- **Import:** a folder imported or dragged into the app now appears below its parent folder in the sidebar when that parent is already in the catalog, instead of one level too high. A folder that already exists in the catalog keeps its place.
- **Printer connection:** prints that did not fit into the 500 open prints are no longer skipped later (the next fetch now continues at the first print that was left out); "Include older history" continues behind the prints taken over before instead of reading the newest ones again; a deleted API key is no longer sent by a pass that is already under way.
- **Restore:** the fallback copy `catalog.db.bak-…` of the replaced database no longer keeps API keys or the Thingiverse key once the restored catalog is open.
- **G-code:** a print time with a non-ASCII character (for example `1µ`) no longer aborts the import of the file; it counts as no time.

## [0.17.2] - 2026-11-03

### Fixed

- **Slicers (Linux AppImage):** A slicer started from the AppImage no longer inherits the AppImage's own `APPDIR`, `APPIMAGE`, `ARGV0` and `OWD` variables. Start scripts that resolve their libraries relative to `APPDIR` (for example the one of the `orca-slicer-unstable-bin` package) looked in the app's folder and failed with "error while loading shared libraries".

## [0.17.1] - 2026-11-02

### Fixed

- **Import:** Cancelling the file dialog of "Import → Files…" no longer opens an empty import window with 0 items. This happened where the app uses the zenity dialog (the container version, Linux without a desktop portal).
- **Tag menu:** the menu of an automatic tag ("Remove and do not assign automatically again") no longer closes by itself when it is opened right after the model's tag suggestions have loaded.
- **Slicers:** Registering a slicer that is already registered (for example the same program chosen again or reached through a link) no longer fails with a database error; the existing entry is kept.

## [0.17.0] - 2026-10-28

### Added

- **Sync with disk:** "Select all" and "None" for the lists of new files and copies of existing models. Files skipped because their path is still held by the trash are now counted in a notice (restore them or empty the trash, then sync again); the dialog also opens when that is the only finding.
- **Automatic tags:** new setting "Assign tags automatically" (Settings, Catalog; on by default). When it is off, import, folder sync and source folders assign no tags automatically. Existing tags stay; adding tags by hand and the list of blocked automatic tags keep working.
- **Import:** The result dialog after an import offers to show the newly added models.
- **Accessibility:** Screen readers now announce model cards and list rows with name and selection state, and the number of selected models.
- **Source folders:** set up folders like Downloads, check them for new models (on request, optionally at app start) and move the chosen files into the catalog or decline them.
- **Detail view:** for models downloaded from Makerworld, platform, model ID and profile ID are shown (read from the 3MF file); use 'Rescan metadata' to fill them for existing models.
- **Import:** After an import, the notice offers a button to open the 'Recently added' view.
- **Folders:** Rename a folder from the folder tree (context menu or F2); the folder is renamed on disk too and its models are carried along.
- **Folders:** Delete a folder from the folder tree: its models move to the app trash (7 days), other files and non-empty folders stay on disk.
- **Import filenames:** optional date/time prefixes (`YYYY-MM-DD_HH-MM_`), off by default. New catalog models get collision-safe names with extension-preserving length limits; external files imported in place are not renamed. Existing entries, disk sync, backup restoration and archive extraction are unchanged.
- **Rename with date:** the selection bar has a new entry "Rename with date …" that prefixes existing models with a date (`YYYY-MM-DD_HH-MM_`), taken from the file's modified date (default) or the import date. A preview lists every old and new name first; files that already have a date, whose target name is taken, that are missing, in the trash or outside the catalog folders are skipped, and nothing is renamed before you confirm. Files are renamed on disk and in the catalog together; a failure on one file does not stop the others.
- **Sync with disk:** files that were renamed or moved outside the app (for example in the file manager, including a renamed folder) are recognised by their identical content and offered as "Renamed or moved", ticked by default. Applying keeps the existing catalog entry with its tags, favourite, notes, print log and collections instead of creating a second, empty one; when a whole folder was renamed, the folder entry follows. A match is only made when it is unambiguous and the file is unchanged. New files with the same content as a model already in the catalog are listed separately, not ticked by default. Every entry in the dialog now has its own checkbox.
- **Folders:** Folders that no longer exist on disk are marked in the folder tree and listed by the sync with disk. They are only reported; "Remove missing files from the catalog" then also removes the folder entry together with its missing models (into the app trash).
- **Moving models:** Several models can be moved at once, by dragging a selected card (all selected cards travel along, the folder shows the count) or with "Move to …" (selection bar, context menu or key M). The notice names the folder and says which files were skipped or failed.
- **Undo:** Ctrl+Z (Cmd+Z on macOS) or the "Undo" button takes back moving models, moving folders and renaming folders, several steps in a row, as long as the app is running.
- **Companion files:** add pictures, PDFs and text files to a model, show them and open them (pictures as thumbnails with an enlarged view, PDF and text with the default program). Archive imports assign them to their model automatically. They live in a folder `Name_extras` next to the model and go to the trash together with the model. Companion files removed by mistake can be restored from the notice or from the "Removed" list of the model for 7 days.
- **Sync with disk on start:** optional setting that checks the catalog folders at start and shows a notice only when something changed; a second option adds new files and detected renames without asking (never removes anything, never adds duplicates).
- **Detail page:** a 3MF without slicer data now explains why no filament usage is shown and how to export a sliced plate, with a link to the manual.
- **Print bed:** the detail view lists, for every printer of the Printer Manager that has a build volume, whether the model fits (width and depth may swap when the model is turned on the plate; the height stays). A new filter "Fits on" in the filter bar shows only models that fit the chosen printer; models without known size stay visible.
- **Material Manager:** equal spools are grouped into one card with the count, total rest and total target amount; a click shows the single spools, each with its own bar. Spools in a printer form a group per unit (for example "X1C · AMS 1"). Cards are sorted by remaining share, lowest first. A switch "Grouped / Single" (grouped by default, remembered) applies to the dashboard and the list; the header also shows the number of different kinds.
- **Material Manager:** multi-color spools: up to four colors per spool, shown as a split color dot. The first color is used to match the slicer colors.
- **Material Manager:** a new spool starts with the weight last used for the same manufacturer and material (otherwise the manufacturer, otherwise 1000 g); the field stays editable. When loading from the shelf into a printer or deducting resin by hand, the spool with the smallest rest that still suffices is suggested.
- **Block automatic tags:** for a tag the app would assign to the model by itself, the ✕ in the detail view offers "Remove and do not assign automatically again". The tag is then no longer assigned automatically on new imports and syncs, in every language and regardless of upper or lower case; you can still add it by hand. Settings → Catalog lists all blocked tags under "Blocked automatic tags", and each block can be lifted with "Lift block".

### Fixed

- **Search field and all other inputs:** no more system focus frame (blue on macOS, black on Windows) inside or instead of the app's own highlight; this now includes tag entry, date and note on the detail page.
- **Import menu:** the explanations of "Folder contents…" and "Check source folders" no longer appear a second time as a browser tooltip; the panel in the menu shows both.
- **Companion files in the container:** "Open" now explains that the file cannot be opened inside the container and to open it on the Docker host.
- **Folders:** renaming or moving a folder now also carries files whose catalog entry is not assigned to that folder, and trashed entries below it, so they no longer point to a path that does not exist any more. If a new path is already taken by another entry, the rename or move is cancelled and nothing is changed.
- **Sync with disk:** Sync with disk no longer offers a file again as new when the catalog knows it under a symbolic-link path.
- **3D preview:** colors of Bambu Studio, OrcaSlicer and MakerWorld projects are now shown, with "File colors / Single color" and the legend: the filament of each object and part, and painted areas. A painted triangle that the slicer subdivided shows the color that covers most of it, and the legend says so. Files whose colors the preview cannot show (for example color groups, or paint without a filament color list) get a short note in the 3D view instead of a silent single color. Files with standard 3MF materials are shown as before.

### Changed

- **Import:** For duplicates the app now names the catalog file it matches ("Same content as …" or "Already in the catalog: …"). If the catalog file is ambiguous or gone, the previous generic reason is shown.
- **Automatic tags:** More automatic tags are shown in the app language: lid, drawer, hook, vase, box, organizer, wall mount, keychain, toy, gear, tool, adapter, spare part, lamp and small. The German name is still what is stored; hand-typed names such as 'lid' or 'couvercle' are merged with 'deckel'. Existing catalogs are otherwise unchanged.
- **Settings:** Settings now open in the right-hand panel instead of a small window over the models and folders.
- **Moving model files:** Moved model files keep the permissions and modification time of the original file.
- **Trash:** Restoring a model from the trash now recreates its folder if it no longer exists, so models of a deleted folder can be brought back.
- **Catalog database:** The catalog database gets three new columns for the platform and model ID of downloaded files; older catalogs are upgraded automatically (a copy is saved first).
- **Catalog database:** The catalog database gets new tables for companion files and for remembered source folders; older catalogs are upgraded automatically (a copy is saved first).
- **Catalog database:** The catalog database gets a new column for the colors of a spool (schema version 50); older catalogs are upgraded automatically (a copy is saved first).
- **Catalog database:** The catalog database gets a new table that remembers blocked automatic tags (schema version 51); older catalogs are upgraded automatically (a copy is kept).
- **Robustness:** More robust handling of companion files, folder deletion and the start sync with unusual or oversized files.
- Updated the library used for catalog backups and archive import.
- **Selection bar:** The selection bar is always visible, grouped by purpose, with rarely used actions in a "More" menu, and no longer hidden by the detail panel.
- **Error messages:** The most common error messages (creating, renaming, moving and deleting folders, moving and renaming models, source folders, removing models from the catalog, restoring a backup) now appear in the selected language instead of always in German. Technical errors keep their original text and the "Report problem" link.


## [0.16.3] - 2026-10-21

### Fixed

- **Material Manager:** the chosen view ("Dashboard" or "List") is now kept when you switch to the catalog and back.
- **Tag suggestion list:** long tags now wrap, so the highlight spans the full width of the list instead of showing a horizontal scroll bar. The empty list no longer stops after 200 tags.
- **Material Manager, manufacturers:** manufacturers you typed yourself now appear in the suggestion list for new and edited spools (filament and resin kept apart).
- **Sync with disk:** each entry now shows the file path and the catalog folder on separate, labeled lines ("File" / "Catalog folder"), so they are no longer read as one split path.
- **Long tags:** very long tags no longer run out of their chip in the detail panel, detail page, list and sidebar. The display is cut after 29 characters with “…”; the full tag shows as a tooltip and is stored unchanged.

## [0.16.2] - 2026-10-19

### Fixed

- **Linux AppImage:** the start-menu entry now shows the app logo on KDE Plasma (the launcher file points at the icon file directly instead of a theme icon name); existing entries are updated on the next start.

## [0.16.1] - 2026-10-19

### Added

- **Start-menu entry (Linux AppImage):** on request, the AppImage adds itself to the start menu. It asks once on the first start ("Yes" / "Not now" / "Never ask"); the switch "Show in start menu" in Settings → General adds or removes the entry later. Nothing is written without your consent, the entry follows the file if you move or replace it, and entries from other tools (for example AppImageLauncher) or foreign files of the same name are never touched. Not shown for package installs.

### Changed

- **Filter bar:** the button "Clear all" is now called "Reset filters", so it is clear that only the filters are reset and no models are deleted.

### Fixed

- **Delete on the detail page:** "Delete" now asks for confirmation first, like the list and the side panel; cancelling (button or Escape) changes nothing and returns focus to the "Delete" button.
- **Deleting several models:** if a file cannot be deleted (for example because it is locked or read-only), a message now names how many files are left (with their names, shortened for long lists) and stays until dismissed. A failure while reloading the list no longer hides it.
- **Moving into a missing folder:** if the target folder (or the file itself) no longer exists on disk, moving a model now explains this and suggests syncing the catalog with the disk, instead of showing a raw system error with a "Report problem" link.
- **Moving folders:** a drop that cannot work now says why instead of doing nothing: onto the folder itself or one of its subfolders, onto the folder it is already in, onto a folder that already has a folder of the same name, or for the catalog root folder and the folders above it. If a folder is missing on disk, the message suggests syncing the catalog; the backend also checks the real locations on disk.
- **Number fields:** turning the mouse wheel over a focused number field no longer changes its value while you scroll the page; the field simply loses focus and the page scrolls on.
- **Docker, slicer links:** special characters in the file name (such as `+`, spaces or umlauts) no longer show up as `%2B`, `%20` or similar in the slicer. The name in the link is now simplified to plain characters (for example `Würfel Größe.3mf` becomes `Wurfel_Grosse.3mf`); the downloaded file keeps its real name.
- **Update from within the app (Linux AppImage):** after "Restart and install" the app now starts again on its own. Before, the new version was installed and the catalog backed up, but the app closed and had to be started by hand. The update from 0.16.0 to 0.16.1 itself still runs with the old code, so start the app by hand once after it; from 0.16.1 on it restarts by itself.

## [0.16.0] - 2026-10-17

### Added

- **Docker (working, but possibly still unstable):** the Catalog Manager runs as a container with a browser desktop (Selkies), login protection, a companion page for the catalog in the browser and a published image. It is experimental and in maintenance mode: only bug and security fixes, no new features. See `docker/README.md`.

- **Archive import:** when a ZIP or other archive contains files that are not models (for example TXT or PDF), the import notice now says how many were extracted but not added to the catalog (the catalog only shows models) and that they are in the target folder.
- **Automated UI tests:** expanded real mouse/keyboard coverage for disk sync, licenses and usage, print status, collection sorting, bulk tags, trash restoration and cancelling bug reports; updated printer/plate checks and excluded screenreader-only text from visual layout audits.

- **Print status:** filter by printed or not yet printed, combine with usage and other filters, and sort by print status in either direction with names ordered within each group.

- **Model licenses:** save a Creative Commons preset, personal/commercial license, own design or custom text per model or for a selection. Usage badges and a combined usage filter distinguish commercial permission, private use and unspecified usage. Existing tags stay unchanged.

- **Collections:** all collection lists sort alphabetically in the selected language, including umlauts and natural number ordering; new collections appear in the right place immediately.
- **Bulk tags:** “Add tag” suggests existing tags, excluding those already assigned to every selected model, with the same keyboard controls as the model details.
- **Folder contents import:** “Import → Folder contents…” recursively imports supported files into the current target folder without recreating the source folders. Files are moved as with “Files…”, and empty source folders are kept.

- **Sync with disk:** “Refresh” (F5) previews new files, folders and missing files before applying changes. Missing entries are kept by default; optional removal uses the existing trash behavior. Unreachable catalog folders abort the sync without changing the catalog. Empty folders are intentionally excluded; only folders containing new supported files are added. Unreadable files are skipped and reported with their paths while readable files are still imported. With no applicable changes, the dialog only offers “Close”.

- **Printer Manager:** printers get their own area in the left rail. Keep several printers in one place: name, manufacturer and model, nozzle, build volume, material units (Bambu AMS, AMS lite, AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro, spool holder or custom), recent prints and the printer link switch for Klipper/Moonraker.
- **Material Manager:** the filament storage is now called Material Manager (filament and resin); the header names the current area.
- **Filters at a glance:** a bar above the models shows every active filter (folder, tag, collection, search); each can be removed on its own, "Clear all" resets everything.
- **Sorting:** sort by modified date (the app remembers each file's date, also for existing entries), import date, name, file size, volume and last viewed, each in both directions.
- **Tags:** search the tag list, show tags with only one model, and get suggestions from existing tags while typing (top bar and details). The colored tag dot also shows in the details panel and the detail page.
- **Folders and sidebar:** "Collapse all folders", a sidebar that can be dragged wider or narrower, and icons from the icon set for folders, collections and tags.
- **Collections:** right-click a collection in the sidebar to rename or delete it, a back button leaves the collections gallery, and models can be dragged into a collection.
- **Detail page:** step to the previous or next model (arrow keys too) with the position shown; unsaved input is protected when switching.
- **Details panel only when needed:** it opens on click (or stays open, your choice in Settings) and shows badges for printed or not, material, filament check, favorite, queue and last printer.
- **Import:** a progress row with "Cancel", a hint in the Import menu telling where files end up, a full list of files that were not imported with reason and a copy button, and more robust error handling. "Set up later" is a proper button in the first-start dialog. Imports run as jobs in a queue: files dropped while an import is running wait their turn, and the scan shows the files found so far.
- **Moving files by dragging:** grip handle on cards, a preview while dragging, highlighted targets, folders open when you hover over them, and a tip on first use.
- **Keyboard:** visible focus, dialogs keep and return the focus, Escape closes menus and dialogs, "/" jumps to search, Ctrl/Cmd+A selects all visible models, a shortcuts and tips dialog ("?" or the help icon), and single-key shortcuts can be turned off in Settings.
- **3D preview:** colors from the file ("File colors" or "Single color") with a legend, a floor under the model, understandable cards instead of an empty area (file not found, cannot be read, too large, no WebGL), and a plate selector for 3MF files with several print plates (Bambu Studio, Orca, Creality Print) with camera fit and a legend for the selected plate.
- **Show in file manager** from the detail page, the details panel and the card context menu (Explorer, Finder, and Linux file managers that support it).
- **Creality Print** is detected automatically (Windows, macOS, Linux).
- **Safety copy before a catalog migration:** when a new version has to migrate an existing catalog, the app first copies the catalog database to `update-backups` (the last two of these copies are kept), also when you install the version by hand. Going back to an older version is then possible by restoring the copy.
- Update channel "Release Candidate": a switch in Settings → Info (shown for pre-release installs by default) lets you receive further pre-releases and later the final version automatically. Switching on shows a warning with a one-click catalog export.
- **Plate selector:** multi-plate models are paged through with previous/next arrows and a number bar below the 3D view instead of a dropdown; at the first or last plate the arrow turns grey.

### Changed

- **Smooth with large catalogs:** the grid, the list and big groups only draw what is visible, and thumbnails load when they come into view (measured with 2,000 models).
- Model cards have one height per density; tags stay on one line, the rest collapses into a "+n" chip.
- Confirmations such as "really delete?" use the app's own dialogs instead of the browser's.
- **One download per system.** The app can only be started once; a second launch brings its window to the front.
- From v0.16.0, there is only one download per system, always including STEP preview. The file is larger than the former standard package and its name has no `-STEP` suffix. Users of the former standard variant receive it automatically with their next in-app update.
- **One typeface:** Barlow for everything you read, IBM Plex Mono only for paths, addresses and keys; fixed type sizes from 11.5 px and SVG icons instead of text characters, so the interface looks the same on Windows, macOS and Linux. Contrast and hover behavior were improved in the light and dark theme.
- The startup window waits for the themed surface on all systems, with a timed fallback; large catalogs show a loading state before their first results. Settings no longer cover the navigation.
- Archives that already contain a folder no longer create a nested duplicate folder when extracted.
- Catalog backups made before an update or a schema change have clear names (`Katalog-Sicherung_<date>_vor-Update_<from>_auf_<to>.db`). The backup of the stable version you came from is never deleted automatically, so the way back stays open.

### Fixed

- Grid tiles keep a fixed width instead of stretching to fill the row, so the grid no longer jumps when the details panel opens or closes.

- Select all (Ctrl/Cmd+A and "Select all") in an open collection now selects only the models shown there. Before, models outside the collection were selected too, so bulk actions such as delete or set license reached them.
- After a bulk delete the list is reloaded from the catalog, so models whose deletion was skipped (for example for missing file permissions) stay visible instead of disappearing until the next refresh.
- An open details page keeps source, slicer info, cost estimate and plate count when an import finishes; before they were missing until the model was opened again.
- A changed default license on the details page now counts as an unsaved change and asks before "Next model" discards it.
- A model that already sits in the import destination folder is now assigned to that folder instead of being reported as imported but not placed.
- The catalog root folder and its parent folders can no longer be dragged elsewhere or renamed, which broke every later import ("target missing").
- The tag list is up to date right after an import: suggestions in "Add tag" no longer stay empty until you switch the view.
- The "Remove tag" and "Add to collection" menus no longer run off the bottom of the window with very many entries; they scroll (mouse wheel, scrollbar, arrow keys).
- Security: the dependencies `ruzstd` and `rustls` are updated to the versions fixing RUSTSEC-2026-0344, -0347, -0348 and -0349.
- The 3D view of very large STL and OBJ files no longer freezes the window: binary STL over 3 million triangles, ASCII STL over 256 MiB and OBJ over 128 MiB show the notice that the model is too large for the 3D view (use the preview image or open it in the slicer).
- The tag suggestion list in "Add tag" (bulk selection and details) stays open when its scrollbar is pressed, so long lists can be scrolled.
- The 3D preview no longer redraws constantly while nothing moves. On computers without a graphics card (for example the Docker container) an open preview kept the processor at over 100 %; it now only draws when you move, zoom or rotate the model or something changes. Automatic rotation still draws continuously.
- The "New prints" dialog no longer closes the app when hundreds of prints are waiting: preview images load at most four at a time, and an HTTP client that cannot be created ends the request with an error instead of crashing the app.
- If the app cannot start (data folder not writable or full, catalog from a newer app version, catalog damaged or migration failed), it now shows a message with the folder and the next step instead of closing silently. A log folder that cannot be created no longer prevents the start; logging then goes to the error output only. The catalog is left untouched.
- An import that finished with skipped or unplaced files no longer shows the green "Finished" row: it turns to the warning color and reads "Finished, with notes".
- Preview images for very large catalogs no longer use up memory until the window freezes. STL/OBJ/PLY files over 200 MB no longer get an automatic background preview; their tiles show a placeholder.
- Arrow keys navigate between models after focusing the preview, a link or a plain button; widgets such as the plate selector keep their own arrow controls.
- Disk sync shows a separate confirmation action for removing missing files even when no new files were found.
- File and model names display bidirectional text controls as visible codes such as `[U+202E]`, so extensions cannot be disguised; stored names stay unchanged.
- Renaming a file or folder only by upper/lower case no longer fails with “already exists” on Windows and macOS.
- Folder imports now report skipped archives and point to “Import → Files...”, even when no models were imported.

- Disk sync on Windows and macOS no longer creates duplicate files or folders after case-only renames; existing catalog paths are preserved.

- When syncing with the disk, files of an empty or unmounted folder (NAS/USB not mounted) and files on an unplugged removable drive are no longer treated as "missing"; they count as unreachable and are not offered for removal.

- The import banner counted only models that had also been moved to the target folder, so it could say “0 models imported” although they were in the catalog. Models imported but not moved are now counted as imported and shown as “of which not placed”.
- Large 3MF projects (model files up to 2 GiB unpacked, such as high-resolution Bambu Studio projects) can now be imported: model XML is read without loading the whole text into memory. Models above 3 million triangles show the translated size-limit explanation instead of opening the 3D preview.

- Size tags for new multi-plate imports use the largest individual plate; displayed dimensions stay unchanged.
- Stable settings scrolling and initial grid sizing; reliable dragging from thumbnails, no ghost of the previous model behind error cards and bounded rename/detail layouts.

- Error cards adapt to small 3D fields without covering the image switch; compact unreadable-file cards also offer problem reporting. Collection views wait for their members and ignore outdated responses. Manager panels reserve scrollbar space, and the initial model grid uses several columns with the correct themed surface.
- Windows file selection in Explorer handles spaces and special characters. Print plates sit below the 3D preview; small viewers use compact controls and a collapsible legend.
- Import hints and settings keep controls steady; narrow headers, data-folder buttons and printer statuses stay readable. Escape leaves search without erasing it; printer decimals follow the UI language and material-unit suggestions follow existing names.
- Setup no longer describes STEP previews as unavailable; unreadable-file guidance includes locked files, and invalid backup databases show a plain message.
- Model, file, folder and tag counts use the correct singular and plural forms in all four languages.
- Import details open on the first tab containing entries.
- Skipped import files and reasons are logged individually only with verbose logging; normal logs show anonymous totals. Every file, folder, drop, catalog adoption and archive import writes one final summary with its source and duration. Damaged import files are logged as warnings rather than command errors.
- Unavailable update releases no longer produce a duplicate plugin error; download and installation errors remain visible.
- Starting another catalog import clears the previous error before confirmation and file selection.
- Model cards retain material and weight after loading, moving, restoring, renaming and opening details.
- Linux (AppImage): "Open folder" and "Open in file manager" work again.
- Oversized or unsupported images: a visible message instead of silence.
- Printer Manager: "Edit" no longer saves and closes the form with the same click.
- Favorites use the heart symbol everywhere.
- Archive imports count the models inside the extracted archives, and the setup import no longer lists adopted models twice.
- Printer Manager: an unknown connection error gets a readable message, and the hint for a switched-off printer link points to the switch in the printer list (the settings tab is gone).
- Spool form: invalid diameter, negative price and a remaining weight above the initial weight are rejected, with the message at the field. Input accepts a decimal comma or point.
- Printer Manager: the error for nozzle and build volume appears at the field with a concrete text and moves the focus there.
- Plate bar: one fixed row below the 3D view (All, previous, plate list with names, next) instead of a long pill row that was cut off in the narrow sidebar.
- Small 3D view: the playback bar no longer covers the model; resizing keeps your rotation.
- Card titles no longer turn blue while dragging.
- "Show in file manager" reads "Show in Finder" on macOS and "Show in Explorer" on Windows.
- Arrow keys page through the detail view again right after switching between image and 3D view.
- Creating a folder via "All models" puts it below the matching catalog folder in the tree; an existing folder gives a clear message instead of a raw system error.
- Automatic tags from file names skip filler words such as "für", "mit", "und" (new imports only).
- Importing many files without a preview image no longer crashes the interface when the 3D preview is unavailable.
- Invalid folder names (for example with `:` or `/`, reserved names, trailing dots) are explained in a dialog in the middle of the screen, and a hint appears while you type.
- Klipper/Moonraker: finished prints are no longer mistaken for one another when the printer reuses a job number; entries from earlier versions are still recognised.
- Sturdier import, restore and anonymization of log files: unusual file and folder names are handled safely.
- 3D preview of large slicer projects: projects with up to 128 part files (before: 32) now open in the 3D view; the catalog showed a size warning for them.
- Catalogs from early development builds could keep slicer data (filament use per plate) in the wrong database column, which made the 3D view report an unsupported file type. The app repairs this at the first start (a safety copy of the catalog is made first), and the preview only follows the trash location for files that are really in the trash.

## [0.15.4] - 2026-10-10

### Fixed
- 3MF projects from Bambu Studio and Orca Slicer with more than 32 part files could not be imported ("Too many referenced model files") and showed no 3D preview. The app now reads up to 128 part files per project.

## [0.15.4] - 2026-10-10

### Fixed
- 3MF projects from Bambu Studio and Orca Slicer with more than 32 part files could not be imported ("Too many referenced model files") and showed no 3D preview. The app now reads up to 128 part files per project.

## [0.15.3] - 2026-10-04

### Fixed
- Linux: the message "Something went wrong – ResizeObserver loop completed with undelivered notifications" and the flickering technical data when clicking a model no longer appear. In a window height band of about 8 pixels, the preview in the right panel kept changing its height (4:3 ratio) as the scrollbar appeared and disappeared, which made the layout oscillate endlessly. The preview now has a fixed height, the model page reserves room for its scrollbar, and the harmless browser notice is no longer shown as an error. Reported by a user on Linux Mint 22.3.

## [0.15.2] - 2026-10-04

### Fixed

- Returning from model details keeps your catalog scroll position and selected model in grid, folder and list views.
- Sort and import menus now close when clicking outside, pressing Escape, opening the other menu or changing pages. Escape returns focus to the menu button.
- Old broken umlaut tags from file names are repaired once on startup: matching fragments are removed per file and missing complete file-name tags are added.

## [0.15.1] - 2026-10-04

### Fixed

- List view: selecting and scrolling through a large catalog no longer creates an extra outer scrollbar that can move the whole interface out of the window and leave a blank area. Scrolling remains inside the model list.
- Small windows: the app layout now fits the window height instead of forcing a minimum height of 620 pixels and creating an outer scrollbar.

## [0.15.0] - 2026-10-03

### Added

- **Remove from catalog / Reset catalog:** remove individual models, selections or folders from the catalog without changing files on disk. Reset clears models, folders, tags and collections while keeping trash entries, filament stock, printers, printer jobs, slicers and other settings. Deleting folders from disk will follow later.

- **Report a bug from the app:** "Report a bug" under Settings → Info and "Report problem" next to unexpected errors open a short dialog. You decide whether to attach the log file: the app shows an anonymized preview (user name, computer name, home folder and catalog paths, printer and other network addresses, e-mail addresses and — if you tick "Replace file names" — file names replaced) and saves it to your download folder. Afterwards the bug report form on 3mfkatalog.de opens with version and system already filled in; nothing is sent by the app itself.
- **Log file:** the app now writes a log (errors, warnings and short summaries; at most 5 files of 2 MB in the app's log folder). "Detailed log" under Settings → Info adds every action with file names and turns itself off after 7 days. Errors that used to disappear silently now show "Something went wrong" with "Report problem".
- **Update from within the app:** when a new version is available, "Update now" downloads it (signature checked), backs up your catalog database to `update-backups` in the app's data folder (the last 3 backups are kept) and installs it after "Restart and install". Installations of 0.14 or older update once by hand to 0.15.0. Downloads now have readable file names such as `3MF-Katalog-Manager-0.15.0-Windows-x64.msi`.
- **Test versions:** "3MF Katalog Manager Preview" keeps its own catalog, settings and logs, installs next to the normal app and updates only from the test channel (the pre-release `preview` on GitHub). Each test version comes with a guided test assistant per system (Windows, macOS, Linux; German and English): a single HTML file that opens in the browser, offers the right installer (with or without STEP preview) with one click, prepares the test data, walks through one scenario at a time with screenshots and numbered click marks, remembers where you left off and has "Start over" on every screen. At the end it saves the result and prepares an e-mail to testing@3mfkatalog.de. The assistants are attached to the `preview` release under stable names (e.g. `Test-Assistant-EN-Windows.html`, `Testassistent-DE-Windows.html`), which the "Try the test version" page on 3mfkatalog.de links to. The earlier PDF guide and result sheet are no longer produced.
- **Create a new catalog folder during setup:** "Set up a new location" (in the setup dialog and under Settings → Catalog Location) no longer opens the folder dialog right away. You choose the place (suggested: your Documents folder) and type the name of the new folder (suggested: "3D Catalog"); the app shows the full path and creates the folder itself. Before, the folder had to exist already, and the folder dialog can't always create one (e.g. with GTK on Linux). If a folder with that name already exists, it is used as the storage location. "pick an existing folder directly" still works as before.
- **Open data and log folders:** the new "Folders" section under Settings → Info has "Open data folder" (catalog, backups before updates) and "Open log folder" (log files), so you no longer have to find or type these paths. It replaces the "Log files – Open folder" row in the troubleshooting section.
- **STEP files without STEP preview:** opening a STEP file in the standard variant no longer shows "Something went wrong" with "Report problem" — the preview area now explains that this variant shows STEP files without a 3D preview and offers "Get the variant with STEP preview", which opens the download section on 3mfkatalog.de with that variant preselected. Catalog cards keep showing the placeholder; the hint only appears when you open the preview.

### Changed

- Documentation: the architecture diagram (`docs/architecture/`) now shows version 0.15.0 – updates from GitHub, the printer connection, "Report a bug" with log files and archive import – and was regenerated with Archify 3.0 (German viewer interface).
- User guide and README: new "Uninstalling" section (catalog, settings and logs are kept on purpose; which folders to delete for a complete removal), notes on antivirus programs such as Avast and on the macOS "damaged" error; when choosing a variant, the one with STEP preview is now recommended when in doubt.
- GitHub page: new README start with what the app does, a short demo GIF, download buttons, a "Is it safe to install?" section (why Windows/macOS warn, checking SHA-256, starting anyway) and the features grouped into six areas; the full list moved into a collapsible section. New CONTRIBUTING.md, Code of Conduct, translation guide, issue and pull request templates. The internal security fix report moved to docs/security/.
- Documentation: the README and the user guide now mention resin printers, the printers tested with the printer connection (Sovol SV08, Anycubic Kobra S1 running Rinkhals) and the current roadmap. The Linux installation now describes the AppImage file instead of a `.tar.gz` archive, and a new FAQ explains why you should create a backup before updating.
- User guide: all images now show v0.14.0 (coral 3D preview), plus new images of resin printers, "Manage printers", the printer connection (notice and "New prints" dialog) and Settings → Printers.
- The automatic CI check now runs on Node 24; with Node 20 the test environment didn't start.
- The README is now split into `README.md` (English) and `README.de.md` (German) with a language link at the top, and has a compatibility table (systems, file formats, slicers, printer connection). Changelog and user guide show the English text first, followed by the German version.
- README: new "Tested printers" table (printer, system, what was checked, result) and a link to the new bug report form on the website, also in `CONTRIBUTING.md` and the issue chooser.
- New `SECURITY.md`: supported versions and how to report security problems privately by email instead of in a public issue. Release notes follow a new template (`.github/RELEASE_TEMPLATE.md`) with highlights, who should update, known limitations and a download table.
- Code: all comments and developer log messages are now in English. Removed unused code (translations no UI used anymore, the creator and saved-filter lists that were loaded but never shown, an obsolete backend command) and merged duplicated drag-and-drop and inventory helpers. No visible change in the app.

### Removed

- Saved filters and the creator list, which had no place in the interface since the redesign. The database table for saved filters is removed on the next start; searching by creator still works.

### Fixed

- Catalog backup: a backup taken while the trash held a file can now be imported again. Before, the import rejected it, also the backup offered before "Reset catalog". The bug existed since v0.7.8.
- Update backups: when tidying up old backups, the app now keeps the most recently created ones. Before, opening an older backup in another program could make the app delete a newer one instead. Found in the Windows test.
- Update check: if the connection to GitHub drops briefly, the app now tries again automatically once instead of reporting that the check failed. The log now names the exact cause of a failed check. Found in the Windows test.
- Automatic tags on macOS: umlauts in file names could produce broken tags such as "#hne". Newly imported files now get complete tags; existing tags stay unchanged and can be removed by hand. Found in the macOS test.
- Selection bar: in narrow windows (e.g. with 125 % display scaling) the buttons now wrap onto a second row. Before, "Remove from catalog" and "Delete" were hidden under the details panel and could not be clicked. Escape now also closes the "Add tag", "Remove tag" and collection menus of the bar; before, a stray click after trying to close the menu could remove a tag. Escape now also clears the selection when no menu is open, also right after ticking a box. Escape also cancels the "Delete" and "Remove from catalog" confirmations of the bar, and only one of its menus is open at a time. Found in the Windows and macOS tests.
- 3D preview: on systems without WebGL (for example virtual machines without graphics acceleration, some remote desktop sessions or blocked graphics drivers) the app no longer shows only "Something went wrong" after an import, also not after reloading. The preview now says "Preview unavailable" and everything else keeps working. Found in a macOS test VM.
- Windows: the app now also starts on a freshly installed Windows. Since v0.13.0 it needed the Microsoft Visual C++ runtime (msvcp140.dll), which only exists if another program installed it; the runtime files now ship with the app.
- Windows: "Report a bug" and other links now open in the browser. Before, some Windows systems opened the "Documents" folder in Explorer instead.
- Extracting an archive whose models are all already in the catalog no longer leaves a folder on disk. Before, every retry created another "Name (2)", "Name (3)" folder; the archive is kept.
- When the update check fails (offline, firewall), the Info tab now says so instead of claiming the latest version is installed.
- Exporting the catalog no longer freezes the app. The copy of the catalog paused a quarter of a second after every few database pages while the rest of the app waited for it; a catalog with around 120 preview images took about a minute and a half, during which the window stopped responding (macOS: spinning beachball). The export now takes a moment. Found through a tester report of a freeze on macOS.
- macOS: Apple Silicon Macs no longer report the downloaded app as "damaged" and refuse to open it (right-click → "Open" didn't help either). The app is now signed ad hoc during the build; the first start still shows the usual warning for apps from the internet. The DMGs of v0.14.0 were already replaced with fixed builds on 2026-09-27. Reported by a tester.
- macOS: the variant with STEP preview no longer fails to start on newer macOS versions (reported on Sequoia 15.7) with "Library missing … libtbb". Two bundled libraries (libtbb, libtbbmalloc) listed their search path twice, and macOS refuses to load such a library. The build now removes the duplicate and stops if one is left. The standard variant was not affected. Reported in a forum.
- Fonts: the interface now actually uses its fonts Barlow and IBM Plex Mono. They were meant to load from Google Fonts, which the app's own security policy blocks, so every system showed substitute fonts (e.g. Arial and Consolas on Windows). Both fonts now ship with the app (SIL Open Font License, see THIRD-PARTY-LICENSES.md); nothing is loaded from the internet. Reported in a forum as "narrow text in two or three different fonts".
- Archive import: if saving fails, all catalog entries from that archive are rolled back together, so no entries remain for files removed during cleanup.
- Import: files that can't be imported are no longer skipped silently. The import summary now names them, grouped by reason (empty file, damaged or no readable model, could not be saved – the last one with "Report problem") and stays open until you close it. Empty STL files and STL files without any triangles are no longer added to the catalog as models. Found in the Windows test run.
- STL and OBJ files now get their preview image automatically in the background after import, also with the setting "Preferred view: Image" – before, they showed the placeholder until opened once. Files are rendered one after another; 3MF files keep the image they bring.
- Security: specially crafted 3MF files can no longer crash the app or keep it busy for hours (invalid mesh references are rejected, resolving components has a work limit). Model files are only read if they are regular files and at most 1 GB, and a catalog backup can no longer block the next start or keep the import busy through special paths or database objects. Backup exports and their temporary files are now readable only by you. Thanks to an external security review.
- Printer connection: when a print could match several catalog models, the guess now prefers the model whose whole name appears in the print name (e.g. "Crysknife Hilt" for a "Crysknife Hilt_120pc" print instead of "Crysknife Blade_120pc"). Prints whose file the printer deleted after printing (current Rinkhals on the Anycubic Kobra S1) are still offered and weighed by length and spool. Found through a third anonymous test report of an Anycubic Kobra S1 with ACE Pro 2.
- Importing large folders no longer freezes the window (macOS: spinning beachball, Windows: "Not responding"), neither when adopting an existing folder structure during setup nor when dragging a folder into the window. The app now reads the files in the background and saves them in small batches, so you can keep using it while the import runs. Reported in a forum for an import from an external drive.
- Right-clicking outside text fields no longer opens the built-in browser menu ("Reload", "Back", "Print" …). "Reload" looked like "refresh the catalog" but only reloaded the interface. In text fields and on selected text the menu stays for copy and paste.
- Printer connection: with multi-material units (AMS, ACE, MMU) the suggested material is now the one that was used most in the print, not simply the first loaded slot (e.g. PETG instead of PLA for a print that used 66 g PETG and 0.35 g PLA).
- Printer connection: prints that used no filament at all (e.g. cancelled right at the start) are no longer offered as "new print" with 0 g.
- Printer connection: the catalog model is now also found when the Anycubic slicer (Kobra S1) names the file like "Axle Cleaning Tool_plate_1(1)", "slide(01)" or with a date in front ("0926-1506-…"); such files used to be suggested only as unsure or not at all. Found through a second anonymous test report of an Anycubic Kobra S1 with Rinkhals.
- Printer connection: prints from printers whose clock is wrong (no time sync, e.g. a Qidi Smart 3 whose clock was in 2023) were never found, because the app compared the printer's times with the computer's time. The app now reads the printer's clock with every connection test, corrects any difference of more than 5 minutes, and stores the end times in the computer's time. Under "Manage printers", the note "The printer's clock is wrong" shows both times and suggests turning on time sync (NTP) on the printer. Found through an anonymous test report of a Qidi Smart 3 (Moonraker v0.7.1), whose answers are now part of the automated tests.

## [0.14.0] - 2026-09-26

### Added

- **Printer connection (Klipper/Moonraker):** New “Printers” settings tab with the “Printer connection” switch (off by default). Under “Manage printers” you can enter and test type and address per printer. The app asks connected printers at startup, every 5 minutes and on demand for finished prints, reads the filament actually extruded (for aborted prints only up to the abort) and converts it to grams. The filament storage then shows “N new prints waiting for confirmation”: in the dialog you check the spool (suggested: the one loaded in the printer) and the catalog model (suggested from the file name) per print, then confirm or ignore it. Nothing is deducted before you confirm; with a model, a print log entry is added and the model is marked as printed. Only prints ending after the first connection are deducted. The app only talks to addresses you entered yourself on your home network, only reads, and never changes anything on the printer. Tested with a Sovol SV08. Resin bottles are never suggested or deducted by the printer connection.
- **Resin printers with a resin vat:** Under “Manage printers” you now choose “Filament” or “Resin” next to the name when adding a printer; the kind is fixed afterwards, existing printers are filament printers. A resin printer gets exactly one “Resin vat” for one bottle instead of the spool holder; it can't be renamed or deleted, and resin printers have no further units and no printer connection. In the “Resin” view of the filament storage it appears in the right-hand column: insert a bottle by dragging it or via the vat's menu (which only lists resin bottles), the vat shows the bottle, its color and the remaining ml, “Unload” returns it to its home location, and “− Use” is available for the inserted bottle too. “Is there enough filament?”, the cost estimate and the queue icon ignore resin printers.

### Changed

- Resin bottles now only fit into the resin vat of a resin printer, and filament spools never go into a resin vat. While dragging, a slot that doesn't fit is no longer highlighted, the slot menu only lists matching entries, and a loaded entry can only be switched to the other kind after unloading it. The right-hand column of the filament storage shows only filament or only resin printers, depending on the view. Older catalogs and backups are converted automatically when opened.
- Printer connection: the matching catalog model is also suggested when the slicer puts the printer model or a date in front of the file name or appends the plate as “plate(01)” (e.g. Anycubic Kobra S1 with Rinkhals, thanks to an anonymous tester).
- The update check now correctly recognizes preview versions (e.g. "0.14.0-gharac") as older than the matching final release, instead of never reporting an update.
- Internal quality checks: test code is now clippy-clean, plus an automated CI check (TypeScript, tests, clippy) and a weekly dependency security audit (cargo-deny, npm audit).

## [0.13.1] - 2026-09-25

### Added

- Filament stock: **Resin**. "Filament | Resin" at the top of the stock switches between spools and resin bottles; the app remembers your choice. Overview, list, search, filters and stats apply to the selected type ("Total bottles", amounts in ml). Resin bottles show a bottle icon, the remaining amount in ml and the bottle size instead of the diameter; the status (in stock/low/empty) follows the same rules. "− Use" deducts the milliliters you used (to 0.1 ml, never below 0). New entries get the type of the currently selected area (no switch in the form), and material and manufacturer suggest matching values; for resin the amount is called "Volume (ml)" and there is no diameter. Resin never goes into a printer slot and is left out of "Is there enough filament?", the material cost estimate, the queue's filament symbol and gram totals. All existing entries stay filament, and older backups can still be restored.
- Filament stock: **Restock**. Every card has a "＋ Restock" button at the bottom left, and every row in the list view has a "＋" button. A small window adds 1 to 20 new, full spools or bottles with the same details (type, material, manufacturer, color name, color value, image, diameter). Amount, price per item and storage location are prefilled from the template (storage location: its home location if it currently sits in a printer) and can be changed first. New entries always go to storage. Everything is created in one step: if anything fails (for example because the template was deleted in the meantime), nothing is created. The new cards get a brief green outline, and a message states how many were added. Escape or a click outside closes the window without adding anything.
- Filament stock: **Double-clicking** a card or a table row opens the edit form (same as ✎). Double-clicks on buttons don't trigger it.
- Filament stock: Remaining weights are stored and shown to 0.1 g.

### Changed

- The 3D preview now shows models in coral instead of beige, so they stand out clearly from the background in both the light and the dark theme.

### Fixed

- Filament stock: The image field in the spool form ("Drop an image here or click") now also accepts images dropped onto it via **drag & drop**; previously only clicking worked. Exactly one PNG, JPG or WebP file up to 5 MB is accepted (same as the click upload). The field is highlighted while you drag over it. Several files, a different file type or an image that is too large show a notice right below the image field, and saving keeps the form open until another image is chosen or the notice is closed. A drop in the filament stock never starts a model import.
- Filament stock, list view: spools without their own image show a spool icon in the spool color instead of an empty square that looked like a checkbox.

## [0.13.0] - 2026-09-24

### Added

- Extract archives directly: archives added via "Import → Files…" or drag & drop (`.zip`, `.7z`, `.rar` (RAR4/RAR5), `.tar`, `.tar.gz`/`.tgz`, `.tar.bz2`/`.tbz2`, `.tar.xz`/`.txz`, `.tar.zst`/`.tzst`) open a dialog: target folder (prefilled with the active catalog folder or the storage location), one subfolder per archive, a choice between "new numbered folder" and "merge" when the folder already exists (existing files stay unchanged), and optional deletion of the original archives after extraction (off by default; an archive is only deleted when every entry was extracted – if anything was skipped, it stays in place and the result banner names the reason). Images, instructions, and license files inside stay next to the models. Folder import still does not extract anything.
- Extraction safety: entries with `..`, absolute paths, or drive letters (zip slip) and symlinks are skipped. Executables, scripts, and shortcuts (`.exe`, `.bat`, `.ps1`, `.lnk`, `.url`, `desktop.ini`, `.desktop`, `.app`, etc.) are never extracted. No entry may write into protected system locations, extracted files are never executable, and the download's "from the internet" mark (Windows Mark-of-the-Web, macOS quarantine) is carried over to the extracted files. Each archive is limited to 2 GB unpacked and 10,000 entries (also against forged size headers), plus memory limits for decompression. RAR entries are extracted one at a time in memory; an entry over 1 GB makes the whole archive fail (anything already extracted is removed). File references in RAR archives (file-copy/hardlink entries created with `rar -oi`) never take over the content of the referenced file: they are skipped, yield an empty file when their size is 0, or make the whole archive fail on a checksum error. Only archives that actually came in through the file dialog or drag & drop are extracted (verified by the backend itself). Only catalog folders or a folder chosen in one of the app's folder-selection dialogs can be the target; folders that contain protected locations (e.g. the home directory itself) are blocked as a target. On any error everything already extracted is removed again.
- Filament storage: **printers & AMS slots**. Printers and their multi-material units can be added via "Manage printers" – with templates for Bambu AMS/AMS lite/AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro and spool holder, or as a custom unit with 1–16 slots; name and order can be changed; every new printer automatically gets a spool holder (1 slot), so printers without an AMS can take a spool right away. Spools go in by drag & drop or via the slot menu; loading into an occupied slot sends the spool already there back to its home location, slot to slot moves the spool. Loaded spools are listed in their own column to the right of the storage and still count towards the total stock. When unloaded, a spool automatically returns to its home location (notice with "Change"). Deleting a unit or printer sends its spools back as well.
- Filament storage: spools now have a **color value** (palette of 16 common filament colors or hex input) in addition to the color name; known color names of existing spools (e.g. "Black", "Galaxy Black", "Dark blue") are converted automatically on update.
- Automatic tags in the interface language: the tags assigned on import ("mehrteilig", "miniatur", "grossformat", "mehrfarbig") now appear in English (multipart, mini, large, multicolor), Spanish and French when the interface is set to that language. Search finds them under both names. Typing one of these names in another language by hand (e.g. "Multipart") adds the existing tag instead of a second one. Existing tags with such names (e.g. from file names) are merged into the automatic tag once on the next start, including in saved filters, except the ambiguous words "mini", "large" and "grande", which are only mapped to the automatic tag when typed by hand.
- Tag suggestions from file names now also ignore English, Spanish and French filler words (e.g. "untitled", "copia", "nouveau").
- Filament inventory: **"Is there enough filament?"** – for 3MF files sliced in Bambu Studio or OrcaSlicer, the detail page compares the filament requirement (summed over all plates) with your spools: same material and similar color (CIEDE2000 color distance). For each filament it shows "enough", "enough with spool change", "not enough" (with the missing amount) or "unclear", plus the matching spool with its remaining weight and whether it is loaded in a printer (printer · unit · slot) or where it is stored. The print queue shows the status as a symbol per entry and works top to bottom with the combined requirement. Nothing is deducted.
- **Tools in the sidebar:** a new section groups the print queue (collapsible, reorder by dragging as before), the views "Recently viewed" (the 20 most recently viewed models), "Recently added" (last 7 days), "Favorites" (all models marked with a heart, alphabetical) and "Duplicates" (models with identical file content, grouped) as well as the cleanup suggestions – each with a count. Filament inventory and trash stay in the left rail as before. A selected view appears as a filter chip at the top and can be combined with folders, tags and search.

### Fixed

- Robustness: renaming or moving folders no longer terminates the app abruptly on an inconsistent folder hierarchy (e.g. from a crafted catalog backup); it aborts with an error message instead.
- Catalog backup: importing now also checks the data types of every column; a crafted backup with wrong-typed values (e.g. text instead of a number) is rejected instead of causing load errors afterward.
- Sorting by "Recently viewed" now takes all models into account, not only those already opened in the current session.

## [0.12.1] - 2026-09-23

### Fixed

- The app no longer started (crashed right after launch, without an error message) when the catalog still contained entries from the former Google Drive integration (removed in v0.5.0). The STEP/OBJ database migration introduced in v0.11.0 rebuilds the file table with a stricter check and failed on these entries ("CHECK constraint failed: origin IN ('local')"). Such entries are now turned into regular local entries during the migration – tags, collections, and all other data are preserved. The catalog itself was never damaged: the failed migration was always rolled back completely.
- Also includes the build fixes already delivered silently into the downloads after v0.12.0: the Linux AppImage starts again on systems with newer Mesa (EGL crash caused by bundled, outdated Wayland/X11 libraries), and a true universal DMG (Apple Silicon + Intel) for macOS.

## [0.12.0] - 2026-09-21

### Added

- STEP preview (`.stp`/`.step`) is now available on **all three platforms** — Linux, Windows, and macOS. Each platform has two download variants: one with STEP preview (file name with the `-step` suffix, includes Open CASCADE Technology/OCCT) and a smaller one without (STEP files can still be cataloged — tags, search, renaming, trash — just without 3D preview and without automatically derived dimensions/volume/body count). Assemblies are intentionally shown as one combined preview mesh; STEP still cannot be opened directly in the slicer. Faulty or oversized STEP files stay in the catalog without automatically derived metadata instead of aborting the import.
- Windows: MSI with bundled OCCT DLLs (`build-windows-step.yml`, OCCT built via a pinned vcpkg manifest). macOS: DMG with the OCCT `.dylib`s directly inside the app bundle (`build-macos-step.yml`, rewritten to `@executable_path`-relative paths via `dylibbundler`). Both verified on real target systems without a preinstalled OCCT — the app starts and the STEP preview works even when OCCT is not installed separately on the target machine.
- The OCCT integration is an optional Cargo feature (`step-preview`, enabled by default) and can be removed completely from the build with `--no-default-features` — which is exactly what produces the smaller download variant without STEP preview.
- Automatic slicer detection now also searches known install locations on macOS (Bambu Studio, OrcaSlicer, etc.), matching the existing Linux/Windows support.
- Open CASCADE is dynamically linked under LGPL-2.1 with the Open CASCADE exception. Full license texts, source information, and the documented `opencascade-sys` compatibility fork are provided with the source code and the program package; details are in `THIRD-PARTY-LICENSES.md`.

### Fixed

- The "Third-party licenses" row in the Info tab of the settings wrapped label and value onto two lines, unlike the other rows there — text shortened in all four languages.
- Four security unit tests for the protected-system-directory check failed on macOS because `/home` is an automounter symlink to `/System/Volumes/Data/home` there and `/var` is a symlink to `/private/var` — a pure test bug (non-existent test paths were only canonicalized on one side), not a defect in the actual check logic.

## [0.11.0] - 2026-09-20

### Added

- STEP files (`.stp`/`.step`) can now be cataloged — like 3MF/STL with tags, search, renaming, moving, and trash, but (for now) without a 3D preview, since STEP is parametric CAD geometry rather than a triangle mesh. STEP files are deliberately not launchable directly in a slicer, as most slicers can't import raw STEP.
- OBJ files (`.obj`) can now be cataloged — including a full 3D preview, since OBJ (unlike STEP) is a plain triangle mesh. OBJ files can be opened directly in a slicer, just like 3MF/STL.

## [0.10.1] - 2026-09-20

### Fixed

- Grid arrow-key navigation didn't scroll along when the newly selected tile left the visible area — you'd keep navigating "blind" without seeing which model was currently selected.

## [0.10.0] - 2026-09-20

### Added

- Models can now be renamed directly: context menu → "Rename", inline in the same popup as the delete confirmation. The file extension (.3mf/.stl) is shown fixed and cannot be edited. If a rename moves the model out of the visible area (default sort is by name), the view scrolls to it automatically.
- Real spatial grid navigation: Up/Down now jumps to the next row based on actual rendered tile position, instead of just the next/previous item in list order (previously Down behaved like Right).
- Space bar toggles the multi-select checkbox of the currently selected model.

## [0.9.0] - 2026-09-20

### Added

- Keyboard shortcuts: `/` focuses search, arrow keys move the selection through the currently filtered/sorted model list, Delete/Backspace opens the existing bulk-delete confirmation when a multi-selection is active (does not delete directly). All three are inert while focus is inside a text field.
- Multi-select action bar: tags can now be added to ("Add tag") or removed from ("Remove tag", dropdown listing every tag present in the selection) several selected models at once — previously each model had to be opened individually for this.
- Search now also matches tags, creator and the file path, in addition to the file name.

### Fixed

- The slicer name in settings could nearly disappear entirely for long names (e.g. truncated to "B.."), because it shared a line with the "Default" badge with no minimum width for the name ([GitHub Issue #10](https://github.com/Bexxs75/3mf-katalog-manager/issues/10)). The name now always gets its own full-width line; the badge sits on the line below, in front of the executable path.
- The sidebar creator filter silently matched nothing for any model loaded only through the slim catalog summary, because `creator` was missing from that projection and hardcoded to `null` on the frontend - the same bug class already fixed for the 3D-preview snapshot. Effectively affected the entire catalog until a model was opened individually.

### Removed

- Removed the "Import folder as collection" import option: since folders became real filesystem directories, this option already created a regular folder as a side effect (identical to "Folder...") and additionally packed the files into a collection — its original purpose (forcing some grouping while folders were still purely virtual) no longer applies. Collections can still be created via the multi-select action bar ("Add to collection").

## [0.8.1] - 2026-09-20

### Security

- Internal hardening following the [senior code review from 2026-09-19](docs/superpowers/plans/2026-09-19-senior-code-review-fixes.md) (14 tasks plus a final whole-branch review): database migrations now run through a proper, versioned migration system (`db/migrations.rs`) instead of silently-executed `ALTER TABLE` statements; several error paths when deleting/restoring files from the trash (single and multi-select) now reliably move a file back if it had already been physically moved but its database entry couldn't be updated, instead of leaving it stranded. No visible functional change, purely internal robustness.

### Changed

- Slicer registration (name, executable path, auto-detected or manually added) now lives in the catalog database instead of localStorage. On first launch after the update, only automatically detectable slicers (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura at known install locations) are re-found by the startup scan; manually added, custom executable paths are NOT carried over across the upgrade and must be re-added if still needed. Restoring a catalog backup leaves locally registered slicers untouched; slicer entries that were part of the backup itself (e.g. from a different machine) are NOT restored and must be re-added manually if needed — local slicer configuration is therefore never lost through a backup restore.
- The previously exported, but no-longer-used localStorage key for the old, local slicer list is no longer included in catalog backups (it could have leaked a machine-local executable path).

### Fixed

- The catalog overview (grid/folder/list) didn't show 3D previews already rendered in the background unless a model was opened individually: the slim summary query for the overview deliberately left out the rendered snapshot (assuming it was "the large blob"), even though it's on average smaller than the embedded thumbnail that was already included (~8.9 KB vs. ~54 KB). Models without their own embedded thumbnail (e.g. STL files) therefore permanently showed only the empty "3D preview" placeholder, even though a finished snapshot had long been saved in the database.

## [0.8.0] - 2026-09-19

### Added

- New "Folder" view: models can be shown grouped by folder (as a tile grid or row list), nested subfolders indented with a connecting line, individually collapsible (state persists). Folder headers and files can be dragged directly within this view, exactly like the existing sidebar behavior.
- Update check: on startup, silently checks once whether a newer version is available on GitHub (no automatic download); when found, shows a dismissible hint bottom-right, also available on demand from the new "Info" tab in settings.

### Changed

- Settings split into 4 tabs (General, Slicer, Catalog, Info) instead of one long scrolling list; the density setting (Compact/Comfort) is now part of "Appearance" instead of its own section.

## [0.7.8] - 2026-09-19

### Changed

- Frontend refactor: `App.tsx` (previously 1148 lines, 48 state/effect hooks, 29 inline `invoke()` calls) split into focused hooks (`useCatalogStore`, `useCatalogFilters`, `useCollections`, `useBulkSelection`, `useFileImport`, `useFolderDragAndDrop`, `useCatalogBackup`, `useCatalogCleanup`, `useSlicerLauncher`), a typed `src/lib/api/*` wrapper around all Tauri commands, and three extracted components (`TrashView`, `CatalogWorkspace`, `BulkActionToolbar`). `App.tsx` is now around 310 lines of pure composition. First automated frontend test suite (Vitest + Testing Library) introduced. No behavior change

### Security

- General ISO-27000-oriented security review of the entire codebase performed ([Security Review 2026-09-19](docs/security/security-review-2026-09-19.md)). Four High findings fixed, all tracing to the same root cause: imported catalog backups were only partially treated as untrusted.
  - A slicer launch list from a foreign backup could make an arbitrary program launchable (e.g. `/bin/sh`) — now skipped on import, remaining settings checked against a value whitelist (CWE-829)
  - `files.name`/`trash_path` from an imported catalog could trigger arbitrary writes or automatic deletion of unrelated files — now fully validated, or contained to the real trash directory (CWE-22, CWE-829)
  - `source_url` was only validated on write, not on read — a `javascript:` link could have executed code in the app context on click, now filtered on both backend and frontend
  - No size limit when extracting 3MF/backup zip entries (zip-bomb risk) — now capped at 16-256 MB depending on entry type, checked before full decompression
  - Also fixed: path validation without canonicalization (bypassable via `../`/symlinks), missing validation of the slicer file argument, missing size limit on render snapshots
  - Deleted an unused file containing plaintext Google OAuth credentials (leftover from the cloud integration removed 2026-09-12)

### Fixed

- Dragging a folder in the sidebar unintentionally selected text (mouse-based drag-and-drop instead of native HTML5 DnD); the dragged folder was also visually indistinguishable from the others — now shows reduced opacity while dragging

## [0.7.7] - 2026-09-18

### Security

- Imported catalog backups (`import_catalog`) could set `folders.path`/`files.path` to arbitrary locations, which were then passed unchecked to `fs::rename`/`fs::create_dir` (`create_folder`, `rename_folder`, `move_folder`, `move_file_to_folder`) — a crafted backup ZIP could have pointed these at e.g. autostart directories ([Security review 2026-09-18](docs/security/security-review-2026-09-18.md), Finding 1, CWE-829). New `reject_if_sensitive_path` check rejects targets inside known sensitive system directories (config/autostart/SSH/system directories), both directly on import and on every later folder/file move
- Temporary catalog database copies during export/import (`export_catalog`, `import_catalog`) were written to shared `/tmp` with predictable, PID-based names and default permissions (CWE-377) — readable by other local users on multi-user systems, or vulnerable to a symlink race. Now created exclusively (`create_new`, fails instead of following an existing symlink) and hardened to `0600` like `catalog.db`

### Added

- GitHub Actions workflows `build-macos.yml` and `build-windows.yml` (manual `workflow_dispatch` trigger only): build unsigned `.dmg` and `.msi` packages entirely on GitHub's own cloud runners, no local Mac/Windows toolchain required. Both outputs were added to the existing [v0.7.6 release](https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/v0.7.6), which now covers Linux, macOS, and Windows
- Illustrated user guide (`docs/benutzerhandbuch/BENUTZERHANDBUCH.md`, bilingual DE+EN) for beginners with no prior knowledge of the app, linked from the README. All screenshots show entirely made-up sample data (models, filament spools) with German UI labels, no real user data

## [0.7.6] - 2026-09-16

### Added

- Default slicer: a radio button per row in Settings picks which slicer "Open in slicer" uses ([GitHub Issue #7](https://github.com/Bexxs75/3mf-katalog-manager/issues/7)). Replaces the previous implicit "last used" logic (`lastUsedId`, silently overwritten on every click) with a visible, user-chosen default (`primaryId`). Existing `lastUsedId` values in localStorage are adopted as the initial default on first load. The very first configured slicer becomes the default automatically

### Changed

- `DetailPanel.tsx`: the split-button-plus-dropdown for switching the target slicer on the fly is gone in favor of the new default slicer — consistent behavior across all three entry points (context menu, detail panel, detail page), which now all use the same slicer set in Settings. The context menu needed no change for this, since it already called the action without a fixed slicer choice

## [0.7.5] - 2026-09-16

### Fixed

- List and grid view: scrolling to the end could still be dragged further past the content on Linux (WebKitGTK), an elastic rubber-band overscroll instead of stopping at the end ([GitHub Issue #5](https://github.com/Bexxs75/3mf-katalog-manager/issues/5)). The v0.7.4 fix (`overscroll-behavior: contain` on the two main scroll containers) wasn't enough — the entire window content (including the header/sidebar outside those containers) visibly shifted along with the bounce, because per spec `contain` only stops chaining to ancestor elements, not the bounce effect on the page itself. Now additionally sets `overscroll-behavior: none` on `html`/`body`, which suppresses the page-level bounce at the root

### Reverted

- The pinch-zoom fix from v0.7.4 ([GitHub Issue #6](https://github.com/Bexxs75/3mf-katalog-manager/issues/6)) has been reverted: further analysis showed the observed magnification was the notebook's own screen/trackpad zoom feature (OS level), not an app bug. The global `wheel` listener in `App.tsx` never addressed the actual cause anyway, so it was removed rather than kept as unnecessary complexity for something that isn't an app problem

## [0.7.3] - 2026-09-13

### Fixed

- 3D preview: models could no longer be cleanly rotated around their own upright axis by dragging — 3MF/STL geometry is Z-up (build plate = XY plane, Z = print height), but Three.js/OrbitControls assume Y-up. This left the model's upright axis crosswise to the camera's rotation axis: free dragging tipped it onto its side instead of spinning it like a turntable. Model geometry is now rotated by -90° around the X axis once on load, so every rotation (mouse drag, auto-rotation, arrow buttons) keeps the figure upright while still allowing free tilting

## [0.7.2] - 2026-09-13

### Fixed

- Importing many files at once (folder import) was noticeably slow: every imported file used to open and commit its own database transaction, and SQLite fsyncs on every commit — for a folder with many models this added up to many individual disk syncs one after another. The whole batch now runs inside a single transaction with one commit at the end

## [0.7.1] - 2026-09-13

### Security

- Fixed path traversal in `create_folder`/`rename_folder` (CWE-22, found during a review against ISO/IEC 27002 A.8.28): the folder name was used in path operations without validation, so a value like `../../etc/x` or an absolute path could have triggered a real directory operation far outside the catalog's folder tree — directly reachable via the existing "+ New folder" input field for `create_folder`. A new shared validation helper now rejects path separators, `.`/`..`, and empty names. `open_in_file_manager` additionally now verifies the given path is a real, existing directory before opening it

## [0.7.0] - 2026-09-13

### Added

- Material cost estimate: for models with real slicer filament usage, the detail page now also shows an estimated material cost, computed from the consumption per filament and the average price of matching spools in the filament inventory (matched by material type; color is deliberately not considered); if no price is found it's clearly shown as "unknown" rather than 0
- Print log: the model detail page can now keep a log of multiple print attempts in addition to the existing print-status toggle — date, optional note, optional photo per entry, deliberately independent of print status (no automatic derivation in either direction)
- Catalog backup (export/import): a new section in the settings panel backs up the entire catalog database plus settings (theme, language, slicer list, view) as a ZIP file; import (confirmation-gated, since destructive) safely replaces the current catalog — the old database is never deleted, only set aside as a timestamped `.bak-<timestamp>` file, with automatic restoration if the import fails; after a successful import the app automatically reloads so no stale model IDs remain in the catalog
- Navigation rail (fixed left icon bar) replaces the previous catalog/filament-storage switch button in the header as well as the trash icon; the settings gear moved there too. Design was aligned with the user via a clickable HTML prototype
- Real folder structure: folders in the catalog now mirror real directories on disk. Importing a folder structure automatically builds a matching hierarchy in the database (recursive, including subfolders); the sidebar shows an expandable/collapsible folder tree instead of the previous (practically always-empty) flat list. Files and folders can be dragged to **physically** move them — including recursive path updates for every affected subfolder/file and protection against moving a folder into its own descendant; a new "+ New folder" button creates real directories
- Collections are now part of the left sidebar (with a "view all" gallery and inline creation) instead of a separate tab in the content area
- Catalog storage location setup: a dialog on first launch (reachable anytime afterward via settings) explains the new meaning of folders and offers to adopt an existing folder structure or set up a new, even empty, storage location — noting which file types are captured (.3mf/.stl) and that already-packed archives (e.g. .zip) are not considered. "Import files" then places single files into the currently active folder or the configured storage location, instead of always landing at the root. New "Open folder in file manager" button (in the dialog and in settings)

### Changed

- Unified card corner radius across the catalog grid, collections gallery, and filament inventory (10px, regardless of UI density)
- The header ("3MF Katalog Manager") now spans the full window width; the navigation rail starts only below it
- Sidebar: removed the "Creators" and "Saved filters" sections (no longer needed); "Tags" now appears before the queue

### Fixed

- Live 3D preview silently failed for very large models (several hundred thousand to over a million vertices) in the release build ("preview unavailable"): Tauri delivers large binary IPC responses via a separate internal `fetch()`, which the Content Security Policy blocked without an explicit `connect-src` directive. Only affected exceptionally large files; smaller 3mf models were never affected

## [0.6.0] - 2026-09-13

First tagged release. The individual sections below stem from several development days (2026-09-12 and 2026-09-13), see the note above on retroactive versioning.

### Added

- Filament usage from sliced OrcaSlicer/Bambu Studio 3mf files: reads `Metadata/slice_info.config` on import and shows the real, slicer-calculated weight on the model detail page instead of the previous rough estimate from volume × material density — including a breakdown per build plate and filament (type, color, grams, meters). New "Rescan metadata" button re-reads an already-catalogued file from its path if it has since been re-sliced and overwritten in OrcaSlicer/Bambu Studio (incl. a visible success message, error/success scoped per model). Deliberately out of scope: live printer integration, headless slicing, automatic deduction from the filament inventory
- Filament inventory redesign (following user feedback that it was "not good/intuitive" + a mockup review with 3 proposals): new **storage location** field (autocomplete from previously used locations); local **dashboard/list** toggle directly in the filament inventory (card grid with stock bar/status color, or a sortable table in the style of warehouse management software); stats bar (total spools, remaining stock, occupied storage slots, low/empty) and status filter chips (low/empty); new theme tokens `--good`/`--warn`/`--crit` for standalone status colors; creation form as a side panel with sections (image/identification/storage/stock) instead of the previous cramped 7-field bar, incl. a live preview of the stock bar; "spool count" stepper when creating new spools creates several independent spools with the same values at once
- Filament inventory: curated autocomplete suggestion list of common FDM materials (PLA, PETG, ABS, ASA, TPU, Nylon, PC, PEEK, carbon-fiber variants, etc.) and filament manufacturers (Bambu Lab, Prusament, Polymaker, eSUN, SUNLU, Fillamentum, ColorFabb, etc.) for the material/manufacturer fields; own theme-consistent `AutocompleteInput` component
- New app icon: isometric 3D-printing layer cube, colors computed directly from the real theme tokens (oklch → sRGB), replaces the generic Tauri default icon on all platforms
- Content Security Policy enabled (`tauri.conf.json`)
- Windows `.msi` build verified end-to-end on a Windows 11 VM (QEMU/KVM): build, installation, icon extraction from the installed `.exe` for visual verification

### Changed

- App display name (window title, installer/taskbar name) corrected from "mf-katalog-manager" to "3MF Katalog Manager" — a Cargo crate name may not start with a digit, which is why the very first project scaffold chose "mf-katalog-manager" instead of "3mf-katalog-manager". App identifier and data folder are unchanged
- Source-URL editing in the detail area (compact/comfort side panel, model detail page) consolidated into a shared `useEditableSourceUrl` hook, previously triplicated with identical logic

### Security

- Full code review (senior-dev review against OWASP Top 10 / CWE / ISO 27002 A.8.28), documented in [GitHub Issue #1](https://github.com/Bexxs75/3mf-katalog-manager/issues/1): the Content Security Policy was completely disabled (`csp: null`) — now set to a restrictive policy (`default-src 'self'`, `img-src` allows `data:` for base64 thumbnails); a model's source URL now only accepts `http(s)://` links server-side (previously allowed a `javascript:`/`data:` value to land as a clickable `<a href>` in the WebView); "open in slicer" now checks before launching that the given path points to an existing, executable file instead of passing any string to `process::Command` unchecked
- App data directory (`0700`) and `catalog.db` (`0600`) are hardened on startup under Unix (ISO 27002 A.8.28)
- Various cleanup from the same review (low priority, no security impact): removed the dead Tauri demo command (`greet`), replaced the deprecated `quick_xml` attribute API (`unescape_value` → `normalized_value`), the STL parser now reads the facet count via the same bounds-checked access as the other values instead of implicitly relying on call order, several unused code paths removed or marked "test-only"/"kept deliberately"

### Fixed

- Rotation buttons in the detail page's 3D viewer: hover effect (`bg-white/10`) was practically invisible in the light theme, now theme-consistent via a token; missing `cursor-pointer` added to all three buttons
- Collections, six deferred minor findings: model card count display didn't use real plural forms; dead i18n key `backToCollectionsLabel` removed; multi-select persisted when switching between views/collections; "import folder as collection" didn't detect file duplicates cataloged under a different path; drag-to-reorder started without a tolerance threshold from anywhere on the card; `list_collection_files` loaded per model individually (N+1) instead of batched
- Filament autocomplete: the first version used a native `<input list>`/`<datalist>`, whose suggestion popup is rendered by the operating system/WebKit and doesn't adapt to the dark app theme (appeared as a white system popup) — replaced with the app's own theme-consistent `AutocompleteInput` component
- The "spool count" field in the filament creation form showed both its own -/+ buttons and the number field's native browser spinner arrows at the same time — native spinners hidden via CSS

## [0.5.0] - 2026-09-12

### Added

- File/folder dialogs use the native XDG desktop portal instead of a generic GTK dialog — on KDE, for example, the real Kirigami dialog with Dolphin's folder sorting now appears
- Model detail page: full-screen view (double-click a model) with a large 3D preview, all metadata, and build-plate count for Bambu Studio/OrcaSlicer 3MF files (best-effort detection); the existing side panel remains for quick single selection
- Rotation controls in the detail page's 3D viewer: play/pause button for continuous auto-rotation plus ←/→ buttons for 15° steps, in addition to free mouse dragging; auto-rotation automatically pauses on manual mouse interaction
- Trash instead of immediate hard delete: deleted models are first moved to a trash directory and remain recoverable there (own trash view via a new header icon with a count badge, incl. 3D preview); permanent delete and "empty trash" then permanently remove the file and catalog entry
- Multi-select in the catalog overview: checkbox per card/row, "select all" (respects active filters), action bar for queue, print status, and delete (with confirmation) across multiple selected models at once
- Sidebar: tags and creators now start collapsed and show as compact, wrapping chips instead of long line lists; tags with only one match are hidden by default (actively selected tags remain visible)
- Context menu (right-click on a card) now also offers "printed"/"not printed" directly
- Automatic slicer detection: scans known installation locations for Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, and UltiMaker Cura at startup (PATH, `/opt`, Flatpak exports, common AppImage locations on Linux; `Program Files`/`Program Files (x86)` on Windows) and adds matches automatically (labeled "auto-detected"); manual addition for custom forks remains available
- "Preferred view" setting (gear menu): determines whether catalog cards and the model detail page default to the embedded file image or a rendered 3D view; with "rendered view", the app automatically and sequentially re-renders missing 3D snapshots in the background — a single file that fails to load doesn't block the rest of the queue
- Collections: a third organizational mechanism alongside folders and tags — a many-to-many association like tags, but with a manually definable order (drag & drop). Created via the multi-select action bar ("add to collection") or via the new "import folder as collection" import option. A new "Collections" tab next to "All Models" opens a card overview of all collections (rename/delete possible); clicking a collection shows its models in a fixed order. Models moved to the trash are correctly hidden in collections and automatically reappear after being restored

### Changed

- A file's image sources (own upload, embedded 3MF/STL thumbnail, rendered 3D snapshot) are no longer prioritized server-side into a fixed `displayImage`, but delivered separately to the frontend — the new "preferred view" setting decides the priority
- Model detail page: viewer column (image/3D preview) is about 25% larger on very wide screens (e.g. 3440×1440), the metadata column on the right stays unchanged
- Sort dropdown styled independently in the dark theme (popover pattern like the existing slicer selector) instead of a native `<select>` element with a light system background and wrong font

### Removed

- Cloud integration (Google Drive) removed entirely: backend module `src-tauri/src/cloud/` incl. all 7 Tauri commands, the `tauri-plugin-opener` dependency, and `oauth2`/`keyring`/`reqwest`/`async-trait`/`tokio` from `Cargo.toml`; frontend UI (cloud accounts sidebar section, cloud import option, sync status displays, origin badges) and related i18n keys removed. `cloud_accounts` table and the `sync_status`/`cloud_id` part of the `origin` value range removed from `schema.sql` or reduced to `'local'` (only effective for new installations — existing databases keep the inert `sync_status`/`cloud_id` columns, since this project has no `DROP COLUMN` migration pattern). Reason: the Google Drive integration remained too unstable/error-prone for everyday use despite repeated rework, and consumed too much attention from more important topics

### Fixed

- White screen on startup on systems with an NVIDIA graphics card (proprietary driver): WebKitGTK's default DMA-BUF hardware rendering is incompatible with the NVIDIA driver (`Failed to create GBM buffer`) — the app now automatically sets the required environment variable on startup
- External slicers (e.g. OrcaSlicer) didn't start reliably from the app when the configured path pointed to an `AppRun` launch script: the app was passing its own AppImage-internal environment unfiltered to the launched process — these variables are now stripped before launching external programs
- Bambu Studio wasn't found by automatic slicer detection on Arch/CachyOS AUR installations, since the AUR package installs the binary as `bambustudio` — added as a third name variant
- Trash bug: if a file's catalog path no longer pointed to a reachable location, deleting it previously caused an immediate, unrecoverable loss instead of moving it to the trash
- Automatic background re-rendering of missing 3D snapshots: a single file that failed to load previously blocked the entire queue permanently; failing files are now skipped. Each finished background rendering instance now explicitly releases its WebGL context
- Collections: models moved to the trash remained visible in the collection detail view and were still counted in the model count; sidebar filters didn't leave the collection view when clicked; the list view still showed the entire catalog while a collection was active

## [0.4.0] - 2026-09-11

### Added

- Comfort view as an alternative to the existing compact interface: significantly larger text, graphics, and controls (card layout inspired by printables.com/model), toggleable in the settings panel, compact view remains the default
- Favorite flag per model (heart icon), visible in both views
- The import button in the header now always opens the dropdown menu directly instead of a split button with an immediate default action

### Security

- `quick-xml` bumped from 0.36.2 to 0.41.0: closes two denial-of-service vulnerabilities (RUSTSEC-2026-0194, RUSTSEC-2026-0195, each CVSS 7.5/High — quadratic runtime on duplicate attribute names and unbounded memory allocation on namespace declarations, respectively), reachable via a crafted `.3mf` file during a normal import. Found in the 2026-09-11 security review (`docs/security/security-review-2026-09-11.md`), confirmed fixed via `cargo audit`

### Fixed

- Comfort view had no visible effect at all in the header, sidebar, list view, filament inventory, context menu, cleanup dialog, and import banner: Tailwind compiled the class `text-[var(--font-size-X)]` as a text *color* instead of font size, fixed with an explicit type hint `text-[length:var(--font-size-X)]`; additionally, folder/tag/creator names in the sidebar previously used Tailwind's fixed `text-xs` class instead of a token (new token `--font-size-item`)
- Sidebar entries (folders/tags/creators) didn't scale with the comfort view

## [0.3.0] - 2026-09-10

### Added

- Filament inventory: standalone spool management (material, manufacturer, color, diameter, original/remaining weight, price, image upload) accessible via a new header icon, independent of the model catalog
- Four small catalog extensions: print-status toggle + weight per model estimated from volume/material, sorting by "last viewed" + NEW badge for recently imported models, creators as their own sidebar filter category (from the designer metadata parsed on 3MF import), automatic detection of exact file duplicates on import (SHA-256 content hash) with a summary message
- Model thumbnails in the grid: image priority own upload > embedded 3MF thumbnail > automatically generated 3D snapshot > placeholder; plus an optional source link per model
- Tags and creators sections in the sidebar are individually collapsible
- Queue ("print next"): ordered, drag-and-drop sortable list in its own collapsible sidebar section; automatically removed when marked as printed
- Saved filters: save the current combination of folder/tag/creator/search/sort under a name, reapply with a click
- Cleanup suggestions: manually triggered catalog scan finds orphaned file paths and stock duplicates; result dialog with individual selection, the oldest duplicate per group stays pre-selected

### Fixed

- Cleanup suggestions: a file that was simultaneously orphaned AND part of a duplicate group could be marked "keep" in the selection dialog and still get deleted — orphaned files are now excluded before duplicate grouping; additionally, a filesystem error during deletion previously aborted the entire selection early instead of skipping individual errors
- Queue: drag & drop reordering didn't respond — native HTML5 drag & drop collided under WebKitGTK with Tauri's window-level detection for OS file-drop import; switched to plain mouse events

## [0.2.0] - 2026-09-09

### Added

- Full multilingual support (German/English/Spanish/French): own context-based i18n system without an external library, `Translations` interface enforces dictionary completeness at compile time, language switcher in the settings panel, persisted in localStorage
- Localized formatting (date, relative time, file size, volume, dimensions) via `Intl` APIs in the frontend
- Google Drive integration: OAuth2 PKCE connection, token storage in the OS keyring, file/folder selection via Google's official picker widget, import with duplicate detection and per-file sync status display (later removed entirely again in 0.5.0)
- Native Rust-side geometry extraction for the 3D preview: ZIP extraction and mesh parsing now run entirely in the backend instead of in the frontend via three.js loaders/`DOMParser`
- "Open in slicer": user configures any number of custom slicer program paths, split button for main selection/switching, context menu entry for the most recently used slicer
- Upload to Google Drive: local files can be uploaded to Google Drive, including target folder selection via the picker widget

### Changed

- Backend now only delivers raw, unformatted model data (`ModelFileDto`); server-side, German-only formatting removed and replaced with frontend-side, language-dependent formatting
- Google Drive OAuth scope `drive.readonly` removed, only `drive.file` + `userinfo.email` remain: `drive.readonly` is a "restricted scope" and would have required a paid CASA security audit for Google verification

### Fixed

- Fixed CSS `@import` order and Rust dependencies
- Orphaned tags (last file with that tag deleted) remained stuck in the database and sidebar
- Files imported from Google Drive used the internal cache filename instead of the real Drive filename
- Connecting/disconnecting a Google Drive account and every authenticated cloud call briefly blocked the Tokio worker/IPC dispatch thread via synchronous D-Bus IPC to the keyring — decoupled via `spawn_blocking`

## [0.1.0] - 2026-09-08

Initial scaffold and core catalog.

### Added

- Tauri project scaffold with an integrated React/TypeScript/Tailwind UI package
- Standalone 3MF parsing module (OPC container, model XML, embedded thumbnail)
- Standalone STL parsing module (ASCII and binary)
- SQLite catalog database (schema, models, repository)
- Automatic tagging heuristics (filename, geometry features)
- Tauri command bridge: frontend uses real backend data instead of sample data
- Live 3D preview in the detail area via three.js
- Import workflow: file dialog, folder selection, drag-and-drop
- Delete function for models with a confirmation dialog and context menu

### Fixed

- Fixed sorting by date and file size

## Known Limitations (as of 0.6.0)

- No cloud integration (see "Removed" in 0.5.0) — local filesystem import only
- "Open in slicer" doesn't support macOS (`.app` bundles need a different launch mechanism than Windows/Linux executables)
- The Windows `.msi` build is manually verified but not part of an automated pipeline; a macOS package (`.dmg`) and code signing for both platforms are still outstanding
- CI/CD pipeline (GitHub Actions) not yet set up
- No automated frontend tests (backend/Rust tests only)

---

# Changelog (Deutsch)

Alle nennenswerten Änderungen an diesem Projekt werden hier dokumentiert.
Format angelehnt an [Keep a Changelog](https://keepachangelog.com/de/1.0.0/), Versionierung nach [Semantic Versioning](https://semver.org/lang/de/).

Rückwirkend versioniert am 2026-09-12: das Projekt lief bis dahin komplett unter der Scaffold-Versionsnummer `0.1.0`, ohne dass Meilensteine markiert wurden. Die folgenden Versionsgrenzen wurden nachträglich anhand von Entwicklungs-Tagen und natürlichen Feature-Abschlüssen (jeweils an einem Dokumentations-Commit) gezogen, keine davon wurde zum jeweiligen Zeitpunkt live getaggt oder veröffentlicht.

## [Unreleased]

### Hinzugefügt

- **Modell-Splitter, KI-Zugang (MCP), freiwillig und ab Werk aus:** „Einstellungen → KI-Zugang (MCP)“ lässt ein KI-Programm, das du selbst als MCP-Client eingerichtet hast (zum Beispiel Claude Desktop oder Claude Code), über das neue Hilfsprogramm `mf-splitter-mcp` mit dem im Splitter geöffneten Modell arbeiten. Die KI kann Maße, Figuren, Filamente und den Netzzustand lesen und je einen Schritt vorschlagen (Schnitt, an Drucker anpassen, Verbinder, Reparatur, nach Farbe trennen). Jeder Vorschlag wird streng geprüft und wartet im Splitter als „Vorschlag von KI wartet“; ausgeführt wird erst nach deiner Freigabe dort, gespeichert wird nur von dir. Die KI sieht keine Dateipfade und keine Druckernamen. Die Verbindung ist rein lokal (ein privater Socket, unter Windows eine benannte Pipe nur für deinen Benutzer) mit einem neuen Schlüssel bei jedem Einschalten; Ausschalten oder Beenden der App trennt sie und verwirft alle offenen Vorschläge. Vor schädlichen Programmen unter deinem eigenen Benutzerkonto schützt das nicht.
- **Modell-Splitter, „Wo teilen?“:** Eine neue Karte oben in der Seitenleiste des Splitters misst das Modell und rechnet vor, ob es auf das Druckbett des im Splitter gewählten Druckers passt, in einer Zeile, die sich zu den Einzelheiten aufklappen lässt (Maße, Körper, Dreiecke, Filamente und wie viele Millimeter in der besten Lage fehlen). Passt es nicht, schlägt sie Schnittebenen je Achse vor, die du an- und abhaken kannst; „Ebenen übernehmen“ trägt sie in „Gerader Schnitt“ ein, geteilt wird erst mit „Teilen“. Die Karte merkt sich, ob du sie geöffnet hast, und folgt bei einer Datei mit mehreren Figuren den gewählten Figuren. Allein aus den Maßen gerechnet, ohne KI; schlägt das Messen fehl, läuft der übrige Splitter weiter.
- **Warnung bei abrasivem Filament:** Ein Drucker kann im Printer Manager jetzt ein „Düsenmaterial“ bekommen (unbekannt, Messing, gehärteter Stahl, Hartmetall, Rubin; „unbekannt“ ist die Vorgabe und warnt nie). Nennt die Datei eines Modells abrasives Filament (Carbon- oder Glasfaser wie PLA-CF, PA-GF, oder nachleuchtend) und hat ein Drucker eine Messingdüse, weist die Detailansicht darauf hin: in einem Hinweis neben der Druckbett-Prüfung („Filament und Düse“). Es ist nur ein Hinweis, nichts wird gesperrt; er richtet sich nach dem Filamenttyp, der in der Datei steht, Holz- und Metallfüllungen werden nicht erkannt. Die Druckervorlagen tragen kein Düsenmaterial ein. Katalog-Schema 70 (eine neue Spalte mit der Vorgabe „unbekannt“); ein Katalog, den eine ältere Version öffnet, funktioniert weiter, aber diese Version zeigt das Material nicht. Funktioniert auch in der Web-Version.
- **Printer Manager, Druckerfoto:** Ein Drucker kann ein eigenes Foto bekommen („Foto wählen…“ in seinem Kopf; PNG, JPEG oder WebP bis 5 MB, auf höchstens 640 px verkleinert und im Katalog gespeichert, also Teil von Sicherung und Wiederherstellung). Die Liste zeigt es als 44-px-Bild neben dem Namen, die Detailansicht größer; ohne Foto erscheint ein neutrales Symbol der Druckerart. „Bild entfernen“ löscht es nach einer kurzen Rückfrage. Herstellerbilder sind nicht enthalten. Katalog-Schema 69 (eine neue Spalte); eine ältere Programmversion öffnet den Katalog weiter, zeigt die Fotos aber nicht. Gilt auch in der Web-Version.
- **Optionale Bilder-Pakete (Mechanismus):** Herstellerbilder für die Druckervorlagen können jetzt als eigenes, optionales „Bilder-Paket“ kommen, das du auf Wunsch unter Einstellungen → Dienste → Zusatzpakete installierst („Verfügbare Pakete suchen“, „Installieren“, „Entfernen“). Ein Paket ist ein signiertes ZIP mit Manifest und WebP-Bildern (lange Kante höchstens 640 px); es wird mit demselben Schlüssel wie Updates geprüft, streng validiert (flache Dateinamen, nur WebP, Hashes, Größengrenzen gegen Zip-Bomben) und atomar in den Datenordner der App installiert, ein fehlgeschlagener Versuch hinterlässt nichts. Ein Bild erscheint nur, wenn sein Manifest Credit-Zeile des Rechteinhabers, Bedingungen der Freigabe mit Datum und eine Quelle nennt; unter Einstellungen → Info → Über die App steht dieser Bildnachweis. Nichts wird von selbst geladen, und nie kommt ein Bild von einem Herstellerserver; die Web-Version kennt keine Pakete. Die Reihenfolge bleibt: eigenes Foto, Paketbild, Symbol. Herstellerbilder sind nicht enthalten und werden noch nicht angeboten; diese Version bringt nur den Mechanismus, getestet mit einem erfundenen Platzhalter-Paket. Übersetzt in Deutsch, Englisch, Spanisch und Französisch.
- **Printer Manager, Vorlagen:** Die Liste zeigt jetzt die Quelle der gewählten Vorlage (gekürzte Domain, als Link) und, auf Deutsch, den Hinweis aus der Prüfung. „Drucker hinzufügen“ speichert Drucker, Angaben und vorgeschlagene Einheiten in einem Schritt im Backend; wird ein Teil abgelehnt, entsteht nichts (vorher konnte ein fehlgeschlagener zweiter Schritt einen Drucker ohne Angaben zurücklassen).
- **Einstellungen → Info → Über die App:** Marken-Hinweis („Hersteller- und Produktnamen sind Marken ihrer jeweiligen Inhaber. Abgebildete Produktbilder (falls vorhanden) gehören den jeweiligen Rechteinhabern.“) und ein Abschnitt „Bildnachweis“ (Quelle, Lizenz, Änderungsvermerk „verkleinert“), der derzeit angibt, dass keine lizenzierten Bilder enthalten sind.
- **Printer Manager:** neue Vorlage Bambu AMS 3P (7 Plätze). Vorhandene Drucker, Einheiten und eingelegte Spulen bleiben unverändert.

- Printer Manager, Druckervorlagen: „Drucker hinzufügen“ bietet jetzt eine durchsuchbare Liste geprüfter Druckervorlagen (53 Filament-, 21 Resin-Drucker), nach Art und Hersteller gruppiert. Eine Vorlage füllt Name, Art, Hersteller, Modell, Bauraum und Bettform und legt die passende Standard-Einheit an, wenn die Quelle genau eine nennt (z. B. CFS für Creality K2, MMU3 für Prusa MK4S, AMS 3H für Bambu H3C). „Eigener Drucker (ohne Vorlage)“ bleibt die Voreinstellung, alles lässt sich danach ändern. Keine Herstellerbilder.
- Bündel eines geteilten Modells: Seitenleiste und Detailseite zeigen die Mitglieder als kleine Bildkarten statt als Liste von Dateinamen, das Original getrennt von den Teilen, die Teile in Farbreihenfolge („Farbe 1 (Weiß)“, „Farbe 3 (Rot)“, „Teil 7“) mit Farbchip, Gewicht und Körperzahl; die Seitenleiste zeigt neun Teile und „Alle zeigen“. Aus dem Splitter gespeicherte Teile tragen nicht mehr das Titelbild des ganzen Modells, der Katalog rendert jedes Teil selbst; früher geteilte Teile zeigen ebenfalls ihre eigene gerenderte Ansicht. Farbteile („Druckbare Farbteile“) liegen flach auf dem Bett: eine Dachseite, die in Dachneigung stand, liegt jetzt auf ihrer breiten Seite, zusammenhängende Körper bleiben ganz. Jede Farbdatei druckt in ihrem einen Filament (keine Bemalungsreste), und Schichttiefe und kleinste Wand richten sich nach Düse und Schichthöhe des Projekts, wenn es sie nennt.
- Modell-Splitter, Bemalen: Wer eine einfache 3MF ohne Filamentliste des Slicers bemalt, bekommt die Palette jetzt in die Datei geschrieben (neue Filamentliste); Ergebnis, 3D-Ansicht und Bild im Katalog zeigen die gemalten Farben. Bambu Studio übernimmt diese Liste bei Dateien aus anderen Programmen nicht, das Ergebnis sagt es. Bei Projekten aus Bambu Studio / OrcaSlicer beginnt die Palette mit den Filamentfarben des Projekts, auch für Plätze, die noch kein Dreieck nutzt. „Im Katalog anzeigen“ öffnet die neu gespeicherte Datei, der Modellwähler zeigt bei jedem Modell den Dateityp, und die Zähler heißen „1 Teil“ / „1 Modell“.
- Testversionen nicht freigegebener Branches werden mit eigener Kennung gebaut (`tools/build-test-bundle.sh`): eigener Katalog und eigene Einstellungen, kein Startmenü-Eintrag, keine automatischen Updates und ein sichtbarer Streifen „Testversion“. Sie können den echten Katalog nicht mehr anfassen.
- Zusatzpaket Modell-Splitter (Gerüst): Ein neuer Abschnitt „Zusatzpakete“ in den Einstellungen installiert, aktualisiert und entfernt das optionale Splitter-Paket (Download nur nach Klick, mit Signaturprüfung, Fortschritt und Abbrechen). Ist es installiert, bietet das Kontextmenü der Modelle „Teilen …“; das öffnet ein Fenster, das den Splitter startet und seine Version zeigt; die Werkzeuge zum Teilen folgen später. Ohne das Paket sieht der Katalog genauso aus und verhält sich wie bisher.
- Modell-Splitter, Ebenenschnitt: „Teilen …“ öffnet jetzt das Fenster „Modell teilen“ mit 3D-Vorschau und den Werkzeugen als Tabs. Der Ebenenschnitt funktioniert: eine oder mehrere Ebenen entlang X, Y oder Z, per Schieber oder in Millimetern gesetzt und bei Bedarf geneigt; die Vorschau zeigt die Ebenen, die entstehenden Teile (auf Wunsch auseinandergezogen) und die Schnittkontur. Die Schnittflächen werden geschlossen, jedes Teil ist druckbar. Das Ergebnis listet die Teile mit Maßen und Volumen; ausgewählte Teile werden als neue Katalogmodelle neben dem Original gespeichert (standardmäßig als Bündel „Teile“ mit ihm verknüpft, die Originaldatei bleibt unverändert) oder als 3MF bzw. STL exportiert. Während der Berechnung gibt es Fortschritt und Abbrechen. „Nach Farbe trennen“, „An Drucker anpassen“ und „Verbinder“ zeigen schon ihre Einstellungen und folgen in einer späteren Version.
- Modell-Splitter, Verbinder: Die Art wird über drei Bilder gewählt (Stift am Teil, loser Dübel, Leiste mit Nut), die Passung als locker, normal oder fest (0,3 / 0,2 / 0,1 mm), die Größe ergibt sich aus den Schnittflächen; alle übrigen Werte liegen unter „Erweitert“. Verbinder kommen in einem Durchgang auf alle Schnittflächen aller Teile, das Ergebnis enthält alle Teile. Schon vor dem Rechnen zeigt die Vorschau, wo die Verbinder sitzen werden, und eine zu kleine Fläche wird sofort gemeldet. Im Ergebnisbild gibt es den Knopf „Verbinder hinzufügen“.
- Modell-Splitter, an Drucker anpassen mit Verbindern in einem Zug: „Verbinder automatisch setzen“ (Art und Passung wie im Verbinder-Schritt, Größe aus den Schnittflächen) setzt Verbinder auf alle Schnittflächen und legt die Teile danach wieder aufs Druckbett. Stifte und Leisten zeigen dabei nie ins Bett: Sie kommen an das Teil, dessen Fläche nach oben zeigt, sonst wird dieses Teil anders hingelegt. Schon vor dem Schneiden zeigt die Vorschau den Plan am Modell (jedes Teil in seiner Farbe, die Schnittebenen und die Verbinder) mit einer Zusammenfassung wie „4 Teile, 6 Verbinder“; geht der Plan mit Verbindern nicht (Fläche zu klein, Sockel bricht durch, Teil passt nicht mehr aufs Bett), wird das sofort gemeldet. Nach einem Anpassen ohne Verbinder ist der Verbinder-Schritt nicht mehr gesperrt.
- Modell-Splitter, neues Layout: Der Splitter arbeitet mit einem Modell. Es kommt über „Im Splitter öffnen“ aus dem Katalog oder über „Modell aus dem Katalog wählen“, einen kleinen Dialog mit Suche und Bildern, der sich auch mit der Tastatur bedienen lässt; die Modellliste daneben entfällt. Die 3D-Ansicht nimmt fast die ganze Fläche ein, die Bedienung liegt in einer festen Seitenleiste rechts: das Modell (Name, Größe, Dreiecke, „Modell wechseln“), die Werkzeuge als immer sichtbare Kacheln (gerader Schnitt, nach Farbe trennen, an Drucker anpassen, Verbinder, prüfen & reparieren; ein gerade nicht nutzbares Werkzeug ist ausgegraut und sagt, warum), die Einstellungen des gewählten Werkzeugs mit den selten gebrauchten Werten unter „Erweitert“ und der Hauptknopf unten. In der 3D-Ansicht stehen ein kurzer Hinweis zum Werkzeug, Rückgängig und Wiederholen für die Ebene, die Ansichtsknöpfe, ein Umschalter „Alle / A / B“, der nur eine Seite der Ebene zeigt, und nach dem Rechnen der Weg zurück und der Export. In schmalen Fenstern rückt die Seitenleiste unter die 3D-Ansicht.
- Modell-Splitter, 3D-Ansicht: Vorschau und Ergebnis stehen auf demselben Rasterboden mit weichem Kontaktschatten wie die Detailansicht und werden gleich beleuchtet; der Boden folgt dem hellen/dunklen Design, liegt unter dem tiefsten Teil (auch bei auseinandergezogenen Teilen) und ist breit genug für den gestrichelten Druckbett-Umriss. Die Teile A und B haben klarere Farben (Orange und Blau, im dunklen Design heller, auch in der Helligkeit verschieden), und das Raster behält Zellgröße und Ausblenden der Detailansicht, auch wenn ein Druckbett gezeigt wird.
- Modell-Splitter, nach Farbe trennen: Die Teile tragen das Filament des Originals mit Farbe und Namen aus dem Projekt (Farbliste, Ergebnisliste, 3D-Ansicht des Ergebnisses, gespeicherte 3MF). Kleine Farbinseln unter einer wählbaren Fläche können die Nachbarfarbe bekommen statt eigene Teile zu werden, und jede Farbe zeigt, wie viele winzige Inseln sie hat. „Verzahnen“ ist jetzt wählbar, wo der Splitter es kann: Auf ebenen Flächen zwischen genau zwei Teilen wächst ein Zapfen aus dem einen Teil in eine Aufnahme im anderen (Höhe und Spiel einstellbar). „Teile mit Stiften verbinden“ geht nach dem Trennen direkt zu den Verbindern, auf den ebenen Schnittflächen zwischen zwei Teilen.

### Behoben

- Modell-Splitter, Farbschichten: Teile liegen nicht mehr über dem Plattenrand oder ineinander. Sie bleiben, wo das Original stand, wenn sie dort passen, sonst rücken sie auf freien Platz ihrer Platte, einer anderen oder einer neuen; leere Platten entfallen.
- Modell-Splitter, Bemalen: Ein neues Filament verlängert jetzt alle Filament-Listen eines Bambu-Projekts. Die Kommandozeile von Bambu Studio stürzte bei solchen Dateien ab.
- Modell-Splitter, Farbschichten: Der Hinweis zu dünnen Wänden nennt die Körper und sagt, ob das Modell selbst so dünn ist oder die Farbgrenze die Ursache ist.
- Modell-Splitter, nach Farbe trennen: Modellierte Figuren, deren Hüllen sich an einer Kante berühren oder die Innenwände ohne Volumen enthalten, brechen nicht mehr mit „Das Modell konnte nicht verarbeitet werden“ ab. Die Hüllen werden an der Berührung getrennt (nichts verschiebt sich), Wände ohne Volumen entfallen. Was sich trotzdem nicht schneiden lässt, bleibt unverändert und wird in seiner Hauptfarbe gedruckt, flache Farbflächen ohne Dicke werden weggelassen, und das Ergebnis sagt das. Ein bemaltes Modell mit Löchern genau an den Farbgrenzen bekommt jetzt eine eigene Meldung mit Abhilfe (zuerst „Prüfen & reparieren“). Jede Teildatei enthält jetzt nur noch ihr eigenes Teil statt der Netze aller Teile.

### Behoben

- Docker-Web-Anleitung (Reverse-Proxy): Fehlt ein Hostname oder Port in `KATALOG_ALLOWED_HOSTS`, antwortet der Server mit 421 „Host nicht zugelassen“, nicht wie dort beschrieben mit 403; die Fehlersuche nennt diesen Fall jetzt.

## [0.19.4] - 2026-11-29
### Geändert
- Papierkorb (Desktop): Nach „Alle wiederherstellen“ werden Einträge, die sich nicht wiederherstellen ließen, mit Grund aufgelistet (zum Beispiel „Datei fehlt“); bei fehlender Datei verweist der Hinweis auf „Endgültig löschen“ im Detailbereich (löscht auch die Begleitdateien dieses Eintrags im Papierkorb). Der Hinweis gilt nur für Einträge, die noch im Papierkorb liegen.
- Der Ordner-Papierkorb-Dialog nennt jetzt, dass die Modellzahl die Modelle in Unterordnern einschließt.
- Docker-Web-Anleitung (Reverse-Proxy): `tls internal` für einen reinen LAN-Namen in Caddy, und bei einem Proxy ohne Port 443 gehört der Port in `KATALOG_ALLOWED_HOSTS`.
### Behoben
- Nach „Verschieben nach …“ oder dem Ablegen von Modellen auf einem Ordner bleiben die verschobenen Modelle nicht mehr ausgewählt (ein folgendes „In den Papierkorb“ hätte sie mitgenommen).

## [0.19.3] - 2026-11-29

### Geändert

- Docker-Web-Anleitung: Der Abschnitt zur STEP-Vorschau weist darauf hin, dass Docker in einem LXC-Container (z. B. Proxmox) Landlock im Host-Kernel braucht, das von keinem Seccomp-Profil blockiert wird; sonst bleibt nur die STEP-Vorschau aus.
- Webserver (Docker): Mit `KATALOG_TRUST_PROXY=1` löst der eigene Healthcheck des Containers die Startwarnung „Proxy-Header von 127.0.0.1 ignoriert“ nicht mehr aus (er sendet selbst einen Forwarded-For-Header von der Loopback-Adresse). Anfragen von anderen Adressen und von Loopback an andere Pfade werden weiter gemeldet.
- Docker-Web-Anleitung (Reverse-Proxy): Die Hostnamen-Variante steht jetzt bei Schritt 1 und nutzt den neutralen Beispielnamen `caddy`; ein Hinweis erklärt, dass der Name bis zu 30 Sekunden nicht auflösbar ist, wenn der Katalog vor dem Proxy startet (Warnung im Log, 403 bei der Anmeldung; `depends_on` vermeidet das).

### Behoben

- Web und Desktop: Nach „Mit Festplatte abgleichen“ funktioniert die Hervorhebung der neu gefundenen Dateien und Ordner wieder. Sie wurde von der Sicherheitsrichtlinie der Seite blockiert und wird jetzt ohne eingebettetes Style-Element gesetzt.
- Web: Wird ein Upload abgelehnt, weil er ein Serverlimit überschreitet (zu viele Dreiecke oder Punkte, entpackt zu groß), sagt die Meldung das jetzt, statt „Die Datei konnte nicht gelesen werden“. Außerdem protokolliert der Server für jeden abgelehnten Upload den Grund des Parsers und den Dateinamen (Ziel `import`), sodass sich eine abgelehnte Datei diagnostizieren lässt. Das macht eine abgelehnte Datei nicht von selbst importierbar: Die Ursache, warum eine Bambu-Studio-3MF abgelehnt wird, ist noch nicht belegt. Das gilt auch für eine STL über dem Dreiecksbudget und eine 3MF mit zu tiefer Komponenten-Verschachtelung. Der eigenständige Server schreibt Warnungen und Fehler jetzt auf stderr (`docker compose logs`); bisher gingen diese Logzeilen ins Leere.
- Die Papierkorb-Frage im Kontextmenü verwendet bei einem Modell die Einzahl („1 Modell“) in allen vier Sprachen.
- Die Logmeldung „could not harden file permissions“ steht nicht mehr unter `startup`, weil sie auch aus dem Entfernen- und Sicherungspfad kommt.

## [0.19.2] - 2026-11-28

### Hinzugefügt

- Webserver (Docker): `KATALOG_TRUSTED_PROXIES` nimmt neben IP-Adressen und CIDR-Bereichen auch Hostnamen an, zum Beispiel einen Compose-Dienstnamen. Namen werden alle 30 Sekunden neu aufgelöst, höchstens 16 Adressen je Name; ein nicht auflösbarer Name vertraut nichts und wird mit einer Warnung gemeldet. Beim Start warnt der Server, wenn ein Eintrag im Loopback-Bereich 127.0.0.0/8 liegt (ein Zahlendreher 127/172). Einmal je Absender-Adresse vermerkt das Log, dass Proxy-Header von einer nicht vertrauten Adresse ignoriert werden. Der Fehlertext „Origin nicht zugelassen“ nennt jetzt KATALOG_TRUST_PROXY und KATALOG_TRUSTED_PROXIES. Die Docker-Web-Anleitung (Reverse-Proxy) ist entsprechend ergänzt.
- Web: Stürzt die Oberfläche ab, steht der Fehlertext jetzt in der Browser-Konsole (F12), und die Absturzseite sagt das (vorher stand dort „im Protokoll“, aber nichts wurde geschrieben).

### Geändert

- Das Häkchen ab 20 Modellen gilt jetzt auch im Papierkorb des Kontextmenüs, im Ordner-Papierkorb-Dialog und im Web-Papierkorb.
- Ist der Katalog für die automatische Sicherung vor „Aus Katalog entfernen“ zu groß (Datenbank über 256 MiB, die sich nicht wiederherstellen ließe), wird nichts entfernt, und eine Meldung erklärt es.

### Behoben

- Die Aufräumregel für die automatischen Sicherungen vor dem Entfernen (neueste 3) löscht nur noch genau die selbst erzeugten Dateinamen, nie andere ZIP-Dateien im Ordner.
- Web: Schlägt beim Papierkorb für einen Ordner mit über 200 Modellen ein späterer Block fehl, bekommen die schon verschobenen Modelle trotzdem „Rückgängig“, und die Meldung bleibt sichtbar.
- Im Papierkorb-Dialog des Kontextmenüs war die Sperre während eines Imports unwirksam (der Knopf war freigeschaltet); jetzt wirkt sie.

## [0.19.1] - 2026-11-28

### Hinzugefügt

- „In den Papierkorb“ lässt sich rückgängig machen: Nach dem Löschen (ein Modell, eine Auswahl, per Tastatur, über das Kontextmenü oder ein ganzer Ordner) bietet der Hinweis „Rückgängig“ an, und Strg+Z (Cmd+Z unter macOS) tut dasselbe. Genau diese Modelle kommen in ihre Ordner zurück, mit Tags, Sammlungen, Bündel, Druckprotokoll und Begleitdateien. Können nicht alle zurück, nennt der Hinweis, wie viele es geschafft haben und warum der Rest nicht; ein Modell, dessen alter Name inzwischen vergeben ist, kommt in der Desktop-App unter neuem Namen zurück. Funktioniert auch in der Weboberfläche.
- Der Papierkorb der Desktop-App hat „Alle wiederherstellen“: holt alles auf einmal aus dem Papierkorb zurück.
- Bevor „Aus Katalog entfernen“ 20 oder mehr Modelle auf einmal entfernt (Modelle, eine Auswahl oder einen Ordner), sichert die Desktop-App jetzt automatisch den ganzen Katalog und nennt danach den Ablageort; einspielen lässt sich die Sicherung unter Einstellungen → Wartung. Die neuesten drei dieser Sicherungen bleiben erhalten. Kann die Sicherung nicht geschrieben werden, wird nichts entfernt.
- Webserver (Docker): Unbekannte `KATALOG_*`-Umgebungsvariablen, etwa ein falsch geschriebenes `KATALOG_TRUSTED_PROXY`, meldet der Start jetzt mit Warnung und Vorschlag („Meinst du KATALOG_TRUST_PROXY?“); ebenso ein leeres oder ungültiges `KATALOG_TRUST_PROXY` und ein gesetztes `KATALOG_TRUSTED_PROXIES` ohne `KATALOG_TRUST_PROXY=1`. Bisher wurden solche Namen still ignoriert, und hinter einem HTTPS-Proxy scheiterte die Anmeldung an der Origin-Prüfung. Der Server startet weiterhin. Die Docker-Web-Anleitung hat ein vollständiges Reverse-Proxy-Beispiel mit Fehlersuche.
- Der Festplattenabgleich bricht nicht mehr ab, wenn ein Katalogordner gelöscht wurde oder nicht verbunden ist: Die übrigen Ordner werden weiter verglichen, und der Dialog führt den Ordner unter „Nicht abgeglichen“. Du kannst ihn überspringen oder samt Modellen aus dem Katalog entfernen (die Modelle gehen in den Papierkorb; bei einem Ordner, der nur abgezogen wirkt, etwa einem USB-Stick, ist eine zweite Bestätigung nötig).

### Geändert

- Löschen und Entfernen fragen sorgfältiger: Die Dialoge heben die Anzahl der Modelle hervor, nennen die 7 Tage im Papierkorb, und ab 20 Modellen ist ein Häkchen nötig. „Aus Katalog entfernen“ nennt, was endgültig verloren geht (Tags, Druckprotokoll, Sammlungszuordnungen) und dass die Dateien auf der Festplatte unverändert bleiben. Das Löschen eines Bündels fragt genauso.

### Behoben

- Strg+A in einem Ordner markiert nur die Modelle dieses Ordners, nicht mehr die seiner Unterordner.
- Vorschaubilder, die nach dem Entfernen eines Modells fehlten, werden erneut angefordert (höchstens drei Versuche je Bild). Ein ausführliches Protokoll (Einstellungen → Info → Ausführliches Protokoll) hält die Anfragen zur Diagnose fest.

## [0.19.0] - 2026-11-26

### Hinzugefügt

- Die Druckeranbindung funktioniert jetzt auch in der Web-Oberfläche: Der Server fragt die Drucker ab (nur Adressen aus seiner Drucker-Freigabeliste), die Web-App zeigt Status, Test, neue Drucke und Verlauf wie die Desktop-App.
- In der Web-Oberfläche lassen sich Quellordner aus den vom Server freigegebenen Ordnern wählen (nur lesendes Durchsuchen, nur relative Pfade), auflisten, entfernen und beim Start prüfen. Ein gewählter Ordner lässt sich jetzt importieren: Die Dateien werden mit Fortschrittsanzeige und Abbruchknopf in den Katalog kopiert, schon vorhandene werden übersprungen und die Quelle bleibt unverändert.
- Die Web-API kann Katalogsicherungen in einem privaten Zwischenverzeichnis hochladen, prüfen und verwerfen. Die Vorschau meldet nötige Migrationen und Pfadwarnungen. Geprüfte Sicherungen lassen sich mit erneuter Passwortbestätigung, automatischer Rückfallsicherung, Recovery nach Unterbrechungen und kontrolliertem Serverneustart einspielen. Im Browser gibt es unter Einstellungen → Wartung → Katalog sichern jetzt „Sicherung einspielen …“: ZIP wählen, Passwort eingeben, Prüfbericht lesen (Migration, Pfadwarnungen, nicht übernommene Einstellungen), mit erneutem Passwort bestätigen und auf den Neustart des Servers warten; danach neu anmelden. Braucht Schreibrechte. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- In der Web-Oberfläche lässt sich ein Ordner in den Papierkorb legen: Im Kontextmenü des Ordners steht „In den Papierkorb legen …“ mit derselben Bestätigung wie in der Desktop-App. Die Modelle wandern einzeln in den Papierkorb (große Ordner in Blöcken zu 200 mit Fortschrittszeile) und lassen sich einzeln wiederherstellen; fehlende Ordner werden dabei neu angelegt. Anders als die Desktop-App lässt die Web-Oberfläche die Ordner auf der Festplatte des Servers liegen und entfernt nur ihre Katalogeinträge.
- Das Web-Image hat jetzt einen Healthcheck: `katalog-server health` fragt das eigene `/api/health` ab (Exit-Code 0 oder 1); Dockerfile-`HEALTHCHECK` und Compose-Beispiel nutzen ihn, sodass `docker ps` anzeigt, ob der Server gesund ist.
- In der Web-Oberfläche lässt sich das Verschieben von Dateien und Ordnern wieder rückgängig machen (Schaltfläche in der Meldung und Strg+Z), wie am Desktop.
- In der Web-Oberfläche markiert die Ordnerliste jetzt Ordner, die auf der Festplatte nicht mehr existieren (wie in der Desktop-App). Die Prüfung ist begrenzt, folgt keinen Verknüpfungen und überspringt Wurzeln, die nicht eingehängt wirken.
- Uploads in der Web-Oberfläche können jetzt tar-Archive sein (tar, tar.gz, tar.bz2, tar.xz, tar.zst) mit denselben Grenzen wie ZIP und 7z; unsichere Einträge wie Verknüpfungen und Pfade aus dem Ordner heraus werden übersprungen. RAR bleibt eine Desktop-Funktion.
- In der Web-Oberfläche lädt „Als STL speichern“ eine binäre STL-Datei eines 3MF- oder OBJ-Modells herunter (ganzes Modell oder eine Platte), erzeugt mit demselben Schreiber wie in der Desktop-App.
- Der Web-Server kann STEP-Dateien in der 3D-Ansicht zeigen und ihre Maße beim „Neu einlesen“ lesen, wenn er mit dem Feature `step-preview` gebaut ist (Open CASCADE dynamisch gelinkt). Jede STEP-Datei liest ein eigener, begrenzter Hilfsprozess des Servers (Speicher, Rechenzeit und Zeitlimit; kein Netz und kein Einfluss auf andere Prozesse; er kann nur diese Datei und die Systembibliotheken lesen und keine Datei verändern), damit eine beschädigte Datei den Server nicht beeinträchtigt; höchstens zwei laufen gleichzeitig, weitere Anfragen erhalten „bitte gleich erneut versuchen“. Die Lesebeschränkung nutzt Linux-Landlock: Wo Kernel oder Container es nicht anbieten, lässt der Server die STEP-Vorschau aus und vermerkt das im Log. Ohne das Feature meldet der Server die Vorschau wie bisher als nicht verfügbar.
- „Als STL speichern“ kann jetzt auch ASCII-STL schreiben. Der Dialog hat die Auswahl „Format“ (Standard bleibt binär; ASCII ist etwa 4–5-mal größer), sie gilt auch für „Jedes Teil als eigene Datei“ und den Plattenexport; der Web-Download nimmt `format=ascii` (begrenzt auf 250.000 Dreiecke, ein Viertel der binären Grenze, damit der Speicherbedarf des Servers gleich bleibt). Spanische und französische Texte vom Modell geschrieben, nicht von Muttersprachlern geprüft.
- Die Web-Oberfläche kann den Katalog jetzt mit der Festplatte abgleichen und bereinigen (braucht Schreibmodus und `KATALOG_FILE_OPS=1`): Der Abgleichsbericht hat eine Vorschau und übernimmt die gewählten neuen Dateien, fehlenden Modelle und verwaisten Begleitdateien in Blöcken mit höchstens 10 Zeilen, mit Fortschrittszeile und „Abbrechen“ (stoppt nach dem laufenden Block). Der Server prüft jede Zeile vor der Ausführung neu gegen die Platte. Entfernen nimmt nur Katalogeinträge heraus (in den Papierkorb des Katalogs), nur nach ausdrücklicher Bestätigung und zählt gegen das Tageslimit; keine Datei wird verschoben oder gelöscht. Einträge, die er nicht beurteilen kann (unter einem Link, nicht erreichbare Wurzel), stehen als „unklar“ nur zur Ansicht in einer Liste. „Katalog auf Probleme prüfen“ funktioniert im Web mit Ein-Klick-Entfernen für einen ganz gelöschten Ordner, ebenso „Mit Datum umbenennen“. Der optionale Abgleich nach dem Serverstart (Einstellungen, standardmäßig aus, einmal je Start) meldet nur, solange das automatische Übernehmen aus ist; sonst fügt er höchstens 200 neue Dateien je Start hinzu und entfernt nie Einträge. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- Ein Bündel darf jetzt nur eine Datei enthalten, und ein ganzes Bündel lässt sich in einen anderen Ordner verschieben: auf einen Ordner ziehen oder „Verschieben nach“ nutzen (F6 geht auch, wenn nur die Karte des Bündels geöffnet ist) (#23, #27).
- Beim Import wird die Quell-Adresse automatisch eingetragen, wenn eine Makerworld-Datei eine rein numerische Modell-ID trägt (ohne Netzzugriff; andere ID-Formen ergeben keinen Link) (#30).

### Geändert

- Der Web-Server schreibt beim Start eine Warnung ins Log, wenn `KATALOG_TRUSTED_PROXIES` einen Bereich breiter als /24 (IPv4) bzw. /64 (IPv6) enthält; die Dokumentation empfiehlt nur noch die feste Adresse des Proxys (`/32`, IPv6 `/128`) statt des ganzen Docker-Netzes und keinen veröffentlichten Port 8080 hinter einem Proxy. Wer aus einem vertrauten Bereich verbinden kann, setzt `X-Forwarded-For` frei und umgeht so die Anmeldesperre pro Client (es bleiben nur das globale Limit und die zwei Passwortprüfungen). Die Sperre selbst ist unverändert.
- Der Web-Papierkorb erkennt Desktop-Papierkorbeinträge und kann ihre Dateien samt Begleitdateien endgültig löschen. Wiederherstellen bleibt eine Desktop-Aktion.
- Das Web-Image enthält jetzt die STEP-Vorschau: Es wird auf Debian trixie mit Open CASCADE 7.8.1 aus Debian gebaut (LGPL 2.1 mit Open-CASCADE-Ausnahme, dynamisch gelinkt; Lizenzdateien und Quellenangaben im Image unter `/usr/share/doc/occt-runtime/`). Sie braucht Linux-Landlock, das Dockers Standard-Seccomp-Profil erlaubt; ohne Landlock bleibt die Vorschau aus und das Log sagt es. Die Laufzeitbasis ist jetzt `debian:trixie-slim` statt distroless, der Download wächst von etwa 17 MB auf etwa 69 MB (Summe der komprimierten Schichten). Vorerst nur amd64.

- Desktop und Web verweigern den gleichzeitigen Betrieb auf demselben Katalog. `KATALOG_LOCK=off` schaltet die Instanzsperre für selbst koordinierte SMB/NFS-Umgebungen ab.
- Unter Linux erscheint die Startfehler-Meldung (z. B. „Katalog wird bereits verwendet“) jetzt auch ohne `zenity`: Die App weicht auf `kdialog` oder `xmessage` aus und schreibt die Meldung immer auch auf stderr.

- Die Update-Komponente wurde aktualisiert, damit Update-Pakete von einer aktuellen Archiv-Bibliothek verarbeitet werden. Die Abhängigkeitsprüfung braucht dafür keine Ausnahmen mehr.
- Tests decken jetzt das „Neu“-Fenster im Web ab: kein Fenster beim ersten Start, das Fenster nach einem Versionswechsel und eine Marke, die nie rückwärts wandert.
- Umbenennen, Verschieben, Papierkorb, Ordner, Begleitdateien, Festplattenabgleich, Katalogentfernung, Export, Quellordner und Sicherungs-Wiederherstellung der Desktop-App laufen jetzt auf demselben gemeinsamen Kern wie die Web-Version (#20). Sichtbar ändert sich nichts: Das Verhalten wurde mit Testszenarien gegen den alten Code aufgenommen und stimmt byte-genau überein; die Desktop-Tests laufen in der CI jetzt auch unter Windows und macOS.
- Härtung des Web-Servers: Das Entfernen von 50 oder mehr Katalogeinträgen in einem Aufruf (und das Entfernen eines Ordners mit Einträgen) fragt das Passwort; Importe halten die Tag-Grenze auch für automatisch abgeleitete Tags ein; Tags, Sammlungen und Spulenbilder haben Obergrenzen (5000 Tags, 100 je Modell, 500 Sammlungen, 10.000 Modelle je Sammlung, 200 MB Spulenbilder); Listenaufrufe über einer Zeilengrenze werden abgelehnt; gespeicherte Passwort-Hashes mit überzogenen Argon2-Parametern werden abgelehnt; der Server sendet CORP-, COOP- und Permissions-Policy-Header; `KATALOG_BIND` mit Port 0 wird abgelehnt. Außerdem braucht der Web-Server `KATALOG_TRUSTED_PROXIES`, sobald `KATALOG_TRUST_PROXY` an ist, und startet ohne gültige Liste nicht: Weitergeleitete Köpfe gelten nur von diesen Proxys, die X-Forwarded-For-Kette wird von rechts gelesen.
- Das erzeugte Startpasswort des Web-Servers steht nicht mehr im Log: Es wird in `web-initial-password.txt` neben der Passwortdatei geschrieben (Modus 0600), das Log nennt nur den Pfad. Die Datei verschwindet, sobald das Passwort geändert oder ein eigenes gesetzt ist.
- Der Verbindungstest der Web-Druckeranbindung antwortet bei jedem Netzfehler nur noch „nicht erreichbar“ (abgelehnt, gefiltert, zurückgesetzt, kein Moonraker; die Einzelheiten stehen im Server-Log) und ist auf 10 Tests pro Minute je Sitzung begrenzt (HTTP 429 mit Wiederholungshinweis). Der Netzwerkweg zu den Druckern lehnt außerdem die Link-Local-Bereiche (169.254.0.0/16, fe80::/10) und den eigenen Port des Servers ab, nimmt nur echte PNG-Vorschaubilder an, begrenzt Namensauflösungen durch ein Zeitlimit, lehnt Moonraker-Verlaufsseiten mit mehr Einträgen als angefordert ab und sammelt höchstens 1000 Aufträge je Drucker und Durchgang.
- Das Web-Image enthält jetzt `LICENSE` und `THIRD-PARTY-LICENSES.md` sowie OCI-Labels (im Image-Rauchtest geprüft); die CI-Workflows laufen mit minimalen Rechten, eine Dependabot-Konfiguration kam hinzu, und die Bibliothek `cookie` wurde aktualisiert (RUSTSEC-2026-0594). Die Texte des Einstellungs-Zählers sagen jetzt, dass seit dem Öffnen der Einstellungen gezählt wird.

### Behoben

- Tar-Uploads (tar, tar.gz, tar.bz2, tar.xz, tar.zst) können den Server nicht mehr dazu bringen, für einen einzigen Eintragsnamen hunderte MiB Speicher zu belegen: GNU-Langnamen- und PAX-Erweiterungsköpfe über 64 KiB sowie Eintragspfade über 4096 Bytes werden abgelehnt, bevor sie gepuffert werden („Archiv braucht mehr Arbeitsspeicher als erlaubt“). Normale lange Pfade und PAX-Köpfe funktionieren weiter (#76).
- Im Web löschen mehrere Kataloge in einem Ordner beim Start nicht mehr gegenseitig ihre Sicherungsvorschauen, die Sicherungsprüfung sieht sich keine Quellordner außerhalb der freigegebenen Ordner mehr an (und auch keine Datei-, Ordner-, Papierkorb- oder Begleitdatei-Pfade außerhalb davon, außer um Pfade in den geschützten Datenordnern abzulehnen), und die Druckerseiten teilen sich das Leselimit der übrigen Listen des Managers (bei Auslastung wird zum erneuten Versuch aufgefordert).
- Im Web hält sich das Einspielen einer geprüften Sicherung jetzt an dieselbe Grenze wie die Prüfung: Pfade aus der Sicherung außerhalb der freigegebenen Ordner werden nicht mehr auf der Platte nachgeschlagen (vorher konnte ein Pfad auf einem nicht erreichbaren Netzlaufwerk den Server aufhalten, während er mit gesperrtem Katalog wartete), und Prüfung und Einspielen kommen bei derselben Datei zum selben Ergebnis.
- Beim Wiederherstellen aus dem Web-Papierkorb werden fehlende Elternordner neu angelegt und ihre Katalogeinträge verknüpft, auch nach einer unterbrochenen Wiederherstellung. Namenskonflikte bleiben Fehler.
- Eine Datei ohne darstellbare Geometrie (zum Beispiel ein gesliceltes Paket, das nur G-Code enthält) wird bei der Vorschau nicht mehr als Fehler protokolliert, sondern als Information.
- Das Fenster merkt sich Größe und Maximiert-Zustand über Neustarts hinweg und startet unter GNOME/Wayland wie eingestellt maximiert (dort blieb es bisher klein).
- Die Einstellungssuche findet die Option zum Minimieren in den Infobereich jetzt auch unter dem Begriff „Tray“.
- Das Herausziehen einer Datei aus dem Katalog in andere Programme funktioniert unter Linux wieder: Bambu Studio, OrcaSlicer und einfache Editoren nehmen die Datei an (die Adresse wird richtig prozent-kodiert, auch bei Namen mit Umlauten, und die Daten bleiben nach dem Loslassen abrufbar). Geprüft mit Bambu Studio und OrcaSlicer unter GNOME und KDE (Wayland) und mit Bambu Studio unter KDE X11; siehe die bekannten Einschränkungen (#25).
- In einer schmalen Seitenleiste bleibt der Name eines fehlenden Ordners lesbar, und seine Markierung „fehlt“ erscheint ganz oder gar nicht (#29). Der Abgleich nennt neue Ordner „Ordner“ statt „Datei“ (#28).
- Im Web verliert „Als STL speichern“ die heruntergeladene Datei im Dialog nicht mehr stillschweigend, ein Server-Ordner-Import öffnet den Ergebnisdialog nicht mehr doppelt, und der Knopf zum Herunterladen der Sicherung samt Hinweis bricht um statt abgeschnitten zu werden. Der Importfortschritt heißt „x von y“.
- Der Web-Viewer fragt den Server jetzt, ob er STEP-Dateien darstellen kann, bevor er den Hinweis „keine 3D-Vorschau“ zeigt; so zeigen STEP-Dateien ihre 3D-Ansicht in einem Image mit Vorschau.
- Im Web warten Importe und die Suche nach neuen Dateien nach dem Einspielen einer Sicherung einen Moment (die Meldung sagt es, HTTP 409), bis der Server die Datei-Prüfsummen wieder ergänzt hat; vorher kopierte ein Import desselben Quellordners jede bekannte Datei ein zweites Mal. Dateien in dieser Zeit umzubenennen oder zu verschieben ist unbedenklich.

### Bekannte Einschränkungen

- Unter GNOME (Wayland) bekommt das Fenster nach „Öffnen“ im Menü des Infobereich-Symbols keinen Tastaturfokus: Der Fokus-Stehlschutz des Compositors verhindert es. Die Reihenfolge unminimize, show und set_focus ist korrekt; ein Fix bräuchte xdg-activation. Klicke ins Fenster, um weiterzumachen.
- Herausziehen in OrcaSlicer unter GNOME (Wayland): In der Test-VM nahm OrcaSlicer bei künstlicher Eingabe keine Datei an (unter GNOME X11 und KDE geht es); mit echter Maus noch nicht bestätigt. Falls es fehlschlägt, eine X11-Sitzung oder den Dateimanager nutzen.
- In den Einstellungen vergleichen die Zahl in der Kopfzeile und die Markierung „Geändert“ mit dem Wert beim Öffnen der Einstellungen, nicht mit dem Standard.
- Das Fenster merkt sich Größe und Maximiert-Zustand, nicht die Position: Eine wiederhergestellte Position könnte die Titelleiste außerhalb des Bildschirms lassen, wenn ein Monitor entfernt wurde.
- Herausziehen unter Linux: Wird die Maustaste sofort losgelassen, kann der Zug trotzdem noch starten (etwa 1 von 3 Versuchen in der Messung); nach einem Abbruch durch ein GTK3-Ziel fror die Oberfläche in den Tests ein (3 Reproduktionen, nicht erneut gemessen). Beides bleibt für 0.19.0 bewusst so.
- Tar-Uploads: Sparse-tar-Archive (GNU sparse) werden als nicht unterstützt abgelehnt, und ein Archiv, dessen PAX-`size`-Eintrag von der Größe im Eintragskopf abweicht, gilt als beschädigt.
- Web-Verbindungstest der Drucker: Er meldet nur „nicht erreichbar“ und ist auf 10 Tests pro Minute je Sitzung begrenzt; ein verbleibender Zeitunterschied des Tests ist dokumentiert und akzeptiert.
- Betreiber hinter einem Reverse-Proxy: `KATALOG_TRUSTED_PROXIES` auf die feste Adresse des Proxys oder ein kleines festes Proxy-Subnetz setzen (`/32`, IPv6 `/128`) und Port 8080 hinter dem Proxy nicht veröffentlichen; jeder Client, der aus einem vertrauten Bereich verbinden kann, setzt `X-Forwarded-For` frei und umgeht die Sperre je Client beim Anmelden.
- Web: Die Schreibdrossel je Sitzung bremst nur leicht; eine strengere Grenze folgt in 0.19.1 (#90).

## [0.18.7] - 2026-11-22

### Behoben

- „In den Tray minimieren“ funktioniert wieder: Das Schließen versteckte das Fenster, aber der Schließen-Handler der Einstellungen zerstörte es danach und beendete die App (ab Version 0.18.5).
- Strg+A in der Protokoll-Vorschau des Problemberichts markiert jetzt nur den Protokolltext statt des ganzen Fensters.

## [0.18.6] - 2026-11-22

### Behoben

- Das Neuigkeiten-Fenster erscheint nach einem Update wieder: Version 0.18.5 wurde ohne ihre mitgelieferten Versionshinweise ausgeliefert, deshalb blieb das Fenster leer und die Versionsmarkierung wurde nicht weitergesetzt.

## [0.18.5] - 2026-11-22

### Geändert

- Oberflächen-Einstellungen der Desktop-App werden in `ui-settings.json` im App-Datenordner gespeichert, automatisch aus dem WebView übernommen und mit kompatiblen Katalogsicherungen gesichert. Im Web bleiben Einstellungen im localStorage jedes Browsers, unabhängig von anderen Benutzern, Geräten und Server-Schreibrechten; dort gibt es weder Einstellungsmigration noch eine serverseitige Einstellungsdatei. Desktop-Farbschema, Sprache und Dichte behalten einen synchronen Startcache; Vorschau-Absturzmarker bleiben lokal. Andere Desktop-Einstellungen werden nicht zurückgespiegelt; ihr Browser-Rückfallstand kann veraltet sein.

- Vor der Updateinstallation werden ausstehende Einstellungen mit kurzer Frist geschrieben. Erzwungenes Beenden oder eine abgelaufene Schreibfrist kann die letzte Änderung weiterhin verlieren. Der Start verwendet nach drei Sekunden ohne Einstellungsantwort lokale Rückfallwerte; bei inkompatiblem Schema bleiben diese ohne Backend-Schreibzugriffe nutzbar. Maßgebliche Backendstände entfernen fehlende Bootcache-Schlüssel. Neuere Einstellungsschemata bleiben unverändert und schreibgeschützt; überzählige unbekannte Felder im aktuellen Schema blockieren nicht länger alle Schreibzugriffe.

- Neues App-Icon.

- Einheitliche Begriffe und Barrierefreiheit: „Aus Katalog entfernen“ lässt die Datei liegen, „In den Papierkorb“ entfernt sie, und „Löschen“ bleibt Sammlungen und Tags vorbehalten. Die Slicer-Aktion heißt überall „Im Slicer öffnen“, der Festplattenabgleich überall „Mit Festplatte abgleichen“, der Titel in der Kopfzeile sowie die Beschriftungen von Printer Manager und Material Manager sind übersetzbar, und der Hilfedialog nennt F5, F2 und die Seitenleisten-Tasten; der Sortier-Tipp stimmt wieder mit dem Menü überein. Enter sendet das Nachkaufen-Fenster ab, das Slot-Fenster am Drucker ist eine beschriftete Gruppe statt eines Menüs, die drei Ansichts-Knöpfe melden ihren gedrückten Zustand, die zwei Kopieren-Knöpfe einer Thingiverse-Seite sind für Screenreader unterscheidbar, und die Emojis im Detailbereich sind entfernt. Die Web-Ordnerdialoge beziehen ihre Texte aus den normalen Sprachdateien.

## [0.18.4] - 2026-11-18

### Geändert

- Vorschaubilder, die Versionen vor 0.16 noch mit der früheren, flacheren Beleuchtung erzeugt haben, werden einmal neu gerendert. So haben auch lange importierte Modelle denselben Kontrast wie neue. Das geschieht einmalig beim nächsten schreibenden Öffnen des Katalogs; eigene und eingebettete Bilder bleiben erhalten.
- Beim Bearbeiten einer Filamentspule lassen sich Düsen- und Betttemperaturen mit einem standardmäßig eingeschalteten Kontrollkästchen auf alle Spulen ihrer Gruppe übertragen. Nur die vier Temperaturwerte werden übernommen, einschließlich geleerter Werte.

## [0.18.3] - 2026-11-17

### Hinzugefügt

- **Farbschema Weiß:** Die ursprüngliche helle Farbpalette ist als „Weiß“ wieder wählbar, neben System, Sand, Schiefer und Dunkel. Bestehende Sand-Einstellungen und das Verhalten von System bleiben unverändert.
- **Neuigkeiten:** Nach einem Update zeigt ein einmaliges Fenster die mitgelieferten Versionshinweise in deiner Oberflächensprache. Erneut öffnen lässt es sich unter Einstellungen → Info → Version und Updates oder neben den Tastaturtipps. Die Fragen beim Start erscheinen nacheinander.

## [0.18.2] - 2026-11-17

### Hinzugefügt

- Optionale Düsen- und Druckbetttemperaturbereiche je Filamentrolle, mit Prüfung der Eingaben und Düsentemperaturen in der Lagertabelle.

## [0.18.1] - 2026-11-16

### Geändert

- **Farbschemata: „Hell“ heißt jetzt „Sand“, dazu das neue Schema „Schiefer“:** Das bisherige helle Schema ist durch „Sand“ ersetzt, einen wärmeren, etwas dunkleren Ton mit stärkerem Kontrast zwischen Text, Flächen und Rahmen. Der gespeicherte Wert bleibt `light`, eine vorhandene Einstellung „Hell“ zeigt also einfach Sand. „Schiefer“ (englisch „Slate“) ist ein neues, warmes, mitteldunkles Grau, das sich nur von Hand wählen lässt: „System“ folgt weiter dem Betriebssystem zwischen Sand und Dunkel und wechselt nie auf Schiefer. Die Auswahl in den Einstellungen lautet jetzt System, Sand, Schiefer, Dunkel. Der Fensterhintergrund beim Start passt zu jedem Schema (Sand, Schiefer, Dunkel), sodass vor dem Laden der Oberfläche kein Aufblitzen in der falschen Farbe entsteht. Ein unbekannter gespeicherter Farbschema-Wert fällt jetzt auf „System“ zurück. Die neuen Namen gibt es in allen vier Sprachen (de/en/es/fr; Spanisch und Französisch wurden vom Modell geschrieben und nicht von Muttersprachlern geprüft).

- **Farbschemata, Kontrast:** Text auf dem weichen Akzenthintergrund (Akzentfarbe auf Akzent-weich) erreicht in Sand und Schiefer jetzt mindestens 4,5:1 (WCAG AA); der automatische Kontrasttest prüft dieses Paar.

## [0.18.0] - 2026-11-14

### Hinzugefügt

- **Printer Manager:** neue Vorlage Bambu AMS 3H (9 Plätze, für den Bambu Lab H3C).

- Der Detailbereich (Modell und Bündel) lässt sich an der linken Kante mit Maus oder Tastatur in der Breite ändern; die Breite wird gemerkt.

- **STEP-Einzelteile (Stufe A):** Eine STEP-Datei mit mehreren Körpern wird jetzt in ein Netz je Körper zerlegt statt in ein Netz für die ganze Datei; die Aufteilungsregeln liegen außerhalb des STEP-Features und sind durch die Standardtests abgedeckt. Im Viewer einer STEP-Datei aus dem Katalog erscheint eine einklappbare Liste „Teile (n)“: Ein Kontrollkästchen zeigt oder verbirgt das Teil, Überfahren oder Fokus auf einer Zeile färbt das Teil im Bild ein, der Name wählt es und zeigt seine Maße, „Alle zeigen“ holt alles zurück, und die Pfeiltasten wechseln zwischen den Kontrollkästchen (ein Screenreader liest „Teil 3 von 12, sichtbar“). Dieselbe Liste bietet „Teil n als STL speichern“, „Sichtbare Teile als STL speichern“ und „Jedes Teil als eigene Datei speichern …“; Letzteres fragt nach einem Ordner und schreibt Dateien `<Name>_Teil…`, ohne etwas zu überschreiben. Alles läuft über den vorhandenen Befehl `export_model_as_stl` mit den Bereichen `parts` und dem neuen `eachPart`; kein neuer Befehl und keine Änderung an der Datenbank. Bei mehr als 256 Körpern zeigt der 256. Eintrag ein Sammelteil „Weitere Teile“. Eine Datei mit nur einem Körper, Dateien von außerhalb des Katalogs und die kleine Vorschau zeigen keine Liste. Der STEP-Code selbst (OCCT) wird in den automatischen Tests nicht gebaut und wurde für diese Änderung nur übersetzt und gelesen, nicht ausgeführt. Neue Texte auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft).
- **Herausziehen (experimentell, noch auf keinem System abgenommen):** Der Schalter bleibt standardmäßig aus. Karten, Listenzeilen und Detailseite haben einen Anfasser für 3MF/STL/OBJ einschließlich Mehrfachauswahl; STEP verweist auf STL-Export. Während nativer Sitzungen werden Ablagen ins eigene Fenster ignoriert. Jeder Drag erhält eigene temporäre Kopien in einem privaten App-/Instanzordner; der nächste Drag löscht frühere Kopien nicht. Ein Klick allein startet keinen Kopiervorgang; erst mehr als vier Pixel Bewegung bei gedrückter linker Maustaste starten den Drag. Start und Beenden bereinigen ausschließlich eigene, verwaiste, nicht gesperrte Instanzordner oberhalb der gemeinsamen Aufbewahrungsgrenze von 24 Stunden; Preview und normale App sind getrennt. Die Drei-System-Slicer-Probe steht aus: Vor Release muss der Auftraggeber Windows/macOS/Linux (X11 und Wayland) abnehmen oder die Funktion entfernen/verbergen lassen. Siehe `docs/ABNAHME-0180.md`. Keine Datenbankänderung.
- **Slicer-Meldung (Vorarbeit):** Ein Slicer kann dem Programm jetzt eine fertige Datei melden: `<Programm> --report-sliced <Datei>` (als Nachbearbeitungsskript von PrusaSlicer, SuperSlicer, OrcaSlicer, Bambu Studio oder Creality Print; der Slicer hängt den Pfad an, den endgültigen Dateinamen liefert `SLIC3R_PP_OUTPUT_NAME`). Der Aufruf öffnet weder ein Fenster noch eine Datenbank: Er liest die Datei so begrenzt wie der G-Code-Leser (nichts wird ausgeführt), legt eine kleine Notiz (höchstens 64 KiB, atomar, nur für dich lesbar) im Ordner `slicer-inbox` der App-Daten ab und endet sofort, egal ob das Programm offen oder geschlossen ist. Das Programm übernimmt die Notizen beim Start, bei einem zweiten Start und wenn das Fenster danach fragt; sie landen in der neuen Tabelle `slicer_reports` (Datenbankschritt 63), dieselbe Datei zweimal gemeldet zählt einmal, Notizen über 30 Tage oder über 200 Stück fallen weg, ein symbolischer Link oder eine beschädigte Notiz wird ignoriert. Jede Notiz gilt als nicht vertrauenswürdig: Der Pfad darin wird angezeigt, aber erst nach deiner Entscheidung je geöffnet. Nichts wird von selbst aufgenommen, verschoben oder zugeordnet. Ein fehlgeschlagener Aufruf hinterlässt eine Zeile mit dem Grund, die die Einstellungen zeigen.
- **Slicer-Meldung (Oberfläche):** Einstellungen → Slicer & Dienste hat einen Schalter „Geslichte Dateien automatisch melden“ (standardmäßig aus) mit einer kopierbaren Befehlszeile je Slicer, einer Zwei-Schritte-Anleitung, einer Testmeldung und dem Hinweis „Der Programmpfad hat sich geändert“ mit „Befehlszeilen neu erzeugen“ (ein AppImage wird an der gestarteten Datei erkannt). Ein Hinweis und die Liste „Neue Slicer-Dateien“ zeigen jede Meldung mit Name, Zeit, Gewicht, Material, Slicer, Pfad und dem vorgeschlagenen Katalogmodell, gekennzeichnet als sicher oder unsicher (die vorhandene Namenszuordnung). „Zuordnen“ merkt die Verknüpfung, „Anderes Modell wählen“ und „Verwerfen“ gibt es auch, und „Auch in den Katalog aufnehmen (verschiebt die Datei)“ ist ein eigener Haken mit Warnhinweis. Die Druckeranbindung bevorzugt eine bestätigte Meldung gegenüber dem Raten am Namen, und G-Code- oder Resin-Einträge des Katalogs sind keine Kandidaten für einen Druck mehr, ein Druck kann also nicht mehr am G-Code-Eintrag statt am Modell gebucht werden. Sicherungen enthalten die Meldungen und prüfen sie beim Wiederherstellen. Neue Texte in Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch maschinell erstellt und noch nicht von Muttersprachlern geprüft). Nur Desktop; mit echten Slicern noch nicht geprüft.
- **Druckstatistik (Oberfläche):** Der Druckerverwalter hat jetzt unter den Druckerdaten eine Karte „Statistik“. Man wählt „Alle Drucker“ oder einen Drucker und den Zeitraum (30 Tage, 12 Monate, Alles). Sie zeigt die Zahl der Drucke mit gelungen / abgebrochen / fehlgeschlagen, die Erfolgsquote, die gesamte Druckzeit und das Filament in Gramm (nur bestätigte Drucke, dazu die Zahl der Drucke ohne Gramm), Drucke je Monat (bei 30 Tagen je 5 Tage) als Balken mit gleichwertiger Tabelle (Umschalter „Diagramm / Tabelle“), die Fehlergründe (dein eigener Grund und das, was der Drucker gemeldet hat, „Kein Grund angegeben“ als eigene Zeile), Gramm je Material und bei „Alle Drucker“ eine Tabelle je Drucker. Die Karte nennt, seit wann gezählt wird (erste Druckerverbindung), weist darauf hin, wenn nur die neuesten 5000 Drucke enthalten sind, zeigt einen Leerzustand mit Hinweis auf die Anbindung und sagt in der Web-Version, dass der Server keine Drucker abfragt. Zustände unterscheiden sich durch Beschriftung und Muster, nicht nur durch Farbe; Diagramm und Tabelle sind per Tastatur erreichbar, ein Screenreader hört nach jeder Änderung das Ergebnis. Monate und Tage richten sich nach der Zeitzone des Rechners. Neue Texte auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft). Kein neuer Befehl und keine Änderung an der Datenbank.
- **Druckstatistik, Vorarbeit:** Der neue Lesebefehl `get_print_statistics` liefert die Druckzeilen aller Drucker (oder eines Druckers) für die kommende Statistikansicht: alle Zustände, neueste zuerst, höchstens 5000 Zeilen mit einem Hinweis, wenn es mehr gibt, Gramm nur bei bestätigten Drucken, dazu den Beginn der frühesten Druckerverbindung. Er liest nur und steht auch in der Web-Version bereit (die nur zeigt, was die Datenbank schon enthält). Sichtbar ändert sich noch nichts.
- **Bündel auf den Katalogkarten (Oberfläche, erster Schritt):** Ein Bündel aus Varianten oder Teilen kann in Raster, Liste und Ordneransicht als eine Karte erscheinen. Die Karte ist so groß wie eine Einzelkarte, nennt die Anzahl („3 Varianten“, „3 Teile · 1 von 3 gedruckt“, „2 von 3 Varianten“, wenn ein Filter ein Mitglied ausblendet) und zeigt das Bild des Titelmodells; in der Liste klappt ein Pfeil-Knopf die Mitglieder auf. Ein Klick öffnet das Titelmodell, das Kästchen wählt alle Mitglieder aus. Die Suche findet ein Bündel auch über seinen Namen, und die Karten werden zwischen den Dateien sortiert (nach Bündelname, Gesamtgröße, frühestem Import und so weiter). Der neue Schalter „Bündel als eine Karte zeigen“ in der Filterleiste ist standardmäßig **an** und erscheint, sobald ein Bündel existiert (ohne Bündel ändert sich nichts); ausgeschaltet behält jede Datei ihre eigene Karte, gekennzeichnet mit „Teil von …“. Die Wahl wird gemerkt. Im Papierkorb sagt eine Datei „war Teil von Bündel …“, auch in ihrem Detailbereich. Werkzeugansichten und Sammlungen listen nur Dateien. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Bündel anlegen und auflösen (Oberfläche):** Ausgewählte Dateien lassen sich jetzt bündeln: Im Menü „Mehr“ der Auswahlleiste (und im Rechtsklick-Menü einer Datei) öffnet „Bündeln …“ einen Dialog für den Namen (mit dem Namen des Titelmodells vorbelegt), die Art (Varianten oder Teile), die Reihenfolge (am Griff ziehen oder mit den Pfeil-Knöpfen bzw. den Pfeiltasten am Griff), eine Beschriftung je Mitglied und das Titelmodell; „Zu Bündel hinzufügen …“ hängt die Auswahl an ein vorhandenes Bündel an, „Bündel bearbeiten …“ ändert Name, Art, Reihenfolge und Beschriftungen eines gewählten Bündels, und „Aus Bündel entfernen“ nimmt Dateien heraus (bleibt ein Modell übrig, wird das Bündel aufgelöst). Eine Datei, die schon in einem anderen Bündel ist, wechselt erst nach deiner Bestätigung; identische Dateien werden markiert. „Bündel auflösen“ lässt alle Dateien unberührt und bietet „Rückgängig“ an (auch Strg+Z), das Name, Art, Reihenfolge und Beschriftungen wiederherstellt. Entf auf einer ganzen Bündelkarte fragt zuerst: „Nur Bündel auflösen“ (vorausgewählt) oder „Alle n Modelle in den Papierkorb“. Das Rechtsklick-Menü einer Bündelkarte wirkt auf alle Mitglieder („Alle 3 als gedruckt markieren“, Warteschlange, Favoriten). Screenreader hören „2 Bündel, 7 Modelle ausgewählt“. Noch nicht dabei: Vorschläge, Ziehen ganzer Bündel. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Bündel-Bereich und Detailseite (Oberfläche):** Ein Klick auf eine Bündelkarte öffnet rechts jetzt einen Bündel-Bereich statt des Bereichs des Titelmodells: Bild, Name und Art, eine Liste aller Mitglieder (Beschriftung, Dateiname, Typ, Größe, Druckzeit, Druckstatus; ein Klick öffnet die Detailseite dieses Mitglieds), die zusammengefassten Werte (Größe, Tags als Vereinigung aller Mitglieder, „gemischt“ bei verschiedenen Lizenzen, „x von y gedruckt“; bei Teilen zusätzlich Volumen, Druckzeit, Gewicht und Material als Summen, mit „mindestens“, wenn einem Mitglied der Wert fehlt; bei Varianten bleiben Zeit und Gewicht bei der jeweiligen Variante) und „Auf alle n Mitglieder anwenden“: als gedruckt oder nicht gedruckt markieren, Favorit, Tag hinzufügen, Lizenz setzen. „Zur Warteschlange …“ fragt bei Varianten „Welche Variante?“ (das Rechtsklick-Menü der Karte bietet dasselbe an) und stellt bei Teilen alle auf einmal ein. Tags, Lizenz und alles Übrige bleiben an der Datei; das Bündel speichert nichts davon. Die Detailseite einer Datei in einem Bündel zeigt eine Umschaltfläche zwischen den Varianten oder eine Teileliste mit Summen sowie einen Abschnitt „Bündel“ mit Sprungzeilen, „Bündel bearbeiten …“ und „Aus Bündel entfernen“; nach dem Wechsel liegt der Fokus auf dem geöffneten Eintrag. In der Web-Version sind dieselben Ansichten schreibgeschützt, solange die Sitzung nichts ändern darf. Der eigene Knopf „In den Papierkorb“ der Web-Version fragt jetzt wie die Entf-Taste am Desktop zuerst die Bündel-Auswahl. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Bündel-Vorschläge (Oberfläche):** Das Programm weist jetzt auf Dateien hin, die vermutlich zusammengehören, bündelt aber nie von selbst. Zwei Signale zählen: Dateien desselben Plattform-Modells (zum Beispiel MakerWorld) mit verschiedenen Profil-IDs werden als Varianten vorgeschlagen; Dateien mit gleichem Namensstamm im selben Ordner (Endungen wie „Teil 1“, „_v2“, „(2)“ oder Endziffern werden ignoriert) werden mit offener Art vorgeschlagen. Nach einem Import oder Katalog-Abgleich erscheint ein ruhiger Hinweis („n Vorschläge zum Bündeln gefunden“) mit „Ansehen“ und „Später“; der Eintrag „Bündel-Vorschläge“ im Werkzeugbereich der Seitenleiste öffnet denselben Dialog jederzeit. Der Dialog zeigt jede Gruppe mit Grund, Dateien, Name und Art (bei ähnlichen Namen Pflicht; diese sind anfangs nicht angehakt); „Ausgewählte bündeln“ legt die angehakten Bündel an. „Nicht vorschlagen“ blendet eine Gruppe dauerhaft aus (sie steht dann unter „Nicht mehr vorgeschlagen“ mit „Wieder vorschlagen“), und ein Schalter schaltet den Hinweis nach Import und Abgleich ab. Beide Einstellungen werden nur in diesem Browser bzw. Programmprofil gemerkt, nicht im Katalog. Wo die Sitzung nichts ändern darf, wird nichts angeboten. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Fehlermeldungen in deiner Sprache:** Weitere Meldungen erscheinen jetzt in der gewählten Sprache (Deutsch, Englisch, Spanisch, Französisch): Prüfungen von Slicer-Pfad und Modelldatei, Entpacken von Archiven in einen nicht freigegebenen oder fehlenden Ordner, Öffnen einer Adresse, die keine Web-Adresse ist, die veraltete Log-Vorschau, ein fehlendes oder noch nicht heruntergeladenes Update, zu viele Dateien beim Umbenennen nach Datum und ungültige Namen in einem Backup. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Öffnen mit, nur ansehen:** Eine Modelldatei, die das System der App übergibt und die nicht im Katalog liegt, öffnet jetzt den Dialog „Nur ansehen“ mit 3D-Ansicht, Name und Größe; die Datei wird weder verändert noch verschoben. „Zum Katalog hinzufügen“ startet den normalen Import (derselbe Auftrag wie bei einer abgelegten Datei, in den gewählten Ordner) und ist abgeschaltet, solange ein Import läuft. Mehrere Dateien öffnen eine Liste, die nennt, wie viele schon im Katalog sind, und nur die neuen importiert; eine einzelne Datei aus dem Katalog öffnet ihre Detailseite. Die App bekommt solche Dateien bisher nur über die Kommandozeile oder einen zweiten Start; die Dateizuordnung folgt. Neue Texte auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft).
- **Öffnen mit, Dateizuordnung:** Der Installer meldet das Programm jetzt als zusätzliches Programm („Öffnen mit“) für `.3mf`-, `.stl`-, `.obj`-, `.step`- und `.stp`-Dateien an, als Betrachter mit dem niedrigsten Rang, es übernimmt also nie das Standardprogramm; die Preview-Variante meldet dieselben Typen unter ihrem eigenen Namen an. Das Benutzerhandbuch erklärt, wie man das Standardprogramm unter Windows, macOS und Linux setzt (das AppImage registriert von selbst nichts). Unter Windows und macOS nicht getestet: es gibt nur die Konfiguration und einen Test der Dateiliste.
- **Öffnen mit, Vorarbeit:** Modelldateien, die der App übergeben werden (Kommandozeile, ein zweiter Start bei laufender App, das macOS-Ereignis „Öffnen mit“), sammelt das Backend jetzt und reicht sie als Anfragen an das Fenster weiter: Dateien, die schon im Katalog liegen (erkannt per Pfad oder Inhaltsprüfsumme), als Katalogtreffer, alle anderen als reine Ansichtsquellen mit einer Kennung statt eines Pfads. Der zweite Start holt weiterhin nur das Fenster nach vorn. Der Ansehen-Dialog und die Dateizuordnung folgen in späteren Schritten, sichtbar ändert sich also noch nichts.
- **G-Code-Dateien (erster Schritt):** `.gcode`- und `.bgcode`-Dateien lassen sich als Einträge einer eigenen Dateiart in den Katalog aufnehmen, einzeln (Import, Dateien, oder per Drag-and-drop); Neu einlesen und Dubletten-Prüfung funktionieren. Ordner-, Archiv- und Quellordner-Läufe nehmen sie nicht von selbst auf, und ein Archiv mit einem Modell plus einer G-Code-Datei gibt seine Bilder weiterhin an das Modell. Die Katalog-Datenbank erhält Schemaversion 56 (die beiden neuen Dateiarten `gcode` und `resin`); eine Sicherung mit G-Code-Einträgen lässt sich in einer älteren Version nicht wiederherstellen.
- **Druckdaten aus G-Code:** bei `.gcode`- (Text) und `.bgcode`-Dateien (binär) liest die App jetzt, was der Slicer in die Datei geschrieben hat: geschätzte Druckzeit, Filamentverbrauch je Filament (Länge und Gewicht), Schichthöhe, Düsendurchmesser, Düsen- und Betttemperatur, Filamentarten und -farben, Zieldrucker, Name und Version des Slicers sowie das Vorschaubild (PNG). Gesehen an Ausgaben von PrusaSlicer (Text und binär), OrcaSlicer, Bambu Studio, Creality Print und CuraEngine. Von einer Textdatei werden nur die ersten und die letzten 256 KiB gelesen, nie die ganze Datei. Nichts wird berechnet oder geraten: Werte, die der Slicer nicht geschrieben hat, und Platzhalter (Cura schreibt `;TIME:6666` und `;Filament used: 0m`, bis seine Oberfläche sie füllt) bleiben unbekannt, und eine Datei ohne Slicer-Zeile gilt als „nicht erkannt“. Vorschaubilder im JPG- oder QOI-Format werden nicht angezeigt. Eine beschädigte Binärdatei wird als nicht lesbar markiert und behält ihren Eintrag. „Metadaten neu einlesen“ liest die Werte für früher aufgenommene Einträge; Einträge ohne Werte gelten als „noch nicht gelesen“. Die spanischen und französischen Fehlertexte sind nicht von Muttersprachlern geprüft.
- **G-Code im Katalog (Oberfläche):** `.gcode`- und `.bgcode`-Einträge sehen jetzt eigenständig aus. Die Karte zeigt ein Kennzeichen „G-Code“ oder „bgcode“, das eingebettete Vorschaubild, falls die Datei eines hat (sonst eine ruhige Platzhalterfläche „Keine Vorschau“), und Druckzeit, Gewicht und Material, soweit die Datei sie nennt. Detailansicht und Seitenpanel zeigen statt des 3D-Betrachters die Karte „Druckdaten (aus Slicer)“ mit dem Hinweis „Keine 3D-Vorschau für G-Code“; „Im Slicer öffnen“, Maße/„Passt auf“ und der 3D-Schnappschuss entfallen dafür. Eine Datei ohne Slicer-Angaben trägt den Hinweis „Keine Druckdaten erkannt“ (nie „nicht geslict“). Die Filterleiste bekommt „Dateiart: Alle, Modelle, G-Code“, sobald der Katalog G-Code enthält. „Reicht das Filament?“ arbeitet mit dem Verbrauch einer G-Code-Datei wie bei einer 3MF. Nennt eine Datei nur Längen und kein Gewicht (CuraEngine), steht auf der Karte „Länge bekannt, Gewicht unbekannt“; Gewicht, Kosten und Filament-Prüfung entfallen dann. Kubikzentimeter werden nicht angezeigt. Die spanischen und französischen Texte dieser Funktion wurden nicht von Muttersprachlern geprüft.
- **Druckdaten aus 3MF-Dateien:** Die Detailansicht hat eine neue Karte „Druckdaten (aus Slicer)“. Bei geslicten Dateien zeigt sie Gewicht, Material und Filamentverbrauch je Platte samt Summe aller Platten sowie die Druckzeit je Platte und gesamt, soweit die Datei sie angibt. Gemeinsame Angaben sind Zieldrucker, Betttyp, Layerhöhe und Düsendurchmesser; Bett- und Düsentemperatur erscheinen nur, wo die Datei sie hergibt (die bisher unterstützten Dateiarten aus Bambu Studio, OrcaSlicer und Creality Print enthalten keine Temperaturen). Ein Wert, den die Datei nicht angibt, steht als Strich mit dem Hinweis „In der Datei nicht gefunden“; die App schätzt nichts. Die Karte erscheint auch im kompakten Detailbereich, bei mehreren Platten mit Plattenwähler.
- **Druckdaten:** Die Karte unterscheidet vier Fälle nach dem Inhalt der Datei: Druckdaten vorhanden; „Keine Druckdaten“ (Chip auf der Karte: die Datei enthält keine Slicer-Ergebnisse, zum Beispiel ein Projekt, das ohne Slicen gespeichert wurde); „Keine Slicer-Druckdaten erkannt.“; und „Die Slicer-Daten dieser Datei konnten nicht gelesen werden.“ Bei einer Datei ohne Druckdaten zeigt die Karte trotzdem die Projekteinstellungen (Zieldrucker, Betttyp, Layerhöhe, Düse), wenn die Datei sie enthält. Eine Datei, die vor dieser Funktion importiert wurde, weist darauf hin, dass ihre Druckdaten noch nicht gelesen wurden.
- **PrusaSlicer-Projekte:** Ein PrusaSlicer-3MF-Projekt, das ohne Slicen gespeichert wurde, wird jetzt erkannt. Seine Karte zeigt „Keine Druckdaten“ und die Projekteinstellungen (Druckermodell, Layerhöhe, Düse); der Betttyp steht in solchen Dateien nicht und erscheint als Strich, Temperaturen und Druckzeit werden nicht angezeigt. Weil sich das Lesen geändert hat, gelten früher gelesene Dateien als „noch nicht gelesen“: nutze „Alle noch nicht gelesenen 3MF-Dateien nachlesen“ in den Einstellungen oder wähle sie aus und nutze „Druckdaten nachlesen“ im Menü „Mehr“.
- **Druckdaten nachlesen:** „Metadaten neu einlesen“ liest die neuen Werte für ein einzelnes Modell. In den Einstellungen unter Katalog liest „Druckdaten nachlesen“ mit „Alle noch nicht gelesenen Dateien nachlesen“ jede 3MF- oder G-Code-Datei, die noch nicht gelesen wurde (3MF geslict oder nicht, von jedem Slicer); die Auswahlleiste hat für die gewählten Dateien „Druckdaten nachlesen“ im Menü „Mehr“. Das Nachlesen zeigt seinen Fortschritt, lässt sich abbrechen (es endet nach der aktuellen Datei und behält das Gelesene), pausiert, solange ein Import läuft, und meldet Dateien, die nicht gelesen werden konnten. Die Dateien selbst werden nie verändert.
- **Nach Druckdaten filtern:** Die Filterleiste hat fünf neue Knöpfe: **Zieldrucker**, **Düse**, **Layerhöhe**, **Druckzeit** (in Stufen) und **Farbe** (eine oder alle der gewählten Farben), jeweils mit den im Katalog gefundenen Werten und der Zahl der Dateien ohne diese Angabe. Fehlt einer Datei der Wert eines aktiven Filters, gilt sie weder als passend noch als unpassend: Eine Zeile über den Modellen sagt, wie viele ausgeblendet sind, bietet an, sie einzublenden (markiert mit „Angabe fehlt“), und nennt, wenn einige nie gelesen wurden, wie viele, samt Knopf zu der Stelle, an der sie sich lesen lassen. Solange ein solcher Filter aktiv ist, zeigen die Karten Zieldrucker, Druckzeit, Layerhöhe, Düse und Farbpunkte. Ein fehlender Wert wird nie als 0 angezeigt. Farben kommen aus den geslicten Filamenten und, bei Bambu- und Orca-Projekten ohne Slice-Daten, aus dem Projekt; PrusaSlicer-Dateien haben noch keine.
- **Plattenübersicht:** Ein Dialog, der jede Platte einer 3MF-Datei mit Name, Objekten, Druckzeit und Gewicht auflistet, als Tabelle oder Kacheln, auf Wunsch mit den Plattenbildern und mit einer Summe, die „mind.“ sagt, wenn bei einer Platte ein Wert fehlt. Er öffnet sich von der Druckdaten-Karte, dem Kontextmenü und, solange ein Druckdaten-Filter aktiv ist, von den Karten. Objektzahl und Bilder werden beim Öffnen aus der Datei gelesen; fehlt die Datei, bleiben die Katalogwerte.
- **Duplikate:** Die Ansicht „Duplikate“ der Seitenleiste zeigt die Duplikate jetzt als Gruppen. Du wählst je Gruppe den Eintrag, der behalten wird (standardmäßig der älteste, mit Knöpfen für den ältesten oder neuesten jeder Gruppe), und „Abgewählte entfernen …“ legt die übrigen nach einer Bestätigung in den App-Papierkorb. Tags und Druckprotokoll der entfernten Modelle werden nicht auf den behaltenen übertragen. Die Ansicht ignoriert die Filter der Katalogansicht.
- **Hinweis nach dem Update:** Nach einem Update oder nach einer manuellen Installation, die die Katalog-Datenbank hochgestuft hat, erklärt ein Dialog einmalig, was passiert ist und wie du zurückkehrst: Version und Datenbank-Schema vorher und nachher, Name, Datum und Größe der Sicherungskopie, der Ordner, in dem sie liegt (mit Knopf zum Öffnen), ein Knopf zum Herunterladen der vorigen Version, wo sie bekannt ist, und die Schritte, um die Kopie zurückzulegen. Er nennt auch, was die Rückkehr kostet (Einträge und Änderungen seit dem Update gehen verloren). Ist die Sicherung gescheitert, sagt der Dialog das und nennt keine Schritte. In der Container-Version nennt er nur die Sicherungsdatei und ihren Ordner. Die App spielt die Kopie nicht selbst zurück. „Verstanden“ oder Escape schließt ihn für diese Version und dieses Schema. Die spanischen und französischen Texte dieses Dialogs wurden nicht von Muttersprachlern geprüft.
- **Ablegen auf einen Ordner:** Dateien und Ordner, die aus dem Dateimanager auf einen Ordner der Seitenleiste gezogen werden, werden in diesen Ordner verschoben (wie bei „Import, Dateien“); ein abgelegter Ordner wird mit seiner Struktur zum Unterordner. Der Ordner unter dem Zeiger ist umrahmt und sagt, wohin die Dateien kommen. Ein fehlender Ordner und der Katalogordner selbst sind keine Ziele: es wird nichts importiert, eine Meldung nennt den Grund. Neben dem Baum abgelegt bleiben die Dateien wie bisher an ihrem Ort. Archive in so einem Ablegen schlagen den Ordner zum Entpacken vor. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Abgleich, Kopien:** Kopien von Modellen, die schon im Katalog sind, bleiben im Abgleich-Dialog wie bisher nicht angehakt. Was du nicht anhakst, wird jetzt gemerkt (Pfad und Größe) und beim nächsten Abgleich weder angeboten noch erneut gelesen; das spart bei großen Dateien Zeit. Die Meldung nach dem Übernehmen nennt, wie viele Kopien gemerkt wurden. Eine gemerkte Kopie wird wieder angeboten, sobald ihr Original aus dem Katalog verschwunden ist oder die Datei ihre Größe ändert. In den Einstellungen unter „Abgleich“ öffnet „N gemerkte Kopien“ die Liste (mit dem Modell, von dem jede eine Kopie ist), „Zurücksetzen“ vergisst alle. Übernehmen ist jetzt auch möglich, wenn nichts angehakt ist, solange Kopien gelistet sind; so lehnst du sie ab. Beim Wiederherstellen einer Sicherung wird die neue Tabelle wie die anderen Listen geprüft.
- **Als STL speichern:** 3MF-, OBJ- und STEP-Modelle lassen sich als binäre STL speichern, aus dem Rechtsklick-Menü eines Modells, der Detailseite und dem Detailpanel (nicht für STL-Dateien, nicht in der Web-Version, nicht im Container). Ein Dialog lässt dich alles oder eine Platte eines 3MF mit mehreren Platten wählen und weist darauf hin, dass Farben und Materialien nicht in STL gespeichert werden und die Positionen der Druckplatte folgen. Der Speichern-Dialog schlägt den Ordner des Modells vor, ist er nicht mehr da, den zuletzt benutzten. Eine vorhandene Datei wird nie überschrieben, auch nicht, wenn du es im Systemdialog bestätigst, und das Modell selbst ist nie das Ziel. Es wird nichts verschoben und nichts in den Katalog aufgenommen; landet die Datei im Katalogordner, verweist die Meldung auf „Abgleich mit der Festplatte“. STEP braucht einen Build mit STEP-Vorschau, sonst ist der Eintrag mit Hinweis ausgegraut. Einzelne Teile wählen und eine Datei je Teil folgen mit der Teileliste. Die spanischen und französischen Texte stammen vom Modell und sind nicht von Muttersprachlern geprüft.
- **Thingiverse-Suche (experimentell):** ein optionaler Bereich „Thingiverse“ in der Leiste links, standardmäßig aus (Einstellungen → Slicer & Dienste → Thingiverse; beim Einschalten erklärt ein Dialog, was wohin gesendet wird). Du trägst einen eigenen API-Schlüssel ein (das Programm enthält keinen, und es gibt keinen Server von uns); er wird mit einer Anfrage geprüft, nur auf diesem Rechner gespeichert und nie wieder angezeigt (nur eine Maske mit den letzten vier Zeichen). Der Bereich durchsucht Thingiverse auf Wunsch (nie beim Tippen), zeigt Treffer mit Vorschau und Urheber (die Lizenz kennt Thingiverse nur in der Detailansicht, deshalb steht in der Trefferliste „Lizenz: siehe Details“), eine Detailseite (großes Bild, Lizenz, Beschreibung als reiner Text, Tags zur Ansicht) und die Knöpfe „Auf Thingiverse öffnen“ und „Link kopieren“. Er lädt nie Dateien herunter und schreibt nie in den Katalog oder zu Thingiverse; Treffer und Vorschaubilder bleiben höchstens zehn Minuten im Arbeitsspeicher. Das Programm begrenzt sich selbst auf eine Anfrage pro Sekunde und 60 in fünf Minuten, führt einen ungefähren Tageszähler (Warnung ab 800, Stopp bei 1000) und zeigt zu jedem Fehler ein klares Banner (keine Verbindung, Schlüssel abgelehnt, vom Schutzdienst von Thingiverse blockiert, zu viele Anfragen mit Rückwärtszähler, Tageskontingent aufgebraucht, Modell weg). Nur Desktop und Desktop im Container, nicht in der Web-Version. Experimentell: Es ist noch nicht bestätigt, dass Thingiverse diese Nutzung erlaubt. Die Schnittstelle wurde am 4. November 2026 gegen den echten Dienst getestet (Benutzer, Suche, Detail, Bilder). Die spanischen und französischen Texte stammen vom Modell und sind nicht von Muttersprachlern geprüft.
- **Fenster schließen:** Die Einstellungen, Allgemein, haben eine neue Wahl „Beim Schließen des Fensters“: „Programm beenden“ (Standard, wie bisher) oder „In den Infobereich minimieren“ (auf macOS: die Menüleiste). Bei der zweiten Wahl versteckt das Schließen das Fenster nur; Importe und Druckeranbindung laufen weiter, und das Symbol öffnet das Fenster wieder (Menü: Öffnen, Beenden; ein zweiter Programmstart holt es ebenfalls zurück). Ohne deine Wahl ändert sich nichts. Lässt sich das Symbol nicht erzeugen, beendet das Schließen das Programm wie bisher und die Einstellungen sagen es; bis zum nächsten Start gibt es keinen neuen Versuch. Unter Linux braucht das Symbol Unterstützung des Desktops (zum Beispiel die AppIndicator-Erweiterung bei GNOME), worauf die Einstellungsseite hinweist; ohne sie ist das versteckte Fenster nur durch erneutes Starten erreichbar, danach wieder auf „Beenden“ stellen. Nicht im Container und nicht in der Web-Version. Die Menütexte folgen der Oberflächensprache. Die spanischen und französischen Texte stammen vom Modell und sind nicht von Muttersprachlern geprüft.
- **Windows-Installer (NSIS), nur Vorschau:** Vorabversionen (Release-Kandidaten) und Testversionen enthalten jetzt zusätzlich zur MSI einen zweiten Windows-Installer, `…-Windows-x64-Setup.exe`. Er installiert für den aktuellen Benutzer ohne Administratorrechte, bietet Deutsch, Englisch, Spanisch und Französisch, und sein Deinstallierer hat ein Kästchen „Anwendungsdaten löschen“, standardmäßig aus (die Katalog-Datenbank wird nur entfernt, wenn du es ankreuzt; Modelldateien werden nie angefasst). Die MSI bleibt unverändert, eine installierte MSI wird weiter über die MSI aktualisiert, stabile Versionen bleiben vorerst nur als MSI. Vor einem Wechsel zwischen MSI und NSIS in beiden Richtungen die andere Variante unter Windows-Einstellungen → Apps deinstallieren; bei paralleler Installation können ohne Warnung zwei Einträge entstehen. Das stille NSIS-Setup (`/S`) löscht keine Benutzerdaten. Windows zeigt die MSI-Version der Vorabversion `0.18.0-2` als `0.18.0.2` an. Der Windows-VM-Test bestätigte Installation, Start und stille Deinstallation; interaktives Datenlöschen und Updates sind weiterhin ungeprüft. Die NSIS-Deinstallation entfernt jetzt den eigenen Registry-Schlüssel mit dem gespeicherten Installationspfad, damit eine spätere MSI diesen Pfad nicht übernimmt. Namen und Beschreibungen der Preview-Dateizuordnungen tragen jetzt „(Preview)“ zur Trennung von normalen Builds; die Korrekturen benötigen noch einen Windows-Bau und erneuten VM-Test. Außerdem: Der Linux-Bau sucht im fertigen AppImage jetzt nach der Tray-Bibliothek und schreibt das Ergebnis als Warnung ins Protokoll (der Bau schlägt deswegen nie fehl). Die spanischen und französischen Installertexte stammen aus den Sprachdateien des Installers.
- **Bündel, Vorarbeit (noch nicht sichtbar):** Das Programm kann jetzt Bündel von Modellen speichern (Varianten eines Modells oder die Teile eines mehrteiligen Modells). Sieben neue Befehle lesen die Liste und legen ein Bündel an, benennen es um, ändern seine Art, füllen es auf, leeren es, beschriften seine Mitglieder und lösen es auf, im Desktop-Programm und in der Web-Version (dort mit dem Recht, Metadaten zu bearbeiten). Die Oberfläche nutzt sie noch nicht. Bündeln fasst nur Katalogeinträge zusammen: Es verschiebt, benennt und löscht keine Datei, und Tags, Lizenz und Druckstatus bleiben am einzelnen Modell. Die neuen Fehlermeldungen gibt es auf Deutsch, Englisch, Spanisch und Französisch; die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.
- **Druckeranbindung, API-Schlüssel (Klipper/Moonraker):** Ein Drucker, der eine Anmeldung verlangt, lässt sich jetzt verbinden: Das Feld „API-Schlüssel“ in der Verbindung des Druckers (Druckerverwalter) ist freigeschaltet. Der Schlüssel geht als Kopfzeile `X-Api-Key` mit jeder Anfrage an den Drucker, und nur an die Adresse, die du eingetragen hast. Nach dem Speichern bleibt das Feld leer und zeigt „Schlüssel gespeichert“ mit „Ersetzen“ und „Entfernen“; der Schlüssel selbst wird nie wieder angezeigt. Er liegt nur in der Katalog-Datenbank auf diesem Rechner und wird aus jeder Sicherungs-ZIP, jeder Update-Kopie und dem Katalog für die Web-Version entfernt; nach dem Wiederherstellen einer Sicherung trägst du ihn neu ein. Eine geänderte Adresse nimmt den alten Schlüssel nicht mit. Meldet ein Drucker „Anmeldung nötig“, verweist der Text jetzt auf das Schlüsselfeld; ein abgelehnter Schlüssel zeigt „Der API-Schlüssel wurde abgelehnt“ und pausiert die Verbindung bis zum nächsten Test. Der Knopf „Jetzt abgleichen“ heißt jetzt „Jetzt verbinden“. Der Schlüssel geht unverschlüsselt durch dein Heimnetz. Katalog-Datenbank: Schema 59 (eine neue Spalte); Kataloge dieses Entwicklungsstands lassen sich mit älteren Versionen nicht öffnen. Spanische und französische Texte vom Modell geschrieben, nicht von Muttersprachlern geprüft.
- **Druckeranbindung, Drucke ohne Verbrauch und älterer Verlauf (Klipper/Moonraker):** Ein Druck ohne Filamentverbrauch (gleich am Anfang abgebrochen, Drucker vor dem Extrudieren ausgegangen) wurde bisher verworfen; er wird jetzt als Verlauf übernommen, in der Liste des Druckers mit „ohne Verbrauch“ gekennzeichnet und nie zur Abbuchung angeboten. Der Knopf „Älteren Verlauf einbeziehen“ in der Verbindung des Druckers übernimmt auf dieselbe Weise die Drucke von vor der Verbindung (höchstens die letzten 2000), damit spätere Statistiken sie zählen können; nichts davon wird abgebucht oder angeboten. Drucke mit Verbrauch verhalten sich wie bisher. Die Datenbank bekommt dafür drei Spalten (Schema 61): den Grund eines vorzeitigen Endes und eine Notiz, die mit dem nächsten Schritt nutzbar werden, sowie die Markierung „vom Programm geschlossen“; Sicherungen prüfen sie. Texte auf Deutsch, Englisch, Spanisch und Französisch.
- **Druckerverlauf: Ergebnis und Grund eines vorzeitig beendeten Drucks:** Im Dialog „Neue Drucke“ hat jeder abgebrochene oder gescheiterte Druck ein optionales Feld „Grund“ (neun Gründe wie Haftung, Düse verstopft, Filament, Strom- oder Netzausfall oder „Sonstiges“ mit einem Kurztext von höchstens 200 Zeichen). Nichts ist vorausgewählt, nichts ist Pflicht; der Grund wird kurz vor dem Bestätigen oder Ignorieren gespeichert. Die Liste „Letzte Drucke“ des Druckers bekommt die Spalten „Ergebnis“ (gelungen, abgebrochen, fehlgeschlagen; ein Druckerfehler oder eine Unterbrechung steht neben „fehlgeschlagen“, jeder andere Status wird mit dem vom Drucker gesendeten Text gezeigt) und „Grund“; ein Stift-Knopf setzt, ändert oder löscht den Grund nachträglich, in jedem Zustand des Drucks (nur im Programm auf dem Rechner; die Webversion zeigt ihn nur an). Der vom Drucker gemeldete Status steht im Tooltip und wird von Screenreadern vorgelesen. Ein von dir gesetzter Grund überstimmt die Einordnung: „bewusst abgebrochen“ bleibt abgebrochen, jeder andere Grund zählt als fehlgeschlagen. Vom Programm selbst geschlossene Drucke tragen die Marke „ohne Verbrauch“ oder „älterer Verlauf“, ein Hinweis nennt, dass sie nicht zur Grenze von 500 offenen Drucken zählen. Ein langer Verlauf scrollt in seiner Karte und wird zu je 100 Zeilen gezeigt. Neuer Befehl `set_printer_job_failure` (nur Programm auf dem Rechner, wie das Bestätigen); keine Datenbankänderung. Die spanischen und französischen Texte stammen vom Modell und sind nicht muttersprachlich geprüft.
- **Womit druckst du?:** neue Auswahl zwischen Filament, Resin und Beides. Eine neue Installation fragt einmal beim ersten Start; eine bestehende Installation bekommt nur einen kleinen Hinweis („Jetzt auswählen“ oder „Schließen“) und zeigt weiter alles an, bis du wählst. Ändern kannst du es jederzeit unter Einstellungen, Allgemein. Bei Filament sind der Resin-Umschalter und die Resin-Drucker ausgeblendet; bei Resin zeigt das Lager nur Resin, die Spulenprüfung („Reicht das Filament?“) und die Kostenschätzung sind ausgeblendet; Beides ist wie bisher und die Voreinstellung. Nichts wird gelöscht: ausgeblendete Daten bleiben im Katalog und kommen bei einer Änderung zurück. Die Browser-Version zeigt die Auswahl, ändert sie aber nur in der Desktop-App.
- **Begleitdateien, weitere Formate:** Neben Bildern, PDF und Text kann ein Modell jetzt FreeCAD-Dateien (`.fcstd`), OpenSCAD (`.scad`), DXF, CSV, Word (`.docx`) und OpenDocument-Text (`.odt`) als Begleitdateien behalten; hinzugefügt mit „Hinzufügen …“ in der App oder per Upload in der Web-Version. Diese Dateien werden abgelegt und wieder herausgegeben, aber nie vom Programm geöffnet: Die App bietet „Im Dateimanager zeigen“ statt „Öffnen“, die Web-Version den Download (immer als neutraler Anhang). Der Inhalt muss zur Endung passen (ein ZIP-Container bei `.fcstd`, `.docx` und `.odt`, gültiger Text bei den übrigen); STEP, SVG, Archive, Makro-Formate und Skripte bleiben abgelehnt. **Geändertes Verhalten:** Beim Import eines Archivs blieben Dateien dieser Formate bisher im entpackten Ordner liegen; sie werden jetzt als Begleitdateien des Modells übernommen, wenn sie dieselben Regeln erfüllen (die Zusammenfassung zählt sie als zugeordnet). Die Katalogdatenbank wechselt beim ersten Start dieser Version auf Schema 60 (eine Tabelle wird neu aufgebaut, alle Einträge bleiben); ein Server oder Docker-Web-Build muss in derselben Version gestartet werden. „Im Dateimanager zeigen“ markiert bei allen Begleitdateien jetzt die Datei selbst.
- **Resin-Dateien im Katalog:** Resin-Slicerdateien (`.ctb`, `.cbddlp`, `.goo`, `.pwmx`, `.pwms`, `.sl1`) lassen sich als Einträge einer eigenen Dateiart in den Katalog aufnehmen, einzeln (Import, Dateien, oder per Ablegen), und werden bei erneutem Einlesen und Duplikatprüfung wiedergefunden; ein Ordner-, Archiv- oder Quellordner-Lauf nimmt sie nicht von selbst auf, und Projektdateien von Resin-Slicern (`.lys`, `.chitubox`, `.voxl`) werden gar nicht aufgenommen. Von ihrem Inhalt wird nichts gelesen: der Eintrag hat Name, Größe, Ordner, Tags, Notizen und den Papierkorb wie jede andere Datei. Die Karte zeigt die Endung als Kennzeichen („CTB“, „GOO“ …) auf einer Platzhalterfläche; Detailseite und Seitenpanel sagen „Resin-Dateien werden bisher nur katalogisiert“ statt eines 3D-Betrachters und bieten weder „Im Slicer öffnen“ noch Maße oder „Passt auf“. Der Dateiart-Filter bekommt „Resin“, und „Passt auf Drucker“ listet nur die Drucker, die die gewählte Drucktechnik anzeigt. In der Web-Version lassen sich diese Dateien hochladen; eine `.sl1` muss ein ZIP-Container sein, die übrigen Endungen dürfen nur keine ausführbare Datei oder kein Skript sein, und keine wird je geöffnet oder entpackt. Druckzeit, Schichthöhe und Vorschaubilder von Resin-Dateien folgen später. Die spanischen und französischen Texte dieser Funktion wurden nicht von Muttersprachlern geprüft.
- **Drucker-Manager, neuer Einheitentyp „Bambu AMS 2 Pro“:** Die Einheitenliste eines Druckers bietet jetzt „Bambu AMS 2 Pro“ neben AMS, AMS lite und den anderen an (4 Fächer, zusammen mit den anderen AMS-Einheiten mit 0 bis 3 gezählt, höchstens vier je Drucker). Der Katalog bekommt dafür ein kleines Update (Schema-Schritt 62); **keine bestehende Einheit wird umgestellt**, weil das Programm nicht wissen kann, ob Sie ein AMS oder ein AMS 2 Pro haben. Wer ein AMS 2 Pro hat, öffnet die Einheit mit „Bearbeiten“ und wählt im neuen Feld „Art“ den neuen Typ: Das geht nur zwischen AMS, AMS lite und AMS 2 Pro, Fächer, eingelegte Spulen und der Name bleiben unverändert (der Name lässt sich im selben Dialog ändern). Dasselbe geht in der Web-Version (Befehl `update_unit`, weiter in der Klasse der übrigen Einheiten-Änderungen). Das ist reine Buchführung: Das Programm spricht weiterhin nicht mit Bambu-Druckern. Eine Sicherung mit einer AMS-2-Pro-Einheit lässt sich in älteren Programmversionen nicht wiederherstellen. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.

### Geändert

- Karten lassen sich bei eingeschaltetem „Dateien aus dem Katalog ziehen“ direkt aus dem Fenster in einen Slicer, Dateimanager oder auf den Desktop ziehen; die separaten Ziehgriffe auf Karten und in der Liste entfallen (die Detailseite behält ihren Griff). Linux: Das Ablegen in Bambu Studio, OrcaSlicer und Texteditoren funktioniert jetzt auch bei Namen mit Leerzeichen oder Umlauten.

- Der Ziehgriff zum Herausziehen hat ein eigenes Symbol (Pfeil aus einem Rahmen) und einen Tooltip; beide Ziehgriffe der Karte sind beschriftet.

- **Einstellungen, Breite und Umbruch:** Der Bereich ist angedockt ab 1280 px Fensterbreite 480 px breit, von 1000 bis 1279 px 440 px. Unter 1000 px legt er sich über die Ansicht (480 px, höchstens die freie Breite minus 32 px; unter 600 px über die volle Breite); auf der Detailseite und in den anderen Hauptansichten immer. Die Regel steht an einer Stelle (`src/lib/settingsLayout.ts`); die Einstellungen haben eigene Stilklassen, das gemeinsame Overlay des Detailbereichs bleibt unverändert. Innenabstand 20 px, unter 600 px 16 px. Knöpfe wachsen bei mehrzeiligen Beschriftungen mit statt feste Höhe zu haben, Knopfpaare stehen untereinander, wenn sie nicht nebeneinander passen, und Katalog- und Slicerpfade brechen um und lassen sich markieren statt mit Ellipse zu enden. Die fünf Reiter brechen in eine zweite Zeile um, wenn sie nicht nebeneinander passen.

- **Einstellungen, Bedienung per Tastatur und Screenreader:** „Slicer aus der Liste entfernen“ ist jetzt ein echter Knopf mit eigenem Namen je Slicer (vorher ein nur anklickbares Symbol), und der Standard-Slicer wird über eine Radiogruppe „Standard-Slicer“ mit einer benannten Option je Slicer gewählt. Nach dem Entfernen springt der Fokus auf den nächsten Eintrag, beim letzten auf „Hinzufügen“. Farbschema, Darstellungsdichte, Modellvorschau, Detailbereich und Sprache sind jetzt benannte Radiogruppen (Pfeiltasten wechseln, die Auswahl zeigt zusätzlich zur Farbe ein Häkchen); die frühere „Bevorzugte Ansicht“ heißt jetzt „Modellvorschau“. Die Klickflächen der Slicer-Liste sind mindestens 32 × 32 px groß (44 px bei Touch-Bedienung). Der Schalter kann für Screenreader jetzt auf einen Erklärungstext verweisen.
- **Einstellungen, Herausziehen leichter zu finden:** Der experimentelle Schalter steht jetzt in einem eigenen Abschnitt „Dateien weitergeben“ (mit der Plakette „Experimentell“) ganz oben unter Einstellungen → Slicer & Dienste, mit einem Hilfetext dazu, was übergeben wird. Unter Windows erscheint ein fester Hinweis, auch bei ausgeschaltetem Schalter: Ein als Administrator laufender Slicer blockiert das Ablegen aus dem normal gestarteten Programm, also den Slicer ohne Administratorrechte starten; „Funktioniert das Ablegen nicht?“ klappt eine Anleitung in fünf Schritten auf. Der alte Satz „noch auf keinem System abgenommen“ ist ersetzt durch „Experimentell: Ob das Ablegen funktioniert, hängt vom Betriebssystem und vom Zielprogramm ab.“ Es bleibt bei einem Schalter. Neue Texte auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft). Das Handbuch nennt den Schalter.

- **Einstellungen, neue Gliederung:** Die Einstellungen haben jetzt fünf Reiter in der Reihenfolge Allgemein, Katalog, Slicer & Dienste, Wartung und Info (die Browserversion hat kein „Slicer & Dienste“; im Container steht dort „Lokale Slicer und Dateiübergabe sind im Container nicht verfügbar.“ plus Drucker und Thingiverse). Jeder Reiter ist in Abschnitte mit Überschrift gegliedert: Allgemein hat Darstellung, Sprache, Bedienung, Druckverfahren und Programmverhalten (Browser: Drucker statt Programmverhalten); Katalog hat Speicherort, Quellordner, Beim Import, Katalogordner abgleichen, Automatische Tags und Druckdaten; Slicer & Dienste hat Dateien weitergeben, Installierte Slicer, Meldungen vom Slicer, Drucker und Thingiverse (die beiden experimentellen Bereiche tragen die Plakette „Experimentell“); Wartung hat Katalog prüfen, Sichern und wiederherstellen und Katalog zurücksetzen (rot abgesetzt; im Browser nur „Katalog sichern“); Info hat Version und Updates, Vorab-Versionen, Hilfe und Fehlersuche, App-Daten und Protokolle und Über die App. „Tastenkürzel und Tipps“ ist von Info zu Bedienung gewandert, der Druckerhinweis zu Slicer & Dienste, der Schalter für Vorab-Versionen aus dem Update-Kasten in einen eigenen Abschnitt. Der Paneltitel ist eine Überschrift der Ebene 2, die Abschnitte sind Überschriften der Ebene 3, die großgeschriebenen kleinen Überschriften entfallen. Unter Speicherort springt „Dateien an andere Programme übergeben →“ zum Abschnitt für das Herausziehen. Die Schalter verhalten sich wie bisher, nur ihr Platz ist neu. Neue Texte auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft).
- **Einstellungen, direkte Einstiege und Fokus:** Stellen der App, die in die Einstellungen verweisen, nennen jetzt einen Abschnitt: Die Quellordner-Prüfung ohne Ordner öffnet Katalog → Quellordner, „In Slicer öffnen“ ohne Slicer öffnet Slicer & Dienste → Installierte Slicer, der Thingiverse-Bereich öffnet Thingiverse, der Druckdaten-Hinweis öffnet Druckdaten und die Erinnerung ans Druckverfahren öffnet Druckverfahren. Das Panel wechselt zum richtigen Reiter, scrollt zum Abschnitt und setzt den Fokus auf dessen Überschrift. Normal geöffnet zeigt es den in dieser Sitzung zuletzt benutzten Reiter (beim ersten Mal Allgemein); jeder Reiter beginnt oben; beim Schließen kehrt der Fokus zu dem zurück, was es geöffnet hat. Liegt es über einer Ansicht (kein Platz neben dem Katalog), verhalten sich die Einstellungen jetzt wie ein modales Fenster: Der Fokus bleibt darin, der Hintergrund ist nicht bedienbar, und Escape schließt zuerst eine Rückfrage und dann die Einstellungen.
- **Einstellungen, klarere Begriffe:** Jedes Verb bedeutet jetzt eine Sache. „Prüfen“ findet Probleme („Fehlende Dateien und Duplikate prüfen …“), „Abgleichen“ vergleicht Dateisystem und Katalog („Katalogordner beim Start abgleichen“), „Suchen“ sucht neue Dateien in Quellordnern („Beim Start nach neuen Dateien suchen“, „Quellordner nach neuen Dateien durchsuchen“), und „Zurücksetzen“ steht nur noch für das Zurücksetzen des ganzen Katalogs. Die beiden „wieder anbieten“-Knöpfe sagen, was sie tun („Gemerkte Kopien wieder anbieten“, „Abgelehnte Dateien wieder anbieten“), und nennen, dass die Dateien beim nächsten Abgleich bzw. bei der nächsten Quellordnersuche wiederkommen; die Knöpfe der Sicherung heißen „Katalog sichern …“, „Katalog aus Sicherung wiederherstellen …“ (mit der Bestätigung „Katalog ersetzen“) und im Browser „Katalog-Sicherung herunterladen“. „Fehlende Druckdaten einlesen“, „Meldungen geslichter Dateien empfangen“, „Speicherort ändern …“ und „Slicer hinzufügen …“ ziehen nach, und das Handbuch nennt jetzt dieselben Namen. Im Spanischen heißt der Slicer in den Einstellungen durchgehend „laminador“.
- **Einstellungen, ein Muster für Ein/Aus:** Einzeltasten-Kürzel, Abgleich beim Start, die Quellordnersuche beim Start und die Vorab-Versionen sind Schalter wie die übrigen Ein/Aus-Einstellungen; der Vorab-Versionen-Schalter bewegt sich weiterhin erst nach bestätigter Warnung. Jeder Schalter ist mit seiner Erklärung verbunden, sodass „Neue Dateien und erkannte Umbenennungen automatisch übernehmen“ direkt am Schalter sagt, dass es den Abgleich beim Start braucht.
- **Einstellungen, kürzere Hinweise:** Die langen Hinweise zu gemerkten Kopien, zur Web-Sicherung und zu einem fehlgeschlagenen Download sind jetzt kurze sichtbare Texte mit aufklappbaren Einzelheiten („Wie werden Kopien erkannt?“, „Voraussetzungen für die Wiederherstellung“, „Download fehlgeschlagen?“). Die Web-Sicherung schreibt während ihrer Pause „Ein weiterer Download ist nach 30 Sekunden möglich.“ und behauptet nicht, eine Sicherung sei erstellt. Der Thingiverse-Schlüsselhinweis steht dort, wo eine Sicherung wiederhergestellt wird, statt in den normalen Einstellungen.
- **Einstellungen, Browser und Container:** Ohne Schreibrecht steht neben den gesperrten Bedienelementen jetzt „Du hast für diesen Katalog nur Leserechte.“ statt nur in einem Tooltip; das Druckverfahren erscheint im Browser als Infozeile, und im Container ist der Katalogpfad als Pfad im Container gekennzeichnet.
- **Einstellungen, gesperrte Tags:** Die Meldung „Die gesperrten Tags konnten nicht geladen werden.“ ist jetzt rot, wird von Screenreadern vorgelesen und hat einen Knopf „Erneut laden“.

- **Dateinamen im Web:** Neue Namen lehnen die Windows-Gerätenamen `CONIN$` und `CONOUT$` ab, auch mit Endungen und anderer Groß-/Kleinschreibung. Erzeugte Papierkorbnamen ersetzen abschließende Punkte und Leerzeichen durch Unterstriche, auch bei Begleitdateien.

- **Prüfvorbereitung:** Lokale Skripte erzeugen ein viersprachiges Übersetzungsprüfblatt und ein nur lesendes Tag-Inventar aus einer Katalogkopie des Eigentümers. Ohne Kopie und Freigabe keine neuen Tag-Übersetzungen. ES/FR-Prüfung offen. Bestehende Alias-Zusammenführung kann Alias-Farben verlieren; vor künftiger Wörterbucherweiterung sichern. Betreiberhinweise erläutern Erstpasswort-Protokolle und Hardlink-Grenzen.

- **Druckeranbindung robuster (Klipper/Moonraker):** die Anbindung unterscheidet jetzt, warum ein Drucker nicht antwortet (zu langsam, Verbindung abgelehnt, Verbindung abgebrochen, Moonraker startet neu nach einem Proxy-Fehler), statt alles als „nicht erreichbar“ zu melden. Eine Anfrage, die auf eine Weise scheiterte, die meist von selbst vergeht, wird im selben Abgleich bis zu zweimal wiederholt; ein Drucker darf höchstens 45 Sekunden brauchen (eine Verlaufsseite 10, die erste Anfrage 5), und bis zu vier Drucker werden nebeneinander statt nacheinander abgefragt. Ein ausgeschalteter Drucker zeigt keinen roten Fehler mehr: erst „Verbinde neu“ (grau), dann „Nicht erreichbar seit …“, und erst nach 24 Stunden ohne Erfolg einen Fehler; Probleme, die du beheben musst (Anmeldung, Verlauf ausgeschaltet, Adresse), bleiben sofort rot. Nach wiederholten Fehlern wird der Drucker seltener gefragt (nach zwei Fehlern alle 10 Minuten, nach vier alle 30 Minuten); „Jetzt verbinden“ und ein erfolgreicher Verbindungstest überspringen die Wartezeit. Vier neue Fehlertexte (de/en/es/fr; Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft). Katalog-Datenbank: Schema 58 (zwei neue Spalten für den Fehlerzähler, Platz 57 ist reserviert); Kataloge dieses Entwicklungsstands lassen sich mit älteren Versionen nicht öffnen. Eine wiederhergestellte Sicherung beginnt mit zurückgesetztem Zähler.
- **Detailansicht:** Der bisherige Block „Filamentverbrauch“ ist Teil der neuen Karte „Druckdaten“ (Material, Filamentverbrauch je Platte, Prüfung der Materialkosten). Der Hinweis „Kein Verbrauch angegeben.“ erscheint nur noch, wenn die Datei keine Slicer-Daten enthält und ihre Druckdaten nicht gelesen wurden.
- **Metadaten neu einlesen:** Das Lesen einer Datei hält die App für andere Aktionen nicht mehr auf, solange die Datei gelesen wird.
- **Sicherung:** Beim Wiederherstellen einer Sicherung werden jetzt auch die neuen Druckdaten-Tabellen geprüft; eine Sicherung mit beschädigten Druckdaten wird mit einer Meldung abgelehnt statt wiederhergestellt.
- **Sicherungen und Exporte:** Der Thingiverse-Schlüssel ist nie Teil einer Sicherungs-ZIP, einer Update-Sicherungskopie oder des Katalogs für die Web-Version; ein Schlüssel in einer wiederhergestellten Sicherung wird ignoriert, und der Schlüssel dieses Rechners (samt Schalter) bleibt beim Wiederherstellen erhalten; der Wiederherstellen-Dialog und die Thingiverse-Einstellungen weisen darauf hin.
- **Katalog-Datenbank:** Die Katalog-Datenbank bekommt zwei neue Tabellen für Druckdaten (Schemaversion 53, dazu eine Spalte für die Filamentfarben in Version 54) und eine Tabelle für die gemerkten Kopien des Abgleichs (Version 55); ältere Kataloge werden automatisch aktualisiert (vorher wird eine Kopie gesichert). Der Web-Server braucht einen Katalog, den die Desktop-App zuvor aktualisiert hat; nach dem Update die Desktop-App einmal starten.
- Die spanischen und französischen Texte dieser Funktion wurden nicht von Muttersprachlern geprüft.
- **Katalog-Datenbank, Bündel:** Die Katalog-Datenbank bekommt zwei neue Tabellen für Bündel von Modellen (Varianten eines Modells oder die Teile eines mehrteiligen Modells; Schemaversion 57). Sie sind leer und ungenutzt, bis die Bündel-Funktion folgt; keine bestehende Tabelle wird verändert und keine Datei angefasst. Ein Bündel, das unter zwei Modelle fällt (ein Modell endgültig gelöscht, aus dem Katalog entfernt, ein Ordner oder der ganze Katalog entfernt), wird mit aufgelöst. Beim Wiederherstellen einer Sicherung werden die neuen Tabellen mitgeprüft. Wie bei jedem Schema-Schritt kann eine Version, die die Tabellen nicht kennt, den hochgestuften Katalog nicht öffnen: der Weg zurück ist die Kopie vor dem Hochstufen.
- **Web-Version, Meldungen:** Die Meldungen des Web-Servers (Anmeldung, Passwortänderung, Downloads, „In Slicer öffnen“, Auslastungs- und Fehlerantworten) erscheinen jetzt in der Sprache der Oberfläche statt immer auf Deutsch. Server-Fehler enthalten keine Texte aus der Datenbank oder dem Betriebssystem mehr, und der Download einer Datei, die nicht mehr auf der Festplatte liegt, antwortet mit „Datei nicht gefunden“ statt mit einer Systemmeldung.
- **Web-Version, Meldungen (Rest):** Abgelehnte Eingaben der Web-Version (ungültige Farbe, Menge, Anzahl, zu langer Name, unbekannter Eintrag, Prüfungen bei Tags und Druckern, zu viele IDs, zu große oder nicht unterstützte Dateien, Abgleich mit der Festplatte) erscheinen jetzt ebenfalls in der Sprache der Oberfläche. Dieselben Prüfungen am Desktop zeigen ihre Meldungen ebenfalls in allen Sprachen.
- Die spanischen und französischen Texte dieser Meldungen wurden nicht von Muttersprachlern geprüft.
- **Sicherungswarnung:** Die Warnung, wenn die Sicherung vor einer Datenbank-Aktualisierung scheiterte, ist jetzt Teil des Update-Hinweis-Dialogs statt eines eigenen Banners.
- **Thingiverse-Schlüsselanleitung und Bilder:** Die Anleitung „So bekommst du einen Schlüssel“ folgt jetzt den echten Schritten (Plattform „Desktop App“, App-Name nur mit Buchstaben, Zahlen und Leerzeichen, Haken bei den MakerBot-API-Bedingungen, den „App Token“ kopieren, nicht das Client Secret) und nennt sich nicht mehr ungeprüft. Vorschaubilder zählen nicht mehr im Tageszähler und im Fenster von 60 je fünf Minuten: Sie kommen von den Bildservern von Thingiverse, brauchen keinen Schlüssel und haben eine eigene Grenze (zehn je Sekunde, 300 in fünf Minuten). Treffer nutzen jetzt das kleine Vorschaubild der Schnittstelle statt der Originaldatei, die oft über der Größengrenze von 512 KiB lag. Die spanischen und französischen Texte sind nicht von Muttersprachlern geprüft.
- **Wiederherstellen behält den Thingiverse-Schlüssel:** Der Schlüssel dieses Rechners (und der Schalter) bleibt beim Wiederherstellen einer Sicherung jetzt erhalten, statt gelöscht zu werden. Ein Schlüssel ist weiterhin nie Teil einer Sicherung, und einer in einer wiederhergestellten Datei wird ignoriert. Der Wiederherstellen-Dialog, die Thingiverse-Einstellungen und das Handbuch sagen: „Dein Thingiverse-Schlüssel bleibt auf diesem Rechner erhalten und ist in keiner Sicherung enthalten.“

### Behoben

- Das Einstellungszahnrad ist nur bei geöffneten Einstellungen hervorgehoben.
- Auswahlkästchen behalten Aussehen und Lage mit 16 px bei und erhalten eine Klickfläche von 28 × 28 px.
- Die Modellauswahl weist darauf hin, wenn nur die ersten 50 Treffer angezeigt werden.
- Ein Abbruch der Ordnerauswahl nach Neuer Ordner endet still; Fehler beim Anlegen werden übersetzt.
- Materialeinheiten mit neun Plätzen lassen die Platzgruppe bei Platzmangel unter den Namen umbrechen, sodass der Name lesbar und die Schaltflächen erreichbar bleiben.
- Die Radios zum Verhalten beim Fensterschließen verwenden den eigenen Punkt in Akzentfarbe, damit die Auswahl auch unter macOS sichtbar ist.
- Der Update-Hinweis verwendet die zuletzt gespeicherte App-Version, soweit vorhanden, sonst die Schema-Ableitung; die Versionsaufzeichnung beginnt mit diesem Build.

- Einstellungs-Overlays schließen nach einem Klick auf die Abdunklung, ignorieren Ziehen aus dem Panel und Klicks hinter einer offenen Bestätigung und geben den Fokus an den Auslöser zurück.
- Druckbett-Überschreitungen werden aus ungerundeten Maßen berechnet und wie die Modellgröße bei Bedarf mit einer Nachkommastelle angezeigt.
- Radiokarten für das Druckverfahren zeichnen den ausgewählten Punkt in Hell und Dunkel auch unter macOS in der Akzentfarbe.
- Favoriten-Herzen im Kompakt- und Komfort-Raster zeigen 18-px-Symbole mit mindestens 24 × 24 px großen Klickflächen.
- Radios, Checkboxen und Schalter in den Einstellungen zeigen einen 2 px starken Fokusring in Akzentfarbe mit 2 px Abstand.

- Linux: Herausziehen nimmt Namen mit Leerzeichen und Umlauten an; Windows/Linux/macOS: Ein Zug startet nicht mehr, wenn die Maustaste schon losgelassen ist.

- Einstellungen: Schalter und die Auswahl „Beim Schließen des Fensters“ verlieren beim Speichern nicht mehr den Tastaturfokus (er fiel bisher in den Katalog zurück).

- Druckbett-Prüfung und Druckerfilter nutzen bei Mehrplatten-3MF gespeicherte Maße je Platte. Ältere Einträge lassen sich neu einlesen; unbekannte Mehrplatten-Passformen bleiben im Filter sichtbar. Die Detailgröße zeigt die größte Platte statt der Arbeitsraum-Ausdehnung.

- **Einstellungen korrigiert:** Offene Bestätigungen behalten beim Wechsel zwischen angedocktem Bereich und Overlay den Fokus und Escape-Vorrang; Schließen gibt den Fokus an den ursprünglichen Auslöser zurück. Aufklapphinweise sind per Tab erreichbar. Nachladen zeigt Fortschritt und Fehler samt zuletzt bestätigtem Wert und erneuter Wiederholungsmöglichkeit. Nicht gespeicherte Thingiverse-Schlüssel bleiben beim Reiterwechsel bis zum Schließen erhalten. Aktionen zum erneuten Anbieten brechen bei wenig Platz um. Erzwungene Overlays sind auch bei 1000–1279 px Fensterbreite 480 px breit, begrenzt durch den verfügbaren Platz.

- **Bündel-Panel:** hat in der jeweiligen Darstellungsdichte dieselbe Breite wie das Modell-Panel; lange Namen verbreitern es nicht mehr.
- **Web:** „In Slicer öffnen“ mit Bambu Studio funktioniert jetzt unter macOS (Bambu Studio versteht dort nur `bambustudioopen://`); Hinweis zu Vertrauensfrage und Network-Plug-in.

- Die gewählte Ansicht (Raster, Ordner, Liste) bleibt nach einem Neustart oder einer erneuten Anmeldung erhalten. Sie wird pro Browser bzw. App gemerkt.
- **Slicer-Meldungen, „Anderes Modell wählen“:** Die Modellliste öffnete sich hinter dem Dialog und ließ sich nicht bedienen. Modell- und Spulenauswahl liegen jetzt über Dialogen.
- **Druckerverbindung während einer Abfrage geändert:** Wurde die Adresse eines Druckers geändert oder seine Verbindung entfernt und neu angelegt, während noch eine Druckerabfrage lief (regulärer Abgleich oder „Ältere Drucke übernehmen“), konnte die Antwort des alten Druckers in die neue Verbindung geschrieben werden. Die Antwort wird jetzt verworfen, wenn Art, Adresse oder Anlegezeit der Verbindung vom Beginn der Abfrage abweichen. Keine Änderung an der Datenbank.
- **Bündel (Rückgängig):** „Rückgängig“ nach dem Auflösen eines Bündels stellt jetzt jedes frühere Mitglied wieder her, auch Modelle, die in diesem Moment im Papierkorb liegen, mit Platz und Beschriftung. Bisher gingen diese Mitglieder stillschweigend verloren. Mitglieder, deren Datei inzwischen endgültig gelöscht wurde oder die in ein anderes Bündel gewechselt sind, bleiben draußen; die Meldung nennt dann, wie viele Modelle nicht zurückkommen konnten. Das Bündel wird im Backend in einem Schritt wiederhergestellt (der bestehende Befehl `create_bundle` nimmt die neuen optionalen Argumente `labels` und `restore`, auch in der Web-Version); können weniger als zwei Mitglieder zurückkommen, ändert sich nichts. Neuer Meldungstext auf Deutsch, Englisch, Spanisch und Französisch (Spanisch und Französisch vom Modell geschrieben, nicht von Muttersprachlern geprüft). Kein neuer Befehl und keine Änderung an der Datenbank.
- **Prüfungsfunde (Infobereich, STL-Export, Öffnen mit, Thingiverse-Schlüssel):** Fehlt unter Linux die Systembibliothek für das Infobereichs-Symbol, prüft die App das jetzt vorher und bleibt bei „Beenden“, statt das Programm abzubrechen; der STL-Export ersetzt auf Dateisystemen ohne Hardlinks nie mehr eine vorhandene Datei (das Ziel wird exklusiv angelegt und hineinkopiert); bis zu 64 gleichzeitig übergebene Dateien behalten gültige Kennungen (eine volle Liste lehnt weitere Dateien ab, statt frühere still ungültig zu machen); Entfernen oder Abschalten des Thingiverse-Schlüssels während einer laufenden Schlüsselprüfung wird von der späten Antwort nicht mehr rückgängig gemacht.
- **Slicer (Linux-AppImage):** Ein aus der AppImage gestarteter Slicer erbt die AppImage-eigenen Variablen `APPDIR`, `APPIMAGE`, `ARGV0` und `OWD` nicht mehr. Startskripte, die ihre Bibliotheken relativ zu `APPDIR` suchen (zum Beispiel das des Pakets `orca-slicer-unstable-bin`), suchten im Ordner der App und brachen mit „error while loading shared libraries“ ab.
- **Import:** Bricht man den Dateidialog von „Import → Dateien …“ ab, öffnet sich kein leeres Import-Fenster mit 0 Elementen mehr. Das passierte dort, wo die App den Zenity-Dialog verwendet (Container-Version, Linux ohne Desktop-Portal).
- **Tag-Menü:** Das Menü eines automatischen Tags („Entfernen und nicht mehr automatisch vergeben“) schließt sich nicht mehr von selbst, wenn es unmittelbar nach dem Laden der Tag-Vorschläge des Modells geöffnet wird.
- **Slicer:** Das Registrieren eines Slicers, der schon registriert ist (zum Beispiel dasselbe Programm erneut gewählt oder über einen Link erreicht), schlägt nicht mehr mit einem Datenbankfehler fehl; der vorhandene Eintrag bleibt erhalten.
- **Import:** Ein importierter oder hineingezogener Ordner erscheint in der Seitenleiste jetzt unter seinem Elternordner, wenn dieser schon im Katalog steht, statt eine Ebene zu hoch. Ein Ordner, der schon im Katalog steht, behält seinen Platz.
- **Druckeranbindung:** Drucke, die nicht mehr in die 500 offenen Drucke passten, werden später nicht mehr übersprungen (der nächste Abruf setzt beim ersten ausgelassenen Druck fort); „Ältere Drucke einbeziehen“ setzt hinter den bereits übernommenen Drucken fort, statt die neuesten erneut zu lesen; ein gelöschter API-Schlüssel wird von einem bereits laufenden Durchgang nicht mehr gesendet.
- **Wiederherstellung:** Die Rückfallkopie `catalog.db.bak-…` der ersetzten Datenbank behält keine API-Schlüssel und keinen Thingiverse-Schlüssel mehr, sobald der wiederhergestellte Katalog geöffnet ist.
- **G-Code:** Eine Druckzeit mit einem Nicht-ASCII-Zeichen (zum Beispiel `1µ`) bricht den Import der Datei nicht mehr ab; sie gilt als keine Zeit.

## [0.17.2] - 2026-11-03

### Behoben

- **Slicer (Linux-AppImage):** Ein aus der AppImage gestarteter Slicer erbt die AppImage-eigenen Variablen `APPDIR`, `APPIMAGE`, `ARGV0` und `OWD` nicht mehr. Startskripte, die ihre Bibliotheken relativ zu `APPDIR` suchen (zum Beispiel das des Pakets `orca-slicer-unstable-bin`), suchten im Ordner der App und brachen mit „error while loading shared libraries“ ab.

## [0.17.1] - 2026-11-02

### Behoben

- **Import:** Bricht man den Dateidialog von „Import → Dateien …“ ab, öffnet sich kein leeres Import-Fenster mit 0 Elementen mehr. Das passierte dort, wo die App den Zenity-Dialog verwendet (Container-Version, Linux ohne Desktop-Portal).
- **Tag-Menü:** Das Menü eines automatischen Tags („Entfernen und nicht mehr automatisch vergeben“) schließt sich nicht mehr von selbst, wenn es unmittelbar nach dem Laden der Tag-Vorschläge des Modells geöffnet wird.
- **Slicer:** Das Registrieren eines Slicers, der schon registriert ist (zum Beispiel dasselbe Programm erneut gewählt oder über einen Link erreicht), schlägt nicht mehr mit einem Datenbankfehler fehl; der vorhandene Eintrag bleibt erhalten.

## [0.17.0] - 2026-10-28

### Hinzugefügt

- **Abgleich mit der Festplatte:** „Alle auswählen“ und „Keine“ für die Listen der neuen Dateien und der Kopien vorhandener Modelle. Dateien, die übersprungen werden, weil ihr Pfad noch im Papierkorb belegt ist, werden jetzt in einem Hinweis gezählt (dort wiederherstellen oder Papierkorb leeren, danach erneut abgleichen); der Dialog öffnet sich auch dann, wenn das der einzige Befund ist.
- **Automatische Tags:** Neue Einstellung „Tags automatisch vergeben“ (Einstellungen, Katalog; standardmäßig an). Ist sie aus, vergeben Import, Ordnerabgleich und Quellordner keine Tags mehr automatisch. Vorhandene Tags bleiben; Tags von Hand vergeben und die Liste der gesperrten automatischen Tags funktionieren weiter.
- **Import:** Auch der Ergebnisdialog nach einem Import bietet an, die neu hinzugefügten Modelle anzuzeigen.
- **Barrierefreiheit:** Bildschirmleser sagen Modellkarten und Listenzeilen jetzt mit Name und Auswahlzustand an, außerdem die Anzahl der ausgewählten Modelle.
- **Quellordner:** Ordner wie Downloads einrichten, auf neue Modelle prüfen (auf Knopfdruck, optional beim Start) und die gewählten Dateien in den Katalog verschieben oder ablehnen.
- **Detailansicht:** Bei von Makerworld heruntergeladenen Modellen werden Plattform, Modell-ID und Profil-ID angezeigt (aus der 3MF-Datei gelesen); über „Metadaten neu einlesen“ lassen sie sich für bestehende Modelle nachtragen.
- **Import:** Nach einem Import bietet der Hinweis einen Knopf, der die Ansicht „Neu hinzugefügt“ öffnet.
- **Ordner:** Ordner lassen sich in der Ordnerliste umbenennen (Kontextmenü oder F2); der Ordner wird auch auf der Festplatte umbenannt und seine Modelle werden mitgeführt.
- **Ordner:** Ordner lassen sich in der Ordnerliste löschen: Ihre Modelle wandern in den App-Papierkorb (7 Tage), andere Dateien und nicht leere Ordner bleiben auf der Festplatte.
- **Dateinamen beim Import:** optionaler Datums-/Uhrzeitpräfix (`JJJJ-MM-TT_HH-MM_`), standardmäßig aus. Neue Katalogmodelle erhalten kollisionsfreie Namen mit Längenbegrenzung und erhaltener Endung; externe Dateien, die an ihrem Ort bleiben, werden nicht umbenannt. Bestehende Einträge, Festplattenabgleich, Backup-Wiederherstellung und Archiv-Entpacken bleiben unverändert.
- **Mit Datum umbenennen:** Die Auswahlleiste hat den neuen Eintrag „Mit Datum umbenennen …“, der bestehenden Modellen ein Datum (`JJJJ-MM-TT_HH-MM_`) voranstellt, wahlweise aus dem Änderungsdatum der Datei (Standard) oder dem Importdatum. Eine Vorschau zeigt vorher alle alten und neuen Namen; Dateien mit schon vorhandenem Datum, vergebenem Zielnamen, fehlende, im Papierkorb liegende oder außerhalb der Katalogordner liegende Dateien werden übersprungen, und ohne Bestätigung wird nichts umbenannt. Datei auf der Festplatte und Katalogeintrag werden zusammen umbenannt; ein Fehler bei einer Datei hält die übrigen nicht auf.
- **Abgleich mit der Festplatte:** Dateien, die außerhalb der App umbenannt oder verschoben wurden (z. B. im Dateimanager, auch ein umbenannter Ordner), werden am gleichen Inhalt erkannt und als „Umbenannt oder verschoben“ angeboten, standardmäßig angehakt. Beim Übernehmen bleibt der bestehende Katalogeintrag mit Tags, Favorit, Notizen, Druckprotokoll und Sammlungen erhalten, statt einen zweiten, leeren anzulegen; wurde ein ganzer Ordner umbenannt, zieht der Ordnereintrag mit. Eine Zuordnung erfolgt nur, wenn sie eindeutig ist und die Datei unverändert ist. Neue Dateien mit gleichem Inhalt wie ein Modell, das schon im Katalog ist, stehen in einer eigenen Gruppe und sind nicht vorausgewählt. Jeder Eintrag im Dialog hat jetzt eine eigene Checkbox.
- **Ordner:** Ordner, die auf der Festplatte nicht mehr existieren, sind im Ordnerbaum markiert und werden vom Abgleich mit der Festplatte aufgelistet. Sie werden nur gemeldet; „Fehlende Dateien aus dem Katalog entfernen“ entfernt dann auch den Ordnereintrag samt seinen fehlenden Modellen (in den App-Papierkorb).
- **Modelle verschieben:** Mehrere Modelle lassen sich auf einmal verschieben, durch Ziehen einer markierten Karte (alle markierten Karten ziehen mit, der Ordner zeigt die Anzahl) oder über „Verschieben nach …“ (Auswahlleiste, Kontextmenü oder Taste M). Der Hinweis nennt den Ordner und welche Dateien übersprungen wurden oder fehlgeschlagen sind.
- **Rückgängig:** Strg+Z (Cmd+Z auf macOS) oder der Knopf „Rückgängig“ nimmt das Verschieben von Modellen, das Verschieben von Ordnern und das Umbenennen von Ordnern zurück, auch mehrere Schritte hintereinander, solange die App läuft.
- **Begleitdateien:** Bilder, PDF- und Textdateien lassen sich einem Modell hinzufügen, anzeigen und öffnen (Bilder als Vorschau mit Großansicht, PDF und Text mit dem Standardprogramm). Beim Archiv-Import werden sie automatisch dem Modell zugeordnet. Sie liegen in einem Ordner `Name_extras` neben dem Modell und gehen mit dem Modell in den Papierkorb. Versehentlich entfernte Begleitdateien lassen sich 7 Tage lang über den Hinweis oder die Liste „Entfernt“ des Modells wiederherstellen.
- **Abgleich mit der Festplatte beim Start:** Optionale Einstellung, die beim Start die Katalogordner prüft und nur bei Änderungen einen Hinweis zeigt; eine zweite Option nimmt neue Dateien und erkannte Umbenennungen ohne Rückfrage auf (entfernt nie etwas, nimmt nie Duplikate auf).
- **Detailseite:** Eine 3MF ohne Slicer-Daten erklärt jetzt, warum kein Filamentverbrauch angezeigt wird und wie man eine geslicte Platte exportiert, mit Link zum Handbuch.
- **Druckbett:** Die Detailansicht listet für jeden Drucker des Printer Managers mit Bauraum, ob das Modell passt (Breite und Tiefe dürfen vertauscht werden, wenn das Modell auf der Platte gedreht wird; die Höhe bleibt). Ein neuer Filter „Passt auf“ in der Filterleiste zeigt nur Modelle, die auf den gewählten Drucker passen; Modelle ohne bekannte Maße bleiben sichtbar.
- **Material Manager:** Gleiche Spulen werden zu einer Karte mit Stückzahl, Gesamtrest und Gesamtsoll zusammengefasst; ein Klick zeigt die einzelnen Spulen, jede mit eigenem Balken. Spulen in einem Drucker bilden je Einheit eine eigene Gruppe (z. B. „X1C · AMS 1“). Die Karten sind nach Restbestand-Anteil sortiert, knappe zuerst. Ein Umschalter „Gruppiert / Einzeln“ (Standard gruppiert, wird gemerkt) gilt für Dashboard und Liste; die Kopfzahlen zeigen zusätzlich die Zahl der verschiedenen Sorten.
- **Material Manager:** Mehrfarbige Spulen: bis zu vier Farben je Spule, als geteilter Farbpunkt dargestellt. Die erste Farbe gilt für den Abgleich mit den Slicer-Farben.
- **Material Manager:** Eine neue Spule startet mit dem zuletzt genutzten Gewicht für denselben Hersteller und dasselbe Material (sonst für den Hersteller, sonst 1000 g); das Feld bleibt änderbar. Beim Einlegen aus dem Regal in einen Drucker und beim manuellen Abbuchen von Resin wird die Spule mit dem kleinsten noch ausreichenden Rest vorgeschlagen.
- **Automatische Tags sperren:** Bei einem Tag, den die App für das Modell selbst vergeben würde, bietet das ✕ im Detailbereich „Entfernen und nicht mehr automatisch vergeben“ an. Der Tag wird dann bei neuen Importen und beim Abgleich nicht mehr automatisch vergeben, in allen Sprachen und ohne Groß-/Kleinschreibung; von Hand kannst du ihn weiterhin vergeben. Unter Einstellungen → Katalog listet „Gesperrte automatische Tags“ alle Sperren, jede lässt sich mit „Sperre aufheben“ lösen.

### Behoben

- **Suchfeld und alle weiteren Eingabefelder:** kein System-Fokusrahmen mehr (blau auf macOS, schwarz auf Windows) innerhalb oder anstelle der eigenen Hervorhebung der App; das gilt jetzt auch für Tag-Eingabe, Datum und Notiz auf der Detailseite.
- **Import-Menü:** Die Erklärungen zu „Ordnerinhalt…“ und „Quellordner prüfen“ erscheinen nicht mehr zusätzlich als Browser-Tooltip; das Feld im Menü zeigt beide.
- **Begleitdateien im Container:** „Öffnen“ erklärt jetzt, dass sich die Datei im Container nicht öffnen lässt und auf dem Docker-Host geöffnet werden muss.
- **Ordner:** Beim Umbenennen oder Verschieben eines Ordners werden jetzt auch Dateien mitgeführt, deren Katalogeintrag diesem Ordner nicht zugeordnet ist, sowie Einträge im Papierkorb darunter; sie zeigen danach nicht mehr auf einen nicht mehr vorhandenen Pfad. Ist ein neuer Pfad bereits durch einen anderen Eintrag belegt, wird das Umbenennen oder Verschieben abgebrochen und nichts verändert.
- **Abgleich mit der Festplatte:** Der Abgleich bietet eine Datei nicht mehr erneut als neu an, wenn der Katalog sie unter einem Pfad über einen symbolischen Link kennt.
- **3D-Vorschau:** Farben aus Projekten von Bambu Studio, OrcaSlicer und MakerWorld werden jetzt angezeigt, mit „Dateifarben / Einfarbig“ und Legende: das Filament jedes Objekts und Teils sowie bemalte Flächen. Ein bemaltes Dreieck, das der Slicer unterteilt hat, zeigt die Farbe, die den größten Teil davon bedeckt, und die Legende weist darauf hin. Dateien, deren Farben die Vorschau nicht darstellen kann (zum Beispiel Farbgruppen oder Bemalung ohne Filament-Farbliste), bekommen in der 3D-Ansicht einen kurzen Hinweis statt einer kommentarlos einfarbigen Darstellung. Dateien mit Standard-3MF-Materialien werden wie bisher angezeigt.

### Geändert

- **Import:** Bei Duplikaten nennt die App jetzt die Katalogdatei, mit der die Datei übereinstimmt („Gleicher Inhalt wie …“ bzw. „Schon im Katalog: …“). Ist die Katalogdatei nicht eindeutig oder nicht mehr vorhanden, bleibt der bisherige Hinweis.
- **Automatische Tags:** Mehr automatische Tags erscheinen in der App-Sprache: Deckel, Schublade, Haken, Vase, Box, Organizer, Wandhalterung, Schlüsselanhänger, Spielzeug, Zahnrad, Werkzeug, Adapter, Ersatzteil, Lampe und klein. Gespeichert wird weiter der deutsche Name; von Hand getippte Namen wie „lid“ oder „couvercle“ werden mit „deckel“ zusammengeführt. Bestehende Kataloge bleiben sonst unverändert.
- **Einstellungen:** Die Einstellungen öffnen sich jetzt im rechten Bereich statt in einem kleinen Fenster über den Modellen und Ordnern.
- **Modelldateien verschieben:** Verschobene Modelldateien behalten die Rechte und die Änderungszeit der Originaldatei.
- **Papierkorb:** Beim Wiederherstellen eines Modells aus dem Papierkorb wird sein Ordner neu angelegt, falls er nicht mehr existiert; so lassen sich Modelle eines gelöschten Ordners zurückholen.
- **Katalog-Datenbank:** Die Katalog-Datenbank bekommt drei neue Spalten für die Plattform und die Modell-ID heruntergeladener Dateien; ältere Kataloge werden automatisch aktualisiert (vorher wird eine Kopie gesichert).
- **Katalog-Datenbank:** Die Katalog-Datenbank bekommt neue Tabellen für Begleitdateien und für gemerkte Quellordner; ältere Kataloge werden automatisch aktualisiert (vorher wird eine Kopie gesichert).
- **Katalog-Datenbank:** Die Katalog-Datenbank bekommt eine neue Spalte für die Farben einer Spule (Schema 50); ältere Kataloge werden automatisch aktualisiert (vorher wird eine Kopie gesichert).
- **Katalog-Datenbank:** Die Katalog-Datenbank bekommt eine neue Tabelle, die gesperrte automatische Tags merkt (Schema 51); ältere Kataloge werden automatisch aktualisiert (vorher wird eine Kopie gesichert).
- **Robustheit:** Begleitdateien, Ordner löschen und der Abgleich beim Start kommen besser mit ungewöhnlichen oder sehr großen Dateien zurecht.
- Die Bibliothek für Katalog-Backups und Archiv-Import wurde aktualisiert.
- **Auswahlleiste:** Die Auswahlleiste ist immer sichtbar, nach Zweck gegliedert, selten genutzte Aktionen stehen im Menü „Mehr“, und der Detailbereich verdeckt sie nicht mehr.
- **Fehlermeldungen:** Die häufigsten Fehlermeldungen (Ordner anlegen, umbenennen, verschieben und löschen, Modelle verschieben und umbenennen, Quellordner, Modelle aus dem Katalog entfernen, Backup wiederherstellen) erscheinen jetzt in der gewählten Sprache statt immer auf Deutsch. Technische Fehler behalten ihren Originaltext und den Link „Problem melden“.


## [0.16.3] - 2026-10-21

### Behoben

- **Material Manager:** Die gewählte Ansicht („Dashboard“ oder „Liste“) bleibt erhalten, wenn du zum Katalog und zurück wechselst.
- **Tag-Vorschlagsliste:** Lange Tags brechen jetzt um, damit der Treffer-Balken die volle Listenbreite hat und keine waagerechte Scroll-Leiste erscheint. Die leere Liste endet nicht mehr nach 200 Tags.
- **Material Manager, Hersteller:** Selbst eingetippte Hersteller erscheinen jetzt in der Vorschlagsliste für neue und bearbeitete Spulen (Filament und Resin getrennt).
- **Abgleich mit der Festplatte:** Pro Eintrag stehen Dateipfad und Katalogordner jetzt in getrennten, beschrifteten Zeilen („Datei“ / „Katalogordner“) und werden nicht mehr als ein geteilter Pfad gelesen.
- **Lange Tags:** Sehr lange Tags laufen in Detailbereich, Detailseite, Liste und Seitenleiste nicht mehr aus dem Chip. Die Anzeige wird nach 29 Zeichen mit „…“ gekürzt; der volle Tag erscheint als Tooltip und bleibt unverändert gespeichert.

## [0.16.2] - 2026-10-19

### Behoben

- **Linux-AppImage:** Der Startmenü-Eintrag zeigt unter KDE Plasma jetzt das App-Logo (die Starter-Datei verweist direkt auf die Symboldatei statt auf einen Symbolnamen aus dem Theme); bestehende Einträge werden beim nächsten Start aktualisiert.

## [0.16.1] - 2026-10-19

### Hinzugefügt

- **Startmenü-Eintrag (Linux-AppImage):** Auf Wunsch trägt sich das AppImage selbst ins Startmenü ein. Beim ersten Start fragt es einmal nach („Ja“ / „Nicht jetzt“ / „Nie fragen“); mit dem Schalter „Im Startmenü anzeigen“ unter Einstellungen → Allgemein lässt sich der Eintrag später anlegen oder entfernen. Ohne deine Zustimmung wird nichts geschrieben, der Eintrag folgt der Datei, wenn du sie verschiebst oder ersetzt, und Einträge anderer Programme (zum Beispiel AppImageLauncher) oder fremde Dateien gleichen Namens bleiben unangetastet. Bei Paket-Installationen wird nichts davon angezeigt.

### Geändert

- **Filterleiste:** Der Knopf „Alle löschen“ heißt jetzt „Filter zurücksetzen“, damit klar ist, dass nur die Filter zurückgesetzt werden und keine Modelle gelöscht werden.

### Behoben

- **Löschen auf der Detailseite:** „Löschen“ fragt jetzt vorher nach, wie in der Liste und im Seitenbereich; Abbrechen (Knopf oder Escape) ändert nichts und setzt den Fokus zurück auf „Löschen“.
- **Mehrere Modelle löschen:** Lässt sich eine Datei nicht löschen (zum Beispiel weil sie gesperrt oder schreibgeschützt ist), nennt eine Meldung jetzt, wie viele Dateien übrig geblieben sind (mit Namen, bei langen Listen gekürzt); sie bleibt, bis du sie schließt. Ein Fehler beim Neuladen der Liste überdeckt sie nicht mehr.
- **Verschieben in einen fehlenden Ordner:** Existiert der Zielordner (oder die Datei selbst) auf der Festplatte nicht mehr, erklärt das Verschieben eines Modells das jetzt und empfiehlt, den Katalog mit der Festplatte abzugleichen, statt eine rohe Systemmeldung mit „Problem melden“ zu zeigen.
- **Ordner verschieben:** Ein Ablegen, das nicht funktionieren kann, sagt jetzt, warum, statt nichts zu tun: auf den Ordner selbst oder einen seiner Unterordner, auf den Ordner, in dem er schon liegt, auf einen Ordner, der schon einen gleichnamigen Ordner enthält, oder beim Katalog-Stammordner und den Ordnern darüber. Fehlt ein Ordner auf der Festplatte, empfiehlt die Meldung den Abgleich des Katalogs; das Backend prüft außerdem die tatsächlichen Orte auf der Festplatte.
- **Zahlenfelder:** Das Mausrad über einem fokussierten Zahlenfeld ändert beim Scrollen der Seite den Wert nicht mehr; das Feld verliert nur den Fokus, und die Seite scrollt weiter.
- **Docker, Slicer-Links:** Sonderzeichen im Dateinamen (etwa `+`, Leerzeichen oder Umlaute) erscheinen im Slicer nicht mehr als `%2B`, `%20` o. Ä. Der Name im Link wird jetzt auf einfache Zeichen vereinfacht (zum Beispiel wird aus `Würfel Größe.3mf` `Wurfel_Grosse.3mf`); die heruntergeladene Datei behält ihren echten Namen.
- **Update aus der App (Linux-AppImage):** Nach „Neu starten und installieren“ startet die App jetzt wieder von selbst. Bisher wurde die neue Version zwar installiert und der Katalog gesichert, die App schloss sich aber und musste von Hand gestartet werden. Das Update von 0.16.0 auf 0.16.1 selbst läuft noch mit dem alten Programmteil, daher danach einmal von Hand starten; ab 0.16.1 startet die App von selbst neu.

## [0.16.0] - 2026-10-17

### Hinzugefügt

- **Docker (funktionsfähig, aber möglicherweise noch instabil):** der Katalog Manager läuft als Container mit Browser-Desktop (Selkies), Anmeldeschutz, Begleitseite für den Katalog im Browser und veröffentlichtem Image. Er ist experimentell und befindet sich im Wartungsmodus: nur noch Fehler- und Sicherheitskorrekturen, keine neuen Funktionen. Anleitung in `docker/README.md`.

- **Archiv-Import:** Enthält ein ZIP oder anderes Archiv Dateien, die keine Modelle sind (zum Beispiel TXT oder PDF), nennt der Import-Hinweis jetzt, wie viele davon entpackt, aber nicht in den Katalog aufgenommen wurden (der Katalog zeigt nur Modelle), und dass sie im Zielordner liegen.
- **Automatische Oberflächentests:** Tests mit echter Maus und Tastatur für Festplatten-Abgleich, Lizenzen und Nutzung, Druckstatus, Sammlungssortierung, Mehrfach-Tags, Wiederherstellen aus dem Papierkorb und Abbrechen von Fehlermeldungen erweitert; Drucker-/Plattenprüfungen aktualisiert und reine Screenreader-Texte aus visuellen Layout-Audits ausgenommen.

- **Druckstatus:** Nach gedruckten oder noch nicht gedruckten Modellen filtern, mit Nutzung und weiteren Filtern kombinieren und in beiden Richtungen nach Druckstatus sortieren; innerhalb jeder Gruppe nach Name.

- **Modell-Lizenzen:** Creative-Commons-Preset, private/kommerzielle Lizenz, eigene Konstruktion oder Freitext pro Modell und für eine Mehrfachauswahl speichern. Nutzungs-Badges und ein kombinierbarer Nutzungsfilter unterscheiden kommerziell erlaubte, private und nicht angegebene Nutzung. Bestehende Tags bleiben unverändert.

- **Sammlungen:** Alle Sammlungslisten werden in der gewählten Sprache alphabetisch sortiert, einschließlich Umlauten und natürlicher Zahlenreihenfolge; neue Sammlungen erscheinen sofort an der richtigen Stelle.
- **Tags bei Mehrfachauswahl:** „Tag hinzufügen“ schlägt vorhandene Tags vor, außer denen, die bereits allen ausgewählten Modellen zugeordnet sind; die Tastatursteuerung entspricht den Modelldetails.
- **Ordnerinhalt importieren:** „Importieren → Ordnerinhalt…“ übernimmt unterstützte Dateien auch aus Unterordnern in den aktuellen Zielordner, ohne die Quellordner nachzubilden. Dateien werden wie bei „Dateien…“ verschoben; leere Quellordner bleiben erhalten.

- **Festplatten-Abgleich:** „Aktualisieren“ (F5) zeigt neue Dateien, Ordner und fehlende Dateien vor dem Übernehmen. Fehlende Einträge bleiben standardmäßig erhalten; die optionale Entfernung nutzt den bestehenden Papierkorb. Nicht erreichbare Katalog-Ordner brechen den Abgleich ohne Katalogänderung ab. Leere Ordner bleiben bewusst ausgeschlossen; nur Ordner mit neuen unterstützten Dateien werden ergänzt. Einzelne unlesbare Dateien werden übersprungen und mit Pfad gemeldet; lesbare Dateien werden trotzdem importiert. Ohne anwendbare Änderungen bietet der Dialog nur „Schließen“.

- **Printer Manager:** Drucker bekommen einen eigenen Bereich in der linken Leiste. Mehrere Drucker an einem Ort pflegen: Name, Hersteller und Modell, Düse, Bauraum, Materialeinheiten (Bambu AMS, AMS lite, AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro, Spulenhalter oder eigene), letzte Drucke und der Schalter für die Druckeranbindung (Klipper/Moonraker).
- **Material Manager:** Das Filament-Lager heißt jetzt Material Manager (Filament und Resin); die Kopfzeile nennt den aktuellen Bereich.
- **Filter im Blick:** Eine Leiste über den Modellen zeigt alle aktiven Filter (Ordner, Tag, Sammlung, Suche); jeder lässt sich einzeln entfernen, „Alle löschen“ setzt alles zurück.
- **Sortieren:** nach Änderungsdatum (die App merkt sich das Datum jeder Datei, auch nachträglich für vorhandene Einträge), Importdatum, Name, Dateigröße, Volumen und zuletzt angesehen, jeweils in beide Richtungen.
- **Tags:** Tag-Liste durchsuchen, Tags mit nur einem Modell einblenden und beim Tippen Vorschläge aus vorhandenen Tags erhalten (obere Leiste und Details). Der farbige Tag-Punkt erscheint auch im Detailbereich und auf der Detailseite.
- **Ordner und Seitenleiste:** „Alle Ordner zuklappen“, eine in der Breite ziehbare Seitenleiste und Icons aus dem Iconset für Ordner, Sammlungen und Tags.
- **Sammlungen:** Rechtsklick auf eine Sammlung in der Seitenleiste zum Umbenennen und Löschen, ein Zurück-Knopf aus der Sammlungsgalerie, und Modelle lassen sich per Ziehen in eine Sammlung legen.
- **Detailansicht:** zum vorherigen oder nächsten Modell wechseln (auch mit den Pfeiltasten), die Position wird angezeigt; ungespeicherte Eingaben sind beim Wechsel geschützt.
- **Detailbereich nur bei Bedarf:** Er öffnet sich beim Anklicken (oder bleibt offen, einstellbar) und zeigt Badges für gedruckt oder nicht, Material, Filament-Prüfung, Favorit, Warteschlange und letzten Drucker.
- **Import:** eine Fortschrittszeile mit „Abbrechen“, ein Hinweis im Importmenü, wohin die Dateien kommen, eine vollständige Liste der nicht importierten Dateien mit Grund und Kopieren-Knopf und robustere Fehlerbehandlung. „Später einrichten“ ist im Einrichtungsdialog ein richtiger Knopf. Importe laufen als Aufträge in einer Warteschlange: Dateien, die du während eines Imports ablegst, warten, bis sie dran sind, und der Scan zeigt die bisher gefundenen Dateien.
- **Dateien per Ziehen verschieben:** Griff auf den Karten, Vorschau beim Ziehen, hervorgehobene Ziele, Ordner klappen beim Darüberhalten auf und ein Tipp beim ersten Mal.
- **Tastatur:** sichtbarer Fokus, Dialoge halten und geben den Fokus zurück, Escape schließt Menüs und Dialoge, „/“ springt zur Suche, Strg/Cmd+A wählt alle sichtbaren Modelle aus, ein Dialog für Tastenkürzel und Tipps („?“ oder das Hilfe-Symbol) und Einzeltasten-Kürzel lassen sich in den Einstellungen abschalten.
- **3D-Vorschau:** Farben aus der Datei („Dateifarben“ oder „Einfarbig“) mit Legende, ein Boden unter dem Modell, verständliche Karten statt einer leeren Fläche (Datei nicht gefunden, nicht lesbar, zu groß, kein WebGL) und eine Plattenauswahl für 3MF-Dateien mit mehreren Druckplatten (Bambu Studio, Orca, Creality Print) mit Kameraanpassung und Legende der gewählten Platte.
- **Im Dateimanager anzeigen** von der Detailseite, dem Detailbereich und dem Karten-Kontextmenü (Explorer, Finder und Linux-Dateimanager, die es unterstützen).
- **Creality Print** wird automatisch erkannt (Windows, macOS, Linux).
- **Sicherung vor einer Katalog-Migration:** Muss eine neue Version einen vorhandenen Katalog umbauen, kopiert die App die Katalog-Datenbank vorher nach `update-backups` (von diesen Kopien bleiben die letzten zwei erhalten), auch wenn du die Version von Hand installierst. Zurück zu einer älteren Version geht dann mit der Kopie.
- Update-Kanal „Release Candidate“: Ein Schalter unter Einstellungen → Info (bei Vorab-Installationen standardmäßig an) liefert weitere Vorab-Versionen und später die finale Version automatisch. Beim Einschalten erscheint eine Warnung mit Katalog-Export per Klick.
- **Plattenauswahl:** Mehrplatten-Modelle blättert man mit Vor-/Zurück-Pfeilen und einer Nummernleiste unter der 3D-Ansicht durch statt per Dropdown; bei der ersten oder letzten Platte wird der Pfeil grau.

### Geändert

- **Flüssig bei großen Katalogen:** Raster, Liste und große Gruppen zeichnen nur, was sichtbar ist, und Vorschaubilder laden erst, wenn sie ins Bild kommen (gemessen mit 2.000 Modellen).
- Modellkarten haben eine einheitliche Höhe je Dichte; Tags bleiben in einer Zeile, der Rest wird zu einem „+n“-Chip zusammengefasst.
- Rückfragen wie „Wirklich löschen?“ nutzen die eigenen Dialoge der App statt der des Browsers.
- **Ein Download pro System.** Die App lässt sich nur einmal starten; ein zweiter Start holt das Fenster nach vorn.
- Ab v0.16.0 gibt es nur noch eine Download-Variante pro System, immer mit STEP-Vorschau. Die Datei ist größer als das bisherige Standardpaket und ihr Name hat keinen `-STEP`-Zusatz. Nutzer der bisherigen Standardvariante erhalten sie automatisch beim nächsten Update in der App.
- **Eine Schrift:** Barlow für alles Gelesene, IBM Plex Mono nur noch für Pfade, Adressen und Schlüssel; feste Schriftgrößen ab 11,5 px und SVG-Symbole statt Textzeichen, damit die Oberfläche auf Windows, macOS und Linux gleich aussieht. Kontrast und Hover-Verhalten wurden im hellen und dunklen Design verbessert.
- Das Startfenster wartet auf allen Systemen auf die Oberfläche im gewählten Design, mit zeitlicher Reserve; große Kataloge zeigen vor den ersten Ergebnissen einen Ladezustand. Die Einstellungen verdecken keine Navigation mehr.
- Archive, die schon einen Ordner enthalten, erzeugen beim Entpacken keinen doppelten Ordner mehr.
- Sicherungen des Katalogs vor einem Update oder einer Schema-Änderung haben klare Namen (`Katalog-Sicherung_<Datum>_vor-Update_<von>_auf_<nach>.db`). Die Sicherung der stabilen Ausgangsversion wird nie automatisch gelöscht, der Rückweg bleibt offen.

### Behoben

- Kacheln im Raster behalten eine feste Breite und werden nicht mehr zu einer Zeile gestreckt: Beim Öffnen und Schließen des Detailbereichs springt das Raster nicht mehr.

- „Alles auswählen“ (Strg/Cmd+A und die Schaltfläche) in einer geöffneten Sammlung wählt nur noch die dort angezeigten Modelle aus. Vorher wurden auch Modelle außerhalb der Sammlung gewählt, sodass Sammelaktionen wie Löschen oder Lizenz setzen sie mit trafen.
- Nach dem Sammellöschen wird die Liste aus dem Katalog neu geladen: Modelle, deren Löschen übersprungen wurde (zum Beispiel wegen fehlender Dateirechte), bleiben sichtbar, statt bis zur nächsten Aktualisierung zu verschwinden.
- Eine geöffnete Detailseite behält beim Ende eines Imports Quelle, Slicer-Info, Kostenschätzung und Plattenzahl; vorher fehlten sie, bis das Modell neu geöffnet wurde.
- Eine geänderte Standardlizenz auf der Detailseite zählt jetzt als ungespeicherte Änderung und fragt nach, bevor „Nächstes Modell“ sie verwirft.
- Ein Modell, das schon im Import-Zielordner liegt, wird diesem Ordner zugeordnet, statt als „importiert, aber nicht abgelegt“ gemeldet zu werden.
- Der Katalog-Stammordner und seine übergeordneten Ordner lassen sich nicht mehr verschieben oder umbenennen; das machte jeden späteren Import unmöglich („Ziel fehlt“).
- Die Tag-Liste ist nach einem Import sofort aktuell: Vorschläge unter „Tag hinzufügen“ bleiben nicht mehr leer, bis man die Ansicht wechselt.
- Die Menüs „Tag entfernen“ und „Zu Sammlung hinzufügen“ laufen bei sehr vielen Einträgen nicht mehr unten aus dem Fenster, sondern scrollen (Mausrad, Balken, Pfeiltasten).
- Sicherheit: die Abhängigkeiten `ruzstd` und `rustls` sind auf die Versionen mit den Korrekturen für RUSTSEC-2026-0344, -0347, -0348 und -0349 aktualisiert.
- Die 3D-Ansicht sehr großer STL- und OBJ-Dateien friert das Fenster nicht mehr ein: Binäre STL über 3 Millionen Dreiecke, ASCII-STL über 256 MiB und OBJ über 128 MiB zeigen den Hinweis, dass das Modell für die 3D-Ansicht zu groß ist (Vorschaubild nutzen oder im Slicer öffnen).
- Die Vorschlagsliste bei „Tag hinzufügen“ (Mehrfachauswahl und Details) bleibt offen, wenn man auf ihren Scroll-Balken drückt, sodass sich lange Listen scrollen lassen.
- Die 3D-Vorschau zeichnet nicht mehr dauernd neu, solange sich nichts bewegt. Auf Rechnern ohne Grafikkarte (zum Beispiel im Docker-Container) hielt eine offene Vorschau den Prozessor bei über 100 %; jetzt wird nur noch gezeichnet, wenn du das Modell bewegst, zoomst oder drehst oder sich etwas ändert. Die automatische Drehung zeichnet weiterhin laufend.
- Der Dialog „Neue Drucke“ beendet die App nicht mehr, wenn hunderte Drucke warten: Vorschaubilder laden höchstens vier gleichzeitig, und ein HTTP-Client, der sich nicht anlegen lässt, beendet die Anfrage mit einem Fehler statt die App abzustürzen.
- Lässt sich die App nicht starten (Datenordner nicht beschreibbar oder voll, Katalog aus einer neueren App-Version, Katalog beschädigt oder Migration fehlgeschlagen), zeigt sie jetzt eine Meldung mit Ordner und nächstem Schritt statt sich still zu beenden. Ein Log-Ordner, der sich nicht anlegen lässt, verhindert den Start nicht mehr; protokolliert wird dann nur auf der Fehlerausgabe. Der Katalog bleibt dabei unverändert.

- Beim Abgleich mit der Festplatte gelten Dateien eines leeren oder nicht eingehängten Ordners (NAS/USB nicht eingehängt) sowie Dateien auf einem ausgesteckten Wechseldatenträger nicht mehr als „fehlend“, sondern als nicht erreichbar und werden nicht zum Entfernen angeboten.
- Ein Import, der mit übersprungenen oder nicht eingeordneten Dateien endet, zeigt nicht mehr die grüne Zeile „Fertig“: Sie wechselt in die Warnfarbe und lautet „Fertig, mit Hinweisen“.
- Vorschaubilder sehr großer Kataloge verbrauchen nicht mehr immer mehr Speicher, bis das Fenster einfriert. STL/OBJ/PLY-Dateien über 200 MB erhalten keine automatische Hintergrundvorschau mehr; ihre Kacheln zeigen einen Platzhalter.
- Pfeiltasten blättern auch nach Fokus auf Vorschau, Link oder einfachem Knopf zwischen Modellen; Widgets wie die Plattenleiste behalten ihre eigene Pfeilsteuerung.
- Der Festplatten-Abgleich zeigt eine eigene Bestätigungsaktion zum Entfernen fehlender Dateien, auch wenn keine neuen Dateien gefunden wurden.
- Datei- und Modellnamen zeigen Steuerzeichen für die Textrichtung als sichtbare Codes wie `[U+202E]`, damit Endungen nicht verschleiert werden; gespeicherte Namen bleiben unverändert.
- Wird beim Umbenennen einer Datei oder eines Ordners nur die Groß-/Kleinschreibung geändert, erscheint unter Windows und macOS nicht mehr „existiert bereits“.
- Ordnerimporte melden jetzt übersprungene Archive mit einem Hinweis auf „Importieren → Dateien...“, auch wenn keine Modelle importiert wurden.

- Der Festplatten-Abgleich unter Windows und macOS erzeugt bei reinen Änderungen der Groß-/Kleinschreibung keine doppelten Dateien oder Ordner mehr; gespeicherte Katalogpfade bleiben erhalten.

- Das Import-Banner zählte nur Modelle, die auch in den Zielordner verschoben wurden, und konnte „0 Modelle importiert“ melden, obwohl sie im Katalog waren. Importierte, aber nicht verschobene Modelle zählen jetzt als importiert und erscheinen als „davon nicht abgelegt“.
- Größen-Tags neuer Mehrplatten-Importe richten sich nach der größten einzelnen Platte; angezeigte Maße bleiben unverändert.
- Stabile Einstellungs-Bildlaufleisten und anfängliche Rastergröße; zuverlässiges Ziehen von Vorschaubildern, kein Durchscheinen des vorigen Modells hinter Fehlerkarten und begrenzte Umbenennen-/Detailbreiten.

- Fehlerkarten passen sich kleinen 3D-Feldern an und lassen den Bildschalter frei; kompakte Karten für unlesbare Dateien bieten ebenfalls „Problem melden“. Sammlungsansichten warten auf ihre Mitglieder und ignorieren veraltete Antworten. Manager-Panels reservieren Platz für Bildlaufleisten; das erste Modellraster nutzt mehrere Spalten und die passende Designfarbe.
- Die Dateiauswahl im Windows-Explorer berücksichtigt Leerzeichen und Sonderzeichen. Druckplatten stehen unter der 3D-Vorschau; kleine Vorschauen haben kompakte Bedienelemente und eine aufklappbare Legende.
- Importhinweise und Einstellungen halten Knöpfe an ihrem Platz; schmale Kopfzeilen, Datenordner-Knöpfe und Druckerstatus bleiben lesbar. Escape verlässt die Suche ohne Löschen; Druckerzahlen folgen der Sprache und Materialeinheiten dem vorhandenen Namensschema.
- Die Einrichtung bezeichnet STEP-Vorschauen nicht mehr als fehlend; Hinweise zu unlesbaren Dateien berücksichtigen Sperren, ungültige Backup-Datenbanken erhalten eine verständliche Meldung.
- Modell-, Datei-, Ordner- und Tag-Anzahlen verwenden in allen vier Sprachen die richtige Einzahl und Mehrzahl.
- Importdetails öffnen auf dem ersten Reiter mit Einträgen.
- Übersprungene Importdateien und Gründe stehen nur im ausführlichen Protokoll einzeln mit Namen; das normale Protokoll zeigt anonyme Summen. Jeder Datei-, Ordner-, Drop-, Übernahme- und Archivimport schreibt eine abschließende Zusammenfassung mit Quelle und Dauer. Beschädigte Importdateien werden als Warnung statt als Befehlsfehler protokolliert.
- Nicht erreichbare Update-Releases erzeugen keinen zusätzlichen Plugin-Fehler; Download- und Installationsfehler bleiben sichtbar.
- Ein erneuter Katalogimport entfernt die vorige Fehlermeldung vor Rückfrage und Dateiauswahl.
- Modellkarten behalten Material und Gewicht nach Laden, Verschieben, Wiederherstellen, Umbenennen und Öffnen der Details.
- Linux (AppImage): „Ordner öffnen“ und „Im Dateimanager öffnen“ funktionieren wieder.
- Zu große oder falsche Bilder: sichtbare Meldung statt Stille.
- Printer Manager: „Bearbeiten“ speichert und schließt das Formular nicht mehr mit demselben Klick.
- Favoriten haben überall das Herz-Symbol.
- Archivimporte zählen die Modelle in den entpackten Archiven mit, und der Import bei der Einrichtung führt übernommene Modelle nicht mehr doppelt auf.
- Printer Manager: Ein unbekannter Verbindungsfehler bekommt einen lesbaren Text, und der Hinweis bei ausgeschalteter Druckeranbindung zeigt auf den Schalter in der Druckerliste (den Einstellungs-Reiter gibt es nicht mehr).
- Spulenformular: ungültiger Durchmesser, negativer Preis und ein Restgewicht über dem Ursprungsgewicht werden abgelehnt, mit der Meldung am Feld. Eingaben akzeptieren Dezimalkomma und -punkt.
- Printer Manager: Die Fehlermeldung bei Düse und Bauraum steht am Feld, nennt einen konkreten Text und setzt den Fokus dorthin.
- Plattenleiste: eine feste Zeile unter der 3D-Ansicht (Alle, zurück, Plattenliste mit Namen, vor) statt einer langen Pillenreihe, die in der schmalen Seitenleiste abgeschnitten wurde.
- Kleines 3D-Feld: Die Wiedergabeleiste verdeckt das Modell nicht mehr; beim Größenändern bleibt deine Drehung erhalten.
- Kartentitel färben sich beim Ziehen nicht mehr blau.
- „Im Dateimanager anzeigen“ heißt am Mac „Im Finder anzeigen“, unter Windows „Im Explorer anzeigen“.
- Die Pfeiltasten blättern in der Detailansicht direkt nach dem Wechsel zwischen Bild und 3D-Ansicht wieder weiter.
- Ordner anlegen über „Alle Modelle“ legt ihn im Baum unter dem passenden Katalogordner ab; ein vorhandener Ordner führt zu einer klaren Meldung statt eines rohen Systemfehlers.
- Automatische Tags aus Dateinamen lassen Füllwörter wie „für“, „mit“, „und“ weg (nur neue Importe).
- Der Import vieler Dateien ohne Vorschaubild stürzt die Oberfläche nicht mehr ab, wenn die 3D-Vorschau nicht verfügbar ist.
- Ungültige Ordnernamen (z. B. mit `:` oder `/`, reservierte Namen, Punkt am Ende) werden in einem Dialog mitten im Bild erklärt, und beim Tippen erscheint ein Hinweis.
- Klipper/Moonraker: Fertige Drucke werden nicht mehr verwechselt, wenn der Drucker eine Auftragsnummer wiederverwendet; Einträge aus früheren Versionen werden weiter erkannt.
- Robusterer Import, Wiederherstellen und Anonymisieren von Logdateien: ungewöhnliche Datei- und Ordnernamen werden sicher behandelt.
- 3D-Vorschau großer Slicer-Projekte: Projekte mit bis zu 128 Teiledateien (vorher 32) öffnen jetzt in der 3D-Ansicht; für sie zeigte der Katalog einen Größenhinweis.
- Kataloge aus frühen Entwicklungsständen konnten Slicer-Daten (Filamentverbrauch je Platte) in der falschen Datenbankspalte halten, wodurch die 3D-Ansicht „Dateityp nicht unterstützt“ meldete. Die App repariert das beim ersten Start (vorher entsteht eine Sicherungskopie des Katalogs), und die Vorschau folgt dem Papierkorb-Ort nur noch bei Dateien, die wirklich im Papierkorb liegen.

## [0.15.4] - 2026-10-10

### Behoben
- 3MF-Projekte aus Bambu Studio und Orca Slicer mit mehr als 32 Teiledateien ließen sich nicht importieren („Zu viele referenzierte Modelldateien“) und zeigten keine 3D-Vorschau. Die App liest jetzt bis zu 128 Teiledateien je Projekt.

## [0.15.4] - 2026-10-10

### Behoben
- 3MF-Projekte aus Bambu Studio und Orca Slicer mit mehr als 32 Teiledateien ließen sich nicht importieren („Zu viele referenzierte Modelldateien“) und zeigten keine 3D-Vorschau. Die App liest jetzt bis zu 128 Teiledateien je Projekt.

## [0.15.3] - 2026-10-04

### Behoben
- Linux: Die Meldung „Etwas ist schiefgelaufen – ResizeObserver loop completed with undelivered notifications“ und das Flimmern der technischen Daten beim Anklicken eines Modells erscheinen nicht mehr. In einem Höhenbereich des Fensters von etwa 8 Pixeln änderte die Vorschau im rechten Seitenfeld (Verhältnis 4:3) ihre Höhe, sobald die Scrollleiste erschien oder verschwand, und das Layout schaukelte sich endlos auf. Die Vorschau hat jetzt eine feste Höhe, die Modellseite reserviert Platz für ihre Scrollleiste, und die harmlose Browsermeldung wird nicht mehr als Fehler angezeigt. Gemeldet von einem Nutzer unter Linux Mint 22.3.

## [0.15.2] - 2026-10-04

### Behoben

- Beim Zurückgehen aus den Modelldetails bleiben Scrollposition und ausgewähltes Modell in Raster-, Ordner- und Listenansicht erhalten.
- Sortier- und Importmenü schließen jetzt bei Außenklick, Escape, Öffnen des anderen Menüs oder Seitenwechsel. Escape setzt den Fokus zurück auf den Menüknopf.
- Alte Umlaut-Bruchstück-Tags aus Dateinamen werden einmalig beim Start bereinigt: passende Bruchstücke werden pro Datei entfernt und fehlende vollständige Dateinamen-Tags ergänzt.

## [0.15.1] - 2026-10-04

### Behoben

- Listenansicht: Beim Auswählen und Scrollen in einem großen Katalog entsteht keine zusätzliche äußere Scrollleiste mehr, die die gesamte Oberfläche aus dem Fenster schieben und eine leere Fläche hinterlassen kann. Das Scrollen bleibt innerhalb der Modellliste.
- Kleine Fenster: Die Oberfläche passt sich jetzt an die Fensterhöhe an, statt mindestens 620 Pixel Höhe zu erzwingen und dadurch eine äußere Scrollleiste zu erzeugen.

## [0.15.0] - 2026-10-03

### Added

- Creality Print wird automatisch erkannt (Windows, macOS, Linux).

- **Aus dem Katalog entfernen / Katalog zurücksetzen:** Einzelne Modelle, eine Auswahl oder Ordner aus dem Katalog entfernen, ohne Dateien auf der Festplatte zu verändern. Zurücksetzen leert Modelle, Ordner, Tags und Sammlungen; Papierkorb-Einträge, Filament-Lager, Drucker, Druckerjobs, Slicer und übrige Einstellungen bleiben. Echtes Löschen von Ordnern auf der Festplatte folgt später.

- **Fehler melden aus der App:** „Fehler melden“ unter Einstellungen → Info und „Problem melden“ bei unerwarteten Fehlern öffnen einen kurzen Dialog. Ob die Logdatei mitgeht, entscheidest du: Die App zeigt eine anonymisierte Vorschau (Benutzername, Rechnername, Pfade im Benutzerordner und im Katalog, Drucker- und andere Netzwerkadressen, E-Mail-Adressen und – wenn du „Dateinamen ersetzen“ anhakst – Dateinamen ersetzt) und speichert sie in deinem Download-Ordner. Danach öffnet sich das Formular auf 3mfkatalog.de mit bereits eingetragener Version und System; die App selbst verschickt nichts.
- **Logdatei:** Die App schreibt jetzt ein Protokoll (Fehler, Warnungen und kurze Zusammenfassungen; höchstens 5 Dateien à 2 MB im Log-Ordner der App). „Ausführliches Protokoll“ unter Einstellungen → Info ergänzt jede Aktion mit Dateinamen und schaltet sich nach 7 Tagen selbst aus. Fehler, die bisher unbemerkt verschwanden, zeigen jetzt „Etwas ist schiefgelaufen“ mit „Problem melden“.
- **Update aus der App:** Ist eine neue Version verfügbar, lädt „Jetzt aktualisieren“ sie herunter (die Signatur wird geprüft), sichert deine Katalog-Datenbank nach `update-backups` im Datenordner der App (die letzten 3 Sicherungen bleiben erhalten) und installiert sie nach „Neu starten und installieren“. Installationen von 0.14 oder älter aktualisieren einmal von Hand auf 0.15.0. Downloads haben jetzt lesbare Dateinamen wie `3MF-Katalog-Manager-0.15.0-Windows-x64.msi`.
- **Test-Versionen:** „3MF Katalog Manager Preview“ hat einen eigenen Katalog, eigene Einstellungen und Logs, installiert sich neben der normalen App und aktualisiert sich nur aus dem Test-Kanal (Vorab-Release `preview` auf GitHub). Zu jeder Test-Version gibt es einen geführten Testassistenten pro System (Windows, macOS, Linux; Deutsch und Englisch): eine einzelne HTML-Datei, die sich im Browser öffnet, per Klick die passende Installationsdatei (mit oder ohne STEP-Vorschau) anbietet, die Testdaten vorbereitet, Schritt für Schritt durch jedes Szenario führt – mit Screenshots und nummerierten Klick-Markierungen –, sich merkt, wo du aufgehört hast, und auf jedem Bildschirm „Von vorn beginnen“ anbietet. Am Ende speichert er das Ergebnis und bereitet eine E-Mail an testing@3mfkatalog.de vor. Die Assistenten hängen unter festen Namen am Release `preview` (z. B. `Testassistent-DE-Windows.html`, `Test-Assistant-EN-Windows.html`), auf die die Seite „Vorab testen“ auf 3mfkatalog.de verlinkt. Die bisherige PDF-Anleitung und der Ergebnisbogen entfallen.
- **Neuen Katalog-Ordner beim Einrichten anlegen:** „Neuen Ort einrichten“ (im Einrichtungsdialog und unter Einstellungen → Katalog-Speicherort) öffnet nicht mehr sofort den Ordner-Dialog. Du wählst den Ort (Vorschlag: dein Dokumente-Ordner) und tippst den Namen des neuen Ordners ein (Vorschlag: „3D-Katalog“); die App zeigt den ganzen Pfad und legt den Ordner selbst an. Vorher musste der Ordner schon existieren, und der Ordner-Dialog kann nicht immer einen neuen anlegen (z. B. mit GTK unter Linux). Gibt es den Ordner schon, wird er als Speicherort verwendet. „einen vorhandenen Ordner direkt wählen“ geht weiterhin wie bisher.
- **Daten- und Log-Ordner öffnen:** Der neue Abschnitt „Ordner“ unter Einstellungen → Info hat „Datenordner öffnen“ (Katalog, Sicherungen vor Updates) und „Log-Ordner öffnen“ (Logdateien); diese Pfade muss man nicht mehr suchen oder abtippen. Er ersetzt die Zeile „Protokolldateien – Ordner öffnen“ im Abschnitt Fehlersuche.
- **STEP-Dateien ohne STEP-Vorschau:** Öffnet man in der Standard-Variante eine STEP-Datei, erscheint nicht mehr „Etwas ist schiefgelaufen“ mit „Problem melden“ — die Vorschau erklärt jetzt, dass diese Variante STEP-Dateien ohne 3D-Vorschau zeigt, und bietet „Variante mit STEP-Vorschau laden“ an, was den Download-Bereich auf 3mfkatalog.de mit vorausgewählter Variante öffnet. Die Katalogkarten zeigen weiterhin den Platzhalter; der Hinweis erscheint nur beim Ansehen der Vorschau.

### Changed

- Dokumentation: Das Architekturdiagramm (`docs/architecture/`) zeigt jetzt den Stand 0.15.0 – Updates von GitHub, Druckeranbindung, „Fehler melden“ mit Logdatei und Archiv-Import – und ist mit Archify 3.0 neu erzeugt (deutsche Oberfläche).
- Handbuch und README: neuer Abschnitt „Deinstallieren“ (Katalog, Einstellungen und Logs bleiben absichtlich erhalten, welche Ordner man für eine vollständige Entfernung löscht), Hinweise zu Virenscannern wie Avast und zum macOS-Fehler „beschädigt“; bei der Variantenwahl wird im Zweifel die Variante mit STEP-Vorschau empfohlen.
- GitHub-Seite: neuer README-Einstieg mit dem Nutzen der App, einem kurzen Demo-GIF, Download-Knöpfen, einem Abschnitt „Ist die Installation sicher?“ (warum Windows/macOS warnen, SHA-256 prüfen, trotzdem starten) und den Funktionen in sechs Gruppen; die vollständige Liste steht aufklappbar darunter. Neu: CONTRIBUTING.md, Verhaltenskodex, Übersetzungsanleitung, Vorlagen für Issues und Pull Requests. Der interne Security-Fix-Bericht liegt jetzt unter docs/security/.
- Dokumentation: README und Benutzerhandbuch nennen die Resin-Drucker, die mit der Druckeranbindung getesteten Drucker (Sovol SV08, Anycubic Kobra S1 mit Rinkhals) und die aktuelle Roadmap. Die Linux-Installation beschreibt jetzt die AppImage-Datei statt eines `.tar.gz`-Archivs, und eine neue FAQ erklärt, warum man vor einem Update eine Sicherung anlegen sollte.
- Benutzerhandbuch: Alle Bilder zeigen jetzt v0.14.0 (3D-Vorschau in Koralle), dazu neue Bilder zu Resin-Druckern, „Drucker verwalten“, der Druckeranbindung (Hinweis und Dialog „Neue Drucke“) und Einstellungen → Drucker.
- Die automatische CI-Prüfung läuft jetzt mit Node 24; mit Node 20 startete die Test-Umgebung nicht.
- Die README ist jetzt aufgeteilt in `README.md` (Englisch) und `README.de.md` (Deutsch) mit einem Sprach-Link ganz oben und hat eine Kompatibilitätstabelle (Systeme, Dateiformate, Slicer, Druckeranbindung). Changelog und Benutzerhandbuch zeigen zuerst den englischen Text, danach die deutsche Fassung.
- README: neue Tabelle „Getestete Drucker“ (Drucker, System, was geprüft wurde, Ergebnis) und ein Link zum neuen Formular „Fehler melden“ auf der Webseite, auch in `CONTRIBUTING.md` und in der Issue-Auswahl.
- Neue `SECURITY.md`: unterstützte Versionen und wie man Sicherheitsprobleme vertraulich per E-Mail statt in einem öffentlichen Issue meldet. Release-Texte folgen einer neuen Vorlage (`.github/RELEASE_TEMPLATE.md`) mit Highlights, „Für wen lohnt sich das Update?“, bekannten Einschränkungen und Download-Tabelle.
- Code: Alle Kommentare und Entwickler-Logmeldungen sind jetzt englisch. Ungenutzter Code wurde entfernt (Übersetzungen, die keine Oberfläche mehr verwendet, die Ersteller- und Filterlisten, die geladen, aber nie angezeigt wurden, ein veralteter Backend-Befehl), doppelte Hilfsfunktionen für Drag & Drop und das Lager wurden zusammengeführt. In der App ändert sich dadurch nichts Sichtbares.

### Removed

- Gespeicherte Filter und die Ersteller-Liste, die seit dem Redesign keinen Platz mehr in der Oberfläche hatten. Die Datenbanktabelle der gespeicherten Filter wird beim nächsten Start entfernt; die Suche nach Erstellern funktioniert weiterhin.

### Fixed

- **VM-Abnahme korrigiert:** Einstellungen docken ab genau 1000 px an; Katalogschaltflächen bleiben im Arbeitsbereich. Das Overlay bedeckt die Anwendungshöhe mit abgedunkeltem Hintergrund. Radios nutzen die Projektfarbe und Panel-Bedienelemente einen kontrastreichen Fokusring. Modelltitel und Pfade brechen um, Komfort-Aktionen scrollen bei niedrigen Fenstern mit, Ziehgriffe überlagern keine Favoriten mehr. Quellordner-Einrichtungshinweise verschwinden nach sechs Sekunden, Zahl/Aktionszeilen brechen sinnvoll um, Versionsinfos sind linksbündig und überarbeitete französische Anleitungen verwenden „vous“.

- Große 3MF-Projekte (Modell-Datei bis 2 GiB entpackt, z. B. hochaufgelöste Bambu-Studio-Projekte) lassen sich importieren; die Modell-XML wird gelesen, ohne den gesamten Text in den Speicher zu laden. Modelle mit mehr als 3 Millionen Dreiecken zeigen statt der 3D-Vorschau den übersetzten Hinweis auf die Größenbegrenzung.

- Katalog-Backup: Eine Sicherung, die angelegt wurde, während Dateien im Papierkorb lagen, lässt sich jetzt wieder einspielen. Vorher lehnte der Import sie mit „Papierkorb-Eintrag im Archiv abgelehnt“ ab, auch die Sicherung, die „Katalog zurücksetzen“ anbietet. Der Fehler bestand seit v0.7.8.
- Sicherungen vor Updates: Beim Aufräumen behält die App jetzt die zuletzt angelegten Sicherungen. Vorher konnte das Öffnen einer älteren Sicherung in einem anderen Programm dazu führen, dass stattdessen eine neuere gelöscht wurde. Gefunden im Windows-Test.
- Update-Prüfung: Bricht die Verbindung zu GitHub kurz ab, versucht es die App jetzt automatisch noch einmal, statt zu melden, dass die Prüfung nicht möglich war. Die Logdatei nennt jetzt die genaue Ursache einer fehlgeschlagenen Prüfung. Gefunden im Windows-Test.
- Automatische Tags auf macOS: Umlaute in Dateinamen konnten zerlegte Tags wie „#hne“ erzeugen. Neu importierte Dateien erhalten jetzt vollständige Tags; bestehende Tags bleiben unverändert und können von Hand entfernt werden. Gefunden im macOS-Test.
- Auswahlleiste: In schmalen Fenstern (z. B. mit 125 % Anzeigeskalierung) brechen die Knöpfe jetzt in eine zweite Zeile um. Vorher lagen „Aus Katalog entfernen“ und „Löschen“ unter dem Detailbereich und waren nicht erreichbar. Escape schließt jetzt auch die Menüs „Tag hinzufügen“, „Tag entfernen“ und „Zu Sammlung hinzufügen“; vorher konnte ein weiterer Klick nach dem Schließversuch ungewollt ein Tag entfernen. Escape hebt jetzt auch die Auswahl auf, wenn kein Menü geöffnet ist, auch direkt nach dem Häkchen. Escape bricht auch die Rückfragen „Löschen“ und „Aus Katalog entfernen“ der Leiste ab, und es ist jeweils nur eines ihrer Menüs geöffnet. Gefunden im Windows- und macOS-Test.
- 3D-Vorschau: Auf Systemen ohne WebGL (zum Beispiel virtuelle Maschinen ohne Grafikbeschleunigung, manche Remote-Desktop-Sitzungen oder gesperrte Grafiktreiber) zeigt die App nach einem Import nicht mehr nur „Etwas ist schiefgelaufen“, auch nicht nach dem Neuladen. Die Vorschau meldet jetzt „Vorschau nicht verfügbar“, alles andere funktioniert weiter. Gefunden in einer macOS-Test-VM.
- Windows: Die App startet jetzt auch auf einem frisch installierten Windows. Seit v0.13.0 brauchte sie die Microsoft Visual C++ Laufzeit (msvcp140.dll), die nur vorhanden ist, wenn ein anderes Programm sie installiert hat; die Laufzeit-Dateien werden jetzt mitgeliefert.
- Windows: „Fehler melden“ und andere Links öffnen jetzt im Browser. Vorher öffnete sich auf manchen Windows-Systemen stattdessen der Ordner „Dokumente“ im Explorer.
- Beim Entpacken eines Archivs, dessen Modelle alle schon im Katalog sind, bleibt kein Ordner mehr auf der Festplatte zurück. Vorher legte jeder weitere Versuch einen neuen Ordner „Name (2)“, „Name (3)“ an; das Archiv bleibt erhalten.
- Schlägt die Update-Prüfung fehl (offline, Firewall), sagt der Info-Reiter das jetzt, statt zu behaupten, die aktuelle Version sei installiert.
- Den Katalog zu exportieren friert die App nicht mehr ein. Die Kopie des Katalogs machte nach jeweils wenigen Datenbankseiten eine Viertelsekunde Pause, während der Rest der App darauf wartete; ein Katalog mit rund 120 Vorschaubildern brauchte so etwa anderthalb Minuten, in denen das Fenster nicht reagierte (macOS: Beachball). Der Export dauert jetzt nur noch einen Moment. Gefunden über die Meldung einer Testerin zu einem Einfrieren unter macOS.
- macOS: Apple-Silicon-Macs melden die heruntergeladene App nicht mehr als „beschädigt“ und verweigern das Öffnen (auch Rechtsklick → „Öffnen“ half nicht). Die App wird jetzt beim Build ad hoc signiert; beim ersten Start kommt weiterhin die übliche Warnung für Apps aus dem Internet. Die DMGs von v0.14.0 wurden bereits am 27.09.2026 durch korrigierte Builds ersetzt. Von einem Tester gemeldet.
- macOS: Die Variante mit STEP-Vorschau startet auf neueren macOS-Versionen (gemeldet auf Sequoia 15.7) wieder, statt mit „Library missing … libtbb“ abzubrechen. Zwei mitgelieferte Bibliotheken (libtbb, libtbbmalloc) enthielten ihren Suchpfad doppelt, und macOS lädt eine solche Bibliothek nicht. Der Build entfernt den doppelten Eintrag jetzt und bricht ab, falls doch einer übrig bleibt. Die Standard-Variante war nicht betroffen. In einem Forum gemeldet.
- Schriften: Die Oberfläche nutzt jetzt wirklich ihre Schriften Barlow und IBM Plex Mono. Sie sollten von Google Fonts geladen werden, was die eigene Sicherheitsrichtlinie der App aber blockiert – deshalb zeigte jedes System Ersatzschriften (unter Windows z. B. Arial und Consolas). Beide Schriften liegen jetzt im Programm (SIL Open Font License, siehe THIRD-PARTY-LICENSES.md); aus dem Internet wird nichts geladen. In einem Forum als „enge Schrift in zwei, drei verschiedenen Schriftarten“ gemeldet.
- Archiv-Import: Schlägt das Speichern fehl, werden alle Katalogeinträge dieses Archivs gemeinsam zurückgerollt. So bleiben keine Einträge für Dateien zurück, die beim Aufräumen entfernt wurden.
- Import: Dateien, die sich nicht importieren lassen, werden nicht mehr stillschweigend übersprungen. Die Import-Zusammenfassung nennt sie jetzt, sortiert nach Grund (leere Datei, beschädigt oder kein lesbares Modell, konnte nicht gespeichert werden – Letzteres mit „Problem melden“), und bleibt offen, bis man sie schließt. Leere STL-Dateien und STL-Dateien ohne ein einziges Dreieck landen nicht mehr als Modell im Katalog. Gefunden im Windows-Testlauf.
- STL- und OBJ-Dateien bekommen ihr Vorschaubild jetzt nach dem Import automatisch im Hintergrund, auch mit der Einstellung „Bevorzugte Ansicht: Bild“ – vorher zeigten sie den Platzhalter, bis man sie einmal öffnete. Die Dateien werden nacheinander gerendert; 3MF-Dateien behalten ihr mitgebrachtes Bild.
- Sicherheit: Präparierte 3MF-Dateien können die App nicht mehr zum Absturz bringen oder stundenlang beschäftigen (ungültige Mesh-Verweise werden abgelehnt, das Auflösen von Komponenten hat eine Arbeitsgrenze). Modelldateien werden nur noch gelesen, wenn es normale Dateien bis 1 GB sind, und ein Katalog-Backup kann über besondere Pfade oder Datenbank-Objekte weder den nächsten Start blockieren noch den Import endlos beschäftigen. Exportierte Backups und ihre Zwischendateien sind jetzt nur für dich lesbar. Danke an ein externes Sicherheits-Review.
- Druckeranbindung: Passt ein Druck zu mehreren Katalogmodellen, bevorzugt die Vermutung jetzt das Modell, dessen ganzer Name im Druck-Namen steht (z. B. „Crysknife Hilt“ für einen Druck „Crysknife Hilt_120pc“ statt „Crysknife Blade_120pc“). Drucke, deren Datei der Drucker nach dem Druck gelöscht hat (aktuelles Rinkhals auf dem Anycubic Kobra S1), werden weiterhin angeboten und über Länge und Spule gewogen. Gefunden durch einen dritten anonymen Testbericht eines Anycubic Kobra S1 mit ACE Pro 2.
- Der Import großer Ordner friert das Fenster nicht mehr ein (macOS: Wartecursor „Beachball“, Windows: „Keine Rückmeldung“), weder beim Übernehmen einer bestehenden Ordnerstruktur im Einrichtungsdialog noch beim Hineinziehen eines Ordners. Die App liest die Dateien jetzt im Hintergrund und speichert sie in kleinen Portionen; sie bleibt während des Imports bedienbar. Gemeldet in einem Forum bei einem Import von einer externen Festplatte.
- Ein Rechtsklick außerhalb von Textfeldern öffnet nicht mehr das eingebaute Browser-Menü („Aktualisieren“, „Zurück“, „Drucken“ …). „Aktualisieren“ sah aus wie „Katalog neu einlesen“, lud aber nur die Oberfläche neu. In Textfeldern und auf markiertem Text bleibt das Menü zum Kopieren und Einfügen.
- Druckeranbindung: Bei Mehrfarb-Einheiten (AMS, ACE, MMU) wird jetzt das Material vorgeschlagen, das im Druck am meisten verbraucht wurde, statt einfach das des ersten Fachs (z. B. PETG statt PLA bei einem Druck mit 66 g PETG und 0,35 g PLA).
- Druckeranbindung: Drucke ohne jeden Filamentverbrauch (z. B. direkt am Anfang abgebrochen) erscheinen nicht mehr als „neuer Druck“ mit 0 g.
- Druckeranbindung: Das Katalogmodell wird jetzt auch gefunden, wenn der Anycubic-Slicer (Kobra S1) die Datei zum Beispiel „Axle Cleaning Tool_plate_1(1)“ oder „slide(01)“ nennt oder ein Datum voranstellt („0926-1506-…“); solche Dateien wurden bisher nur als unsicher oder gar nicht vorgeschlagen. Gefunden durch einen zweiten anonymen Testbericht eines Anycubic Kobra S1 mit Rinkhals.
- Druckeranbindung: Drucke von Druckern mit falsch gehender Uhr (ohne Zeitabgleich, z. B. ein Qidi Smart 3, dessen Uhr im Jahr 2023 stand) wurden nie gefunden, weil die App die Zeiten des Druckers mit der Uhr des Computers verglich. Die App liest jetzt bei jedem Verbindungstest die Uhr des Druckers, gleicht Abweichungen über 5 Minuten aus und speichert die Endzeiten in der Zeit des Computers. Unter „Drucker verwalten“ zeigt der Hinweis „Die Uhr des Druckers geht falsch“ beide Uhrzeiten und empfiehlt, am Drucker den Zeitabgleich (NTP) einzuschalten. Gefunden durch einen anonymen Testbericht eines Qidi Smart 3 (Moonraker v0.7.1), dessen Antworten jetzt in den automatischen Tests stecken.

## [0.14.0] - 2026-09-26

### Added

- **Druckeranbindung (Klipper/Moonraker):** Neuer Einstellungs-Reiter „Drucker“ mit dem Schalter „Druckeranbindung“ (standardmäßig aus). Pro Drucker lassen sich unter „Drucker verwalten“ Typ und Adresse eintragen und testen. Die App fragt angebundene Drucker beim Start, alle 5 Minuten und per Knopf nach beendeten Drucken, liest den tatsächlich geförderten Filamentverbrauch (bei abgebrochenen Drucken nur bis zum Abbruch) und rechnet ihn in Gramm um. Im Filament-Lager erscheint dann „N neue Drucke warten auf Bestätigung“: Im Dialog lassen sich pro Druck Spule (vorgeschlagen: die im Drucker eingelegte) und Katalogmodell (Vorschlag über den Dateinamen) prüfen, bestätigen oder ignorieren. Erst beim Bestätigen wird abgebucht; mit Modell entsteht zusätzlich ein Druckprotokoll-Eintrag, und das Modell wird als gedruckt markiert. Abgebucht werden nur Drucke, die nach dem ersten Verbinden enden. Die App spricht nur mit selbst eingetragenen Adressen im Heimnetz, liest nur und verändert am Drucker nichts. Getestet mit einem Sovol SV08. Resin-Flaschen werden von der Druckeranbindung nie vorgeschlagen oder abgebucht.
- **Resin-Drucker mit Harzwanne:** Unter „Drucker verwalten“ wählst du beim Anlegen neben dem Namen „Filament“ oder „Resin“; die Art ist danach fest, bestehende Drucker sind Filament-Drucker. Ein Resin-Drucker bekommt statt des Spulenhalters genau eine „Harzwanne“ für eine Flasche, die sich weder umbenennen noch löschen lässt; weitere Einheiten und die Druckeranbindung gibt es für ihn nicht. In der Ansicht „Resin“ des Filament-Lagers steht er in der rechten Spalte: Eine Flasche setzt du per Ziehen oder über das Menü der Wanne ein (es listet nur Resin-Flaschen), die Wanne zeigt Flasche, Farbe und Rest in ml, „Herausnehmen“ bringt sie an ihren Stammplatz zurück, und „− Verbrauch“ gibt es auch für die eingesetzte Flasche. „Reicht das Filament?“, Kostenschätzung und Warteschlangen-Symbol berücksichtigen Resin-Drucker nicht.

### Changed

- Resin-Flaschen passen nur noch in die Harzwanne eines Resin-Druckers, Filament-Spulen nie in eine Harzwanne. Beim Ziehen wird ein unpassendes Fach nicht mehr hervorgehoben, das Fach-Menü zeigt nur passende Einträge, und ein eingelegter Eintrag lässt sich erst nach dem Herausnehmen auf die andere Art umstellen. In der rechten Spalte des Filament-Lagers erscheinen je nach Ansicht nur Filament- oder nur Resin-Drucker. Ältere Kataloge und Sicherungen werden beim Öffnen automatisch umgestellt.
- Druckeranbindung: Das passende Katalogmodell wird auch vorgeschlagen, wenn der Slicer Druckermodell oder Datum vor den Dateinamen setzt oder die Platte als „plate(01)“ anhängt (z. B. Anycubic Kobra S1 mit Rinkhals, Dank an einen anonymen Tester).
- Die Update-Prüfung erkennt jetzt auch Vorschauversionen (z. B. „0.14.0-gharac") korrekt als älter als das zugehörige fertige Release, statt nie ein Update zu melden.
- Interne Qualitätsprüfungen: Testcode ist jetzt clippy-sauber, dazu ein automatischer CI-Prüflauf (TypeScript, Tests, Clippy) sowie eine wöchentliche Abhängigkeits-Sicherheitsprüfung (cargo-deny, npm audit).

## [0.13.1] - 2026-09-25

### Added

- Filament-Lager: **Resin**. Oben im Lager schaltet „Filament | Resin" zwischen Spulen und Resin-Flaschen um; die App merkt sich die Auswahl. Übersicht, Liste, Suche, Filter und Kennzahlen gelten für die gewählte Art („Flaschen gesamt", Mengen in ml). Resin-Flaschen zeigen ein Flaschen-Symbol, den Rest in ml und die Flaschengröße statt des Durchmessers; der Status (vorrätig/niedrig/leer) folgt denselben Regeln. Über „− Verbrauch" buchst du verbrauchte Milliliter ab (auf 0,1 ml genau, nie unter 0). Neue Einträge bekommen die Art des gerade gewählten Bereichs (kein Umschalter im Formular), Material und Hersteller schlagen passende Werte vor; bei Resin heißt die Menge „Inhalt (ml)", der Durchmesser entfällt. Resin kommt nie in ein Druckerfach und zählt nicht bei „Reicht das Filament?", der Materialkosten-Schätzung, dem Filament-Symbol der Warteschlange und den Gramm-Summen. Alle bisherigen Einträge bleiben Filament; auch ältere Sicherungen lassen sich weiter einspielen.
- Filament-Lager: **Nachkaufen**. Jede Karte hat unten links den Knopf „＋ Nachkaufen", jede Zeile der Listenansicht einen „＋"-Knopf. Ein kleines Fenster legt 1 bis 20 neue, volle Spulen bzw. Flaschen mit denselben Daten an (Art, Material, Hersteller, Farbname, Farbwert, Bild, Durchmesser). Menge, Preis je Stück und Lagerort sind mit den Werten der Vorlage vorbelegt (Lagerort: ihr Stammplatz, falls sie gerade im Drucker steckt) und lassen sich vorher ändern. Neue Einträge liegen immer im Lager. Alles wird in einem Schritt angelegt: Schlägt etwas fehl (z. B. weil die Vorlage inzwischen gelöscht wurde), entsteht kein einziger. Die neuen Karten sind danach kurz grün umrandet, eine Meldung nennt die Anzahl. Escape oder ein Klick daneben schließt das Fenster, ohne etwas anzulegen.
- Filament-Lager: Ein **Doppelklick** auf eine Karte oder eine Tabellenzeile öffnet das Bearbeiten-Formular (wie ✎). Doppelklicks auf Knöpfe lösen das nicht aus.
- Filament-Lager: Restgewichte werden auf 0,1 g genau gespeichert und angezeigt.

### Changed

- Die 3D-Vorschau zeigt Modelle jetzt in Koralle statt in Beige. Sie heben sich damit im hellen wie im dunklen Design deutlich vom Hintergrund ab.

### Fixed

- Filament-Lager: Das Bildfeld im Spulenformular („Bild hierher ziehen oder klicken") nimmt jetzt auch per **Drag & Drop** hineingezogene Bilder an; bisher funktionierte nur Klicken. Erlaubt ist genau eine PNG-, JPG- oder WebP-Datei bis 5 MB (wie beim Klick-Upload). Das Feld hebt sich beim Darüberziehen hervor. Bei mehreren Dateien, einer anderen Datei oder einem zu großen Bild erscheint der Hinweis direkt unter dem Bildfeld, und „Speichern" lässt das Formular offen, bis ein anderes Bild gewählt oder der Hinweis geschlossen wird. Ein Drop im Filament-Lager startet nie einen Modell-Import.
- Filament-Lager, Listenansicht: Spulen ohne eigenes Bild zeigen ein Spulen-Symbol in der Spulenfarbe statt eines leeren Kästchens, das wie eine Checkbox aussah.

## [0.13.0] - 2026-09-24

### Added

- Archive direkt entpacken: Über „Importieren → Dateien…" oder per Drag & Drop hinzugefügte Archive (`.zip`, `.7z`, `.rar` (RAR4/RAR5), `.tar`, `.tar.gz`/`.tgz`, `.tar.bz2`/`.tbz2`, `.tar.xz`/`.txz`, `.tar.zst`/`.tzst`) öffnen einen Dialog: Zielordner (vorbelegt mit dem aktiven Katalogordner bzw. dem Speicherort), je Archiv ein eigener Unterordner, bei bereits vorhandenem Ordner Wahl zwischen „neuer nummerierter Ordner" und „zusammenführen" (vorhandene Dateien bleiben unverändert), optional Löschen der Original-Archive nach dem Entpacken (standardmäßig aus; ein Archiv wird nur gelöscht, wenn alle Einträge entpackt wurden – wurde etwas übersprungen, bleibt es liegen und das Ergebnis-Banner nennt den Grund). Enthaltene Bilder, Anleitungen und Lizenzdateien bleiben neben den Modellen erhalten. Der Ordner-Import entpackt weiterhin nichts.
- Schutz beim Entpacken: Einträge mit `..`, absoluten Pfaden oder Laufwerksbuchstaben (Zip-Slip) sowie Symlinks werden übersprungen. Ausführbare Dateien, Skripte und Verknüpfungen (`.exe`, `.bat`, `.ps1`, `.lnk`, `.url`, `desktop.ini`, `.desktop`, `.app` u. a.) werden grundsätzlich nicht entpackt. Kein Eintrag darf in geschützte Systembereiche schreiben, entpackte Dateien sind nie ausführbar, und die „Aus dem Internet"-Markierung des Downloads (Windows Mark-of-the-Web, macOS-Quarantäne) wird auf die entpackten Dateien übertragen. Pro Archiv gelten höchstens 2 GB entpackt und 10 000 Einträge (auch gegen gefälschte Größenangaben), dazu Speichergrenzen für die Dekompression. RAR-Einträge werden einzeln im Speicher entpackt; ein Eintrag über 1 GB lässt das ganze Archiv scheitern (bereits Entpacktes wird entfernt). Datei-Verweise in RAR-Archiven (mit `rar -oi` erzeugte Datei-Kopie-/Hardlink-Einträge) übernehmen nie den Inhalt der referenzierten Datei: Sie werden übersprungen, ergeben bei Größe 0 eine leere Datei oder lassen bei einem Prüfsummenfehler das ganze Archiv scheitern. Entpackt werden nur Archive, die tatsächlich über den Dateidialog oder per Drag & Drop hereingekommen sind (vom Backend selbst geprüft). Als Zielordner sind nur Katalogordner oder ein in einem Ordner-Auswahldialog der App gewählter Ordner möglich; Ordner, die geschützte Bereiche enthalten (z. B. das Home-Verzeichnis selbst), sind als Ziel gesperrt. Bei einem Fehler wird alles bereits Entpackte wieder entfernt.
- Filament-Lager: **Drucker & AMS-Fächer**. Drucker und ihre Mehrfarbeinheiten lassen sich über „Drucker verwalten" anlegen – mit Vorlagen für Bambu AMS/AMS lite/AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro und Spulenhalter oder als eigene Einheit mit 1–16 Fächern; Name und Reihenfolge änderbar; jeder neue Drucker erhält automatisch einen Spulenhalter (1 Fach), damit auch Drucker ohne AMS direkt eine Spule aufnehmen. Spulen kommen per Drag & Drop oder über das Menü am Fach hinein; bei einem belegten Fach kehrt die Spule, die schon im Fach steckt, an ihren Stammplatz zurück, von Fach zu Fach wird verschoben. Eingelegte Spulen stehen in einer eigenen Spalte rechts neben dem Lager und zählen weiter im Gesamtbestand. Beim Herausnehmen kehrt eine Spule automatisch an ihren Stammplatz zurück (Hinweis mit „Ändern"). Löschen einer Einheit oder eines Druckers schickt deren Spulen ebenfalls zurück.
- Filament-Lager: Spulen haben jetzt einen **Farbwert** (Palette mit 16 gängigen Filamentfarben oder Hex-Eingabe) zusätzlich zum Farbnamen; bekannte Farbnamen bestehender Spulen (z. B. „Schwarz", „Galaxy Black", „Dunkelblau") werden beim Update automatisch umgesetzt.
- Automatische Tags in der Oberflächensprache: Die beim Import vergebenen Tags „mehrteilig", „miniatur", „grossformat" und „mehrfarbig" erscheinen jetzt auf Englisch (multipart, mini, large, multicolor), Spanisch und Französisch, wenn die Oberfläche so eingestellt ist. Die Suche findet sie unter beiden Namen. Wer einen dieser Namen in einer anderen Sprache von Hand eingibt (z. B. „Multipart"), bekommt den vorhandenen Tag statt eines zweiten. Bereits vorhandene Tags mit solchen Namen (etwa aus Dateinamen) werden beim nächsten Start einmalig mit dem automatischen Tag zusammengelegt, auch in gespeicherten Filtern – außer den mehrdeutigen Wörtern „mini", „large" und „grande", die nur bei Eingabe von Hand dem automatischen Tag zugeordnet werden.
- Beim Vorschlagen von Tags aus Dateinamen werden jetzt auch englische, spanische und französische Füllwörter ignoriert (z. B. „untitled", „copia", „nouveau").
- Filament-Lager: **„Reicht das Filament?“** – für in Bambu Studio oder OrcaSlicer geslicete 3MF-Dateien vergleicht die Detailseite den Filamentbedarf (über alle Platten zusammengezählt) mit deinen Spulen: gleiches Material und ähnliche Farbe (Farbabstand CIEDE2000). Pro Filament zeigt sie „reicht“, „reicht mit Spulenwechsel“, „reicht nicht“ (mit Fehlmenge) oder „unklar“, dazu die passende Spule mit Restgewicht und ob sie im Drucker steckt (Drucker · Einheit · Fach) oder wo sie liegt. Die Druck-Warteschlange zeigt den Status als Symbol je Eintrag und rechnet von oben nach unten mit dem Gesamtbedarf. Es wird nichts abgebucht.
- **Werkzeuge in der Seitenleiste:** Ein neuer Abschnitt bündelt die Warteschlange (aufklappbar, wie bisher mit Ziehen zum Umsortieren), die Ansichten „Zuletzt angesehen“ (die 20 zuletzt angesehenen Modelle), „Neu hinzugefügt“ (letzte 7 Tage), „Favoriten“ (alle mit Herz markierten Modelle, alphabetisch) und „Duplikate“ (Modelle mit identischem Dateiinhalt, gruppiert) sowie die Aufräum-Vorschläge – jeweils mit Anzahl. Filament-Lager und Papierkorb bleiben wie bisher in der linken Leiste. Eine gewählte Ansicht erscheint oben als Filter-Chip und lässt sich mit Ordnern, Tags und Suche kombinieren.

### Fixed

- Robustheit: Das Umbenennen oder Verschieben von Ordnern beendet die App bei einer inkonsistenten Ordnerhierarchie (z. B. aus einem präparierten Katalog-Backup) nicht mehr abrupt, sondern bricht mit einer Fehlermeldung ab.
- Katalog-Sicherung: Beim Import werden jetzt auch die Datentypen aller Spalten geprüft; eine präparierte Sicherung mit falschen Werten (z. B. Text statt Zahl) wird abgelehnt, statt danach Ladefehler zu verursachen.
- Die Sortierung „Zuletzt angesehen“ berücksichtigt jetzt alle Modelle, nicht nur die in dieser Sitzung bereits geöffneten.

## [0.12.1] - 2026-09-23

### Fixed

- Die App startete nicht mehr (Absturz direkt nach dem Öffnen, ohne Fehlermeldung), wenn der Katalog noch Einträge aus der früheren Google-Drive-Anbindung enthielt (entfernt in v0.5.0). Die mit v0.11.0 eingeführte Datenbank-Migration für STEP/OBJ baut die Dateitabelle mit einer strengeren Prüfung neu auf und scheiterte an diesen Einträgen („CHECK constraint failed: origin IN ('local')"). Solche Einträge werden jetzt während der Migration in normale lokale Einträge umgewandelt – Tags, Sammlungen und alle übrigen Daten bleiben erhalten. Der Katalog selbst war nie beschädigt: die fehlgeschlagene Migration wurde jeweils vollständig zurückgerollt.
- Enthält außerdem die nach v0.12.0 bereits still in die Downloads eingespielten Build-Korrekturen: Linux-AppImage startet wieder auf Systemen mit neuerem Mesa (EGL-Absturz durch mitgebündelte, veraltete Wayland-/X11-Bibliotheken) und ein echtes Universal-DMG (Apple Silicon + Intel) für macOS.

## [0.12.0] - 2026-09-21

### Added

- STEP-Vorschau (`.stp`/`.step`) gibt es jetzt auf **allen drei Plattformen** — Linux, Windows und macOS. Für jede Plattform stehen zwei Downloadvarianten bereit: eine mit STEP-Vorschau (Dateiname mit `-step`-Zusatz, enthält Open CASCADE Technology/OCCT) und eine kleinere ohne (STEP-Dateien lassen sich weiterhin katalogisieren — Tags, Suche, Umbenennen, Papierkorb —, nur eben ohne 3D-Vorschau und automatisch ermittelte Abmessungen/Volumen/Körperzahl). Baugruppen werden bewusst als ein gemeinsames Vorschaunetz dargestellt; STEP lässt sich weiterhin nicht direkt im Slicer öffnen. Fehlerhafte oder zu große STEP-Dateien bleiben ohne automatisch ermittelte Metadaten im Katalog, statt den Import abzubrechen.
- Windows: MSI mit gebündelten OCCT-DLLs (`build-windows-step.yml`, OCCT-Build über ein gepinntes vcpkg-Manifest). macOS: DMG mit den OCCT-`.dylib`s direkt im App-Bundle (`build-macos-step.yml`, per `dylibbundler` auf `@executable_path`-relative Pfade umgeschrieben). Beide auf echten Zielsystemen ohne vorinstalliertes OCCT verifiziert — die App startet und die STEP-Vorschau funktioniert, auch ohne dass OCCT auf dem Zielrechner separat installiert ist.
- Die OCCT-Anbindung ist ein abschaltbares Cargo-Feature (`step-preview`, per Default aktiv) und lässt sich mit `--no-default-features` vollständig aus dem Build entfernen — genau das erzeugt die kleinere Downloadvariante ohne STEP-Vorschau.
- Automatische Slicer-Erkennung durchsucht jetzt auch unter macOS bekannte Installationsorte (Bambu Studio, OrcaSlicer u. a.), analog zur bisherigen Linux-/Windows-Unterstützung.
- Open CASCADE wird dynamisch unter LGPL-2.1 mit Open-CASCADE-Ausnahme eingebunden. Vollständige Lizenztexte, Quellenhinweise und der dokumentierte `opencascade-sys`-Kompatibilitäts-Fork werden mit dem Quellcode beziehungsweise Programmpaket bereitgestellt; Details stehen in `THIRD-PARTY-LICENSES.md`.

### Fixed

- Die Zeile "Drittanbieter-Lizenzen" im Info-Tab der Einstellungen brach bei Label und Wert auf zwei Zeilen um, anders als die übrigen Zeilen dort — Text auf allen vier Sprachen gekürzt.
- Vier Security-Unit-Tests für die Prüfung auf geschützte Systemverzeichnisse schlugen auf macOS fehl, weil `/home` dort ein Automounter-Symlink auf `/System/Volumes/Data/home` ist und `/var` ein Symlink auf `/private/var` — ein reiner Testbug (nicht-existente Testpfade wurden nur einseitig kanonisiert), kein Fehler in der eigentlichen Prüflogik.

## [0.11.0] - 2026-09-20

### Added

- STEP-Dateien (`.stp`/`.step`) können jetzt katalogisiert werden — wie 3MF/STL mit Tags, Suche, Umbenennen, Verschieben und Papierkorb, allerdings (noch) ohne 3D-Vorschau, da STEP parametrische CAD-Geometrie statt eines Dreiecksnetzes ist. STEP-Dateien lassen sich bewusst nicht direkt im Slicer öffnen, da die meisten Slicer kein rohes STEP importieren können.
- OBJ-Dateien (`.obj`) können jetzt katalogisiert werden — inklusive vollwertiger 3D-Vorschau, da OBJ (anders als STEP) ein reines Dreiecksnetz ist. OBJ-Dateien lassen sich wie 3MF/STL direkt im Slicer öffnen.

## [0.10.1] - 2026-09-20

### Fixed

- Pfeiltasten-Navigation im Raster scrollte nicht mit, wenn die neu ausgewählte Kachel den sichtbaren Bereich verließ — man navigierte "blind" weiter, ohne zu sehen, welches Modell gerade ausgewählt ist.

## [0.10.0] - 2026-09-20

### Added

- Modelle lassen sich jetzt direkt umbenennen: Kontextmenü → "Umbenennen", inline im selben Popup wie die Löschen-Bestätigung. Die Dateiendung (.3mf/.stl) wird dabei fest angezeigt und ist nicht editierbar. Verschiebt eine Umbenennung das Modell (Standardsortierung nach Name) aus dem sichtbaren Bereich, scrollt die Ansicht automatisch dorthin.
- Echte Pfeiltasten-Navigation im Raster: Hoch/Runter springt jetzt anhand der tatsächlich gerenderten Kachel-Position zur nächsten Zeile, statt nur zum nächsten/vorherigen Element in der Liste (vorher verhielt sich Runter wie Rechts).
- Leertaste schaltet die Mehrfachauswahl-Checkbox des aktuell ausgewählten Modells um.

## [0.9.0] - 2026-09-20

### Added

- Tastaturkürzel: `/` fokussiert die Suche, Pfeiltasten wechseln die Auswahl innerhalb der aktuell gefilterten/sortierten Modell-Liste, Entf/Rücktaste öffnet bei aktiver Mehrfachauswahl die bestehende Löschen-Bestätigung (löscht nicht direkt). Alle drei greifen nicht, solange der Fokus in einem Eingabefeld liegt.
- Mehrfachauswahl-Leiste: Tags lassen sich jetzt für mehrere ausgewählte Modelle gleichzeitig hinzufügen ("Tag hinzufügen") oder entfernen ("Tag entfernen", Dropdown mit allen in der Auswahl vorkommenden Tags) — bisher musste dafür jedes Modell einzeln geöffnet werden.
- Suche durchsucht jetzt zusätzlich zum Dateinamen auch Tags, Ersteller und den Dateipfad.

### Fixed

- Slicer-Name in den Einstellungen konnte bei langen Namen fast vollständig verschwinden (z. B. auf "B.." verkürzt), weil er sich mit dem "Standard"-Badge eine Zeile ohne Mindestbreite teilte ([GitHub Issue #10](https://github.com/Bexxs75/3mf-katalog-manager/issues/10)). Der Name steht jetzt immer in einer eigenen, vollbreiten Zeile; das Badge steht in der Zeile darunter vor dem Programmpfad.
- Der Creator-Filter (Sidebar) lief für jedes nur per schlanker Katalog-Übersicht geladene Modell ins Leere, da `creator` in dieser Projektion bislang fehlte und im Frontend hartcodiert `null` war — dieselbe Fehlerklasse wie der bereits behobene 3D-Vorschau-Bug. Betraf effektiv den gesamten Katalog, bis ein Modell einzeln geöffnet wurde.

### Removed

- Import-Option "Ordner als Sammlung importieren" entfernt: seit Ordner echte Dateisystem-Verzeichnisse sind, legte diese Option ohnehin schon zusätzlich einen normalen Ordner an (identisch zu "Ordner...") und packte die Dateien zusätzlich in eine Sammlung — der ursprüngliche Zweck (irgendeine Gruppierung erzwingen, als Ordner noch rein virtuell waren) ist damit entfallen. Sammlungen lassen sich weiterhin über die Mehrfachauswahl-Aktionsleiste ("Zu Sammlung hinzufügen") anlegen.

## [0.8.1] - 2026-09-20

### Security

- Interne Härtung nach dem [Senior-Code-Review vom 2026-09-19](docs/superpowers/plans/2026-09-19-senior-code-review-fixes.md) (14 Aufgaben plus Abschluss-Review): Datenbank-Migrationen laufen jetzt über ein richtiges, versioniertes Migrations-System (`db/migrations.rs`) statt stillschweigend ausgeführter `ALTER TABLE`-Anweisungen; mehrere Fehlerpfade beim Löschen/Wiederherstellen aus dem Papierkorb (Einzel- und Mehrfachauswahl) holen eine bereits physisch verschobene Datei jetzt zuverlässig zurück, falls der zugehörige Datenbank-Eintrag nicht aktualisiert werden konnte, statt sie verwaist liegen zu lassen. Keine sichtbare Funktionsänderung, rein interne Robustheit.

### Changed

- Die Slicer-Registrierung (Name, Programmpfad, automatisch erkannt oder manuell hinzugefügt) lebt jetzt in der Katalog-Datenbank statt in localStorage. Beim ersten Start nach dem Update werden nur automatisch erkennbare Slicer (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura an bekannten Installationsorten) erneut per Startup-Scan gefunden; manuell hinzugefügte, individuelle Programmpfade werden beim Upgrade NICHT übernommen und müssen bei Bedarf neu eingerichtet werden. Beim Wiederherstellen eines Katalog-Backups bleiben lokal registrierte Slicer unverändert erhalten; Slicer-Einträge, die im Backup selbst enthalten waren (z.B. von einem anderen Rechner), werden dabei NICHT übernommen und müssen bei Bedarf manuell neu hinzugefügt werden — lokale Slicer-Konfiguration geht durch ein Backup-Restore also nie verloren.
- Der zuvor beim Export exportierte, aber nirgends mehr benötigte localStorage-Schlüssel für die alte, lokale Slicer-Liste wird nicht mehr in Katalog-Backups aufgenommen (konnte dort einen maschinenlokalen Programmpfad hinterlassen).

### Fixed

- Katalog-Übersicht (Raster/Ordner/Liste) zeigte bereits im Hintergrund gerenderte 3D-Vorschauen nicht an, solange ein Modell nicht einzeln geöffnet wurde: die schlanke Summary-Abfrage für die Übersicht ließ den gerenderten Snapshot bewusst weg (in der Annahme, er sei "der große Blob"), obwohl er im Schnitt kleiner ist als das ohnehin mitgelieferte eingebettete Vorschaubild (~8,9 KB vs. ~54 KB). Modelle ohne eigenes Vorschaubild (z. B. STL-Dateien) zeigten deshalb dauerhaft nur den leeren "3D Vorschau"-Platzhalter, obwohl in der Datenbank längst ein fertiger Snapshot lag.

## [0.8.0] - 2026-09-19

### Added

- Neue Ansicht "Ordner": Modelle können nach Ordnern gruppiert angezeigt werden (als Kachel-Raster oder Zeilen-Liste), verschachtelte Unterordner eingerückt mit Verbindungslinie, einzeln einklappbar (Zustand bleibt erhalten). Ordner-Kopfzeilen und Dateien lassen sich innerhalb dieser Ansicht direkt per Maus verschieben, genau wie bisher schon in der Seitenleiste.
- Update-Check: Beim Start wird einmalig still geprüft, ob auf GitHub eine neuere Version vorliegt (kein automatischer Download); bei neuerer Version erscheint ein wegklickbarer Hinweis unten rechts, zusätzlich manuell im neuen "Info"-Tab der Einstellungen abrufbar.

### Changed

- Einstellungen in 4 Reiter aufgeteilt (Allgemein, Slicer, Katalog, Info) statt einer einzigen scrollenden Liste; die Dichte-Einstellung (Kompakt/Komfort) ist jetzt Teil von "Erscheinungsbild" statt eines eigenen Abschnitts.

## [0.7.8] - 2026-09-19

### Changed

- Frontend-Refactor: `App.tsx` (vormals 1148 Zeilen, 48 State-/Effect-Hooks, 29 inline `invoke()`-Aufrufe) in fokussierte Hooks (`useCatalogStore`, `useCatalogFilters`, `useCollections`, `useBulkSelection`, `useFileImport`, `useFolderDragAndDrop`, `useCatalogBackup`, `useCatalogCleanup`, `useSlicerLauncher`), einen typisierten `src/lib/api/*`-Wrapper um alle Tauri-Commands und drei ausgelagerte Komponenten (`TrashView`, `CatalogWorkspace`, `BulkActionToolbar`) aufgeteilt. `App.tsx` ist damit auf rund 310 Zeilen reine Komposition geschrumpft. Erste automatisierte Frontend-Testsuite (Vitest + Testing Library) eingeführt. Keine Verhaltensänderung

### Security

- Allgemeine ISO-27000-orientierte Sicherheitsprüfung des gesamten Codebase durchgeführt ([Security-Review 2026-09-19](docs/security/security-review-2026-09-19.md)). Vier Hoch-Findings behoben, alle auf dieselbe Ursache zurückgehend: importierte Katalog-Backups wurden nur teilweise als nicht vertrauenswürdig behandelt.
  - Slicer-Startliste aus fremdem Backup konnte beliebiges Programm startbar machen (z.B. `/bin/sh`) — wird beim Import jetzt übersprungen, übrige Einstellungen gegen eine Werte-Whitelist geprüft (CWE-829)
  - `files.name`/`trash_path` aus importiertem Katalog konnten beliebiges Schreiben bzw. automatisches Löschen fremder Dateien auslösen — jetzt vollständig validiert bzw. auf das echte Trash-Verzeichnis eingegrenzt (CWE-22, CWE-829)
  - `source_url` wurde nur beim Schreiben, nicht beim Lesen validiert — ein `javascript:`-Link hätte beim Klick Code im App-Kontext ausführen können, jetzt beidseitig (Backend + Frontend) gefiltert
  - Kein Größenlimit beim Entpacken von 3MF-/Backup-Zip-Einträgen (Zip-Bomb-Risiko) — jetzt auf 16-256 MB je nach Eintragstyp begrenzt, Prüfung vor dem vollständigen Dekomprimieren
  - Zusätzlich behoben: Pfadprüfung ohne Kanonisierung (umgehbar via `../`/Symlinks), fehlende Validierung des Slicer-Datei-Arguments, fehlendes Größenlimit bei Render-Snapshots
  - Ungenutzte Datei mit Klartext-Google-OAuth-Credentials (Rest der 2026-09-12 entfernten Cloud-Integration) gelöscht

### Fixed

- Ordner per Drag & Drop verschieben markierte ungewollt Text in der Sidebar (mausbasiertes Drag&Drop statt natives HTML5-DnD); der gezogene Ordner war zudem visuell nicht von den anderen zu unterscheiden — zeigt jetzt reduzierte Deckkraft während des Ziehens

## [0.7.7] - 2026-09-18

### Security

- Importierte Katalog-Backups (`import_catalog`) konnten `folders.path`/`files.path` auf beliebige Orte setzen, die anschließend ungeprüft an `fs::rename`/`fs::create_dir` weitergereicht wurden (`create_folder`, `rename_folder`, `move_folder`, `move_file_to_folder`) — ein präpariertes Backup-ZIP hätte so z.B. Autostart-Verzeichnisse als Ziel unterschieben können ([Security-Review 2026-09-18](docs/security/security-review-2026-09-18.md), Finding 1, CWE-829). Neue Prüfung `reject_if_sensitive_path` lehnt Ziele in bekannten sensiblen Systemverzeichnissen (Config-/Autostart-/SSH-/Systemverzeichnisse) ab, sowohl direkt beim Import als auch bei jeder späteren Ordner-/Datei-Verschiebung
- Temporäre Katalog-Datenbank-Kopien beim Export/Import (`export_catalog`, `import_catalog`) landeten mit vorhersagbaren, PID-basierten Namen und Standard-Berechtigungen im geteilten `/tmp` (CWE-377) — auf Mehrbenutzer-Systemen von anderen lokalen Nutzern mitlesbar bzw. per Symlink-Race angreifbar. Werden jetzt exklusiv angelegt (`create_new`, schlägt fehl statt einem vorhandenen Symlink zu folgen) und wie `catalog.db` auf `0600` gehärtet

### Added

- GitHub-Actions-Workflows `build-macos.yml` und `build-windows.yml` (nur manuell per `workflow_dispatch` auslösbar): bauen unsignierte `.dmg`- bzw. `.msi`-Pakete komplett auf GitHubs eigenen Cloud-Runnern, ohne dass der lokale Rechner eine Mac- oder Windows-Toolchain braucht. Beide Ausgaben wurden nachträglich dem bestehenden [v0.7.6-Release](https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/v0.7.6) hinzugefügt, das damit jetzt Linux, macOS und Windows abdeckt
- Bebildertes Benutzerhandbuch (`docs/benutzerhandbuch/BENUTZERHANDBUCH.md`, zweisprachig DE+EN) für Einsteiger ohne Vorwissen über die App, von der README aus verlinkt. Alle Screenshots zeigen frei erfundene Beispieldaten (Modelle, Filamentspulen) mit deutscher UI-Beschriftung, keine echten Nutzerdaten

## [0.7.6] - 2026-09-16

### Added

- Standard-Slicer: ein Radio-Button pro Zeile in den Einstellungen legt fest, welcher Slicer "In Slicer öffnen" verwendet ([GitHub Issue #7](https://github.com/Bexxs75/3mf-katalog-manager/issues/7)). Ersetzt die bisherige implizite "zuletzt verwendet"-Logik (`lastUsedId`, bei jedem Klick still überschrieben) durch eine sichtbare, selbst gewählte Voreinstellung (`primaryId`). Bestehende `lastUsedId`-Werte aus localStorage werden beim ersten Laden einmalig als initialer Standard übernommen. Der allererste konfigurierte Slicer wird automatisch zum Standard

### Changed

- `DetailPanel.tsx`: der Split-Button+Dropdown zum spontanen Umschalten des Ziel-Slicers entfällt zugunsten des neuen Standard-Slicers — konsistentes Verhalten an allen drei Einstiegspunkten (Kontextmenü, Detailpanel, Detailseite), die jetzt alle denselben, in den Einstellungen festgelegten Slicer verwenden. Das Kontextmenü brauchte dafür keine Änderung, da es schon vorher ohne feste Slicer-Auswahl aufgerufen wurde

## [0.7.5] - 2026-09-16

### Fixed

- Listen- und Grid-Ansicht: Scrollen bis ans Ende ließ sich unter Linux (WebKitGTK) noch weiter über den Inhalt hinaus ziehen (elastischer Rubber-Band-Overscroll), statt am Ende zu stoppen ([GitHub Issue #5](https://github.com/Bexxs75/3mf-katalog-manager/issues/5)). Der v0.7.4-Fix (`overscroll-behavior: contain` an den beiden Haupt-Scroll-Containern) reichte nicht aus, da dabei der komplette Fensterinhalt (auch Header/Sidebar außerhalb dieser Container) sichtbar mitwanderte — laut Spezifikation verhindert `contain` nur die Weitergabe an Eltern-Elemente, nicht den Bounce-Effekt auf der Seite selbst. Jetzt zusätzlich `overscroll-behavior: none` auf `html`/`body` gesetzt, was den Seiten-Bounce auf Root-Ebene unterbindet

### Reverted

- Der Pinch-Zoom-Fix aus v0.7.4 ([GitHub Issue #6](https://github.com/Bexxs75/3mf-katalog-manager/issues/6)) wurde zurückgenommen: nach weiterer Analyse stellte sich heraus, dass die beobachtete Vergrößerung eine Bildschirm-/Trackpad-Zoomfunktion des Notebooks selbst war (Betriebssystem-Ebene), kein Bug der App. Der globale `wheel`-Listener in `App.tsx` löste ohnehin nicht die tatsächliche Ursache und wurde daher wieder entfernt, statt unnötig Komplexität für ein Nicht-Problem der App zu behalten

## [0.7.3] - 2026-09-13

### Fixed

- 3D-Vorschau: Modelle ließen sich per Maus nicht mehr sauber um die eigene stehende Achse drehen — 3MF/STL-Geometrie liegt Z-up vor (Druckplatte = XY-Ebene, Z = Druckhöhe), Three.js/OrbitControls gehen aber von Y-up aus. Dadurch lag die stehende Achse der Figur quer zur Kamera-Drehachse: freies Ziehen kippte sie seitlich um, statt sie wie einen Drehteller zu drehen. Die Modell-Geometrie wird beim Laden jetzt einmalig um -90° um die X-Achse gedreht, wodurch jede Drehung (Maus-Drag, Auto-Rotation, Pfeil-Buttons) die Figur aufrecht hält und dabei frei geneigt werden kann

## [0.7.2] - 2026-09-13

### Fixed

- Import vieler Dateien auf einmal (Ordner-Import) war spürbar langsam: jede importierte Datei öffnete und committete bisher ihre eigene Datenbank-Transaktion, und SQLite fsynct bei jedem Commit — bei einem Ordner mit vielen Modellen summierte sich das zu vielen einzelnen Festplatten-Synchronisationen nacheinander. Der komplette Batch läuft jetzt in einer einzigen Transaktion mit einem Commit am Ende

## [0.7.1] - 2026-09-13

### Security

- Path-Traversal in `create_folder`/`rename_folder` behoben (CWE-22, gefunden bei Review gegen ISO/IEC 27002 A.8.28): der Ordnername wurde ungeprüft in Pfad-Operationen übernommen, wodurch z. B. `../../etc/x` oder ein absoluter Pfad einen echten Verzeichnis-Vorgang weit außerhalb des Katalog-Ordnerbaums hätte auslösen können — bei `create_folder` direkt über das "+ Neuer Ordner"-Eingabefeld erreichbar. Neuer gemeinsamer Validierungs-Helfer lehnt Pfad-Trenner, `.`/`..` sowie leere Namen ab. Zusätzlich prüft `open_in_file_manager` jetzt, dass der übergebene Pfad ein echtes existierendes Verzeichnis ist

## [0.7.0] - 2026-09-13

### Added

- Materialkosten-Schätzung: bei Modellen mit echtem Slicer-Filamentverbrauch zeigt die Detailseite jetzt zusätzlich eine geschätzte Materialkosten-Summe, berechnet aus dem Verbrauch je Filament und dem Durchschnittspreis passender Spulen im Filament-Lager (Materialtyp-Abgleich, Farbe wird bewusst nicht berücksichtigt); fehlt ein Preis, wird das klar als "unbekannt" ausgewiesen statt als 0
- Druckprotokoll: auf der Modell-Detailseite lässt sich jetzt zusätzlich zum bestehenden Druckstatus-Toggle ein Protokoll mehrerer Druckversuche führen — Datum, optionale Notiz, optionales Foto pro Eintrag, bewusst unabhängig vom Druckstatus (keine automatische Ableitung in beide Richtungen)
- Katalog-Backup (Export/Import): neue Sektion im Einstellungen-Panel sichert die komplette Katalog-Datenbank plus Einstellungen (Theme, Sprache, Slicer-Liste, Ansicht) als ZIP-Datei; Import (mit Bestätigungsabfrage, da destruktiv) ersetzt den aktuellen Katalog sicher — die alte Datenbank wird nie gelöscht, nur als `.bak-<Zeitstempel>` beiseitegelegt, mit automatischer Wiederherstellung bei einem fehlgeschlagenen Import; nach erfolgreichem Import lädt die App automatisch neu, damit keine veralteten Modell-IDs im Katalog stehen bleiben
- Navigationsleiste (links, feste Icon-Leiste) ersetzt den bisherigen Katalog/Filament-Lager-Wechsel-Button im Header sowie das Papierkorb-Icon; die Zahnrad-Einstellungen wandern ebenfalls dorthin. Design als klickbarer HTML-Prototyp mit Nutzer-Feedback abgestimmt
- Echte Ordnerstruktur: Ordner im Katalog bilden jetzt echte Verzeichnisse auf der Platte ab. Import einer Ordnerstruktur legt automatisch eine passende Hierarchie in der Datenbank an (rekursiv, inkl. Unterordner), die Sidebar zeigt einen auf-/zuklappbaren Ordner-Baum statt der bisherigen (praktisch immer leeren) flachen Liste. Dateien und Ordner lassen sich per Drag & Drop **physisch** verschieben — inklusive rekursivem Pfad-Update für alle betroffenen Unterordner/Dateien und Schutz vor Verschieben in den eigenen Unterordner; neuer "+ Neuer Ordner"-Button legt echte Verzeichnisse an
- Sammlungen sind jetzt Teil der linken Sidebar (mit "alle anzeigen"-Galerie und Inline-Anlage) statt eines separaten Reiters im Inhaltsbereich
- Katalog-Speicherort-Ersteinrichtung: Dialog beim ersten Start (und jederzeit über die Einstellungen erreichbar) erklärt die neue Ordner-Bedeutung und bietet an, eine bestehende Ordnerstruktur zu übernehmen oder einen neuen, auch leeren Speicherort einzurichten — mit Hinweis, welche Dateitypen erfasst werden (.3mf/.stl) und dass bereits gepackte Archive (z. B. .zip) nicht berücksichtigt werden. "Dateien importieren" platziert Einzeldateien danach im gerade aktiven Ordner bzw. im konfigurierten Speicherort, statt immer in der Wurzel zu landen. Neuer Button "Ordner im Dateimanager öffnen" (Dialog und Einstellungen)

### Changed

- Kartenradius zwischen Katalog, Sammlungen-Galerie und Filament-Lager vereinheitlicht (10px, unabhängig von der UI-Dichte)
- Kopfzeile ("3MF Katalog Manager") geht jetzt über die volle Fensterbreite, die Navigationsleiste beginnt erst darunter
- Sidebar: Abschnitte "Creators" und "Gespeicherte Filter" entfernt (unnötig geworden), "Tags" steht jetzt vor der Warteschlange

### Fixed

- 3D-Live-Vorschau schlug bei sehr großen Modellen (mehrere hunderttausend bis über eine Million Vertices) im Release-Build stumm fehl ("Vorschau nicht verfügbar"): Tauri liefert große IPC-Binärantworten über einen separaten internen `fetch()` aus, den die Content-Security-Policy ohne explizite `connect-src`-Direktive blockierte. Betraf nur außergewöhnlich große Dateien, kleinere 3mf-Modelle waren nie betroffen

## [0.6.0] - 2026-09-13

Erster getaggter Release. Die einzelnen Abschnitte unten stammen aus mehreren Entwicklungstagen (2026-09-12 und 2026-09-13), siehe Hinweis oben zur rückwirkenden Versionierung.

### Added

- Filamentverbrauch aus gesliceten OrcaSlicer/Bambu-Studio-3mf-Dateien: liest `Metadata/slice_info.config` beim Import mit aus und zeigt auf der Modell-Detailseite das echte, vom Slicer berechnete Gewicht statt der bisherigen groben Schätzung aus Volumen × Materialdichte — inklusive Aufschlüsselung pro Druckplatte und Filament (Typ, Farbe, Gramm, Meter). Neuer Button "Metadaten neu einlesen" liest eine bereits katalogisierte Datei erneut vom Pfad ein, falls sie inzwischen in OrcaSlicer/Bambu Studio gesliced und überschrieben wurde (inkl. sichtbarer Erfolgsmeldung, Fehler/Erfolg sind pro Modell gescoped). Bewusst außerhalb des Scopes: Live-Drucker-Anbindung, Headless-Slicing, automatischer Abzug vom Filament-Lager
- Filament-Lager, Neugestaltung (nach Nutzer-Feedback "nicht gut/intuitiv" + Mockup-Review mit 3 Vorschlägen): neues Feld **Lagerort** (Autocomplete aus bereits verwendeten Standorten); lokaler **Dashboard/Liste**-Umschalter direkt im Filament-Lager (Kartenraster mit Bestandsbalken/Statusfarbe bzw. sortierbare Tabelle im Stil einer Lagerverwaltungssoftware); Statistik-Leiste (Spulen gesamt, Restbestand, belegte Lagerplätze, niedrig/leer) und Status-Filter-Chips (Niedrig/Leer); neue Theme-Tokens `--good`/`--warn`/`--crit` für eigenständige Statusfarben; Anlage-Formular als seitliches Panel mit Abschnitten (Bild/Identifikation/Lagerung/Bestand) statt der bisherigen gequetschten 7-Felder-Leiste, inkl. Live-Vorschau des Bestandsbalkens; "Anzahl Spulen"-Stepper beim Neuanlegen legt mehrere unabhängige Spulen mit denselben Werten gleichzeitig an
- Filament-Lager: kuratierte Autocomplete-Vorschlagsliste gängiger FDM-Materialien (PLA, PETG, ABS, ASA, TPU, Nylon, PC, PEEK, Carbon-Fiber-Varianten u. a.) und Filament-Hersteller (Bambu Lab, Prusament, Polymaker, eSUN, SUNLU, Fillamentum, ColorFabb u. a.) für Material-/Hersteller-Felder; eigene, themekonforme `AutocompleteInput`-Komponente
- Neues App-Icon: isometrischer 3D-Druck-Layer-Würfel, Farben direkt aus den echten Theme-Tokens (oklch → sRGB) berechnet, ersetzt das generische Tauri-Standard-Icon auf allen Plattformen
- Content-Security-Policy aktiviert (`tauri.conf.json`)
- Windows-`.msi`-Build auf einer Windows-11-VM (QEMU/KVM) end-to-end verifiziert: Build, Installation, Icon-Extraktion aus der installierten `.exe` zur visuellen Kontrolle

### Changed

- App-Anzeigename (Fenstertitel, Installer-/Taskleisten-Name) von "mf-katalog-manager" auf "3MF Katalog Manager" korrigiert — ein Cargo-Crate-Name darf nicht mit einer Ziffer beginnen, weshalb beim allerersten Projekt-Scaffold "mf-katalog-manager" statt "3mf-katalog-manager" gewählt wurde. App-Identifier und Datenordner sind unverändert
- Quell-URL-Bearbeitung im Detailbereich (Seitenpanel kompakt/komfortabel, Modell-Detailseite) in einen gemeinsamen `useEditableSourceUrl`-Hook zusammengeführt, vorher dreifach mit identischer Logik dupliziert

### Security

- Vollständiges Code-Review (Senior-Dev-Review gegen OWASP Top 10 / CWE / ISO 27002 A.8.28), dokumentiert in [GitHub Issue #1](https://github.com/Bexxs75/3mf-katalog-manager/issues/1): Content-Security-Policy war komplett deaktiviert (`csp: null`) — jetzt auf eine restriktive Policy (`default-src 'self'`, `img-src` erlaubt `data:` für Base64-Thumbnails) gesetzt; die Quell-URL eines Modells akzeptiert serverseitig nur noch `http(s)://`-Links (verhinderte, dass ein `javascript:`/`data:`-Wert als klickbarer `<a href>` im WebView landet); "In Slicer öffnen" prüft vor dem Start, dass der übergebene Pfad auf eine existierende, ausführbare Datei zeigt, statt jeden String klaglos an `process::Command` zu übergeben
- App-Datenverzeichnis (`0700`) und `catalog.db` (`0600`) werden unter Unix beim Start gehärtet (ISO 27002 A.8.28)
- Diverses Aufräumen aus demselben Review (niedrige Priorität, keine Sicherheitswirkung): toter Tauri-Demo-Command (`greet`) entfernt, deprecated `quick_xml`-Attribut-API (`unescape_value` → `normalized_value`) ersetzt, STL-Parser liest den Facet-Count jetzt über denselben bounds-geprüften Zugriff wie die restlichen Werte statt sich implizit auf die Aufrufreihenfolge zu verlassen, mehrere ungenutzte Codepfade entfernt oder als "nur Test"/"bewusst beibehalten" markiert

### Fixed

- Dreh-Buttons im 3D-Viewer der Detailseite: Hover-Effekt (`bg-white/10`) im hellen Theme praktisch unsichtbar, jetzt themekonform über einen Token; fehlendes `cursor-pointer` an allen drei Buttons ergänzt
- Sammlungen, sechs zurückgestellte Minor-Findings: Plural-Anzeige der Modell-Kartenanzahl nutzte keine echten Pluralformen; toter i18n-Schlüssel `backToCollectionsLabel` entfernt; Mehrfachauswahl blieb beim Wechsel zwischen Ansichten/Sammlungen bestehen; "Ordner als Sammlung importieren" erfasste Datei-Duplikate an einem anderen Pfad nicht; Drag-Umsortieren startete ohne Toleranzschwelle von jeder Stelle der Karte aus; `list_collection_files` lud pro Modell einzeln (N+1) statt gebündelt
- Filament-Autocomplete: erste Version nutzte ein natives `<input list>`/`<datalist>`, dessen Vorschlags-Popup vom Betriebssystem/WebKit gerendert wird und sich nicht an das dunkle App-Theme anpassen lässt (erschien als weißes System-Popup) — durch die eigene, themekonforme `AutocompleteInput`-Komponente ersetzt
- "Anzahl Spulen"-Feld im Filament-Anlage-Formular zeigte gleichzeitig die eigenen -/+-Buttons und die nativen Browser-Spinner-Pfeile des Zahlenfelds — native Spinner per CSS ausgeblendet

## [0.5.0] - 2026-09-12

### Added

- Datei-/Ordnerdialoge nutzen das native XDG-Desktop-Portal statt eines generischen GTK-Dialogs — auf KDE erscheint z. B. der echte Kirigami-Dialog mit Dolphins Ordnersortierung
- Modell-Detailseite: vollflächige Ansicht (Doppelklick auf ein Modell) mit großer 3D-Vorschau, allen Metadaten und Druckplatten-Anzahl bei Bambu-Studio-/OrcaSlicer-3MF-Dateien (Best-Effort-Erkennung); das bisherige Seitenpanel bleibt für schnelle Einzelauswahl weiter bestehen
- Dreh-Steuerelemente im 3D-Viewer der Detailseite: Play/Pause-Button für automatische Dauerdrehung plus ←/→-Buttons für 15°-Schritte, zusätzlich zum freien Maus-Ziehen; Auto-Rotation pausiert automatisch bei eigener Maus-Interaktion
- Papierkorb statt sofortigem Hart-Löschen: gelöschte Modelle werden zunächst in ein Papierkorb-Verzeichnis verschoben und bleiben dort wiederherstellbar (eigene Papierkorb-Ansicht über neues Header-Icon mit Mengen-Badge, inkl. 3D-Vorschau); endgültiges Löschen sowie "Papierkorb leeren" räumen Datei und Katalog-Eintrag danach dauerhaft weg
- Mehrfachauswahl in der Katalogübersicht: Checkbox je Karte/Zeile, "Alle auswählen" (respektiert aktive Filter), Aktionsleiste für Warteschlange, Druckstatus und Löschen (mit Bestätigung) über mehrere markierte Modelle gleichzeitig
- Sidebar: Tags und Creators starten eingeklappt und zeigen sich als kompakte, umbrechende Chips statt langer Zeilenlisten; Tags mit nur einem Treffer werden standardmäßig ausgeblendet (aktiv ausgewählte Tags bleiben sichtbar)
- Kontextmenü (Rechtsklick auf eine Karte) bietet jetzt auch "Gedruckt"/"Nicht gedruckt" direkt an
- Automatische Slicer-Erkennung: durchsucht beim Start bekannte Installationsorte für Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer und UltiMaker Cura (PATH, `/opt`, Flatpak-Exports, gängige AppImage-Ablageorte auf Linux; `Program Files`/`Program Files (x86)` auf Windows) und ergänzt Treffer automatisch (Label "automatisch erkannt"); manuelles Hinzufügen für Custom-Forks bleibt bestehen
- Einstellung "Bevorzugte Ansicht" (Zahnrad-Menü): legt fest, ob Katalog-Karten und die Modell-Detailseite standardmäßig das eingebettete Datei-Bild oder eine gerenderte 3D-Ansicht bevorzugen; bei "Gerenderte Ansicht" rendert die App fehlende 3D-Schnappschüsse automatisch und sequenziell im Hintergrund nach, eine einzelne nicht ladbare Datei blockiert dabei nicht die restliche Warteschlange
- Sammlungen: dritter Organisationsmechanismus neben Ordnern und Tags — viele-zu-viele Zuordnung wie Tags, aber mit manuell festlegbarer Reihenfolge (Drag & Drop). Erstellung über die Mehrfachauswahl-Aktionsleiste ("Zu Sammlung hinzufügen") oder per neuer Import-Option "Ordner als Sammlung importieren". Neuer Reiter "Sammlungen" neben "Alle Modelle" öffnet eine Kartenübersicht aller Sammlungen (umbenennen/löschen möglich); Klick auf eine Sammlung zeigt ihre Modelle in fester Reihenfolge. In den Papierkorb verschobene Modelle werden in Sammlungen korrekt ausgeblendet und tauchen nach dem Wiederherstellen automatisch wieder auf

### Changed

- Bildquellen einer Datei (eigenes Upload, eingebettetes 3MF-/STL-Thumbnail, gerenderter 3D-Snapshot) werden nicht mehr serverseitig zu einem festen `displayImage` priorisiert, sondern getrennt ans Frontend geliefert — die Priorisierung entscheidet die neue "Bevorzugte Ansicht"-Einstellung
- Modell-Detailseite: Betrachter-Spalte (Bild/3D-Vorschau) bei sehr breiten Bildschirmen (z. B. 3440×1440) ca. 25 % größer, Metadaten-Spalte rechts bleibt dabei unverändert
- Sortieren-Dropdown eigenständig im dunklen Theme gestylt (Popover-Muster wie die bestehende Slicer-Auswahl) statt eines nativen `<select>`-Elements mit hellem Systemhintergrund und falscher Schriftart

### Removed

- Cloud-Anbindung (Google Drive) komplett entfernt: Backend-Modul `src-tauri/src/cloud/` inkl. aller 7 Tauri-Commands, `tauri-plugin-opener`-Abhängigkeit sowie `oauth2`/`keyring`/`reqwest`/`async-trait`/`tokio` aus `Cargo.toml`; Frontend-UI (Cloud-Konten-Sidebar-Sektion, Cloud-Import-Option, Sync-Status-Anzeigen, Herkunfts-Badges) und zugehörige i18n-Keys entfernt. `cloud_accounts`-Tabelle und der `sync_status`/`cloud_id`-Teil des `origin`-Wertebereichs aus `schema.sql` entfernt bzw. auf `'local'` reduziert (nur für Neuinstallationen wirksam — bestehende Datenbanken behalten die inerten Spalten `sync_status`/`cloud_id`, da dieses Projekt kein `DROP COLUMN`-Migrationsmuster hat). Grund: die Google-Drive-Integration war trotz mehrfacher Nacharbeit im Alltag zu instabil/fehleranfällig und band zu viel Aufmerksamkeit von wichtigeren Themen ab

### Fixed

- Weißer Bildschirm beim Start auf Systemen mit NVIDIA-Grafikkarte (proprietärer Treiber): WebKitGTKs standardmäßiges DMA-BUF-Hardware-Rendering ist mit dem NVIDIA-Treiber inkompatibel (`Failed to create GBM buffer`) — App setzt jetzt automatisch beim Start die nötige Umgebungsvariable
- Externe Slicer (z. B. OrcaSlicer) starteten nicht zuverlässig aus der App heraus, wenn der hinterlegte Pfad auf ein `AppRun`-Startskript zeigte: die App vererbte ihre eigene AppImage-interne Umgebung ungefiltert an den gestarteten Prozess — diese Variablen werden jetzt vor dem Start externer Programme entfernt
- Bambu Studio wurde auf Arch/CachyOS-AUR-Installationen von der automatischen Slicer-Erkennung nicht gefunden, da das AUR-Paket die Binärdatei als `bambustudio` installiert — als dritte Namensvariante ergänzt
- Papierkorb-Bug: zeigte der Katalog-Pfad einer Datei nicht mehr auf einen erreichbaren Ort, landete die Datei beim Löschen bisher sofort unwiderruflich verloren statt im Papierkorb
- Automatisches Hintergrund-Nachrendern fehlender 3D-Schnappschüsse: eine einzelne nicht ladbare Datei blockierte zuvor die gesamte Warteschlange dauerhaft; fehlerhafte Dateien werden jetzt übersprungen. Jede beendete Hintergrund-Rendering-Instanz gibt ihren WebGL-Kontext jetzt explizit frei
- Sammlungen: in den Papierkorb verschobene Modelle blieben in der Sammlungs-Detailansicht sichtbar und wurden in der Modellanzahl mitgezählt; Sidebar-Filter verließen die Sammlungsansicht nicht beim Anklicken; die Listenansicht zeigte bei aktiver Sammlung weiterhin den kompletten Katalog

## [0.4.0] - 2026-09-11

### Added

- Komfort-Ansicht als Alternative zur bestehenden kompakten Oberfläche: deutlich größere Schrift, Grafiken und Bedienelemente (Karten-Layout angelehnt an printables.com/model), umschaltbar im Einstellungen-Panel, Standard bleibt die kompakte Ansicht
- Favorit-Merkmal je Modell (Herz-Icon), in beiden Ansichten sichtbar
- Import-Button in der Kopfzeile öffnet jetzt immer direkt das Dropdown-Menü statt eines Split-Buttons mit Sofort-Aktion

### Security

- `quick-xml` von 0.36.2 auf 0.41.0 angehoben: schließt zwei Denial-of-Service-Schwachstellen (RUSTSEC-2026-0194, RUSTSEC-2026-0195, je CVSS 7.5/Hoch — quadratische Laufzeit bei doppelten Attributnamen bzw. unbegrenzte Speicherallokation bei Namespace-Deklarationen), erreichbar über eine präparierte `.3mf`-Datei beim normalen Import. Gefunden im Security-Review vom 2026-09-11 (`docs/security/security-review-2026-09-11.md`), per `cargo audit` bestätigt behoben

### Fixed

- Komfort-Ansicht wirkte in Kopfzeile, Seitenleiste, Listenansicht, Filament-Lager, Kontextmenü, Aufräum-Dialog und Import-Banner überhaupt nicht: Tailwind kompilierte die Klasse `text-[var(--font-size-X)]` als Text-*Farbe* statt Schriftgröße, behoben durch expliziten Typ-Hinweis `text-[length:var(--font-size-X)]`; zusätzlich nutzten Ordner-/Tag-/Creator-Namen in der Seitenleiste bislang Tailwinds feste `text-xs`-Klasse statt eines Tokens (neuer Token `--font-size-item`)
- Sidebar-Einträge (Ordner/Tags/Creators) skalierten nicht mit der Komfort-Ansicht

## [0.3.0] - 2026-09-10

### Added

- Filament-Lager: eigenständige Spulenverwaltung (Material, Hersteller, Farbe, Durchmesser, Ursprungs-/Restgewicht, Preis, Bild-Upload) über ein neues Header-Icon erreichbar, unabhängig vom Modell-Katalog
- Vier kleine Katalog-Erweiterungen: Druckstatus-Toggle + aus Volumen/Material geschätztes Gewicht pro Modell, Sortierung nach "Zuletzt angesehen" + NEU-Badge für kürzlich importierte Modelle, Creators als eigene Sidebar-Filterkategorie (aus dem beim 3MF-Import geparsten Designer-Metadatum), automatische Erkennung exakter Datei-Duplikate beim Import (SHA-256-Inhalts-Hash) mit Zusammenfassungsmeldung
- Modell-Thumbnails im Raster: Bild-Priorität eigenes Upload > eingebettetes 3MF-Thumbnail > automatisch erzeugter 3D-Snapshot > Platzhalter; zusätzlich pro Modell eine Quelle als Link hinterlegbar
- Tags- und Creators-Sektionen in der Sidebar sind einzeln einklappbar
- Warteschlange ("als Nächstes drucken"): geordnete, per Drag & Drop sortierbare Liste in eigener einklappbarer Sidebar-Sektion; automatisches Entfernen beim Markieren als gedruckt
- Gespeicherte Filter: aktuelle Kombination aus Ordner/Tag/Creator/Suche/Sortierung unter einem Namen speichern, per Klick wieder anwenden
- Aufräum-Vorschläge: manuell auslösbarer Katalog-Scan findet verwaiste Dateipfade und Bestands-Duplikate; Ergebnis-Dialog mit Einzelauswahl, ältestes Duplikat je Gruppe bleibt vorausgewählt

### Fixed

- Aufräum-Vorschläge: eine Datei, die gleichzeitig verwaist UND Teil einer Duplikat-Gruppe war, konnte im Auswahl-Dialog als "wird behalten" markiert und trotzdem gelöscht werden — verwaiste Dateien werden jetzt vor der Duplikat-Gruppierung ausgeschlossen; zusätzlich brach das Löschen bei einem Dateisystemfehler die ganze Auswahl vorzeitig ab statt einzelne Fehler zu überspringen
- Warteschlange: Drag & Drop zum Neusortieren reagierte nicht — natives HTML5-Drag&Drop kollidierte unter WebKitGTK mit Tauris Fenster-Ebene-Erkennung für Datei-Import per OS-Drop; auf reine Maus-Events umgestellt

## [0.2.0] - 2026-09-09

### Added

- Vollständige Mehrsprachigkeit (Deutsch/Englisch/Spanisch/Französisch): eigenes Context-basiertes i18n-System ohne externe Bibliothek, `Translations`-Interface erzwingt Vollständigkeit der Wörterbücher zur Compile-Zeit, Sprachumschalter im Einstellungen-Panel, Persistenz in localStorage
- Lokalisierte Formatierung (Datum, Uhrzeit relativ, Dateigröße, Volumen, Abmessungen) über `Intl`-APIs im Frontend
- Google-Drive-Anbindung: OAuth2-PKCE-Verbindung, Token-Speicherung im OS-Schlüsselbund, Datei-/Ordnerauswahl über Googles offizielles Picker-Widget, Import mit Duplikat-Erkennung und Sync-Status-Anzeige je Datei (später in 0.5.0 wieder vollständig entfernt)
- Native Rust-seitige Geometrie-Extraktion für die 3D-Vorschau: ZIP-Entpacken und Mesh-Parsing laufen jetzt vollständig im Backend statt im Frontend über three.js-Loader/`DOMParser`
- "In Slicer öffnen": Nutzer hinterlegt beliebig viele eigene Slicer-Programmpfade, Split-Button für Hauptauswahl/Wechsel, Kontextmenü-Eintrag für den zuletzt genutzten Slicer
- Hochladen zu Google Drive: lokale Dateien lassen sich zu Google Drive hochladen, inkl. Zielordner-Auswahl über das Picker-Widget

### Changed

- Backend liefert nur noch rohe, unformatierte Modelldaten (`ModelFileDto`); serverseitige, deutsch-only Formatierung entfernt und durch frontendseitige, sprachabhängige Formatierung ersetzt
- Google-Drive-OAuth-Scope `drive.readonly` entfernt, nur noch `drive.file` + `userinfo.email`: `drive.readonly` ist ein "restricted scope" und hätte für die Google-Verifizierung ein kostenpflichtiges CASA-Sicherheitsaudit erfordert

### Fixed

- CSS-`@import`-Reihenfolge und Rust-Abhängigkeiten fixiert
- Verwaiste Tags (letzte Datei mit diesem Tag gelöscht) blieben in Datenbank und Sidebar stehen
- Aus Google Drive importierte Dateien übernahmen den internen Cache-Dateinamen statt des echten Drive-Dateinamens
- Google-Drive-Konto verbinden/trennen und jeder authentifizierte Cloud-Aufruf blockierten kurzzeitig den Tokio-Worker- bzw. IPC-Dispatch-Thread durch synchrones D-Bus-IPC zum Schlüsselbund — über `spawn_blocking` entkoppelt

## [0.1.0] - 2026-09-08

Initialer Scaffold und Kern-Katalog.

### Added

- Tauri-Projektgerüst mit integriertem React/TypeScript/Tailwind-UI-Paket
- Eigenständiges 3MF-Parsing-Modul (OPC-Container, Model-XML, eingebettetes Thumbnail)
- Eigenständiges STL-Parsing-Modul (ASCII und Binär)
- SQLite-Katalogdatenbank (Schema, Modelle, Repository)
- Automatische Tagging-Heuristiken (Dateiname, Geometrie-Merkmale)
- Tauri-Command-Bridge: Frontend nutzt echte Backend-Daten statt Beispieldaten
- 3D-Live-Vorschau im Detailbereich mittels three.js
- Import-Workflow: Dateidialog, Ordnerauswahl, Drag-and-Drop
- Löschfunktion für Modelle mit Bestätigungsdialog und Kontextmenü

### Fixed

- Sortierung nach Datum und Dateigröße korrigiert

## Known Limitations (Stand 0.6.0)

- Keine Cloud-Anbindung (siehe "Removed" in 0.5.0) — nur lokaler Dateisystem-Import
- "In Slicer öffnen" unterstützt macOS nicht (`.app`-Bundles benötigen einen anderen Start-Mechanismus als Windows/Linux-Executables)
- Windows-`.msi`-Build ist manuell verifiziert, aber nicht Teil einer automatisierten Pipeline; macOS-Paket (`.dmg`) sowie Code-Signing für beide Plattformen stehen noch aus
- CI/CD-Pipeline (GitHub Actions) noch nicht eingerichtet
- Keine automatisierten Frontend-Tests (nur Backend/Rust-Tests)
