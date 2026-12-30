# 3MF Katalog Manager

🇩🇪 **Deutsch:** [README auf Deutsch](README.de.md)

[![Latest release](https://img.shields.io/github/v/release/Bexxs75/3mf-katalog-manager?label=release&color=ff7a5c)](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest) [![CI](https://img.shields.io/github/actions/workflow/status/Bexxs75/3mf-katalog-manager/ci-checks.yml?branch=master&label=CI)](https://github.com/Bexxs75/3mf-katalog-manager/actions/workflows/ci-checks.yml) [![Downloads](https://img.shields.io/github/downloads/Bexxs75/3mf-katalog-manager/total?color=4cc38a)](https://github.com/Bexxs75/3mf-katalog-manager/releases) [![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-555)](#download) [![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Discord](https://img.shields.io/badge/Discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/abfVNfFqu3)

**Your 3MF, STL and STEP collection keeps growing? The 3MF Katalog Manager catalogs the folders you already have, finds any model in seconds, shows it in 3D and connects your files with filament, print queue and print history. Everything stays on your computer: no account, no cloud.**

![Demo: search the catalog, open a model with slicer data, Material Manager with AMS slots, Printer Manager, syncing with the disk](docs/assets/demo.gif)

- **100 % local** — no sign-up, no cloud, no tracking. Your files stay where they are.
- **Your existing folders, searchable** — import folders, get automatic tags, real 3D previews and slicer data (weight, filament per plate).
- **More than a file browser** — filament and resin storage with AMS slots, print queue, print log and an optional connection to Klipper printers.

Free and open source (MIT) · Windows, macOS, Linux · English, German, Spanish, French · [Website](https://3mfkatalog.de/en/) · [User guide](docs/benutzerhandbuch/BENUTZERHANDBUCH.md)

## Download

[![Download for Windows](https://img.shields.io/badge/Download-Windows-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/en/#download) [![Download for macOS](https://img.shields.io/badge/Download-macOS-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/en/#download) [![Download for Linux](https://img.shields.io/badge/Download-Linux%20AppImage-ff7a5c?style=for-the-badge)](https://3mfkatalog.de/en/#download)

The buttons open the download section of the website, which always offers the newest version. All files and checksums: [latest release](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest).

From v0.16.0, there is one download per system: Windows `.msi`, macOS `.dmg` (Intel and Apple Silicon), Linux `.AppImage`. STEP preview is always included, making the download larger than the former standard package. File names have no `-STEP` suffix.

## Screenshots

| | |
|---|---|
| **Catalog with the always-visible selection bar** | **Model detail with real file colors** |
| ![Catalog in grid view](docs/assets/readme/en/catalog.webp) | ![Model detail page with file colors and plate bar](docs/assets/readme/en/model-detail.webp) |
| **Material Manager with grouped spools** | **Printers and AMS slots** |
| ![Material Manager with grouped spools](docs/assets/readme/en/material-manager.webp) | ![Printers with AMS slots](docs/assets/readme/en/printers-ams.webp) |
| **Source folders: check Downloads for new models** | **Sync with disk: renamed and moved files** |
| ![Source folders dialog](docs/assets/readme/en/source-folders.webp) | ![Sync with disk dialog](docs/assets/readme/en/disk-sync.webp) |
| **Bundles** | **Print data from the slicer** |
| ![Bundle cards showing variants and parts as one card](docs/assets/readme/en/bundles.webp) | ![Print data card with time, weight and material per plate](docs/assets/readme/en/print-data.webp) |
| **Filters by print data** | **Print statistics** |
| ![Filter bar with target printer, nozzle, layer height, print time and color](docs/assets/readme/en/print-data-filters.webp) | ![Print statistics with prints per month, failure reasons and material](docs/assets/readme/en/print-statistics.webp) |

## What it does

- **Find and organize models** — import files or whole folders, automatic tags, search, folders, collections, favorites, duplicates detection, trash.
- **Remove from catalog / Reset catalog** — remove models or folders, or empty the catalog, without changing files on disk.
- **Understand files and metadata** — 3D preview for 3MF, STL, OBJ (and STEP) with the real file colors of Bambu Studio, OrcaSlicer and MakerWorld projects, dimensions, volume, build plates, filament usage and weight from OrcaSlicer/Bambu Studio; G-code files are read for their print data as well.
- **Bundles** — variants or parts of one model shown as a single catalog card with its own panel; bundle suggestions are only offered, never applied by themselves.
- **Print data and filters** — print time, filament and weight per plate, target printer, layer height, nozzle and (where the file states them) temperatures from 3MF and G-code files; filter the catalog by them and compare plates in a plate overview. Values a file does not state are shown as missing, never estimated.
- **G-code and resin files** — `.gcode`/`.bgcode` and resin slicer files can be added to the catalog as entries of their own; resin files are catalogued only (no preview).
- **Open with** — view a model file in the app without importing it, and add it to the catalog if you like.
- **Manage filament and resin** — spools and resin bottles with stock, location and price (equal spools grouped, up to four colors per spool), printers with AMS/MMU slots, "Is there enough filament?" per model.
- **Plan and document prints** — print queue, print status, print log with photos, estimated material cost, open in your slicer with one click.
- **Connect printers** — optional, read-only: Klipper/Moonraker printers report the filament used, you confirm and it is deducted. Printers that ask for a login work with an API key. The printer's history shows result and optional failure reason per print, and a statistics card summarizes prints, success rate, filament and failure reasons. OctoPrint and Bambu Lab are planned.
- **Keep the catalog in step with your files** — sync with disk recognises renamed and moved files and folders; rename and delete folders in the app, move several models at once, and undo with Ctrl/Cmd+Z.
- **Collect new downloads** — set up source folders such as Downloads, check them for new models and move the chosen files into the catalog.
- **Companion files and print bed check** — attach pictures, PDFs, text files and CAD files to a model. FreeCAD (`.fcstd`) and SolidCraft (`.sc`) attachments show their embedded previews when available. The detail view shows whether a model fits each of your printers, and the "Fits on" filter narrows the catalog.
- **Safe and local** — catalog backup as ZIP, archives extracted safely, Content Security Policy, no cloud.
- **Docker (experimental)** — also available as a container with a browser desktop, in maintenance mode (bug and security fixes only): see [Docker in the wiki](https://wiki.3mfkatalog.de/en/docker/overview/).

<details>
<summary><b>All features in detail</b></summary>

- **3MF, STL, OBJ, and STEP parsing** — 3MF (OPC container extraction incl. embedded thumbnail), ASCII/binary STL, and OBJ each have a 3D preview; STEP files (`.stp`/`.step`) are read through Open CASCADE and provide a 3D preview, dimensions, volume, and body count. From v0.16.0, every platform (Linux/Windows/macOS) ships one download with STEP preview included — see [Downloads](#downloads).
- **Automatic metadata extraction** — dimensions, volume, object count, material (if present in the 3MF)
- **Automatic hashtag generation** — suggestions from filename, geometry features, and slicer profile data, editable by the user
- **Live 3D preview** — three.js rendering directly from the mesh geometry when no embedded thumbnail is available
- **Tag and folder management**, search and filtering
- **Import** of individual files or entire folders (including subfolders) via dialog or drag & drop, through a shared dropdown menu in the header
- **Comfort view** — alternative, significantly more readable interface (larger text, graphics, and controls) alongside the existing compact view, toggleable in the settings panel; favorite marking per model in both views
- **Open in slicer** — launch any number of self-configured slicer programs (vendor-agnostic) directly from the catalog
- **Multilingual UI** — German, English, Spanish, French, switchable at runtime
- **Light/dark theme** with system detection and manual selection, persisted locally
- **Material Manager** — standalone management of your filament spools (material, manufacturer, color, storage location, diameter, original/remaining weight, price) with autocomplete for material/manufacturer/location, independent of the model catalog; toggleable between a card dashboard (stock bar, status color) and a sortable inventory list, including a stats bar and status filters; when adding new spools, several identical ones can be created at once (each with its own independently tracked remaining stock); "＋ Restock" on the card or "＋" in the list row adds 1 to 20 new, full spools with the same details; double-clicking a card or row opens the edit form; remaining weights to 0.1 g; spool image by click or drag & drop (PNG, JPG or WebP up to 5 MB); spools without an image show a spool icon in their color in the list
- **Resin in the stock** — the "Filament | Resin" switch at the top of the Material Manager changes to your resin bottles: amounts in ml, separate stats ("Total bottles"), suggestions for resin material and manufacturer, "− Use" to deduct the milliliters you used, and restocking just like spools; new entries get the type of the selected area. Resin never goes into a filament slot, only into the resin vat of a resin printer, and is left out of "Is there enough filament?" and the material cost estimate.
- **Printers & AMS slots** — add printers and their multi-material units in Printer Manager (Bambu AMS, AMS lite, AMS HT, Creality CFS, Prusa MMU3, Anycubic ACE Pro, spool holder, or custom with any slot count) and put spools into slots by drag & drop or click. Every new printer automatically gets a spool holder, so printers without an AMS can take a spool right away. Loaded spools are shown separately from storage in their own column; when unloaded they automatically return to their home location. Spools have a real color value (palette or hex) in addition to the color name.
- **Resin printers** — when adding a printer you choose "Filament" or "Resin". A resin printer gets a fixed resin vat for one bottle instead of the spool holder; you insert the bottle by dragging or via the vat's menu, see its color and remaining ml, and deduct usage with "− Use".
- **Is there enough filament?** — for sliced 3MF files, the detail page compares the filament requirement with your spools (material and similar color) and shows whether it is enough, enough only with a spool change, or how much is missing – including the matching spool and whether it is loaded in a printer. The print queue shows the status per entry and takes the combined requirement into account.
- **Tools** — a sidebar section with the print queue, "Recently viewed", "Recently added", "Favorites" (all models marked with a heart), "Duplicates" and cleanup suggestions, each with a count; the views filter the catalog and combine with folders, tags and search.
- **Printer connection** — optional (off by default): Klipper/Moonraker printers on your home network report the filament used by finished and aborted prints; after you confirm, it is deducted from the spool, optionally with a print log entry. Read-only, only addresses you entered yourself on your home network. See [Tested printers](#tested-printers); results for more printers are collected on the [test page](https://3mfkatalog.de/en/printer-test.html).
- **Catalog extensions** — print-status toggle + weight per model (real value from the slicer if the 3mf has already been sliced, otherwise a rough estimate from volume × material density), sorting by "last viewed", NEW badge for recently imported models, automatic detection of exact file duplicates on import via content hash
- **Filament usage from the slicer** — reads the filament usage sliced in OrcaSlicer/Bambu Studio (`Metadata/slice_info.config`): real weight instead of an estimate, breakdown per build plate and filament (type, color, grams, meters) on the model detail page; "Rescan metadata" button retrieves the values afterward if an already-catalogued file was re-sliced in OrcaSlicer/Bambu Studio
- **Material cost estimate** — for models with real slicer filament usage, an additional estimated material cost on the detail page, computed from consumption and the prices of matching spools in the Material Manager
- **Print log** — in addition to the print-status toggle, a log of multiple print attempts per model (date, note, photo), independent of print status
- **Catalog backup** — export and re-import the entire catalog (database + settings) as a ZIP, with automatic backup of the existing database before every import
- **Extract archives directly** — archives you import or drag in individually (`.zip`, `.7z`, `.rar`, `.tar`, `.tar.gz`/`.tgz`, `.tar.bz2`, `.tar.xz`, `.tar.zst`) are extracted into a subfolder after a confirmation dialog, and the models inside are cataloged. You choose the target folder, what happens when the folder already exists, and whether the original archive is deleted; nothing is ever overwritten. For security reasons, programs, scripts, and shortcuts inside archives are never extracted. Password-protected and multi-part archives are detected but not extracted.
- **Model thumbnails** — grid view shows a real image per model (own upload, embedded 3MF thumbnail, or a snapshot automatically generated from the live 3D preview), plus an optional source link per model
- **Queue** — ordered, drag-and-drop sortable list ("print next") in its own sidebar section, automatically removed when marked as printed
- **Cleanup suggestions** — manually triggered catalog scan finds orphaned file paths and stock duplicates, cleanup via a selection dialog
- **Model detail page** — full-screen view (double-click a model) with a large 3D preview, all metadata, and build-plate count for Bambu Studio/OrcaSlicer files; dedicated rotation controls (auto-rotation + 15° step buttons) in addition to free mouse dragging
- **Trash** — deleted models remain recoverable for 7 days instead of being removed immediately, own view with a count badge
- **Multi-select** — checkboxes in the catalog overview, "select all", action bar for queue/collection/print-status/tags/delete across multiple models at once
- **Keyboard shortcuts** — `/` focuses search, arrow keys navigate the grid spatially (Up/Down jumps to the next row), Space toggles the multi-select checkbox, Delete/Backspace opens the delete confirmation when a multi-selection is active
- **Rename** — rename models directly from the context menu; the file extension stays fixed
- **Automatic slicer detection** — scans known installation locations at startup (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura on Linux/Windows) and adds matches automatically; manual addition for custom forks remains possible
- **Preferred view** — setting for whether the catalog and detail page default to the embedded file image or a rendered 3D view; missing snapshots are automatically re-rendered in the background as needed
- **Collections** — a third organizational mechanism alongside folders and tags: explicitly group multiple models into a project, with a manually definable order (drag & drop); created via multi-select
- **Custom app icon** — isometric 3D-printing layer cube in the app's real accent colors
- **Content Security Policy** active (no `csp: null`), source URL fields and "open in slicer" validated server-side

</details>

## Compatibility

| Area | Status |
|---|---|
| Windows (`.msi`) | available, unsigned |
| macOS, Intel and Apple Silicon (`.dmg`) | available, unsigned |
| Linux (`.AppImage`) | available |
| 3MF, STL, OBJ | catalog and 3D preview |
| STEP (`.stp`/`.step`) | catalog and 3D preview (included from v0.16.0) |
| G-code (`.gcode`/`.bgcode`) | catalog and print data; embedded preview picture if the file has one |
| Resin files (`.ctb`, `.goo`, `.sl1` and others) | catalog only, no preview |
| OrcaSlicer / Bambu Studio 3MF | filament usage and weight per plate supported |
| Open in slicer | Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura detected automatically, others can be added |
| Klipper / Moonraker | available; [more printer models wanted](https://3mfkatalog.de/en/printer-test.html) |
| OctoPrint | planned |
| Bambu Lab (LAN) | planned, depends on a test on real printers |
| PrusaLink | planned later |
| Languages | English, German, Spanish, French |

### Tested printers

| Printer | System | Checked | Result |
|---|---|---|---|
| Sovol SV08 | Stock Klipper | Print list and usage, deducting from the spool in the app | ✅ Confirmed in daily use |
| Anycubic Kobra S1 with ACE Pro / ACE Pro 2 | Rinkhals | Print list and usage, deducting from the spool, matching file names to the model; cancelled prints are deducted with the actual amount; two printers side by side | ✅ Confirmed in long-term use (2 printers) |
| Qidi Smart 3 | Stock Klipper | Print list and usage readable; the printer's clock was wrong | 🟡 From v0.15.0 |
| Creality K2 Plus (with CFS) | Creality Klipper 1.1.6.1, rooted | Print list and usage readable; no material or weight from the slicer, so the spool is chosen by hand | ☑️ Test report checked |
| Qidi Q1 Pro | Stock Klipper (Moonraker 0.7.1) | Print list and usage readable; material and weight come from the slicer (QIDISlicer) | ☑️ Test report checked |
| Anycubic Kobra 3 V2 | Klipper with Rinkhals | Print list and usage readable; material (PETG) and weight come from the slicer data; the printer reports an ACE module, only one print with a single colour entry was checked | ☑️ Test report checked |
| Prusa MK3S+ | OctoPrint 2.0.2 (firmware 3.14.1) | OctoPrint responses are available (state, job, file list with filament length and counters). The app cannot talk to OctoPrint yet, the integration is planned | ☑️ Test report checked |
| Flashforge Adventurer 5M Pro | Klipper (Forge-X mod, Moonraker API 1.4, version reported as "?") | Print list and usage readable without login; the cancelled print counts as partial. Not tried with the app itself | ☑️ Test report checked |
| Prusa MK4S | PrusaLink 2.0.0 (firmware 9.2.0) | PrusaLink answers are available (state, progress, remaining time, file name). They carry no filament length or weight, and the job is gone after the print. The app cannot talk to PrusaLink yet, the integration is planned | ☑️ Test report checked |

*Confirmed in daily use*: tried with the app on a real printer. *Confirmed in long-term use*: used by users in everyday printing over a longer period and reported back. *Test report checked*: the data from the anonymous [test form](https://3mfkatalog.de/en/printer-test.html) fits, a hands-on test is still missing. Your printer is missing? Your test adds it.

## Is it safe to install?

Windows and macOS show a warning on the first start because the packages are **not code-signed**: the certificates for that cost money every year, which a free hobby project can't cover yet. The warning says "unknown publisher", not that anything harmful was found.

What you can check yourself:

- **Open source:** every release is built from the public source code by [GitHub Actions workflows](https://github.com/Bexxs75/3mf-katalog-manager/tree/master/.github/workflows). The source of each version is the matching tag, e.g. [v0.15.0](https://github.com/Bexxs75/3mf-katalog-manager/tree/v0.15.0).
- **Checksums:** every release contains `SHA256SUMS.txt`. Compare it with the hash of your download:
  - Windows (PowerShell): `Get-FileHash .\3MF-Katalog-Manager-<version>-Windows-x64.msi -Algorithm SHA256`
  - macOS: `shasum -a 256 3MF-Katalog-Manager-<version>-macOS-universal.dmg`
  - Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`
- **Starting anyway:** Windows SmartScreen: "More info" → "Run anyway". macOS: right-click the app → "Open"; on macOS 15 or newer: System Settings → Privacy & Security → "Open Anyway".
- **Local only:** the app works offline. It only goes online to check GitHub for a newer version, to download it when you choose to update, and, if you switch it on, to talk to printers on your home network. The Thingiverse search (off by default, with your own API key) also queries Thingiverse when you switch it on and use it.
- **Antivirus programs** such as Avast or AVG sometimes block new, unsigned programs as a precaution. Restore the file from quarantine and add the installation folder as an exception; you can check the file on [VirusTotal](https://www.virustotal.com) first.
- **Uninstalling** removes the program but keeps your catalog, settings and logs on purpose. The [user guide](docs/benutzerhandbuch/BENUTZERHANDBUCH.md#uninstalling) lists the folders to delete if you want everything gone.

## Updates

From v0.15.0 the app checks for updates on startup and can install them itself on Windows, macOS, and the Linux AppImage. "Update now" downloads the update package and checks the project's update signature (this is not code signing of the installer, see above). "Restart and install" first backs up your catalog database (the last 3 backups are kept, in `update-backups` inside the app's data folder), then installs the update. Linux `.deb`/`.rpm` installs show a "Go to download page" button instead, since only the AppImage can replace itself.

Installations of 0.14 or older have to be updated once by hand — download the current version from the [website](https://3mfkatalog.de/en/#download) or the [latest release](https://github.com/Bexxs75/3mf-katalog-manager/releases/latest); every version from 0.15.0 onward then updates itself. Details, including how to restore a backup: [user guide](docs/benutzerhandbuch/BENUTZERHANDBUCH.md#updating).

## Help and documentation

- [User guide](docs/benutzerhandbuch/BENUTZERHANDBUCH.md) (DE + EN), step by step with screenshots
- [Website](https://3mfkatalog.de/en/) with FAQ
- [Discord](https://discord.gg/abfVNfFqu3) for questions and ideas
- Bugs: in the app use Settings → Info → **Report a bug** (can attach an anonymized log file); or [open an issue](https://github.com/Bexxs75/3mf-katalog-manager/issues/new/choose), ask on Discord, or use the [bug report form](https://3mfkatalog.de/en/report-a-bug.html)

## Contributing

Help is welcome, and not only with code: [try the test version](https://3mfkatalog.de/en/test-version.html) of the next release (own catalog, doesn't touch your installation; a guided test assistant walks you through it), test your printer on the [test page](https://3mfkatalog.de/en/printer-test.html), check a translation, try the installation on your system or report a bug. See [CONTRIBUTING.md](CONTRIBUTING.md), issues labeled [good first issue](https://github.com/Bexxs75/3mf-katalog-manager/labels/good%20first%20issue) and the [translation guide](docs/TRANSLATING.md).

## Support

The 3MF Katalog Manager is free, open source and needs no account. If it saves you time, you can support its development voluntarily. It is never required to use the app.

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/thebexxs)

## Status and roadmap

This project is under active development. The local catalog (import, parsing, tagging, search, 3D preview, multilingual UI, theming) and "open in slicer" are functional. The following is **not** yet implemented:

- **Cloud integration** (Google Drive etc.): existed previously but was removed again — too unstable/error-prone for everyday use. Will be cleanly redesigned at some point, see CHANGELOG
- **"Open in slicer" for manually added slicers on macOS**: opening works reliably for automatically detected slicers (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura), since detection already finds the correct, directly executable program file inside the `.app` bundle. For manually added slicers, that same file needs to be selected in the file picker, not the `.app` bundle itself
- **Code signing**: the macOS `.dmg` and Windows `.msi` packages are unsigned (no Apple Developer or Windows code-signing certificate) — Gatekeeper/SmartScreen will warn accordingly on first launch

The public [roadmap](https://github.com/users/Bexxs75/projects/1/views/1?groupedBy%5BcolumnId%5D=416999698) shows what comes next.

## Tech Stack

- **Framework:** Tauri 2 (Rust backend, WebView frontend)
- **Frontend:** React 19, TypeScript, Tailwind CSS, Vite
- **3D rendering:** three.js
- **Database:** SQLite (`rusqlite`)

## Development

Prerequisites: Node.js, the Rust toolchain (`cargo`), and the [Tauri system dependencies](https://tauri.app/start/prerequisites/) for your operating system. The default STEP-preview build additionally requires Open CASCADE 7.8 or 7.9 as dynamic system libraries, including development files.

```bash
npm install
npm run tauri dev
```

Without OCCT, or to build a variant without STEP preview:

```bash
npm run tauri dev -- -- --no-default-features
# or: npm run tauri build -- -- --no-default-features
```

Backend tests:

```bash
cd src-tauri
cargo test
```

Production build (type checking + Vite build):

```bash
npm run build
```

## Project Structure

```
src/               React frontend (components, i18n, hooks, types)
src-tauri/         Rust backend (Tauri commands, DB, 3MF/STL/OBJ/STEP parsers, tagging)
docs/              Additional documentation
```

## License

The application code is licensed under MIT — see [LICENSE](LICENSE). The optional STEP preview dynamically links Open CASCADE under LGPL-2.1 with the Open CASCADE exception. See [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) for details, full license texts, and source information.

### Optional web writes

The web backend remains read-only by default. `KATALOG_WRITE=1` enables the 32
commands for metadata and material/printer management listed in `katalog_server::WRITE_COMMANDS`; metadata editing is available in the browser, while manager views follow in stage 6 part B. This requires authentication and an explicit, nonempty
`KATALOG_ALLOWED_HOSTS`, with CSRF and a matching Origin on write requests.
`KATALOG_ALLOW_NO_AUTH=1` cannot be combined with writes. At start the server
creates a missing catalog and upgrades an older one after a checked backup, in read-only
mode, too; a newer one is refused. See [details](docker-web/README.md#creating-and-upgrading-the-catalog-english).

Keep `/config` writable for SQLite and authentication data. Model shares remain
read-only. **Choose web or local operation: do not run the desktop app and web server
concurrently against the same database, even in read-only mode.** A write has a 30-second HTTP deadline, but started database work
continues after timeout or disconnect. Reload before retrying an ambiguous result:
`create_collection`, `add_print_log_entry`, `add_filament_spool`, `add_printer` and
`add_unit` can create duplicates on retry. See [WEB-PLAN.md](WEB-PLAN.md)
for limits and the audit contract.

**Network binding and proxies (English).** If `KATALOG_BIND` is not a loopback address, `KATALOG_ALLOWED_HOSTS` is required and the server refuses to start without it (DNS-rebinding protection); list every name and `host:port` browsers use. The server limits connections to 32 per client address (IPv6: per /64) in addition to 256 in total. `KATALOG_TRUST_PROXY=1` makes the server believe `X-Forwarded-For` and `X-Forwarded-Proto`, but only from direct peers listed in `KATALOG_TRUSTED_PROXIES` (comma-separated IPs, CIDR networks or host names, IPv4 and IPv6, e.g. `172.18.0.5,::1,node64-app`; `/0` is refused; the server logs a warning for ranges wider than /24 (IPv4) or /64 (IPv6)). **`KATALOG_TRUSTED_PROXIES` is mandatory with `KATALOG_TRUST_PROXY=1`: without a valid list the server does not start.** Headers from any other peer are dropped and that peer counts with its own address. The proxy must append the connecting address to `X-Forwarded-For`; the server reads the chain from the right and takes the first address that is not itself a trusted proxy as the client, so entries a client forges on the left are never used. Trusted proxies are exempt from the per-address connection limit (only the global limit applies to them); every other peer keeps it. **List only the proxy's fixed address (`/32` for IPv4, `/128` for IPv6), not a whole network.** Everyone who can connect from a trusted range can set `X-Forwarded-For` freely, so a broad range such as the Compose subnet `172.18.0.0/16` is NOT recommended: an attacker in that range gets a new "client address" per request and bypasses the per-client login lock (only the global limit of 100 requests per minute and the two simultaneous password checks remain). For the same reason do not publish port 8080 (remove the `ports:` entry of the server in `docker-compose.yml`) when a proxy in front of it is the only way in. Example (Docker, Caddy/nginx on the same Compose network; give the proxy a fixed address with `ipv4_address:` in the Compose file, here `172.18.0.5`): `KATALOG_TRUST_PROXY=1`, `KATALOG_TRUSTED_PROXIES=172.18.0.5/32`, `KATALOG_ALLOWED_HOSTS=katalog.example`, and in nginx `proxy_set_header X-Forwarded-For $remote_addr; proxy_set_header X-Forwarded-Proto $scheme;` (Caddy `reverse_proxy` sets both by default). Step-by-step example and troubleshooting (sign-in fails because of "Origin"): [docker-web/README.md](docker-web/README.md#behind-an-https-reverse-proxy-english).

### Optionaler Web-Schreibmodus

Der Webserver bleibt standardmäßig lesend. `KATALOG_WRITE=1` aktiviert die 32
Commands für Metadaten sowie Material- und Druckerverwaltung aus `katalog_server::WRITE_COMMANDS`; Metadaten sind im Browser bearbeitbar, die Manager-Ansichten folgen in Stufe 6 Teil B. Anmeldung, eine explizite nicht leere `KATALOG_ALLOWED_HOSTS`-Liste,
CSRF und ein passender Origin sind Pflicht. `KATALOG_ALLOW_NO_AUTH=1` ist damit
unvereinbar. Beim Start legt der Server einen fehlenden Katalog an und
aktualisiert einen älteren nach geprüfter Sicherung, auch im Lesemodus; einen neueren lehnt er ab.
Siehe [Details](docker-web/README.md#katalog-anlegen-und-aktualisieren-deutsch).

`/config` muss für SQLite und Authentifizierungsdaten schreibbar bleiben;
Modellfreigaben bleiben lesend. **Entweder Web oder lokal: Desktop-App und
Web-Server dürfen nicht parallel dieselbe Datenbank verwenden, auch nicht im
Lesemodus.** Nach dem 30-Sekunden-HTTP-Zeitlimit oder Verbindungsabbruch läuft
begonnene DB-Arbeit weiter. Bei unklarer Antwort vor Wiederholung neu laden:
`create_collection`, `add_print_log_entry`, `add_filament_spool`, `add_printer` und
`add_unit` können Duplikate erzeugen. Grenzen und Audit-Vertrag: [WEB-PLAN.md](WEB-PLAN.md).

**Netzbindung und Proxy (Deutsch).** Ist `KATALOG_BIND` keine Loopback-Adresse, ist `KATALOG_ALLOWED_HOSTS` Pflicht, und der Server startet sonst nicht (Schutz vor DNS-Rebinding); alle Namen und `Host:Port`, unter denen Browser den Server erreichen, eintragen. Der Server begrenzt Verbindungen auf 32 pro Client-Adresse (IPv6: pro /64) zusätzlich zu insgesamt 256. `KATALOG_TRUST_PROXY=1` lässt den Server `X-Forwarded-For` und `X-Forwarded-Proto` glauben, aber nur von direkten Peers aus `KATALOG_TRUSTED_PROXIES` (kommagetrennte IPs, CIDR-Netze oder Hostnamen, IPv4 und IPv6, z. B. `172.18.0.5,::1,node64-app`; `/0` wird abgelehnt; für Bereiche breiter als /24 (IPv4) bzw. /64 (IPv6) schreibt der Server eine Warnung ins Log). **`KATALOG_TRUSTED_PROXIES` ist bei `KATALOG_TRUST_PROXY=1` Pflicht: ohne gültige Liste startet der Server nicht.** Header jedes anderen Peers werden verworfen, dieser Peer gilt mit seiner eigenen Adresse. Der Proxy muss die Verbindungsadresse an `X-Forwarded-For` anhängen; der Server liest die Kette von rechts und nimmt die erste Adresse, die nicht selbst ein vertrauenswürdiger Proxy ist, als Client – links vom Client gefälschte Einträge werden nie benutzt. Vertrauenswürdige Proxys sind von der Pro-Adresse-Verbindungsgrenze ausgenommen (für sie gilt nur das globale Limit), alle anderen Peers behalten sie. **Nur die feste Adresse des Proxys eintragen (`/32` bei IPv4, `/128` bei IPv6), kein ganzes Netz.** Jeder, der aus einem vertrauten Bereich verbinden kann, setzt `X-Forwarded-For` frei; ein breiter Bereich wie das Compose-Subnetz `172.18.0.0/16` wird deshalb ausdrücklich NICHT empfohlen: Ein Angreifer in diesem Bereich bekommt pro Anfrage eine neue „Client-Adresse“ und umgeht die Anmeldesperre pro Client (es bleiben nur das globale Limit von 100 Anfragen pro Minute und die zwei gleichzeitigen Passwortprüfungen). Aus demselben Grund Port 8080 nicht veröffentlichen (den `ports:`-Eintrag des Servers in der `docker-compose.yml` entfernen), wenn nur ein davorstehender Proxy den Zugang bildet. Beispiel (Docker, Caddy/nginx im selben Compose-Netz; dem Proxy mit `ipv4_address:` in der Compose-Datei eine feste Adresse geben, hier `172.18.0.5`): `KATALOG_TRUST_PROXY=1`, `KATALOG_TRUSTED_PROXIES=172.18.0.5/32`, `KATALOG_ALLOWED_HOSTS=katalog.example`, in nginx `proxy_set_header X-Forwarded-For $remote_addr; proxy_set_header X-Forwarded-Proto $scheme;` (Caddy `reverse_proxy` setzt beides standardmäßig). Schritt-für-Schritt-Beispiel und Fehlersuche (Anmeldung scheitert an „Origin“): [docker-web/README.md](docker-web/README.md#hinter-einem-reverse-proxy-mit-https-deutsch).

### Browser-Upload und Import (Backend Stufe 5, Deutsch)

Uploads sind standardmäßig aus. `KATALOG_UPLOAD_DIR=/models/uploads` aktiviert das
Backend zusammen mit `KATALOG_WRITE=1`, Anmeldung und einer expliziten
`KATALOG_ALLOWED_HOSTS`-Liste. Die Browser-Oberfläche folgt separat in Teil C.
**Upload legt Dateien dauerhaft auf dem Server ab: nur im Heimnetz oder über VPN
betreiben.** Desktop und Webserver dürfen niemals gleichzeitig dieselbe DB nutzen.
Nur `.3mf`, `.stl`, `.obj`, `.stp` und `.step` sind erlaubt; Archive (ZIP/7z/RAR)
bleiben der Desktop-App vorbehalten. Dateien bleiben im Upload-Ordner, ohne
Zielordner-Auswahl und ohne Kopieren/Verschieben beim Import. STEP wird ohne
OCCT/`step-preview` importiert: keine STEP-Metadaten oder Vorschau im Server.

Den Upload-Ordner vorher anlegen (0755) und gezielt schreibbar einbinden; er muss
unter `KATALOG_ROOTS` liegen. Der Prozess mit `PUID`/`PGID` (Standard 1000:1000)
braucht dort sowie bei DB und Auth-Datei Schreibrechte. Upload-Dateien erhalten
0644. Ein Symlink als Upload-Ordner und Überschneidungen (gleich, Eltern-/Kindpfad)
mit DB-, Auth-, Trash- oder Static-Verzeichnissen verhindern den Start. Andere
Modellfreigaben können lesend bleiben.

**Große 3MF-Dateien im Web.** Überschreitet eine 3MF beim Entpacken das Limit
(`KATALOG_IMPORT_MAX_UNPACKED_MB`, maximal 1024 MiB) oder enthält sie zu viele
Punkte oder Dreiecke, speichert der Katalog Größe, Hash und, soweit vorhanden,
Vorschaubild, Plattenzahl und Druckdaten aus kleinen Einträgen. Maße, Volumen
und Objektzahl bleiben unbekannt. Das Original kann heruntergeladen werden.
3D-Vorschau und STL-Konvertierung sind für diese Einträge nicht verfügbar.
Die Dateigrenze für die komprimierte 3MF und die Grenze von 10.000 ZIP-Einträgen
gelten weiterhin. Für STL/OBJ bleiben es höchstens 512 MiB.

`KATALOG_UPLOAD_MAX_MB` ist die Dateigrenze in MiB (Standard 1024, 1–4096),
`KATALOG_UPLOAD_MAX_FILES` begrenzt gleichzeitig laufende Uploads (Standard 2,
1–32). STL/OBJ sind zusätzlich auf 512 MiB begrenzt. Parsergrenzen:
`KATALOG_IMPORT_MAX_MESH_MB=512`, `KATALOG_IMPORT_MAX_UNPACKED_MB=1024` (nur senkbar),
`KATALOG_IMPORT_MAX_VERTICES=6000000` (Obergrenze 15000000) und
`KATALOG_IMPORT_MAX_TRIANGLES=8000000` (Obergrenze 20000000; vor 0.20.0: 2 bzw. 3 Millionen).
Alle vier Werte sind positive ganze Zahlen. Richtwert für den Arbeitsspeicher:
gemessen etwa 70 MB Spitzenspeicher je Million Dreiecke im Parser (5,7 Mio. Dreiecke: 383 MB, 4 s); da nur ein Import-Job läuft, trägt der Server so viel Speicher wie ein Parser. Falsche Zahlen verhindern den Start, auch bei deaktiviertem
Upload. Ein Import-Job verarbeitet sequenziell; die Grenzen sind keine RSS-Grenze:
Parser, XML, Mesh und Metadaten können mehrere Kopien benötigen. Mehrere GiB freien
RAM einplanen und bei knappen Containern die Grenzen senken; gemessener
Spitzenspeicher hängt von den Dateien ab.

Nicht importierte Uploads sind auf 200 Dateien/20 GiB begrenzt, zusätzlich bleiben
256 MiB Speicherplatzreserve. Das dauerhafte Journal `web-uploads.json` liegt neben
`KATALOG_AUTH_FILE` (0600); zusammen mit DB und Upload-Dateien sichern. Alle
angemeldeten Sitzungen teilen Uploads und Jobs. Logout und Passwortwechsel löschen
keine Uploads und stoppen keine Import-Jobs. Duplikate und ungültige Dateien bleiben
liegen und können verworfen werden; ein abgebrochener Job kann bereits importierte
Dateien enthalten. Beim Neustart gleicht der Server Journal und Katalog ab.

Reverse Proxy: Body-Limit mindestens auf die gewünschte Upload-Grenze setzen
(sonst HTTP 413); Streaming und SSE ohne Pufferung erlauben. Uploads haben maximal
eine Stunde Gesamtdauer und 60 Sekunden ohne 64 KiB Fortschritt. SSE-Pings kommen
alle 15 Sekunden, verlängern aber nicht die Sitzung. Uploads erfordern CSRF,
passenden Origin und Content-Length; Proxy darf diese Header nicht entfernen.

### Browser upload and import (stage 5 backend, English)

Uploads are disabled by default. Set `KATALOG_UPLOAD_DIR=/models/uploads` together
with `KATALOG_WRITE=1`, authentication and an explicit `KATALOG_ALLOWED_HOSTS` list.
The browser interface follows separately in part C. **Uploads store files permanently
on the server: use a home network or VPN only.** Never run the desktop app and web
server against the same database concurrently. Supported files are `.3mf`, `.stl`,
`.obj`, `.stp`, `.step`; ZIP/7z/RAR archives require the desktop app. Files remain in
the upload directory: import neither copies nor moves them and has no target-folder
selection. The server excludes OCCT/`step-preview`, so STEP metadata and preview
are unavailable.

Create the upload directory first (0755) and mount it writable. It must be under
`KATALOG_ROOTS`; the process UID/GID (`PUID`/`PGID`, default 1000:1000) needs write
access there and to DB/auth storage. Uploaded files use 0644. Startup rejects an
upload directory symlink or any ancestor/descendant overlap with DB, auth, trash
or static directories. Other model shares can remain read-only.

**Large 3MF files on the web.** If the unpacked package exceeds
`KATALOG_IMPORT_MAX_UNPACKED_MB` (maximum 1024 MiB) or the mesh exceeds the
vertex or triangle budget, the catalog keeps the file size, hash and any
thumbnail, plate count and print data available from small entries. Dimensions,
volume and object count remain unknown. The original is available for download.
3D preview and STL conversion are unavailable for these entries. The compressed
file limit and the 10,000 ZIP entry limit still apply. STL/OBJ retain their
512 MiB ceiling.

`KATALOG_UPLOAD_MAX_MB` sets the per-file MiB limit (default 1024, range 1–4096);
`KATALOG_UPLOAD_MAX_FILES` limits concurrent uploads (default 2, range 1–32).
STL/OBJ also have a 512 MiB parser limit. Parser settings are
`KATALOG_IMPORT_MAX_MESH_MB=512`, `KATALOG_IMPORT_MAX_UNPACKED_MB=1024` (lower only),
`KATALOG_IMPORT_MAX_VERTICES=6000000` (maximum 15000000) and
`KATALOG_IMPORT_MAX_TRIANGLES=8000000` (maximum 20000000; before 0.20.0 the defaults were 2 and 3 million).
All four require positive integers. Rule of thumb: measured about 70 MB peak RAM per million triangles in the parser (5.7 M triangles: 383 MB, 4 s); only one import job runs, so the server carries about one parser at a time. Invalid numeric
configuration fails startup even with uploads disabled. Only one import job runs,
parsing sequentially. These limits do not cap RSS: parser/XML/mesh/metadata copies
can require several GiB RAM. Lower limits for small containers; measured peak
memory depends on the files.

Pending uploads are limited to 200 files/20 GiB with a 256 MiB disk-space reserve.
The durable `web-uploads.json` journal (0600) sits beside `KATALOG_AUTH_FILE`; back
it up with the database and uploaded files. All authenticated sessions share jobs
and uploads. Logout/password changes neither delete uploads nor stop import jobs.
Duplicates and invalid files remain available for discard; cancellation can leave
already committed imports. Startup reconciles the journal with the catalog.

Set reverse-proxy body limits high enough (otherwise HTTP 413), enable streaming
and disable SSE buffering. Upload deadlines are one hour total and 60 seconds
without 64 KiB progress. SSE pings every 15 seconds do not refresh session activity.
Preserve CSRF, Origin and Content-Length headers at the proxy.

SSE-Neuverbindungen erhalten einen Snapshot der aktiven Jobs, der letzten 32
Job-Ergebnisse und der offenen Uploads (höchstens 500). Insgesamt bleiben die letzten
100 abgeschlossenen Jobs über `get_import_result { jobId }` abrufbar. Die Puffer enthalten höchstens
32 Ereignisse je Verbindung; erlaubt sind vier Verbindungen je Sitzung und 32 insgesamt.
Web-Import-Batches enthalten höchstens 20 Dateien und werden auch ab 16 MiB
gesammelten Metadaten abgeschlossen. Das Journal wird einmal je Batch geschrieben.

SSE reconnections receive active jobs, the latest 32 job results, and pending uploads
(up to 500). The latest 100 completed jobs remain available through
`get_import_result { jobId }`.
Each connection buffers at most 32 events; limits are four connections per session
and 32 overall. Web import batches contain at most 20 files and also flush once
retained metadata reaches 16 MiB. The journal is written once per batch.

The journal retains at most 1,000 imported entries; pruning never deletes model
files or catalog records. `GET /api/uploads` lists only open entries (at most 500;
normal admission remains 200). Startup removes only regular `.journal-*.part`
files older than one hour from auth storage. Untracked upload files and hardlinked
`.upload-*.part` files are kept; one startup warning reports their count without
paths. Administrators should inspect these leftovers manually before removing
anything. After a journal failure, `restart_required` requires repair of storage
and a server restart; it has no `Retry-After`. 3MF containers are limited to 10,000
ZIP entries in both web and desktop import, checked before the ZIP index is built.

Das Journal behält höchstens 1.000 importierte Einträge; beim Kürzen werden weder
Modelldateien noch Katalogeinträge gelöscht. `GET /api/uploads` zeigt nur offene
Einträge (höchstens 500; normale Annahmegrenze weiterhin 200). Beim Start werden
nur reguläre `.journal-*.part`-Dateien im Auth-Ordner entfernt, die älter als eine
Stunde sind. Upload-Dateien ohne Journal-Eintrag und hartverlinkte
`.upload-*.part` bleiben erhalten; ein einmaliger Starthinweis nennt ihre Anzahl
ohne Pfade. Administratoren sollten solche Reste vor dem Löschen manuell prüfen.
Nach einem Journalfehler verlangt `restart_required` eine Behebung des
Speicherproblems und einen Serverneustart; es gibt kein `Retry-After`.
3MF-Container sind im Web und auf dem Desktop auf 10.000 ZIP-Einträge begrenzt;
die Prüfung erfolgt vor dem Aufbau des ZIP-Index.

### Optional web file management (stage 7 server)

**Warning:** `KATALOG_FILE_OPS=1` lets the web server rename, move and delete
files. It defaults to off and requires `KATALOG_WRITE=1`, authentication and an
explicit `KATALOG_ALLOWED_HOSTS`. Browser controls follow separately. Use a home
network/VPN and maintain external backups. Never run desktop and web against the
same database concurrently. Opening that DB in desktop later also matters:
**Desktop startup purges trash entries after 7 days**
(`purge_expired_trash_on_startup`); do not mix desktop and web trash.

File roots and `/models` must be writable (volumes must **not use `:ro`**).
Match Docker `PUID`/`PGID` and filesystem ownership/permissions. Uploaded files
belong to the server user; rename preserves inode, permissions and timestamps.
Each root has its private `<root>/.katalog-papierkorb/` directory (0700). The web
server **never empties it automatically**. Startup rejects overlapping roots,
protected database/auth/static locations, unwritable volumes and filesystems
without `renameat2(RENAME_NOREPLACE)`; some NAS/SMB/NFS systems are unsuitable.
Moves stay inside one root and filesystem, with no copy fallback. Moving folders
also moves uncatalogued contents. Restore never overwrites or creates missing
parents. Existing `list_trash`/`list_folders` absolute path fields remain an API
privacy exception.

Destructive commands share instance-wide budgets: 200 files per 10 minutes and
`KATALOG_FILE_OPS_DAILY_LIMIT=2000` per rolling 24 hours, separately for trash and
permanent removals (including DB-only removals). Reserved attempts conservatively
count even if they subsequently fail. Empty-trash starts are limited to once per
minute; snapshot blocks are at least 2 seconds apart. Calls stop starting files
after 20 seconds. Permanent deletion and emptying the trash need the password the first time after
signing in; after that the confirmation button is enough until you sign out.
Logout/password changes stop before the next file; already started work finishes.
Counting rules: removing a folder from the catalog counts at most one full
window (200 per 10 minutes, the daily limit) however many models it holds, so
large folders stay removable; a single batch above a window limit is rejected
with 422 `limit_exceeded` (no `Retry-After`). Empty-trash blocks count only against
the daily limit, not against the 10-minute pot of single permanent deletions.
`remove_files_from_catalog` also works without `KATALOG_FILE_OPS`: it obeys the
same limits (200 per 10 minutes, daily limit) and triggers backups, so it can fail
with 429 or with 503 `backup_failed` (too little space: DB size + 64 MiB;
`<database directory>/backups` not mode 0700 or not owned by the server user;
foreign `web-fileops-*.db` files there). Backups are stored in
`<database directory>/backups/`.

SQLite backups in `<database directory>/backups/` precede destructive changes:
one per **UTC calendar day**, kept for 7 days; separate event backups before
empty-trash and catalog removal, keeping 5 with a 10-minute minimum interval.
No affected catalog entries means no backup; removing an empty folder still
creates a backup. Free space must cover the DB plus a 64 MiB
reserve; backups have mode 0600. Backup failure rejects the change
(`backup_failed`). These copies do not replace external backups.

Ambiguous journal states block file management (`restart_required`) while reads
and metadata editing remain available. An administrator must manually investigate
the **opId** and local `web-fsops.json`, then restart once with
`KATALOG_FILE_OPS_ACK=<opId[,<opId>…]>` and remove the variable afterward. ACK is
not automatic repair. Without acknowledgement the block survives restarts.
Read-only startup refuses an outstanding journal.

Legacy upload journals may contain imported or importing entries without `fileId`.
With uploads disabled, startup refuses these entries because their catalog identity
cannot be reconstructed safely. Enable the original upload configuration, including
`KATALOG_UPLOAD_DIR`, once to complete recovery.

## Catalog instance lock / Katalog-Instanzsperre

Desktop and web refuse concurrent operation on the same catalog using `<catalog.db>.lock`. SMB/NFS remain allowed, but file locks may be unreliable there. `KATALOG_LOCK=off` explicitly disables the lock and logs a warning; then ensure exclusive use yourself. See [operation and recovery details](docker-web/README.md#catalog-instance-lock-english).

Desktop und Web verweigern den gleichzeitigen Betrieb auf demselben Katalog über `<catalog.db>.lock`. SMB/NFS bleiben erlaubt, Dateisperren können dort aber unzuverlässig sein. `KATALOG_LOCK=off` schaltet die Sperre ausdrücklich ab und protokolliert eine Warnung; koordiniere den exklusiven Zugriff dann selbst. Siehe [Betrieb und Wiederanlauf](docker-web/README.md#katalog-instanzsperre-deutsch).
