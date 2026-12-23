# User Guide — 3MF Katalog Manager

🇩🇪 **Deutsch:** [Deutsches Benutzerhandbuch weiter unten](#benutzerhandbuch--3mf-katalog-manager)

This guide is for anyone using the 3MF Katalog Manager for the first time and not yet familiar
with the app. It walks you step by step through importing, organizing, and preparing your models
for printing, and managing your filament stock.

> **About the screenshots in this guide:** screenshots show the app with its
> interface set to English
> and a made-up demo catalog (models like "Rocket" or "Spiral Vase", made-up filament spools, resin
> bottles and brands) — no real user data.

## Contents

1. [What is the 3MF Katalog Manager?](#what-is-the-3mf-katalog-manager)
2. [Installation](#installation)
3. [Getting started](#getting-started)
4. [Interface overview](#interface-overview)
5. [Importing files](#importing-files)
6. [Browsing and organizing your catalog](#browsing-and-organizing-your-catalog)
7. [Viewing a model in detail](#viewing-a-model-in-detail)
8. [Quick actions: context menu and multi-select](#quick-actions-context-menu-and-multi-select)
9. [Collections](#collections)
10. [Tools in the sidebar](#tools-in-the-sidebar)
11. [The model splitter](#the-model-splitter)
12. [Opening models directly in your slicer](#opening-models-directly-in-your-slicer)
13. [The Material Manager](#the-material-manager)
14. [Print log](#print-log)
15. [The trash](#the-trash)
16. [Thingiverse search (experimental)](#thingiverse-search-experimental)
17. [Settings](#settings)
18. [Updating](#updating)
19. [Backing up and restoring your catalog](#backing-up-and-restoring-your-catalog)
20. [Known limitations](#known-limitations)
21. [Frequently asked questions (FAQ)](#frequently-asked-questions-faq)

---

## What is the 3MF Katalog Manager?

The 3MF Katalog Manager is a desktop application for keeping a large collection of 3D-printing
files (`.3mf`, `.stl`, `.obj`, and CAD source files in `.stp`/`.step` format) organized: with preview images, folders, tags, search, a dedicated
stock manager for your filament spools, and a one-click way to open a model in your slicer of
choice. From v0.16.0, STEP preview is included in every download: Open CASCADE also
provides a 3D preview and extracts dimensions, volume, and body count from STEP files. Everything
runs locally on your machine — there's no cloud connection, and your data never leaves your
computer.

## Installation

The app is available for Linux, Windows, and macOS (see the project's
[releases page](https://github.com/Bexxs75/3mf-katalog-manager/releases)). From v0.16.0 there is one download per platform, always including STEP preview
(`.stp`/`.step`). It is larger than the former standard package and has no `-STEP`
suffix. Users of the former standard package receive it with their next in-app update.

| Platform | Download |
|---|---|
| Windows | `3MF-Katalog-Manager-0.17.0-Windows-x64.msi` |
| macOS | `3MF-Katalog-Manager-0.17.0-macOS-universal.dmg` |
| Linux | `3MF-Katalog-Manager-0.17.0-Linux-x86_64.AppImage` |

- **Linux:** download the `.AppImage` file, make it executable (right-click → Properties or
  `chmod +x`), and run it.
- **Windows:** run the `.msi` installer. The package is unsigned (no Windows code-signing
  certificate) — SmartScreen will warn on first launch. Click "More info" → "Run anyway" to
  continue.
- **macOS:** open the `.dmg` file and drag the app into your Applications folder. This package is
  also unsigned (no Apple Developer certificate) — Gatekeeper will block the first launch.
  Right-click the app → "Open" and confirm in the dialog to start it anyway. If macOS says the app
  "is damaged and can't be opened", move it to the Applications folder first and then run
  `xattr -cr "/Applications/3MF Katalog Manager.app"` in the Terminal.

For preview builds that also offer an NSIS installer (`…-Windows-x64-Setup.exe`),
uninstall the other variant under Windows Settings → Apps **before switching between MSI
and NSIS in either direction**. Installing both can create two entries in Apps without a
warning. Silent NSIS setup (`/S`) does not delete user data. For preview version `0.18.0-2`,
Windows displays the MSI version as `0.18.0.2`.

### Uninstalling

Uninstalling removes the program, but deliberately **keeps your catalog, settings and logs** — so a
reinstall or a manual update doesn't lose anything. To remove everything, delete these folders
afterwards (Settings → Info → App data and logs → "Open data folder" / "Open log folder" shows them while the app is
still installed):

- **Windows:** `%APPDATA%\com.thebexxs.mfkatalogmanager` and
  `%LOCALAPPDATA%\com.thebexxs.mfkatalogmanager` (logs and interface cache)
- **macOS:** `~/Library/Application Support/com.thebexxs.mfkatalogmanager`,
  `~/Library/Logs/com.thebexxs.mfkatalogmanager` and, if present,
  `~/Library/Caches/com.thebexxs.mfkatalogmanager` and `~/Library/WebKit/com.thebexxs.mfkatalogmanager`
- **Linux:** `~/.local/share/com.thebexxs.mfkatalogmanager` (catalog, settings, logs) and, if
  present, `~/.cache/com.thebexxs.mfkatalogmanager`

Your model files themselves are never touched — they stay in your catalog folder.

### Browser server: operator precautions

Keep the optional web server on a home network or VPN; never forward its port or expose it through a public tunnel. Use a dedicated host name and an HTTPS proxy for encrypted access. Behind a proxy, users share the login lock unless client addresses are forwarded correctly. Set `KATALOG_TRUST_PROXY=1` only behind a shielding proxy that overwrites or appends `X-Forwarded-For`, with no direct access to the backend. A complete example (`KATALOG_TRUST_PROXY=1`, the proxy container's IP in `KATALOG_TRUSTED_PROXIES`, `KATALOG_ALLOWED_HOSTS`, `Host` and `X-Forwarded-Proto` headers) and troubleshooting for a sign-in that fails because of "Origin" are in [docker-web/README.md](../../docker-web/README.md#behind-an-https-reverse-proxy-english). Misspelt `KATALOG_*` variable names are reported at start-up with a `WARNUNG:` line in the log. The generated initial password is not written to the log but to `web-initial-password.txt` next to the password file (owner only); change it after first sign-in, the file is then removed. The sign-in lock is a deliberate compromise: failed attempts are counted per client address and also across all clients (100 per minute), so someone who can reach the login page can keep everybody, the owner included, from signing in for a minute at a time without learning anything; this is why the server belongs on a home network or VPN, and why behind a proxy `KATALOG_TRUST_PROXY=1` must be set correctly, otherwise every user counts as the proxy's one address. Do not allow untrusted local writers in the model, upload or config directories; path checks cannot protect against hard links or concurrent directory replacement. See [SECURITY.md](../../SECURITY.md).

## Getting started

The very first time you launch the app, it asks how your catalog should be organized:

![Initial setup dialog](bilder/en/01-ersteinrichtung.png)

As of this app version, folders in the catalog correspond to real directories on your hard
drive — if you move a file to another folder inside the app, it's actually moved there, not just
re-sorted within the catalog. You have two options:

- **Use existing folder structure** — if you already organize your print files in folders,
  choose the top-level folder. The catalog adopts the complete structure including
  subfolders and automatically imports every `.3mf`/`.stl`/`.obj`/`.stp`/`.step` file it contains.
- **Set up a new location** — a folder where the catalog will store newly imported files from
  now on. Under "Where should the catalog folder go?" your Documents folder is suggested; "Choose
  place …" picks another one. Under "Name of the new folder" you type the name (suggested: "3D
  Catalog"). The line below shows the full path before anything happens; "Create folder and set
  up" creates the folder and uses it. If a folder with that name already exists there, the app
  says so and uses it as it is; if there is a file or a link (shortcut) with that name instead, you
  have to choose another name. Names with characters that aren't allowed in folder names
  (`/ \ : * ? " < > |`) are rejected with a hint. If you'd rather use a folder you already have,
  click "pick an existing folder directly".

You can change this choice at any time under Settings → Catalog → Storage location. The dialog can also
be skipped with the "Set up later" button.

Already-packed archives (e.g. `.zip`) are not picked up by the automatic scan and are left
untouched — unpack them first if needed, or open the folder directly from the catalog via your
file manager afterwards.

## Interface overview

![Catalog in grid view](bilder/en/02-katalog-grid.png)

- **Far left, the narrow navigation rail:** switches between the catalog, Printer Manager, Material Manager, and
  the trash (with an item-count badge). The gear icon for Settings sits at the very bottom.
- **Sidebar:** a search field, followed by your folder tree with a model count per folder, your
  collections, your tags, and your print queue.
- **Main area:** your catalog as a grid (tiles with a preview image) or a list, switchable, plus
  sorting and the "Import" button top left.
- **Header:** identifies the current manager area.
- **Detail panel on the right:** opens when you click a model. Under Settings → General →
  Appearance → "Detail panel", choose "Automatic (appears when clicked)" or "Always visible".
  It shows the preview, metadata and print status. Depending on the model's data, badges also
  show material, filament availability, favorite, queue membership and the last printer used.

**Resize the panel:** Drag the left edge of the docked details panel (models and bundles).
You can also focus the edge with Tab: Left/Right changes the width by 16 px (Shift: 64 px),
Home/End selects the minimum/maximum, and Enter or a double-click restores the default width.
The shared width is remembered in this browser. Resizing is unavailable in the narrow-window overlay.

## Importing files

The red "+ Import" button top left offers several ways in: pick individual files via a dialog,
import an entire folder (including subfolders), import only the contents of a folder into your
catalog folder ("Folder contents…", see [Importing folder contents](#importing-folder-contents)),
or drag files straight from your file manager
into the catalog window. On import, dimensions, volume, object count, and (if present in the
file) material information are extracted automatically, and the app suggests matching hashtags
that you're free to edit afterwards. Automatically assigned tags such as "multipart", "mini",
"large" and "multicolor" appear in the interface language you selected; search finds them under
both names. Under Settings → Catalog → Automatic tags, the switch "Assign tags automatically" (on by default) controls
this: when it is off, import, [syncing with the disk](#syncing-with-the-disk) and
[source folders](#source-folders) assign no tags automatically. Tags that already exist stay, and
you can still add tags by hand. See [Automatic tags](#automatic-tags) for blocking single tags.

If the app imports a file that's already present in the catalog content-wise (an exact duplicate
check via content hash), it's recognized instead of being added a second time. In the result list,
the reason names the catalog file the duplicate matches ("Same content as …" or "Already in the
catalog: …"), with a "Show" button. If the catalog file is ambiguous or no longer exists, a general
reason is shown instead.

**Date in the file name:** under Settings → Catalog → On import, the switch "Rename files on import" is off by
default. When it is on, new model files that go into the catalog get the local date and time as a
prefix, for example `2026-10-12_14-41_Model.3mf` (format `YYYY-MM-DD_HH-MM_`). External files that
stay in their current location are not renamed. Existing entries are not changed; to add a date to
models that are already in the catalog, use "Rename with date …" (see
[Quick actions](#quick-actions-context-menu-and-multi-select)).

The Import menu lists "Files...", "Folder..." and "Folder contents…". A hint box at its top
explains where the files will go while you point at an entry: files selected in the file dialog go
to the active catalog folder or catalog location when one is configured. Without one, they stay in
place. Folder imports and files dropped from outside the app keep their existing locations. The
target is fixed when the import starts — switching folders afterwards does not change it.

![Import menu with the hint about where files go](bilder/en/43-import-menue.png)

The progress row shows the current stage and offers "Cancel". Files already imported remain in
the catalog. Additional imports wait in a queue; while scanning, the row shows how many files
have been found. After completion, open "Details" to see files that were not imported, their
reasons and files that were imported but could not be placed. "Copy list" copies the result list.
After an import that added models, the progress row, the result dialog and the notice offer "View
recently added", which opens the "Recently added" view (see
[Tools in the sidebar](#tools-in-the-sidebar)).

![Import progress with "Cancel"](bilder/en/44-import-fortschritt.png)

![Import result with file names and reasons](bilder/en/36-import-ergebnisliste.png)

To move catalog models, drag the grip on a card onto a folder. A preview follows the pointer,
valid targets are highlighted, and collapsed folders with subfolders open when you hover over
them. Dropping onto a collection adds the model to that collection. See
[Moving models and managing folders](#moving-models-and-managing-folders) for moving several
models at once.

### Importing folder contents

"Import → Folder contents…" imports all supported files from a folder you choose, including those
in its subfolders, directly into the current target folder — the active catalog folder, or the
catalog location when "All" is selected. In contrast to "Folder...", the structure of the source
folder is not recreated in the catalog and the source folder itself is not added. Files are moved
into the target folder just like with "Files..." (when a catalog location is configured). Files
with the same name are not overwritten and stay in the source folder. Empty source folders are kept
on disk. The progress row names this import "Folder contents".

### Source folders

Source folders are folders where new models show up, for example your Downloads folder. The app
looks into them on request and moves the files you choose into the catalog. Nothing happens by
itself.

- **Set up:** Settings → Catalog → "Source folders". "Add folder …" adds a folder, "Remove" takes
  it off the list. A source folder must not be the catalog folder itself or inside it, and must
  not be a system folder. While an import is running, the list cannot be changed.
- **Search:** "Import → Search source folders for new files" looks for new models in all source folders. A notice
  reports the result ("N new files in the source folder …", "No new files in the source folders");
  "View" opens the list, "Later" closes the notice. Nothing is moved before you confirm.
- **Search at start:** the switch "Look for new files at start" (off by default) lets the app search
  once after it starts. It then only shows a notice.
- **Dialog "New files in the source folder":** tick the files you want. "Move N to the catalog"
  moves them into the catalog folder like a normal import. "Decline selected" leaves the files
  where they are and the app does not offer them again. Files with the same content as a model in
  the catalog are not ticked in advance.
- **Declined files:** the settings show "Declined files: N". "Offer declined files again" makes the
  app offer them again at the next search of the source folders; it does not search by itself.
- A source folder that is not reachable is marked "not reachable". If the check stops because of
  very many entries, a notice says there may be more files.

### Extracting archives

If you import or drag in a single archive (`.zip`, `.7z`, `.rar`, `.tar`, `.tar.gz`/`.tgz`,
`.tar.bz2`, `.tar.xz`, `.tar.zst`) instead of individual model files, a dialog opens before the
actual import:

- **Target folder** — prefilled with the active catalog folder or your storage location, changeable
  via "Change…". Each archive gets its own subfolder inside it. Only catalog folders or a folder
  chosen in one of the app's folder-selection dialogs (e.g. via "Change…") can be the target; folders that contain protected locations — such as your
  home directory itself — are rejected as a target (pick a subfolder instead, e.g. `~/3D-Prints`).
- **Conflict when the subfolder already exists** — choose between "Create new numbered folder" and
  "Merge" (existing files stay unchanged; skipped ones are counted in the result).
- **"Delete archives after extraction" checkbox** — off by default. When enabled, the original
  archive is only deleted if everything was actually extracted. If something was not extracted
  (blocked file types, unsafe entries, or files that already existed when merging), the archive
  stays in place — the result banner names the reason.
- **Grayed-out rows** — archives with no models inside, that are corrupted, encrypted, or in an
  unsupported format are shown grayed out in the list and are automatically skipped during
  extraction.

If checking the archive fails outright (for example because it was changed or deleted in the
meantime), no dialog opens — instead the result banner shows "<name> failed: <error>" until you
dismiss it.

For security reasons, programs, scripts, and shortcuts inside archives are never extracted;
password-protected and multi-part archives are detected but not extracted. If a RAR archive contains a
single file over 1 GB, the whole archive fails (anything already extracted is removed again). File
references in RAR archives (created with `rar -oi`) are not resolved: they are skipped, created as an
empty file, or make the whole archive fail on a checksum error. Folder import still does not extract any archives it contains.

If an archive also contains files that are not models (for example TXT or PDF), they are extracted
too. The result notice and the "Archives" tab under "Details" then say how many other files were
extracted but not added to the catalog (the catalog only shows models) and that they are in the
target folder.

![Dialog for extracting archives](bilder/en/21-archiv-entpacken.png)

### Files opened from outside (view only)

A model file that is handed to the program from outside (for example on the command line) is
not added to the catalog on its own: an import moves the file, and opening a file you only
want to look at should not make it disappear from, say, your Downloads folder.

- If the file is already in the catalog (found by its location or its content), its detail
  page opens, as after a double click on a card.
- Otherwise a dialog **View only** shows the file in the 3D view. **Add to catalog** starts the
  normal import into the folder that is currently selected (the file is moved there, as with
  any import); **Close** leaves the file untouched.
- Several files at once open a list instead of a 3D view. It says how many of them are already
  in the catalog; **Add to catalog** imports the new ones and skips the rest.
- While an import is running, **Add to catalog** is switched off.

## Browsing and organizing your catalog

Top right, next to "Import", you switch between three views: **grid** (image tiles, see the
screenshot above), **folder**, and **list**.
Your choice is remembered per browser or app profile, independently of your account, including after a restart or signing in again.

![Catalog in list view](bilder/en/03-katalog-liste.png)

The list shows additional columns (tags, volume, file size) and can be sorted by clicking a
column header.

The filter bar above the models shows the active folder, tag, collection, search, tool view,
usage and print status. Remove individual filters with their close buttons; "Reset filters" clears
them all at once (no models are deleted).

![Active filters above the models](bilder/en/34-filterleiste.png)

The same bar has two drop-downs: **Usage** ("All", "Commercial use allowed", "Private use only",
"Not specified" — based on the model's [license](#license-and-usage)) and **Print status**
("All", "Printed", "Not yet printed"). Both combine with each other and with folder, tag, search
and the other filters; an active choice also appears as a chip that you can remove.

A drop-down **Creator** appears as soon as at least one model has a creator. It lists the creators with the number of models in brackets (counted over the whole catalog, like the folder counts; spellings that differ only in case or blanks count as one and appear in the most frequent spelling). It combines with all other filters and shows as a chip that you can remove. How to set a creator is described under [Creator](#creator).

A further drop-down, **Fits on**, appears once at least one printer of the Printer Manager has a
build volume entered. It lists those printers ("All" shows everything). With a printer chosen, only models that fit its print bed stay
visible; models whose size is not known stay visible too. How the fit is judged is described under
[Print bed](#print-bed).

**Filtering by print data.** The filter bar also has five buttons for values read from the 3MF
files: **Target printer**, **Nozzle**, **Layer height**, **Print time** and **Color**. Each opens a
list of the values found in your catalog, with the number of files that have them and the number
of files without that value; you can tick several. Within one button the choices are alternatives
(any of the ticked printers); different buttons must all match. Print time is chosen in steps
(under 1 h, 1–4 h, 4–12 h, 12 h or more; the lower limit is included, the upper one is not) and
uses the sum of all plates. For colors you choose whether a model needs **any** of the ticked colors
(OR) or **all** of them (AND). Layer height is the value of the project settings, not necessarily the
height used for every object.

Only files that were read can be filtered. A file that lacks the value of an active filter (for
example a file without print data, a STL file, or a 3MF that has not been read yet) is neither
counted as matching nor as not matching: a line above the models says how many such files are
hidden and offers "Show"; they then appear marked "Value missing: …". If some of the hidden files
were never read, the line says how many and has a "Read now …" button that opens Settings →
Catalog → Print data, where [Reading print data afterwards](#reading-print-data-afterwards) is. While a print
data filter is active the cards show the target printer, print time, layer height, nozzle and
color dots, and an entry for the [plate overview](#plate-overview). A missing value is never shown
as 0. "Reset filters" resets these filters too.

![Usage and print status filters and the sort menu](bilder/en/42-filter-sortierung.png)

Under "Sort", choose "Name", "Import date", "Modified date", "File size", "Volume",
"Print status" or "Last viewed". Each supports both directions: for example "Oldest first" or
"Newest first" for dates, "A → Z" or "Z → A" for names, and "Not yet printed first" or
"Printed first" for print status. Within each print-status group, models are ordered by name.

In the sidebar, "Filter tags …" searches the tag list. The button below the list also reveals
tags used by only one model. When adding tags in the model details, typing
offers existing tags as suggestions. Colored dots identify tags in the sidebar, detail panel
and detail page. Drag the sidebar edge to change its width. "Collapse all folders" folds up the
tree; icons distinguish folders, collections and tags.

### Folders with or without subfolders

When you choose a folder in the sidebar, the list shows its own models **and** those of all its subfolders. If you only want to see what lies directly in that folder, turn off **Include subfolders** in the header (a switch next to the view and sort controls; it only appears while a folder is chosen). The header then says, for example, "8 models · subfolders hidden"; with the switch on it says "17 models · 8 direct, 9 from subfolders".

- The choice applies to every folder and is kept after a restart. In the desktop app it takes effect at once in both windows. You can also change it, and reset it, in Settings → General → Controls ("Include subfolders in a folder").
- "All models", collections and the tool views (for example "New") are not affected. The numbers in the folder tree stay the total including subfolders. "Select all" (`Ctrl+A`) marks only the models directly in the folder, as before.
- The **Folder** view below is not affected either; it always shows every folder as its own section.

### Folder view

The **Folder** view groups your models by their real folder structure on disk — like a file
explorer, with subfolders indented and a continuous connecting line:

![Folder view as a tile grid](bilder/en/16-ordner-ansicht.png)

Each folder header shows the total number of files it contains, including all subfolders.
Clicking a header collapses or expands that folder — the state persists across app restarts.
Files with no folder appear as a final "No Folder" section. Both folder headers and individual
files can be dragged directly within this view, exactly like in the sidebar — moving something
here also moves it on disk immediately.

The same grouping is available in list form:

![Folder-grouped list view](bilder/en/17-liste-gruppiert.png)

Three independent mechanisms are available for organizing your catalog overall, and you can
combine them freely:

- **Folders** (sidebar, left) — real directories on disk, see above.
- **Tags** — freely assigned hashtags, collected under "Tags" in the sidebar, clickable to
  filter.
- **Collections** — explicitly group several models into a project (see
  [Collections](#collections) below).

The search field at the top of the sidebar filters by name, tag, creator, or file path — a match
in any of these is enough. Press `/` outside text fields to jump into search when single-key shortcuts are enabled.

**Keyboard shortcuts:** `/` focuses search, the arrow keys navigate the grid spatially (Up/Down
jumps to the next row based on actual rendered tile position, Left/Right to the next/previous
model), Space toggles the multi-select checkbox of the currently selected model, and Delete/
Backspace opens the delete confirmation when a multi-selection is active (see
[Multi-select](#quick-actions-context-menu-and-multi-select)). None of these fire while you're
typing in a text field.

Tab navigation has a visible focus indicator. Ctrl+A (Cmd+A on macOS) selects all visible
models. Escape clears the selection or closes a menu or dialog; in search it leaves the field
without clearing the query. Open "Keyboard shortcuts and tips" with `?`, the help icon in the
header or Settings → General → Controls. Settings → General → Controls → "Single-key shortcuts" disables shortcuts
such as `/` and `?`; Ctrl/Cmd shortcuts remain available. With single-key shortcuts enabled, `M`
moves the selected models to a folder. `F2` renames the focused folder in the folder tree, and
Ctrl+Z (Cmd+Z on macOS) undoes the last move, folder rename or move to the trash (see
[Moving models and managing folders](#moving-models-and-managing-folders)).

Screen readers announce model cards and list rows with the name and the selection state, and
announce the number of selected models.

![Keyboard shortcuts and tips](bilder/en/37-tastenkuerzel-dialog.png)

### Automatic tags

On import, the app assigns tags by itself where it can recognize something about a model, such as
"multipart", "mini", "large" or "multicolor". More of these automatic tags now appear in the app
language: lid, drawer, hook, vase, box, organizer, wall mount, keychain, toy, gear, tool, adapter,
spare part, lamp and small. The German name is what is stored; names you typed by hand, such as
"lid" or "couvercle", are merged with "deckel".

- **Turn off:** Settings → Catalog → Automatic tags → "Assign tags automatically". When it is off, import, syncing
  with the disk and source folders assign no tags automatically. Existing tags stay, and you can
  still add tags by hand.
- **Block a single tag:** for a tag the app would assign to the model by itself, the ✕ in the
  detail view offers two choices: "Remove only" (other models can get the tag automatically again)
  and "Remove and do not assign automatically again". The blocked tag is no longer assigned on new
  imports and syncs, in every language and regardless of upper or lower case. You can still add
  it by hand.
- **Lift a block:** Settings → Catalog → Automatic tags lists all blocked tags under "Blocked automatic tags".
  "Lift block" ends a block. The list stays in force if you turn "Assign tags automatically" off
  and on again.
- **When a setting cannot be read or saved:** Settings show "Loading setting …" while they read a
  value. If reading fails, the setting stays visible with the message "The setting could not be
  loaded." and a "Reload" button; its switch is locked until the value is known, so it never shows
  a guessed state. If saving fails, an alert says so, and the previous value stays (for the start
  menu entry, which changes files, you are asked to reload the setting).

### Moving models and managing folders

- **Move several models at once:** drag one of the selected cards onto a folder; all selected
  cards travel along and the folder shows the count. Alternatively use "Move to …" (selection
  bar: "Move …", context menu, or key `M`), which opens a dialog with the folder tree: choose a
  folder with the arrow keys, Enter moves, Esc cancels. The notice names the folder and says which
  files were skipped or failed (for example because a file with the same name is in the target
  folder or the file is missing on disk). Moved files keep the permissions and modification time
  of the original.
- **Undo:** "Undo" in the notice, or Ctrl+Z (Cmd+Z on macOS), takes back moving models, moving
  folders, renaming folders and moving models to the trash, several steps in a row, as long as
  the app is running.
- **Rename a folder:** in the folder tree, right-click a folder and choose "Rename", or press
  `F2`. The folder is renamed on disk too, and its models are carried along. The name must not
  contain "/" or "\". Renaming or moving a folder also carries files whose catalog entry is not
  assigned to that folder and trashed entries below it. If the new path is already taken by
  another entry, the rename or move is cancelled and nothing changes.
- **Delete a folder:** right-click a folder and choose "Move to trash …". Its models go to the
  app [trash](#the-trash) (7 days, restorable). Other files in the folder, such as images or
  notes, stay on disk and are not touched; the folder itself is only removed from disk when it is
  empty. The catalog folder and the folders above it cannot be moved to the trash.
- **Folders missing on disk:** a folder that no longer exists on disk is marked "missing on disk"
  in the folder tree and reported by [syncing with the disk](#syncing-with-the-disk).

### Syncing with the disk

If you add, move or delete files in your catalog folders outside the app (for example in your file
manager), **Refresh** brings the catalog up to date. The button sits in the header next to
"Import" and is only there in the catalog view; **F5** does the same while no dialog is open.
Pointing at the button shows when the catalog was last checked ("Never" if it hasn't been yet). It
is disabled while an import is running.

![Refresh button in the header](bilder/en/39-festplatten-abgleich.png)

Refresh first only looks — nothing changes until you confirm:

- **Everything matches:** a short notice "Everything is up to date" appears at the bottom of the
  window.
- **Otherwise** the "Sync with disk" dialog opens. It counts "new files", "new folders" and
  "missing files" and lists them under "New on disk" and "No longer on disk" (the path inside the
  catalog folder, with the catalog folder below it). New folders appear only when they contain new
  supported files; empty folders are left out. "Apply changes" adds the new files and folders to
  the catalog, "Later" closes the dialog without changing anything.
- **Renamed or moved:** files that were renamed or moved outside the app (for example in the file
  manager, including a renamed folder) are recognised by their identical content and listed under
  "Renamed or moved", ticked by default. Applying keeps the existing catalog entry with its tags,
  favourite, notes, print log and collections instead of creating a second, empty one; when a
  whole folder was renamed, the folder entry follows. A match is only made when it is unambiguous
  and the file is unchanged. Otherwise the file stays under "new" and "missing".
- **Same content as an existing model:** new files with the same content as a model already in
  the catalog are listed separately, not ticked by default. Adding one creates a second model with
  the same data. If you do not add it, it stays in the folder and the sync remembers it (by path and
  size): it is no longer offered or read again. It is offered again when the original is gone from
  the catalog or the file changes its size. With copies listed, "Apply changes" also works with
  nothing ticked; that is how you decline them. In the settings, "Sync with disk" shows
  "N remembered copies" with "Show …" (the list, with the model each is a copy of) and "Offer remembered
  copies again" (all are offered again at the next sync). "How are copies recognised?" explains the detection.
- **Select all / None:** every entry has its own checkbox. "Select all" and "None" tick or untick
  all entries of the lists of new files and of files with the same content as an existing model.
- **Files in the trash:** a new file whose path is still held by the [trash](#the-trash) is
  skipped. A notice counts these files: restore them there, or empty the trash, and sync again.
  The dialog also opens when this is the only finding.
- **Missing files are kept by default.** Their entries stay in the catalog and still show up in the
  catalog check (Settings → Maintenance → Check the catalog). To remove them, tick "Remove missing files from the
  catalog"; the button then offers "Apply changes" (with new files) or "Remove" (only missing
  files). Removed entries go to the [trash](#the-trash), so you can still restore them;
  notes, tags and usage are lost once they are deleted permanently from there. Folders that no
  longer exist on disk are only reported ("N missing folders", marked "missing on disk" in the
  folder tree); with this option ticked, the folder entry is removed together with its missing
  models (into the trash).
- **Nothing to apply:** if there are no new files or folders and you have not ticked the removal
  option, the dialog only offers "Close".
- **Folders that cannot be read** are listed with their paths ("N folders could not be read"); the
  rest is still compared. **Files that cannot be read** are skipped and shown with their paths
  after applying ("N files could not be read"); all readable files are imported anyway.
- **Unreachable catalog folder** (for example a network drive or USB drive that is not connected,
  or an empty or unmounted folder): the sync stops with "A catalog folder is unreachable. Please
  check the connection. Remove the folder from the catalog or reconnect it." and the path, and
  the catalog stays unchanged. Files on such a folder are never treated as missing. "Try again"
  repeats the check. Other messages: "The catalog has changed. Please scan again." (something
  changed between preview and applying), "A path has changed. Please scan again.", "A file could
  not be imported. The catalog is unchanged." and "The sync failed. Please try again."
- **After applying,** a notice sums up "N new files · N new folders · N files removed", and the new
  entries are briefly highlighted.

**Sync at start:** under Settings → Catalog → Sync the catalog folder, the switch "Sync catalog folders at start" lets the
app check your catalog folders in the background when it starts. A notice appears only when
something changed ("Found at start: …"); otherwise nothing happens. With large catalogs or network
drives this can take a while. The second switch, "Take over new files and detected renames automatically", takes over new
files and detected renames at start without asking. It only works together with "Sync catalog folders at start",
never removes anything from the catalog and never adds files with the same content as an existing
model; you decide those in the sync dialog (F5).

![Dialog "Sync with disk" with new and missing files](bilder/en/40-festplatten-abgleich-dialog.png)

## Viewing a model in detail

Double-clicking a model opens the full detail page:

![Model detail page](bilder/en/04-modell-detailseite.png)

Top right in the preview area, you switch between the **3D view** (free rotation by dragging with
the mouse, plus auto-rotation and 15°-step buttons) and the stored **image** — which of the two
is shown by default is set in Settings under "Model preview". On the right you'll find all
metadata (dimensions, volume, estimated weight, material, file size, import date, creator),
followed by a **source** field (e.g. a link to the model's origin page) and your hashtags, with
the option to add or remove more. If the file has already been sliced in OrcaSlicer or Bambu
Studio, the app reads the real filament weight straight from the slicer's metadata instead of
only roughly estimating it — including a breakdown per print plate and filament, plus an
estimated material-cost total if matching spools are on record in the Material Manager. The
"Rescan metadata" button re-fetches these values later on, in case you sliced an already
cataloged file after the fact. For 3MF files, the card
[Print data from the file](#print-data-from-the-file) collects these values together with the
print time, target printer, bed type, layer height and nozzle.

For models downloaded from Makerworld, the metadata also lists the **Platform**, the **Model ID**
and the **Profile ID**. The app reads them from the 3MF file; nothing is shown for files without a
platform. For models that are already in the catalog, "Rescan metadata" fills them in.

At the bottom left you can mark the model as **printed** and add it to the **queue**. The **heart**
marks it as a favorite; you find all favorites under "Tools → Favorites".

Use "Previous model" and "Next model", or the Left/Right arrow keys outside input fields,
to move through the current model order. The position is shown beside the buttons. If edits
are pending, choose "Keep editing" or "Discard and switch" before changing models.

The 3D preview offers "File colors" when color data is available, or "Single color".
Color data are standard 3MF materials or, for Bambu Studio and OrcaSlicer projects, the filament
of each part and painted areas; a subdivided painted triangle shows its main color. If a file has
colors the preview cannot show, the 3D view says so in a short note.
The legend explains the file colors. For multi-plate 3MF files from Bambu Studio, OrcaSlicer or
Creality Print, the plate bar below the preview reads "All", previous arrow, plate numbers, next
arrow. Pointing at a number shows "Plate n" and the plate's name. Selecting a plate fits it into
view and limits the legend to that plate; the Left/Right arrow keys step through the plates while
the bar has focus, and at the first or last plate the arrow turns grey. With more than 12 plates
the numbers are replaced by a counter such as "3 / 14" with the plate name.

![3D preview with plate bar](bilder/en/35-platten-leiste.png)

"Show in file manager" reveals the file from the detail page, detail panel or card context menu.
On macOS it reads "Show in Finder", on Windows "Show in Explorer".

If the 3D preview cannot be shown, a card in the preview area explains why instead of leaving it
empty (the stored image stays visible behind it when there is one):

- **"The file was not found"** — check its location or remove the entry from the catalog. The card
  shows the path and offers "Open in file manager" and "Remove from catalog".
- **"The file cannot be read"** — it is damaged, locked or has no displayable geometry; check
  whether another program has it open. The card offers "Open in slicer".
- **"The model is too large for the 3D view"** — it exceeds the app's limits (for example binary
  STL files with more than 6 million triangles, ASCII STL files over 256 MiB, OBJ files over
  128 MiB, or 3MF models over 6 million triangles). Use the preview image or open it in your
  slicer.
- **"The 3D view is not supported on this computer"** — WebGL is unavailable. Use the preview image
  or open the file in your slicer.
- A file type without a 3D preview shows "This file type has no 3D preview". For unexpected
  errors the card also offers "Report problem".

![3D error card "The file was not found"](bilder/en/45-3d-fehlerkarte.png)

### License and usage

Each model can carry a **license**. In the detail panel and on the detail page, the "License"
section has a drop-down. Its choices are "Not set", the Creative Commons presets (CC BY, CC BY-SA,
CC BY-NC, CC BY-NC-SA, CC BY-ND, CC BY-NC-ND, CC0), "Personal use only", "Commercial use allowed /
license purchased", "Own design" and "Other…". "Other…" opens a free text field "License text"
(up to 200 characters). "Save license" stores it; on the detail page, a changed, unsaved license
counts as an unsaved change and asks before "Next model" discards it.

![License section of a model](bilder/en/41-lizenz.png)

From the license, the app derives a **usage** badge: "Commercial use allowed" (CC BY, CC BY-SA, CC
BY-ND, CC0, "Commercial use allowed / license purchased" and "Own design"), "Private use only" (CC
BY-NC, CC BY-NC-SA, CC BY-NC-ND and "Personal use only") or "Not specified" (nothing set, or a free
text). The badge appears on grid cards and list rows — not for "Not specified" — and, including
"Not specified", next to the license field. Use the **Usage** filter to narrow the catalog (see
[Browsing and organizing your catalog](#browsing-and-organizing-your-catalog)).

To set the license of several models at once, select them and use "Set license" in the action bar
of the multi-selection (see [Quick actions](#quick-actions-context-menu-and-multi-select)). It
opens the same drop-down and applies the choice to all selected models. Existing tags are not
changed.

### Creator

Each model has a **creator** (the author or maker). At the first import it is taken from the `Designer` entry of a 3MF file; STL, OBJ and STEP files usually have none. You can set or change it by hand:

- **Detail page:** the text field "Creator" with "Save creator". Leave the field empty to remove the creator. Unsaved text counts as an unsaved change and asks before "Next model" discards it.
- **Several models:** select them and use "Set creator" in the "More" menu of the selection bar, or in the right-click menu under "Organize". The text applies to all selected models; an empty text removes the creator of all of them.
- **Bundle cards:** "Set creator" in the right-click menu of a bundle card and "Set creator for all …" in the bundle panel apply to every member (or to the whole selection when the card is ticked).

The text is cleaned when it is saved: line breaks and control characters become blanks, repeated blanks collapse and the ends are trimmed; at most 200 characters. A value you set (or cleared) by hand is never overwritten: "Rescan metadata", a rescan of the file or a restored backup leave it alone, and only the first import of a file fills the field from the 3MF. Values already read from files stay as they are, and the search box still looks at the creator. In the web version the same works while writing is allowed. The **Creator** filter in the filter bar is described under [Browsing and organizing your catalog](#browsing-and-organizing-your-catalog).

### Print bed

Multi-plate 3MF files are checked **per plate** when all objects have a readable plate assignment.
All plates must fit the selected printer. The size row shows the largest plate by bounding-box volume;
the overall workspace size includes the distance between plates and is not meaningful for this check.
For older entries, use **Rescan metadata**, or select the files and choose **Read print data** in **More**.
Until reread, entries with several plates and missing plate dimensions stay visible in the filter when
only their overall size is too large (fit unknown). Missing or incomplete assignments use this same fallback.
The automatic unread-only action does not select previously read entries solely for missing plate dimensions.

For every printer of the Printer Manager that has a build volume entered (Printer Manager →
"Edit" → "Build volume X × Y × Z"), the detail panel and the detail page show under "Print bed"
whether the model fits. The line "Model" gives the size of the model. Each printer is marked "fits"
or "does not fit"; for a model that does not fit, the excess is named, for example "12 mm too
wide", "too deep" or "too tall". If the size of the model is not known, the entry reads "size
unknown". The check allows the model to be turned on the plate, so width and depth may swap; the
height stays the height. Printers without a build volume are not listed. The filter "Fits on" in
the filter bar uses the same check (see
[Browsing and organizing your catalog](#browsing-and-organizing-your-catalog)).

### Companion files

Under "Companion files" in the detail panel and on the detail page, you can attach pictures, PDFs
and text files to a model, for example assembly instructions or print notes.

- **Add:** "Add …" opens a file dialog. When you import an archive, companion files in it are
  assigned to their model automatically (see [Extracting archives](#extracting-archives)).
- **Show and open:** pictures appear as thumbnails; a click shows an enlarged view. PDF and text
  files open with your default program via "Open". Each entry also has a menu ("More actions for
  …") with "Show in file manager" and "Remove". A file that was deleted outside the app is marked
  "File missing".
- **Where they live:** companion files are stored in a folder `Name_extras` next to the model file
  and go to the trash together with the model.
- **Removed by mistake:** a removed companion file stays in the app trash for 7 days. Restore it
  from the notice or from the "Removed (N)" list of the model with "Restore".
- **Docker:** inside the container, "Open" cannot start a program. The app says so and asks you to
  open the file on the Docker host.

### Print data from the file

For a 3MF file the detail page and the detail panel show a card **"Print data (from slicer)"**.
All values come from the file itself; the app estimates nothing here. For a sliced file the card
lists, per plate, the weight and the material with the filament usage, the print time where the
file states it, and the total of all plates (with several plates, the plate bar or the plate
buttons choose which plate the panel shows). Below, the shared settings are listed: **target
printer**, **bed type**, **layer height** and **nozzle diameter**. **Bed temperature** and
**nozzle temperature** appear only where the file gives them; the file kinds supported so far
(Bambu Studio, OrcaSlicer and Creality Print) contain no temperatures, so these rows are not
filled for them. If values differ between plates, the card says "several".

A **dash** means that the value is not in the file; pointing at it shows "Not found in the file".
This is not an error. What the card shows depends on the file:

- **Print data present** — the values described above.
- **"No print data"** — a chip on the card. The file has no slicer results (such as print time or
  weight), for example a project that was saved without slicing. These appear only in an exported
  sliced file. If the file has project settings, the card still lists the target printer, bed type,
  layer height and nozzle under "Project settings", without print time and temperatures.
  This also applies to a PrusaSlicer project (saved without slicing): the card shows its printer
  model, layer height and nozzle; the bed type is not stated there and shows a dash. To read such
  files afterwards, use "Read missing print data" in the settings or select them and use
  "Read print data" in the "More" menu.
- **"No slicer print data recognised."** — the file has no slicer data the app knows.
- **"The slicer data of this file could not be read."** — the slicer data is there but damaged or
  unreadable.
- **"The print data of this file has not been read yet."** — the file was imported before this
  card existed. Use [Reading print data afterwards](#reading-print-data-afterwards).

### Plate overview

The **plate overview** lists every plate of a 3MF file with its name, the number of objects, the
print time and the weight. Open it with **"Plate overview"** on the print data card (detail page and
panel), from the right-click menu of a model, or from a card while a print data filter is active.
Show it as a **table** or as **tiles**; "Show preview" adds the picture of each plate. A **total**
row adds up the plates. Where a plate has no value, the cell shows a dash, never 0, and a total over
incomplete plates reads "at least …" with a note. Name, time and weight come from the catalog; the
object count and the pictures are read from the file when the dialog opens. If the file is no longer
at its place, those two stay empty and the dialog says so. The number of objects counts the object
placements on the plate, so copies of one object count several times.

### Reading print data afterwards

Files that are already in the catalog are not read again automatically. There are three ways to
read the print data afterwards; the files themselves are never changed:

- **One model:** on the detail page, "Rescan metadata".
- **All unread 3MF files:** Settings → Catalog → Print data → **"Read missing print data"**. It reads every 3MF file that has not been read yet, whichever slicer made it; a file
  without print data still gives its project settings.
- **Selected models:** select them and choose **"Read print data"** in the "More" menu of the
  selection bar. This reads every selected 3MF file again, whatever its state.

While it runs, the progress is shown as "File n of total". "Cancel" stops after the current file
("Stopping after the current file …"); the values already read are kept. When an import is
running, the read pauses ("Paused: an import is running.") and goes on afterwards. At the end you
see how many files were read and how many could not be read. Only one read runs at a time. If you
slice an already cataloged file again later, "Rescan metadata" updates it.

### Filament usage is missing

On the detail page of a 3MF file, a box "Filament usage" with the hint "No usage given." appears
when the file contains no slicer data and its print data has not been read. (A file that was read
and has no print data shows the chip "No print data" on the card
[Print data from the file](#print-data-from-the-file) instead.) The app then does not know how much
filament the model needs, so it shows no usage. This is not an error of the app. Without usage data,
[Is there enough filament?](#is-there-enough-filament) stays "unclear".

It happens with 3MF files that were not exported from a slicer as a sliced plate, for example a
file downloaded directly from a model page. Only 3MF files can carry slicer data, so the hint does
not appear for STL, OBJ or STEP files.

To get the usage, open the file in your slicer (for example Bambu Studio or OrcaSlicer), slice the
plate and export it as a sliced plate, that is a 3MF with slicer data. The detail page then shows
the real usage. For a file that is already in the catalog, "Rescan metadata" re-reads the values.

### G-code and resin files

Besides models, the catalog can hold files that were already sliced. **G-code** (`.gcode`, `.bgcode`) and **resin**
files (`.ctb`, `.cbddlp`, `.goo`, `.pwmx`, `.pwms`, `.sl1`) are added one by one (Import → Files, or drag and drop). A
folder, archive or source-folder run never takes them in by itself. Project files of resin slicers (`.lys`,
`.chitubox`, `.voxl`) are not accepted.

- **G-code** entries show a "G-Code" or "bgcode" badge, the embedded preview picture (otherwise "No preview") and, in the
  detail view and panel, the card **Print data (from slicer)** instead of the 3D viewer: print time, filament use
  per filament, layer height, nozzle, temperatures, filament types and colors, target printer, slicer and version. The app only
  reads what the slicer wrote into the file (the first and last 256 KiB of a text file) and never calculates anything: missing
  values and placeholders stay unknown, a file without a slicer line says "No print data recognised", and a damaged binary file
  is marked as unreadable. "Rescan metadata" (or Settings → Catalog → Print data) reads entries added
  earlier. "Is there enough filament?" works on a G-code file like on a 3MF; if only lengths are stated (CuraEngine), there
  is no weight, cost or check. There is no "Open in slicer" and no 3D snapshot for G-code.
- **Resin** entries are only catalogued: name, size, folder, tags, notes and trash work as usual, the ending (CTB, GOO …)
  is shown as a badge, and nothing of the content is read. The filter bar offers "File type: Resin" as soon as such files exist.
  In the web version these files can be uploaded; an `.sl1` must be a ZIP container, and none of them is ever opened or unpacked.

### Dropping onto a folder

Files and folders dragged from the file manager onto a folder in the sidebar are moved into that folder (like "Import →
Files"); a dropped folder becomes a subfolder with its structure. The folder under the pointer is framed and says where the
files go. The catalog folder itself and a missing folder are no targets: nothing is imported, and a message says why. Dropped
beside the tree, files stay where they are, as before.

### Saving a model as STL

3MF, OBJ and STEP models can be saved as a binary **STL** from the context menu, the detail page and the detail panel (not for STL
files, not in the web version). For a 3MF with several plates you choose everything or one plate. STL stores neither colors nor
materials, and positions follow the build plate. An existing file is never overwritten.

#### Parts of a STEP file

If a STEP file holds several bodies, its viewer (detail page) shows a collapsible **Parts** list in the picture. A checkbox shows or
hides a part, hovering or focusing a row tints the part, the name selects it and shows its size. **Show all** undoes all hiding.
The arrow keys move between the checkboxes. Below the list you can save the chosen part, the shown parts, or **each part as its
own file** (you pick a folder; the files are called `<name>_Teil<N>.stl`, nothing is overwritten). More than 256 bodies are
merged into one last part "Further parts". A file with one body shows no list.

### More companion formats

Besides pictures, PDF and text, a model can keep FreeCAD (`.fcstd`), Fusion (`.f3d`), OpenSCAD (`.scad`), DXF, CSV, Word (`.docx`) and OpenDocument
text (`.odt`) files as [companion files](#companion-files). They are stored and handed back, never opened by the program: the app
offers "Show in file manager" instead of "Open".

### What do you print with?

In Settings → General → Printing method you choose **Filament**, **Resin** or **Both** (the default). A new installation asks once on first start;
an existing one only shows a small notice and keeps showing everything until you choose. With "Filament" the resin switch and resin
printers are hidden; with "Resin" the stock shows resin only, and the filament check and cost estimate are hidden. Nothing is deleted:
hidden data returns when you change the choice. The browser version shows the choice but changes it only in the desktop app.

## Quick actions: context menu and multi-select

Right-clicking a model opens a context menu with the most important actions:

![Context menu](bilder/en/05-kontextmenu.png)

Use "Rename" to change the file name right in the context menu — the file extension is shown
fixed and can't be typed away. If the new name moves the model out of the visible area
under the default name sort, the view scrolls to it automatically.

To edit several models at once, select them via the checkboxes at the top left of each tile (or
"Select all"). An action bar appears, letting you add the whole selection to the queue or a
collection, add or remove a tag ("Add tag" / "Remove tag" — the latter shows a dropdown listing
every tag present in the selection), mark it printed/not printed, or delete it together. With a
multi-selection active, the Delete/Backspace key also opens the delete confirmation directly:

![Multi-select with action bar](bilder/en/06-mehrfachauswahl.png)

The selection bar is always visible and no longer hidden by the detail panel. Its actions are
grouped by purpose ("Selection", "Edit", "File away"), and rarely used ones are in the "More" menu:
"Set license", "Set creator", "Not printed", "Rename with date …", "Read print data" and "Remove from catalog". "Move …" moves the
selection to a folder (see [Moving models and managing folders](#moving-models-and-managing-folders)).
Screen readers announce the number of selected models.

Several bundles, also mixed with single files, move together in one step: tick their cards, then use "Move …" in the selection bar, F6, or "Move to …" in the right-click menu of a ticked bundle card (the menu then says it applies to all ticked models). Files that cannot move (for example a name already taken in the target) stay where they are, and the message reports both numbers. A bundle card that is not ticked still moves only its own members.

"Add to collection", "Set license" and "Set creator" work the same way on bundle cards: in the selection bar for ticked cards and in the right-click menu of a bundle card. They apply to every file of the bundle (the collection then holds the single files) or, when the card is ticked, to the whole selection.

In the list view every folder section has a box in its header row ("Select all in this folder"). It marks all models of that section, not those of its subfolders; a second click clears them again, and a partial selection shows the box half filled. There is no extra question when marking.

### Rename with date

"More → Rename with date …" in the selection bar adds a date prefix (`YYYY-MM-DD_HH-MM_`) to the
file names of the selected models. Under "Date" you choose the source: "File modified date"
(default) or "Import date". A preview lists every old and new name first; nothing is renamed before
you confirm with "Rename N files". Files are renamed on disk and in the catalog together. Programs
that know the old name will no longer find the files.

Some files are skipped, each with its reason in the preview: they already have a date, the target
name is taken, the file is missing on disk, it is in the trash, it is outside the catalog folders,
the new name would be too long, no date is available, or the name or location is not allowed.
If renaming fails for one file, the others are still renamed; the notice reports how many files
were renamed and how many failed. At most 5000 models can be renamed at once; with a larger selection
the dialog asks you to select fewer.

### Remove from catalog

Use **Remove from catalog** in a model's context menu or in the selection bar to remove
catalog entries. The confirmation names the model or shows the number of selected models.
Confirm with **Remove**. The files on disk stay unchanged and are never moved. The entries wait
in the trash for 7 days (without a file copy) and can be brought back with **Undo** in the notice,
with **Restore** or with **Restore all**, including tags, collections, print log and bundle
membership. In the trash such an entry says that its file still lies on disk; **Permanently drop
from the catalog** and the 7-day clean-up only remove the catalog entry, never the file. Adding
the same file again also restores the entry, as long as the file is unchanged (same content hash);
an entry without a stored hash or a file with other content is reported as a duplicate by path.

Right-click a folder and choose **Remove from catalog** to remove it and its catalog subtree.
The confirmation shows the folder name, the number of subfolders (excluding the selected folder),
and the number of models in the whole subtree (excluding trash entries). The models go to the trash
like above (**Undo** brings the folder back with them). Folders and files on disk stay unchanged.
Existing trash entries are kept. On the web server, removing a folder is final; **Reset catalog**
is final too.

After the 7 days (or **Permanently drop**) the entry is gone: tags, collections and print log of the
removed models are lost then. As a safety net, the desktop app backs up the whole catalog automatically before it removes 20 or more
models at once (models, a selection or a folder). Afterwards a notice names the backup file; it
lies in the folder `update-backups` next to the catalog database, and the newest three of these
backups are kept. Restore it under Settings → Maintenance with "Restore catalog from backup …".
If the backup cannot be written (no space, no permission), nothing is removed and a message says
why.

![Remove a folder from the catalog](bilder/en/31-aus-katalog-entfernen.png)

Removing the catalog location folder or one of its ancestors in the catalog is refused. The
message reads:

> This is the catalog location. To empty it, use “Reset catalog” in Settings.

### Bundling models

A **bundle** groups models that belong together, for example the same model for a 0.4 mm and a
0.6 mm nozzle, or the parts of a multi-part project. Bundling only changes the catalog: **no file is
moved, renamed or deleted.** A bundle has 2 to 200 models, a name (up to 120 characters) and a
**kind**:

- **Variants** — alternatives of the same model, for example 3MF and STL or two nozzle sizes.
- **Parts** — parts that are printed or assembled together.

Select two or more models and choose **Bundle …** in the context menu. In the dialog you set the
name and kind, reorder the models (drag, or the arrow keys) and give each an optional label of up to
60 characters, such as "0.4 mm nozzle". Position 1 is the **title model**: it supplies the preview
image and the sort value of the bundle. A model can be in one bundle at a time; if you add it to
another one, the dialog tells you which bundle it leaves and dissolves a bundle that would drop below 2
models.

In the catalog, a bundle appears as one card with a count ("3 variants", "2 of 5 parts printed") and can
be expanded to show its members. The switch **Show bundles as one card** (on by default) turns this
off, so every model appears on its own with a "Part of …" note. Actions on a bundle (mark all as
printed, add all to the queue, favorite all) apply to all its members.

On the desktop, **Ctrl+click** (**Cmd+click** on macOS) adds or removes a part in the side panel
or on the detail page. **Space** toggles the focused part. Choose **Open selection in slicer (n)**
to open the marked files together. A plain click or **Enter** clears the selection and opens the
part in the catalog. Closing the panel or switching bundles also clears the selection.

- **Edit** changes name, kind, order and labels; **Add to bundle …** appends models; **Remove from
  bundle** takes one model out (the file stays).
- **Dissolve bundle** keeps all files in the catalog; the bundle's name, kind, order and labels are lost,
  but **Undo** brings the bundle back, including members that are in the trash at that moment. A model
  whose file was deleted for good in the meantime, or that joined another bundle, cannot come back; the
  notice tells you how many.
- **Delete …** asks whether to only dissolve the bundle or to also move all its models to the app trash.
  A model in the trash stays a member of its bundle and shows "was part of bundle …"; restoring it
  brings it back. Deleting it permanently removes it from the bundle, and a bundle left with fewer than
  2 models disappears.

**Bundle suggestions** (Tools in the sidebar) list groups that look related: the same platform model ID
with different profiles, or similar names in the same folder. The program **never bundles on its own**.
You tick what you want, check the kind and choose "Bundle selected". "Don't suggest" hides a whole group
for good ("Suggest again" brings it back); a dismissible note after an import tells you about new suggestions and can be switched off.

## Collections

Collections are a third organizational mechanism alongside folders and tags: you explicitly
group several models into a project, with a manually definable order (drag & drop). Create a new
collection via "+ New collection" in the sidebar and populate it via multi-select. Clicking a
collection in the sidebar filters the catalog down to its models:

![Collection "Christmas Market Project"](bilder/en/07-sammlungen.png)

Right-click a collection in the sidebar to choose "Rename" or "Delete". Drag models onto a
collection to add them. The back button leaves the collections gallery.

In a model's detail view the "Collections" row lists the collections the model is in. Click a name to open that collection. The row is read-only (nothing is removed there) and missing when the model is in no collection.

## Tools in the sidebar

At the bottom of the sidebar, the **Tools** section bundles several helpers, each with a count.
Click its heading to collapse it.

![Tools with the "Favorites" view active](bilder/en/23-werkzeuge.png)

- **Print Queue** — models you plan to print next. Collapsible and sortable via drag & drop;
  clicking an entry shows the model. An icon per entry tells you whether your filament is enough
  (see [Is there enough filament?](#is-there-enough-filament)). Marking a model as printed automatically removes
  it from the queue.
- **Recently viewed** — the 20 most recently opened models, newest first.
- **Recently added** — everything imported in the last 7 days.
- **Favorites** — all models you marked with the heart, sorted alphabetically.
- **Duplicates** — models with identical file content, shown as groups. In each group you choose
  the entry to keep (the oldest by default; "Keep the oldest of each" and "Keep the newest of
  each" set all groups at once); exactly one entry always stays. "Remove deselected …" asks first and
  then puts the others in the app trash (7 days, restorable). Tags and print log of the removed
  models are **not** transferred to the kept one. The view shows all models of the catalog and
  ignores the filters of the catalog view; files that are only on disk are not part of it. Entries
  whose file is missing are covered by the cleanup suggestions.
- **Cleanup suggestions** — checks the catalog for missing files and duplicates.

A selected view appears as a filter chip at the top and can be combined with folders, tags and
search (the Duplicates view is the exception: it has its own page without the filter bar; click "Duplicates" in the sidebar again to leave it). Clicking the view again or the ✕ on the chip removes it. Printer Manager, Material Manager and trash are
still reached via the icons in the left rail.

In the model splitter you divide, fit, paint and check a model; see [The model splitter](#the-model-splitter).

## The model splitter

The **model splitter** divides a model into printable parts: along planes, by colour, or so that every part fits your print bed, if you like with connectors (pegs, dowels, ridges) so that the printed parts can be put together. It can also paint a 3MF model in several colours and check and repair a damaged mesh. It works on **one model at a time**, and **the original file is never changed**: the result always comes out as new files.

The splitter is part of the desktop app (and of the desktop container). The browser version has no splitter. You open it with the **Model splitter** icon in the left rail, or in the catalog with **Open in splitter** in a model's context menu. The splitter works with 3MF and STL files.

### Opening the splitter and overview

If you come via the rail, the splitter first asks **Which model do you want to split?**. A click there (or **Change model** later) opens the window **Choose a model**, which you can move and resize:

- **Left:** the folders of your catalog with the number of 3MF and STL models. In a narrow window a button above the list opens them.
- **Middle:** the files of the folder, with **Include subfolders** and a choice of order. The search at the top always looks through the whole catalog, shows the folder of each hit and lists parts saved from an earlier split last.
- **Right:** a large preview you can turn (**3D view**) or the picture of the model, with dimensions, objects, build plates and file size.

A click or the arrow keys only show a model. **Use model**, a double click or Enter takes it; Escape closes the window. You can drag the borders between the columns, or focus them with Tab and move them with the left and right arrow keys. The window remembers its size, the columns, the order and the last folder. If your system cannot open a second window, the same view appears as a dialog in the app that you move by its header.

After you have chosen, or with **Open in splitter** in the catalog, the model is loaded right away. A large model can take up to a minute to load; the window says so.

<!-- Screenshot needed: bilder/en/46-splitter-overview.png (the splitter with a model, tool tiles and sidebar; evidence: vmtest-0210-ki/belege-kubuntu-kde/35-quader-geoeffnet.png, belege-ubuntu-gnome/g23-wo-teilen.png) -->

The window has two parts:

- **The 3D view** takes almost the whole area. A small view toolbar switches the view between **3D**, **Top**, **Front** and **Side**. With the arrows at the top left you **Undo** and **Redo** your last setting steps. A dashed outline shows the print bed of the chosen printer under the model.
- **The sidebar on the right** holds all controls, top to bottom:
  - **Loaded model**: name, size and triangles of the model, and **Change model**.
  - The card **Where to split?**, and with several figures in the file the list **Figures** (see below).
  - The **Tools** as tiles that are always visible: **Straight cut**, **Separate by colour**, **Fit to printer**, **Connectors**, **Check & repair** and **Paint**. A tool that cannot be used right now is greyed out and says why.
  - The settings of the chosen tool; values you rarely need are under **Advanced**.
  - At the bottom the main button of the tool: **Split**, **Place connectors**, **Check model** or **Apply painting**.

For the chosen tool a short hint is shown, for example "Drag the plane by its arrow or set its position in the settings." When the calculation is running, a progress bar shows the stage ("Preparing the model", "Reading the model", "Cutting the model", "Writing the parts"), and **Cancel computation** stops it.

When the result is ready, the sidebar changes to the parts list with **Save parts to the catalog**, **Export …** and, after a straight cut, **Add connectors**. See [Saving the result](#saving-the-result).

### Where to split?

At the top of the splitter's sidebar, the card **Where to split?** measures the model and says whether it fits the print bed of the printer chosen in the splitter. The header shows the result in one line ("Fits the print bed", or "Does not fit · 3 cuts needed"); click it to open the details. It opens by itself when the model does not fit, and it remembers your own choice for all models. The details show size, bodies, triangles and filaments, and, if the model does not fit, how many millimetres are still missing in the best position (upright or turned). It then suggests evenly spaced cutting planes per axis. Each axis has a checkbox, so you can leave one out; the preview shows the planes that are ticked. **Use planes** enters them in the tool "Straight cut", where you can still move them; nothing is split until you press "Split". With several figures in a file, only the chosen figures count. The suggestion is computed from the sizes alone, without AI. If measuring fails, the card offers "Try again" and everything else keeps working.

### Straight cut

**Straight cut** divides the model with one or more planes. Every plane cuts the whole model; each plane can double the number of parts. Up to 16 planes are possible.

1. Choose **Straight cut**. A first plane is already set.
2. Set the **Axis** (X, Y or Z (height)) and the **Position** with the slider or as a number in millimetres. **Middle** moves the plane to the middle of the figure. Under the position the splitter shows the range of the model ("Model from … to … mm").
3. Alternatively, **drag the plane in the 3D view by its arrow**. The arrow keys move it by 1 mm, with Shift by 10 mm. Dragging next to the arrow turns the view.
4. **Add plane** adds another plane; each plane in the list can be removed again. A plane outside the model cuts nothing and is marked.
5. Press **Split**.

<!-- Screenshot needed: bilder/en/47-splitter-straight-cut.png (plane with arrow, parts A and B, settings; evidence: vmtest-splitter-0210/belege/kubuntu-kde-2-gerader-schnitt.png, ubuntu-gnome-2-gerader-schnitt.png) -->

In the preview, part **A** lies in the direction of the arrow and part **B** on the other side; **Pull the parts apart in the preview** moves them apart for a better look. With many planes the preview shows only the planes, not the parts.

Further settings:

- **Angled cut**: normally the plane is square to the axis. Here you tilt it by **Tilt** (at most 80°) and choose with **Tilt towards** the direction; **Make square** resets it.
- **Limit the cut face**: normally a plane cuts the whole model. Here you limit it to a **Rectangle** (width, height, centre X and Y, rotation) or a **Circle** (radius, centre X and Y), all in mm; **Unlimited** is the default and cuts as before. Only what lies inside that face above the plane is cut off; the orange plane in the preview shrinks to the face. Centre X and Y are measured on the plane from the plane's middle, and the form says which model direction X and Y point to. The setting belongs to one plane. With **Cut only fully enclosed parts** off, parts that reach over the edge of the face are cut straight along that edge too; switched on, they stay uncut, and the splitter tells you how many cross sections were left out so that you can enlarge or move the face. The block only appears when the model splitter program supports it; an older version never sees it. **Handles in the preview:** while the face is limited, the preview shows grab points on it. Drag the middle one to move the face, an edge or corner of a rectangle to change width and height (always symmetric about the centre, like the fields), the round handle at the edge of a circle to change the radius, and the handle on the stalk above a rectangle to turn it. The camera stays still while you drag, and the fields in the panel follow (and the handles follow the fields). With the keyboard use the fields; the arrow keys keep moving the plane. The preview of the parts divides along the face as well: part A is what lies above the plane inside the face, part B is the rest. With **Cut only fully enclosed parts** the preview is an approximation: a section that touches the edge of the face stays with the rest, together with everything above the plane inside the bounding box of that section, which can differ from the exact parts of the real cut. The preview divides along at most four limited faces at once.
- **Close the cut faces** (on by default): both parts are then closed and printable.
- **Keep**: **Both parts**, **Only A** or **Only B**.

### Fit to printer

**Fit to printer** divides a model that is too large into pieces that fit the print bed. The printer comes from the [Printer Manager](#printers--ams); its bed dimensions (width, depth, height) must be entered there, round beds and keep-out zones are taken into account.

1. Choose **Fit to printer** and pick your **Printer**. If the model fits already, the splitter says so ("No cut needed").
2. Set the **Edge margin** (0 to 20 mm) and the **Gap between parts** (parts on one plate always stay at least 1 mm apart, even at 0 mm).
3. **Orientation**: **Lay freely** (the splitter turns parts as it likes so that they fit) or **Keep upright**.
4. **Show plan** shows the planned parts before anything is cut, either **In the model** or **On the bed**, with the number of **Build plates**. Parts that fit only tilted or on edge are marked "not flat"; all others lie flat on their largest face. If not all parts fit, the splitter says so and does not run: change the printer or the orientation.
5. Press **Split**.

<!-- Screenshot needed: bilder/en/48-splitter-fit.png (plan on the model with printer choice; evidence: /mnt/claude/projekte/3mf-planung/screens-splitter-fit-flat/, not in the two evidence folders of 07.12.) -->

With the checkbox **Add connectors automatically** the splitter sets connectors on all cut faces in the same run (kind and fit as in [Connectors](#connectors), size from the cut faces) and then lays the parts on the print bed again. Pegs and ridges never point into the bed. The plan summary reads, for example, "4 parts, 6 connectors". A plan that does not work with connectors (face too small, socket breaks through, a part no longer fits the bed) is reported before anything is cut.

### Connectors

Connectors hold the parts together after printing. They are put on the cut faces of a **straight cut**, so the tool **Connectors** is greyed out until you have made one. After **Fit to printer** it is not possible either, because the parts then lie one by one on the bed; make a straight cut first (or use "Add connectors automatically" there). The same step is reached with **Add connectors** under the result of a straight cut.

1. Choose **Connectors**. The preview shows dots where the connectors will sit on the cut faces, and a face that is too small is reported at once ("This does not fit: …").
2. **Kind of connection**:
   - **Peg on the part**: fixed to one part, fits into a hole in the other.
   - **Loose dowel**: a small part of its own that fits into holes in both parts.
   - **Ridge with groove**: runs along the edge of the cut face and lines the parts up. With the tick "Add a ridge around the edge as well" it can be combined with pegs.
3. **Fit**: **Loose** (0.3 mm gap), **Normal** (0.2 mm) or **Tight** (0.1 mm). This is only a starting value: print a small test piece before a large part.
4. The size is taken from the cut faces automatically ("Size set automatically"). Under **Advanced** you set **Own values**: shape (**Triangular prism**, **Cylinder**, **Cuboid**), size, engagement length per side, area per connector, wall around the socket, distance between sockets, and the fit tolerance per side and at the bottom. The count can be **Automatic by area** or a **Fixed count**, and you can choose which **Cut faces** get connectors.
5. **Direction**: **Straight** (the peg stands square on the cut face) or **Tilted**, for thin parts that grow at a slant. The angle follows the part automatically ("Angle automatic") or is a **Fixed angle**. A tilted peg sticks out of the cut face: print the part so that the peg points up, otherwise it needs supports; a tilted dowel has slanted ends and is printed standing up. If connectors do not fit on a thin, slanted part, the splitter offers **Try tilted**.
6. Press **Place connectors**. The result contains all parts with their connectors and, with loose dowels, the dowels as separate parts.

<!-- Screenshot needed: bilder/en/49-splitter-connectors.png (kind tiles, fit, dots on the cut faces; evidence: vmtest-0210-ki/belege-kubuntu-kde/39-verbinder-gesetzt.png, 40-duebel-gesetzt.png, 48-leiste-schraeg-fest.png, 49-leiste-gesetzt.png, belege-ubuntu-gnome/g25-stift-verbinder.png) -->

### Separate by colour

**Separate by colour** divides a painted model at its colour borders into single-colour parts. It works only on models that carry a multicolour paint (for example painted in Bambu Studio or in the splitter's own [painting](#painting)); otherwise the splitter says "This model has no multicolour paint". The tool shows the **colour areas** per object and colour, how many of them are tiny, and an estimate of how many colour changes, minutes and grams of filament you save.

With an AMS or other multicolour printing you **do not need to separate**: the painted file prints as one part with colour changes. Separating pays off when you print every colour on its own and assemble the parts afterwards.

Choose under **Selection** whether you separate **All colours** or one filament, then the method:

- **Printable colour parts (colour layer with depth)**: the default. Every colour is cut out as a solid under its painted surface, the rest stays as the matching **base part**, without a gap. All areas of one colour go into one file and lie next to each other on the bed.
  - **Layer depth** is how deep the colour reaches into the model, **Smallest wall** is what must remain under it; where less would remain, the whole wall goes to the colour. As a rule of thumb for a 0.4 mm nozzle: 1.2 mm depth, 0.8 mm wall. With a Bambu Studio or Orca project the starting values follow the project.
  - **Clearance**: **Lateral clearance** and **Depth clearance** (0 to 1 mm each; 0 means no gap) enlarge the pockets in the base part so the colour parts fit in. Colour parts keep their size; thin walls can become weaker.
  - **Connection** between colour part and base: **Automatic**, **Pegs**, **Ribs**, **Internal rebate** or **None**. With pegs you set the diameter, the engagement depth and the peg clearance (0 mm is a press fit). With the internal rebate you set lip thickness, rebate width and axial rebate clearance; the colour part is inserted from inside and glued if needed, its retention and printability have to be checked on a real print.
  - **Merge tiny solids below** (volume), **Give tiny colour areas to their neighbour** and **Every colour island as its own file** tidy up very small pieces or split the result into more files.
- **Fill smoothly**: closes the cut faces smoothly, with **Inlay depth** and **Merge inverted parts**; tiny islands can take the neighbouring colour (**Give small colour islands the neighbouring colour**, **Smaller than** an area in mm²).
- **Interlock (key and socket)**: on flat faces between exactly two parts a key (**Key height**, **Clearance**) grows out of one part into a matching socket in the other. Faces that are too small or curved are filled smoothly. If the splitter in use does not offer this, the option is greyed out.
- **Join the parts with pins** goes on to the tool Connectors after separating, on the flat cut faces between two parts.

If the colour borders are jagged, **Smooth borders** (with **Strength**) evens them out before you separate.

<!-- Screenshot needed: bilder/en/50-splitter-colour.png (colour tool with method, depth and clearance; evidence: vmtest-splitter-0210/belege/kubuntu-kde-4-farbtrennung-mit-spiel.png, ubuntu-gnome-5b-farbtrennung-mit-spiel.png) -->

**Notes on the result.** The result lists the colour parts with weight, number of bodies and thinnest spot, and the **Notes on the result** say what needs attention, for example:

- **Glue**: parts without a mechanical hold should be glued in after printing (for example with cyanoacrylate or a two-part adhesive on the contact faces). Where the splitter could place no pegs, ribs or rebate on an island, the result says so ("Islands: 3 with pegs · 1 with rebates · 2 without a connection").
- A colour part with spots thinner than the smallest wall is marked; the note says whether the model itself is that thin there or whether the colour border causes it. In the second case it helps to end the paint at an edge instead of painting over it.
- If the clearance had to be left out for an object, those parts were split without clearance and keep their nominal size: **check the fit before printing**.
- Areas that could not be separated (holes or intersecting faces in the mesh) stay as they were and print in their main colour. Repair the model with [Check & repair](#check--repair) first.

Colour parts are named after their colour, for example "… – Colour 3 (red)", and the base part is called "base part".

### Painting

**Paint** paints a 3MF model in several colours directly on the model. It works on 3MF files only ("Painting works on 3MF files"; for an STL the tool says so). Applying creates a **new** 3MF painted for Bambu Studio and OrcaSlicer; the original stays unchanged.

1. Choose **Paint**. Pick a **Colour** (the colours of the model's filaments come first; **Add colour** adds one from the **Standard colours** or as **Own colour (hex)**, written #RRGGBB; **Edit colour** changes it; at most 16 colours).
2. Choose the **Paint mode**:
   - **Brush**: paints on the surface while the left mouse button is held. The mouse wheel over the model changes the **Brush size**, Shift makes finer steps.
   - **Colour fill**: a click recolours everything connected in the same colour; on an unpainted model that is the whole object (the panel then points to the smart fill).
   - **Fill area (smart)**: a click fills the surface up to sharp edges (**Edge angle**, 25° at the start; 20–30° separates roofs, towers and walls, smaller values follow curvature more closely). For small steps raise the angle; very high values also include neighbouring sides.
   - **Height range**: paints a horizontal band all around. A click on the model sets the height, or you set **Height (centre)** and **Thickness** and choose **Paint band**.
3. Outside the model the left button turns the view. **Paint steps** shows how many steps you made; **Undo**, **Redo** and **Undo everything** take them back. Keys: 1–9 colour, B brush, F fill, S smart, H height, Ctrl+Z undo, Ctrl+Shift+Z redo.
4. Press **Apply painting**. With a very large model the preview paints more coarsely; applying paints exactly on all triangles. If the applied painting differs from the preview, the result says so and shows the difference per colour.

<!-- Screenshot needed: bilder/en/51-splitter-paint.png (paint mode, colour palette and painted model; evidence in /mnt/claude/projekte/3mf-planung/screens-splitter-bemalen/ and screens-splitter-bemalen-fix/, not in the two evidence folders of 07.12.) -->

After applying you can save the painted file as it is (for multicolour printing) or press **Split by colours** to separate it into printable colour parts right away.

Slicer note: if the file has no slicer filament list, the splitter writes the colours into a new filament list of the file. **Bambu Studio does not take over this list from files made by other programs**: assign the colours to the filaments there once.  For PrusaSlicer filament colours see [Limits](#limits-of-the-model-splitter).

### Check & repair

**Check & repair** looks for holes and open edges in the original model and repairs them before you split. Press **Check model**. The verdict is one of three:

- green: "The model is fine. You can split it right away."
- yellow: "The model has minor issues (loose parts or self-intersections). Splitting usually still works; repairing is safer."
- red: "The model is not closed (… holes, … open edges). Splitting may fail. Repair it first."

**Repair and continue** repairs the model and goes on with the repaired one. Under **Details and options** you see **Holes**, **Open edges**, **Additional loose parts**, **Self-intersections** and whether the model is **Watertight**, and you can set the repair: **Fill holes**, **Remove small parts** (**Parts smaller than** a volume in mm³) and **Repair**; with **Keep triangles** (percent) and **Simplify** you reduce the number of triangles. Check, repair and simplify apply to the original model; the result is a new file again. After a cut, **Check parts** and **Repair part** do the same for a single part.

### Choosing figures

A file can hold several figures (for example several objects on several plates). The list **Figures** in the sidebar shows them with name, plate and the real triangle count of the file. **Only the chosen figures are worked on**: the result holds only their parts, the other figures stay unchanged in the original file. Click a figure in the 3D view to choose only it; with Ctrl or Shift it is added. **Choose all** chooses all; at least one figure always stays chosen. "Where to split?" follows the chosen figures. For a very large file it can be much faster to choose only one figure.

### Saving the result

Under the result you decide what happens with the parts. In the list of parts you can untick parts: **unticked parts are neither saved nor exported**.

- **Save parts to the catalog** opens the dialog **Save as a new file in the catalog**. The parts are written as new files and added to the catalog; the catalog always stores 3MF. The **File name** is suggested from the model and a suffix ("split", "adjusted" after a fit, "painted" after painting) and can be changed; with several parts **_Teil01**, **_Teil02**, … are appended; the same name is the object name of the part in the slicer's object list (a file with several objects names each "file name – former name"). The **Target folder** is the folder of the original file or another one you choose.
  - The splitter checks the name first and shows the files that will be **created**. A file that exists already is **not overwritten**, and the original is **never overwritten**: choose another name or use the suggestion.
  - **Group the original and the parts as a bundle** (on by default): in the catalog the original and the parts then share one **bundle card** (see [Bundling models](#bundling-models)); you can set the **Bundle name**. If the original already belongs to a bundle, the parts are added to it. Without a bundle the new files appear as models of their own next to the original. "Show in catalog" opens the saved files.
  - If you have made a straight cut without connectors, the splitter asks first: "No connectors yet – add connectors now?". Without pegs or a ridge the printed parts only rest on each other and have to be glued. Choose **Add connectors** or **Save anyway**.
- **Export …** opens **Export as a new file**. You choose the file format: **3MF** (one 3MF per part, opens in every slicer) or **STL** (one file per part, without colours). Nothing is added to the catalog.

**Open the saved parts together in the slicer.** Once the parts are saved to the catalog, the list **Saved parts** appears under the result:

- A click chooses one part, **Ctrl+click** (Mac: **Cmd+click**) adds or removes one, **Shift+click** chooses a range from the last part you clicked, **Ctrl+A** (Mac: **Cmd+A**) chooses all, **Esc** clears the choice. With the keyboard, the arrow keys, **Home** and **End** move, **Space** adds or removes the part in focus, and **Shift+arrow** extends the range. A chosen part is marked with a tick and the word "chosen", not by colour alone; the heading counts "2 of 5 chosen".
- **Open selection in slicer** sends the chosen parts to your default slicer; with nothing chosen the button reads **Open all parts in slicer** and sends all of them. The right-click menu (or the menu key) has the same entry; a right click on a part outside the choice chooses just that part first.
- How the slicer takes several files, and the question for more than five files, are described in [Opening models directly in your slicer](#opening-models-directly-in-your-slicer).
- **Parts that are not saved to the catalog yet cannot be opened.** Until you save them (or if you only exported them to a folder), the button stays disabled and says so. Saving stays your decision: nothing is saved for you.


If you leave the splitter with a result that is not saved, a dialog asks whether to **Save**, **Discard** or **Stay**; if a calculation is still running, you can **Cancel it and leave**.

<!-- Screenshot needed: bilder/en/52-splitter-save.png (the save dialog with file name, folder and bundle; evidence: vmtest-0210-ki/belege-kubuntu-kde/44-speichern-dialog-2.png, belege-ubuntu-gnome/g26-speichern-dialog.png) and bilder/en/53-splitter-bundle.png (the bundle card in the catalog; evidence: vmtest-splitter-0210/belege/kubuntu-kde-7-katalog-buendel.png) -->

### Messages and what they mean

- **Little free memory** (before the cut, Linux only): "for … triangles the splitter needs about … GB, … GB are free. The cut may stop." Close other programs, simplify the model or choose only one figure.
- **Not enough memory for this model**: the system ended the splitter while it worked. Same remedy: close other programs or add memory, simplify the model (fewer triangles) or choose one figure.
- **The model is too large for the splitter**: above a fixed number of triangles the splitter refuses the model. Reduce the triangles in your slicer or in a 3D program, save and open it again. For large models the preview is simplified; the cut itself uses the full resolution.
- **The model could not be loaded** or loading takes longer than a few minutes: try again; if that does not help, simplify the model.
- **The model could not be split**: the reason follows, for example holes or intersecting faces. Run **Check & repair** and try again.
- **Modifier volumes** of slicer projects (setting areas, support blockers or enforcers) are **not taken over**: the parts hold only the printable shape; the splitter says how many were left out. **Negative volumes** (for example recesses for magnets) are taken away from the model like the slicer does when printing. If one cannot be taken away, the message names it: apply it in the slicer with a boolean operation and save the project again, or export the model as STL.
- **Connector messages**, for example "The cut face is too small for the chosen connectors" or "A connector would come too close to another surface of the part": reduce size or number, or choose another kind.
- **Without a result preview**: if the 3D preview is not available (no WebGL), the splitter says so; cutting still works.

### Limits of the model splitter

Honestly, what the splitter does not do or has not been checked yet:

- **Slicer check outstanding.** The painted files and the colour parts have been opened and sliced with the Bambu Studio command line. Looking at them in the **graphical** Bambu Studio and OrcaSlicer is still outstanding, and no printed test of the pegs, ribs and internal rebates exists yet. Check the fit with a small test piece before you print a large part.
- **Bambu Studio does not take over the filament list** that the splitter writes into files made by other programs. Assign the colours to the filaments there once.
- **PrusaSlicer filament colours**: painting writes the paint, but not the filament colours for PrusaSlicer; assign them in the slicer.
- **Painting works on 3MF only**, not on STL files. There is no eraser and no "paint only over this colour" yet.
- **Colour parts and connectors are not everywhere possible**: roof-like faces cannot be joined permanently up to the edge of the model (the splitter advises gluing); interlocking makes one key per flat face and only between exactly two parts; very thin walls, faces that are too small or curved are filled smoothly or reported.
- **After "Fit to printer" no connectors afterwards**; use "Add connectors automatically" in the fit tool, or make a straight cut first.
- **Large models and colour separation can take long.** The separation of a large painted model with clearance can take about half a minute or more.
- **The splitter does not put parts back together** and does not edit size, position or number of copies.
- Modifiers and support blockers of slicer projects are left out (see above).
- **Browser version**: no splitter.
- Tested on Linux (KDE, GNOME); Windows and macOS have not been checked in detail yet.

### Model splitter: AI access (MCP)

Optional and off by default. Under **Settings → AI access (MCP)** you can let an AI program that you set up yourself as an MCP client (for example Claude Desktop or Claude Code) work with the model that is open in the splitter. The settings show the line to add to the client's configuration; it starts the helper program `mf-splitter-mcp`. The AI can read the model's measurements, figures, filaments and mesh health and propose steps. A proposal appears in the splitter as **Suggestion from AI is waiting**: you see the step with its values and the AI's own words (marked as such), and choose **Approve and run** or **Reject**. The result is shown and saved like any other splitter result. The AI never sees file paths or printer names, but what it reads goes to the provider of your AI program. Switching off or closing the app ends the connection and drops every open proposal.

#### Switching on, staying on, switching off

- **First time:** when you switch the access on for the first time, the settings show a text about what the AI can read and what it cannot do, and you confirm with **Agree and switch on**.
- **The access is remembered.** Once switched on, it comes back at every start of the app, with a new key each time, until you switch it off. A notice in the settings says so.
- **Badge:** while the access runs, a badge **AI access active · n connected** sits in the top bar (text and symbol, not only colour; desktop only). n is the number of connected AI programs (at most two). A click opens the settings. If the preview image is allowed, the badge adds "sees preview image".
- **Not reachable:** if the access is on but could not be opened at the start (for example because the private socket is taken), the app starts anyway and the access stays remembered. The settings then show **AI access is switched on but cannot be reached right now**, with the error, and the switch stands at off, and the badge is not shown. Turn the switch on to try again.
- **Switching off:** use the same switch in the settings. The connection ends, all open proposals are dropped, and the access is no longer remembered.

#### Preview image

Under **Preview image for the AI** you choose whether the AI may see a small picture of the splitter:

- **Off** (default): the AI gets no picture.
- **Only this session:** allowed until you switch the access off or quit the app. The setting is back to Off at every start of the app.
- **Always:** allowed, and remembered across restarts.

The picture shows only the 3D area of the splitter, at most 512 px on a side, without the interface, names or paths. It can be taken only while the splitter is open; otherwise the AI is told that the preview is not available. Allowed pictures are shown in the badge.

#### What the AI can do

| Tool | What it does |
| --- | --- |
| `describe_model` | Reads the model's size, objects, filaments, mesh health, the suggested cut planes and the colours for painting; with a printer it says whether the model fits. |
| `check_mesh` | Reads the mesh health (open edges, holes, flipped faces). |
| `probe_surface` | Shoots a ray at the model and reports the hit point, the surface direction and the connected surface group; helps to find places for painting. |
| `propose_cut` | Proposes a straight cut along one or more planes. |
| `propose_fit` | Proposes to fit the model to a printer's print bed. |
| `propose_connectors` | Proposes connectors (pegs, dowels, ridge with groove) on cut faces. |
| `propose_repair` | Proposes check and repair of the mesh. |
| `propose_color_split` | Proposes to split the model by colour. |
| `propose_paint` | Proposes painting with the modes height range, bucket (fill an area) or smart fill; there is no brush. |
| `propose_simplify` | Proposes to reduce the number of triangles. |
| `propose_plan` | Proposes a chain of steps (see below). |
| `get_preview` | Fetches the preview image, if you allowed it. |
| `get_proposal_status` | Asks for the state of one of its proposals (for example waiting for your approval, done, rejected, failed) and, for a finished cut, the handle that a connectors step needs. |
| `cancel_proposal` | Withdraws a proposal that you have not approved yet. |

That makes 14 tools: three that read (`describe_model`, `check_mesh`, `probe_surface`), eight that propose (`propose_cut`, `propose_fit`, `propose_connectors`, `propose_repair`, `propose_color_split`, `propose_paint`, `propose_simplify`, `propose_plan`), `get_preview`, and the two that ask for the state of a proposal or withdraw it. The AI can never approve, run, save or export anything.

#### Chains and approval

- A **chain** is a cut followed by connectors on its parts, at most **4 steps** in all. Every other step (fit, repair, colour split, paint, simplify) the AI sends as a proposal of its own after you have approved the step before it.
- The AI's cut always writes 3MF parts, even when the model is an STL file, so that connectors can follow. If a cut leaves no cut faces that fit together (for example a cut that does not close the parts), the connectors step is dropped and the panel says: "This cut does not produce matching cut faces, so no connectors can be placed."
- **You approve every step on its own.** There is no "Approve all". A later step of a chain waits ("Waits for step 1") until the step before it is done. If you reject a step or it fails, the steps after it are dropped; steps you approved earlier stay.
- All numbers are checked strictly: a value outside the allowed range is refused with the reason, not adjusted.
- The AI never saves or exports. Saving stays with you, in the usual dialog.

#### Painting with the printer's colours

When you paint (by hand or through the AI), the paint tool takes the colours of the spools loaded in your printer, as stored in the Printer Manager and Filament Manager. The colours are numbered like the slicer numbers its filaments: by position over all units (AMS) of the printer; an empty slot keeps its number but offers no colour. If you have several filament printers, a selection **Colours from the printer** appears; with one printer its name is shown. Where the file has another colour for the same number, the printer's colour is used and a small dot shows the colour in the file. If no loaded spool is found, the colours of the model are used. The AI learns the same colours and numbers from `describe_model` (without the printer's name); a paint proposal is only valid for the colours that were current when it was made.

#### Edit with AI in the splitter (catalog)

While the AI access runs, a button **Edit with AI in the splitter** appears next to the splitter button in the detail panel and on the detail page, and an entry of the same name in the right-click menu. It works for one model at a time and only in the desktop app; with the access off, or in the web version, it is not shown. It opens the splitter with the model and offers exactly this model to the AI; a new offer replaces the earlier one. It does not switch the access on. If no AI program is connected yet, the splitter says so and points to the guide in the settings.

#### Connecting an AI program

The guide is in **Settings → AI access (MCP)**, with the snippet ready to copy. It names the real path of the helper program and contains no key.

- **Claude Desktop:** open **Settings › Developer › Edit Config**; this opens the file `claude_desktop_config.json` (macOS `~/Library/Application Support/Claude/`, Windows `%APPDATA%\Claude\`, Linux `~/.config/Claude/`). Add the entry from the settings under `mcpServers`; existing entries stay. Then **quit Claude Desktop completely and start it again**.
- **ChatGPT Desktop:** described after OpenAI's documentation and **not tested on a real ChatGPT Desktop installation**; menu names may differ. According to it, you add a server of the type STDIO under Settings › MCP servers with the command and arguments from the snippet, or you add the snippet to the file `~/.codex/config.toml`, which the ChatGPT desktop app shares with Codex. Restart the app afterwards.
- **Other clients** (for example Codex or Claude Code): any MCP client that can start local programs over stdio needs the same command and arguments as in the snippet.

#### Known limit

The connection is local only (a private socket, on Windows a named pipe for your user) and protected by a key that is new each time the access is switched on, and the helper program reads it itself. This does not protect against a harmful program running under your own user account: such a program can do what you can do, including using the access. Switch the access off when you do not need it, and keep in mind that it stays on after a restart.

## Opening models directly in your slicer

"Open in slicer" (available in the detail panel, on the detail page, and in the context menu)
launches your slicer program directly with the selected file. Which slicers are available, and
which of them is your **default slicer**, is configured in Settings (see below).

> On macOS, this works reliably for automatically detected slicers. If you add a slicer
> manually instead, you need to select the program file **inside** the `.app` bundle in the
> picker (not the bundle itself) — see [Known limitations](#known-limitations).

### Opening several files together

With several models selected in the catalog, the right-click entry **Open in slicer** (it shows the
number of models) opens **all of them in one go** in your default slicer. The same action is in the splitter's
result view for the saved parts (see [The model splitter](#the-model-splitter)).

- **Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer and UltiMaker Cura** document that they take several
  files on the command line, so the app starts them **once** with all files. How they place the files
  (on one plate, or after a question of their own) is up to the slicer.
- **Any other slicer**, for example Creality Print or one you registered yourself, is not known to take several
  files, so the app starts it **once per file**, which opens that many windows.
- With **more than five files** (six or more), whichever slicer is used, the app asks first ("Open 8 files in
  the slicer?" with **Open** and **Cancel**). Cancel starts nothing; up to five files open without a question.
- In a bundle, right-click a marked part or press the menu key and choose **Open selection in slicer (n)**
  to open several marked parts together. On an unmarked part, **Open in slicer** opens only that file.
- At most **50 files** at once. If the selection lists the same file twice, a file is missing (deleted or moved
  outside the app), or the slicer is no longer registered, the app tells you why and **starts nothing**.
- Desktop version only. The AI access (MCP) cannot open files in a slicer.

## Opening model files with the app (file association)

The installer announces the app as an additional program for `.3mf`, `.stl`, `.obj`, `.step` and
`.stp` files. It does **not** make itself the default program: your slicer or CAD program keeps
opening these files on a double-click. A file opened with this app that is not in the catalog
shows the "View only" dialog; nothing is changed or moved until you choose "Add to catalog".
The Preview variant announces the same file types under its own name, so both variants can
appear in the "Open with" list.

To open a file with the app:

- **Windows:** right-click the file, "Open with", "Choose another app", pick the app. Tick
  "Always use this app" only if it should become your default program (Windows leaves that
  decision to you). Alternatively: Settings, Apps, Default apps, search for the file type.
- **macOS:** right-click the file, "Open With", pick the app. To make it the default: "Get Info",
  "Open with", choose the app, "Change All...". The entry appears once macOS has registered the
  app (app in the Applications folder, sometimes only after the first start).
- **Linux:** the published package is an AppImage, which registers nothing by itself: use a tool such as AppImageLauncher, or start the
  AppImage with the file as argument (`./3MF-Katalog-Manager.AppImage model.3mf`).

## The Material Manager

The Material Manager is an independent manager for your filament spools, separate from the model
catalog. You reach it via the second icon in the navigation rail on the far left.

![Material Manager dashboard](bilder/en/08-filament-dashboard.png)

At the top is a stats bar (total spools, total remaining weight, occupied storage locations,
spools with low/empty stock, and the number of "Different kinds"). Each spool card shows material, manufacturer, color, storage
location, remaining weight as a bar and percentage, and a status: **In stock** (green), **Low**
(orange, once stock is running low), or **Empty**. The "Low"/"Empty" filter buttons or the search
field help you find spools that need reordering soon.

**Grouped or single:** the switch "View" with "Grouped" and "Single" (grouped by default, your
choice is remembered) applies to the dashboard and the list. Grouped, equal spools form one card
with the number of spools, the total remaining amount and the total target amount; a click on
"Show spools" shows the single spools, each with its own bar. Spools in a printer form a group per
unit (for example "X1C · AMS 1"). Cards are sorted by remaining share, lowest first. "Single"
shows every spool on its own card. Spools on the shelf stay in one group even when they lie at
different storage locations: the card names the locations ("Shelf 1, Shelf 3"), and each spool
below it shows its own location, so changing the location of one spool never takes it or its twin
out of the group. Spools in a printer unit still never mix with shelf spools. In both the dashboard
and the list, the group header shows one location per spool, including repeats. For loaded spools,
the header and expanded rows show each slot together with its home location if one is set.

As an alternative to the tile view, there's a sortable list view ("List" next to "Dashboard"):

![Filament table](bilder/en/09-filament-tabelle.png)

"+ Add spool" opens the form for a new spool:

![Form for adding a new spool](bilder/en/10-filament-spule-formular.png)

Besides the usual fields (material, manufacturer, color, storage location, diameter, price,
original/remaining weight, optionally a photo), you can also set a **quantity** here: adding,
say, three identical PLA spools at once still gives each one its own, independently tracked
remaining weight. Weights are stored to 0.1 g. For material, manufacturer, and storage location,
the app suggests previously used values as you type (autocomplete). A new spool starts with the
weight last used for the same manufacturer and material (otherwise the manufacturer, otherwise
1000 g); the field stays editable. Pick the photo by clicking
the image field, or drag it straight from your file manager onto the field (one PNG, JPG or WebP
file, up to 5 MB). If an image doesn't fit, the notice appears right below the image field and
the form stays open when you save: choose another image or close the notice with ✕ to save
without it.

**Multi-color spools:** under "Colors (max. 4)", a spool can have up to four colors ("+ Color",
"Remove color N"); they are shown as a split color dot, and such a spool is labeled "multicolor".
The first color is used to match the slicer colors.

**Print speed:** under "Print settings", next to the nozzle and bed temperature, a filament spool
can carry a recommended **speed (mm/s)** as a range ("from" / "to"; whole numbers from 1 to 1000,
"from" not above "to"; either end may stay empty). The list shows it next to the material. It is
only recorded and shown: it changes no time estimate and no printer choice. It is part of backups,
restock copies it, and it works in the web version too.

**Edit with a double-click:** Double-clicking a card or a row in the list opens the same form as
the pencil ✎.

**Restock:** When you've bought more of a spool you already have in stock, click "＋ Restock" on
its card (in the list: "＋" in the row). In the small window, choose the quantity (1 to 20) and
adjust amount, price and storage location if needed. They are prefilled from the template; the
storage location is its home location if it currently sits in a printer. The new entries copy
type, material, manufacturer, color, color value, image and diameter, are full and go to storage.
Afterwards they get a brief green outline. Escape or a click outside the window closes it without
adding anything.

**Resin:** Use "Filament | Resin" at the top of the stock to switch to your resin bottles; the
app remembers your choice. Overview, list, search and stats then show only resin, with amounts in
milliliters ("Total bottles"). "Add bottle" there always creates a resin bottle, while the
filament area always creates a spool. Instead of the weight you enter the "Volume (ml)", there is
no diameter, and material and manufacturer suggest resin values. When you've used resin, click
"− Use" on the bottle and enter the milliliters (to 0.1 ml); the remaining amount never drops
below 0. Resin bottles never go into a filament slot, only into the resin vat of a resin printer
(see [Resin printers](#resin-printers)), and are left out of "Is there enough filament?" and the
material cost.

![Resin bottles in the Material Manager](bilder/en/12-resin-bottles.png)

### Is there enough filament?

For 3MF files sliced in Bambu Studio or OrcaSlicer, the detail page compares the filament needed
(summed over all plates) with your spools: same material and similar color. For each filament
you see a status:

- **enough** — a matching spool has enough remaining weight,
- **enough with spool change** — only enough if you load a second spool along the way,
- **not enough** — with the missing amount,
- **unclear** — no matching spool found or no slicer data.

The app also names the matching spool with its remaining weight and tells you whether it is in a
printer (printer · unit · slot) or where it is stored. The print queue shows the same status as an
icon and calculates top to bottom with the combined need. Nothing is deducted.

### Printers & AMS

Open "Printer Manager" in the left rail to manage printers. Select a printer and use "Edit"
to change "Name", "Manufacturer", "Model", "Nozzle" (filament printers) and
"Build volume X × Y × Z". "Material assignment" manages the units, "Connection & network"
sets up the printer link, and "Recent prints" shows its print history.
Loading spools or resin bottles and confirming new prints remain in Material Manager.

**AMS 2 Pro.** "Add unit" offers "Bambu AMS 2 Pro" (4 slots). The app doesn't talk to Bambu printers, so this is bookkeeping
only. Existing units are never converted automatically; to change an existing AMS or AMS lite into an AMS 2 Pro (or back),
use "Edit" → "Type". Slots and loaded spools stay unchanged. The type can only be changed within this Bambu family.

**Template and photo.** "+ Add printer" starts with a searchable list of checked printer templates. A template fills
in name, type, manufacturer, model, build volume and bed shape and adds the suggested unit; below the list you see where
the values come from (source). The printer, its details and its units are saved in one step: if something is refused,
no half-finished printer is left behind. A printer can get its own photo ("Choose photo…" below its name; PNG, JPEG or
WebP up to 5 MB). The photo is shrunk to at most 640 px, stored in the catalog (it is part of backups) and shown as a small
picture in the printer list and larger in the printer's header. "Remove image" deletes it after a short confirmation;
without a photo the printer shows the symbol of its kind. The app ships no manufacturer pictures; under
Settings → Info → About the app you find the trademark notice and the image credits.

![Printer Manager with hardware, units and connection](bilder/en/33-printer-manager.png)

![Printers & AMS slots](bilder/en/22-drucker-ams.png)

1. In Printer Manager, use "+ Add printer" to add a printer — next to the name you choose "Filament" (default)
   or "Resin"; the kind can't be changed afterwards. A filament printer automatically gets a
   "Spool holder" unit (1 slot); for a printer without an AMS this is initially its only slot, but you can delete it
   at any time. Then add more multi-material units to it via "+ Add unit" — either from
   templates (Bambu AMS/AMS lite/AMS HT/AMS 3H/AMS 3P, Creality CFS, Prusa MMU3, Anycubic ACE Pro, Spool
   holder) or as "Custom…" with any slot count you like. Reorder units by their drag handle. If
   a printer ends up with no slots at all (e.g. after deleting its spool holder), its column
   shows the hint "No slots – add them in Printer Manager"; clicking it opens printer
   management directly. The AMS 3H has nine slots; its drying function is not represented in the catalog. The AMS 3P has seven slots.
2. In Material Manager, load a spool by dragging a card or row from the stock onto a slot — or click the slot and pick
   a spool from the list. If the slot is already occupied, the spool already in it returns to
   its home location.
   The spool with the smallest rest that still suffices is suggested ("Suggested: smallest rest").
   The same applies when you deduct resin by hand with "− Use": the bottle with the smallest rest
   that is still enough is suggested.
3. Unloading: drag the spool from the slot back into the stock area, or choose "Unload" from
   the slot's menu. It automatically returns to its home location; the notice lets you change
   that location.
4. The spool form now has a **color value** (palette or hex input) in addition to the color
   name; for a loaded spool, the storage-location field is labeled "Home location".
5. Which spool is in which slot is still something you enter by hand here (drag & drop or the
   slot menu). What the app can take off your hands is reading the filament used after a print
   on connected Klipper/Moonraker printers — see [Printer connection](#printer-connection).

In the "Filament" view the right-hand column only shows filament printers, in the "Resin" view
only resin printers.

### Resin printers

![Resin view with a resin printer and its resin vat](bilder/en/24-resin-drucker.png)

If you choose "Resin" when adding a printer, it gets exactly one **resin vat** with room for one
bottle instead of the spool holder. The vat can't be renamed or deleted, and resin printers
can't have any other units; the printer itself can be renamed and deleted like any other.

![Printer Manager: a printer's material units under "Material assignment", with "Add unit" and "Edit"](bilder/en/25-drucker-verwalten.png)

- In the "Resin" view of the stock, the resin printer appears in the right-hand column. The vat
  shows the inserted bottle with its color, the remaining ml and a fill bar.
- To insert a bottle, drag its card or row onto the vat, or click the vat and pick a bottle —
  the menu only lists resin bottles. If the vat already holds a bottle, that one returns to its
  home location.
- "Unload" (vat menu, or drag it back into the stock area) returns the bottle to its home
  location, just like spools.
- "− Use" is available for an inserted bottle in the vat's menu.
- Resin bottles only fit into a resin vat, filament spools never do. A target that doesn't fit
  isn't highlighted while dragging, and dropping there does nothing.
- Resin printers have no printer connection and are left out of "Is there enough filament?",
  the material cost and the queue icon.
- A bottle in the vat keeps its kind: you can only change it to filament after unloading it
  (and the same goes for spools in a slot).

### Printer connection

With a Klipper printer running Moonraker (e.g. controlled via Mainsail or Fluidd), the app can
read the filament used by finished and aborted prints itself, instead of you entering it by
hand. This is **off by default** and read-only: the app only sends queries, never a command, and
only talks to addresses you enter yourself on your home network.
Resin printers cannot be connected; "Connection & network" shows a notice instead of connection controls.
The connection has been tested with a Sovol SV08, an Anycubic Kobra S1 running Rinkhals and a Qidi Smart 3. Other
Klipper printers should work the same way; if you want to test yours, the
[test page](https://3mfkatalog.de/en/printer-test.html) helps.

1. **Printer Manager** → switch on "Connection" at the bottom of the printer list.
2. Select the printer → "Connection & network" → enter the address (the same IP or name you'd use to open Mainsail in a browser) → "Test
   connection". If it works, the app shows the version and port, plus the point in time from
   which prints will be deducted — older prints are left alone. If the printer reports "Login
   required", the printer asks for an API key: create one in Moonraker's settings (the
   `[authorization]` section), enter it in the "API key" field and test again. The key stays
   on this computer only, is shown as "Key saved" afterwards (with "Replace" and "Remove"),
   and is not stored in backups or in update copies; after restoring a backup, enter it
   again. It is sent unencrypted over your home network. If the printer's
   clock is wrong (no time sync), a note "The printer's clock is wrong" shows both times: the app
   corrects the difference automatically, but it's better to turn on time sync (NTP) on the
   printer.
3. After that, the app automatically asks the printer for newly finished prints at startup,
   every 5 minutes, and via the "↻" button next to its status. If there are any, the Material
   Manager shows the hint "N new prints waiting for confirmation" with a "Review" button.
4. In the "New prints" dialog that opens, you see the usage in grams per print, plus a
   suggested spool (the one loaded in the printer, if known) and a suggested catalog model
   (matched from the file name) — both can be changed. Only "Confirm" (individually or via
   "Confirm all N") deducts the weight from the spool; with a model selected, this also adds a
   print log entry and marks the model as printed. "Ignore" discards the suggestion without
   booking anything.

![Material Manager with the new-prints notice and connection status](bilder/en/26-druckeranbindung-lager.png)

!["New prints" dialog](bilder/en/27-neue-drucke.png)

### Print history, failure reasons and statistics

"Recent prints" in the Printer Manager lists the prints the printer connection has seen, including cancelled ones. Three
things are worth knowing:

- **Prints without usage.** A print for which the printer reports no filament (or 0) is no longer dropped. It is
  listed as "without usage", is never offered for deduction and does not count towards the limit of 500 open
  prints. The new button **Include older history** (under "Connection & network") additionally takes over
  prints that ended *before* you set up the connection, up to 2000 at a time; they are history only and are never
  deducted. Prints that were discarded before this update are not recovered.
- **Failure reason.** For a cancelled print you can optionally pick a reason (adhesion, clogged nozzle, filament,
  power or network, slicer error, mechanics, print came off the bed, stopped on purpose, other) and, for "other", a short
  note of up to 200 characters. It is never required and never preselected, because the printer only reports *that* a print
  stopped, not why. In the history, the pencil adds or changes the reason afterwards (desktop only; the web
  version only displays it). A chosen reason decides how the print counts: "stopped on purpose" counts as cancelled,
  every other reason counts as failed.
- **Statistics.** A card below the printer details shows prints, success rate, total print time, filament in grams
  (confirmed prints only; prints without grams are counted separately), prints per month or per 5 days as a chart or a
  table, and the failure reasons, for one printer or all. It counts from the first printer connection on, shows at most the
  newest 5000 prints and says so when it truncates.

## Print log

In addition to the simple printed/not-printed status, you can keep a log of multiple print
attempts per model (date, a note, optionally a photo) — useful if you print the same model
repeatedly and want to keep track of which attempt worked and when.

## The trash

Deleted models aren't removed immediately — they move to the trash for 7 days and can be restored
during that time:

![Trash with two deleted models](bilder/en/13-papierkorb.png)

"Empty trash" top right removes everything it contains immediately and permanently.

Deleted by mistake? Right after moving models to the trash (one model, a selection or a whole
folder), the notice at the bottom offers "Undo" for 15 seconds, and Ctrl+Z (Cmd+Z on macOS) does
the same afterwards: exactly these models come back to their folders, with their tags,
collections, bundle, print log and companion files. If the old name is taken in the meantime, the
desktop app brings the model back as "name (wiederhergestellt)" and says so; in the web interface
it stays in the trash. A model that cannot come back stays in the trash and the notice says why.
In the desktop app, "Restore all" next to "Empty trash" brings back everything in the trash at
once.

Models of a folder that you moved to the trash with "Move to trash …" and models you removed with
the sync appear here as well. Restoring a model recreates its folder if it no longer exists, so
models of a deleted folder can be brought back. Companion files go to the trash together with their
model; companion files removed on their own are restored from the model (see
[Companion files](#companion-files)).

## Thingiverse search (experimental)

The Thingiverse area is an extra for finding models on Thingiverse. It is **off by default** and **experimental**: it needs a key of your own, and it is not yet confirmed that Thingiverse permits this way of using its interface. It only searches and shows; it never downloads files and never writes into your catalog.

**Switching it on.** In Settings → Slicers & services → Thingiverse, turn on "Show the Thingiverse area". A dialog tells you first what happens: your search terms, your IP address and your key go to Thingiverse (and to Cloudflare, its protection service); there is no server of ours in between; a Thingiverse key has no partial permissions, so it gives full access to your Thingiverse account, and this app only uses it for reading; you enter into an agreement with Thingiverse yourself, its terms apply, and Thingiverse can block your access at any time. Only after you confirm does the entry "Thingiverse" appear in the bar on the left. Turning the switch off removes the entry again and drops everything held in memory.

**Getting a key.** Every user needs a key of his or her own: the program contains none and there is no server of ours. The settings block has a folding guide ("How to get a key"): sign in at Thingiverse with your account (an account is required), open the page "Create an app" (there is a button for it), choose "Desktop App" as the platform, enter a name and a short description, and tick the box for the MakerBot API terms. The app name may contain only letters, numbers and spaces (no hyphens or special characters), and no web addresses are needed. After creating it, the page shows three values under "API INFORMATION": copy the **App Token** (not the Client Secret and not the Client ID) into the key field. The app stays private and unpublished; only you use it. The steps were checked against the real site on 4 November 2026; Thingiverse can change them. Never give your token to anyone. "Check and save" tests the key with one request and stores it only if Thingiverse accepts it; the field is emptied afterwards and the key is never shown again, only a mask with its last four characters. "Replace" and "Remove" are next to it; removing deletes the key on this computer only, at Thingiverse it stays valid until you revoke it there.

**Where the key is kept.** In the catalog database on this computer, with the same protection the operating system gives any file in your user folder (no key ring, no encryption). It is left out of every backup ZIP, every update backup copy and the catalog sent to the web version, and a key inside a backup you restore is ignored. **Your Thingiverse key stays on this computer when you restore a backup and is not contained in any backup:** the key in the working database is kept, together with the switch, and the restore dialog says so. Several people should not share one installation, because the key belongs to one person.

**Searching.** The area has a search field; the search runs only when you press Enter or "Search", never while you type and never when the area opens. Each hit shows a preview, the title, the author ("by ..."), the note "License: see details" (Thingiverse only gives the license in the detail view) and three buttons: "Details", "Open on Thingiverse" and "Copy link". In a container, "Open on Thingiverse" shows the address with a copy button instead. "Load more" fetches the next page. The detail page shows the large image, author, license (with the reminder to respect it, or the note that none is given), date, likes, the description as plain text and the tags for viewing only. Files can only be downloaded on Thingiverse; to keep a link with a model, copy it and paste it into the field "Source (link)" yourself.

**Limits.** The app asks for at most one result per second and 60 per five minutes, and counts its own requests per day ("about N of roughly 1000"; an estimate on this computer, not Thingiverse's count). From about 800 it warns, at 1000 it stops until midnight. Preview images are not counted: they come from Thingiverse's image servers, not from the interface, need no key, and have a more generous limit of their own (ten per second, 300 per five minutes). If Thingiverse says "too many requests", the area counts down the seconds and blocks the search button. If its protection service blocks the request, nothing is retried automatically; wait a few minutes. A VPN or a shared network can trigger this.

**What is stored.** Results and preview images are kept in memory for ten minutes at most and are dropped when you leave the area, switch it off, remove the key or close the program. This program stores no content from Thingiverse on your disk and does not use it for tagging or any other automatic function. The only things saved are the switch, the key and the day's counter.

**What it needs.** The area exists in the desktop version and in the desktop version in a container; it is not part of the web version. If Thingiverse blocks the key, the area stops working and the rest of the program is not affected. The program is not on Thingiverse's side: you are responsible for keeping to Thingiverse's terms, and the area is not meant for children under 13. The Spanish and French texts have not been checked by native speakers.

## Settings

The gear icon at the bottom of the navigation rail opens Settings. On the left is the overview, on the right the content of one
section. The overview has five groups in this order: **General**, **Catalog**, **Slicers & services**, **Maintenance** and **Info**;
under each group every section can be chosen at once. The browser version has no "Slicers & services" group. In the container version that group says
"Local slicers and file handover are not available in the container." and offers only printers and Thingiverse. The search above the overview
filters the list, a dot behind a section marks a setting changed since you opened Settings, and "Reset all" at the bottom still resets everything.
Unsaved Thingiverse key drafts survive section changes while Settings is open; closing Settings discards them.

On the desktop the window lies over the application (up to 960 px wide, otherwise the free width minus 48 px) and dims the background.
Below 720 px of window width, and on phones, the overview is a list; choosing a section opens it on a view of its own with a "Back to overview" button.
In the overview the arrow keys, Home and End move between the sections and Enter opens one. Paths, for example the catalog folder, wrap instead of being cut off and can be selected and copied.

In the browser Settings are a page of their own, not a dialog, with the address `#einstellungen` or `#einstellungen/<section>`, for example
`#einstellungen/quellordner` (source folders). The names are: `aussehen`, `sprache`, `bedienung`, `druckverfahren`, `drucker`, `programm`,
`speicherort`, `quellordner`, `import`, `abgleich`, `tags`, `druckdaten`, `weitergabe`, `slicer`, `slicer-meldungen`, `thingiverse`, `pruefen`, `sicherung`,
`web-sicherung`, `zuruecksetzen`, `version`, `vorabversion`, `hilfe`, `appdaten`, `ueber`. A name the browser version does not have opens the first section.
"Done" returns to the catalog; the browser's back button does the same, and you can bookmark a section.

| Group | Sections |
|---|---|
| General | Appearance, Language, Controls, Printing method, App behavior (browser: Printers) |
| Catalog | Storage location, Source folders, On import, Sync the catalog folder, Automatic tags, Print data (browser: Automatic tags and Print data only) |
| Slicers & services | Passing files on, Installed slicers, Messages from the slicer, Printers, Thingiverse |
| Maintenance | Check the catalog, Back up and restore, Reset the catalog (browser: Back up the catalog) |
| Info | Version and updates, Preview versions, Help and troubleshooting, App data and logs, About the app (browser: Version and About the app only; container: no Preview versions) |

Other parts of the app that point into Settings jump straight to the right section: it is chosen in the overview and the focus lands on its heading.

On the desktop (and in the Docker desktop) Settings open in a window of their own: you can move it, resize it freely and keep it open next to the catalog. The gear opens it or, when it is already open, brings it forward. Changes apply at once, also in the catalog window. When Settings need something only the main window can do (the printer dialog, keyboard tips, "What's new", the catalog set-up, the slicer inbox, the catalog check), the main window comes forward and does it. If you change the size of the window and close it, the program asks "Keep the window size?": "Yes, keep it" opens the window at that size from now on, "No, standard size" forgets it, "Don't ask again" turns the question off (after "Yes" the size is then always kept, after "No" never). Escape closes the question without changing anything. You can change this under Settings > General > App behavior ("Remember the size of the settings window": ask, always, never; the button "Reset the remembered window size" returns to the standard size). A maximized, full-screen or minimized window is not remembered. If the window cannot be opened, Settings appear as a panel over the catalog as before. When you quit the program, the settings window closes too. The browser version shows Settings as a page, as described above.
Opened with the gear, Settings show the section you used last in this session (Appearance the first time). As a window over the application,
focus stays inside it, the background cannot be used, and Escape closes a confirmation first and then Settings. Closing returns the focus to the gear.

### General

![Settings: General](bilder/en/18-einstellungen-allgemein.png)

- **Appearance** — "Color scheme" follows your system setting automatically, or is fixed to
  light/dark. Right below it, "Display density": "Compact" (dense, small text, a lot at a glance) or "Comfort" (larger
  text, graphics, and controls, noticeably easier to read). "Model preview" decides whether the catalog and the detail
  page default to the stored preview image or the rendered 3D view. Missing snapshots are rendered automatically in the
  background, one file after another. With "Image", this happens for files without an image of
  their own (e.g. STL, OBJ). "Model color in the 3D view" is "File colors" (default), "Uniform gray" or
  "Custom color" (palette or a hex value such as #d0603f). It applies to the 3D view only and takes effect at once in
  an open view; multi-color or painted models appear in one color with gray or custom color. Saved preview images
  (thumbnails) are not changed by it. "Detail panel" is "Automatic (appears when clicked)" or "Always visible".
- **Language** — German, English, Spanish, or French, effective immediately without a restart.
- **Controls** — the switch for single-key shortcuts and the button "Keyboard shortcuts and tips" (the browser version only has the button).
- **Printing method** — Filament, Resin or Both (see [What do you print with?](#what-do-you-print-with)).
- **App behavior** (desktop app only), **when the window is closed** — "Quit the program" (the default) or "Minimize
  to the notification area" (on macOS: the menu bar). With the second choice, closing the window only
  hides it: imports and the printer connection keep running. To open the window again, click the
  icon (a click on "Open" in its menu does the same) or start the program again; "Quit" in the icon's
  menu ends the program. If the icon cannot be created, the program quits when the window closes, and
  the setting says so; there is no new attempt until the next start. On Linux the icon needs support
  from your desktop (on GNOME, for example, the AppIndicator extension). Without it you cannot see the
  icon: start the program again to bring the window back, then switch the setting back to "Quit". The
  choice is not offered in the container version. Known limitation: on GNOME (Wayland) the window gets
  no keyboard focus after "Open" in the icon's menu, because the desktop's focus-stealing prevention
  blocks it; click into the window to continue.
  The section also holds the start-menu switch on Linux (AppImage) where it is supported.

### Slicers & services

![Settings: slicer management](bilder/en/11-einstellungen-slicer.png)

#### Passing files on (experimental)

At the top of this tab, the section "Passing files on" carries the label "Experimental" and one switch, "Drag files out of the
catalog" (**off** by default). Dragging a card or list row onto a folder inside the window moves the file there, including on disk.
With the switch on, drag the card out of the window into a slicer, file manager or onto the desktop to hand over a 3MF, STL or OBJ file.
Temporary copies are handed over; the files in the catalog stay intact. Whether dropping works depends on the operating system and the target program.
Only the detail page keeps its arrow-out-of-a-frame drag handle. Keyboard users can use “Open in slicer” or “Move to …”.
Bundle cards and collection reordering do not support dragging out; cards cannot be dragged during an import.

**Windows:** if the target slicer (for example Bambu Studio or OrcaSlicer) runs as administrator, Windows blocks dropping from the
normally started Catalog Manager. Start the slicer without administrator rights. This note shows under Windows even while the
switch is off. "Dropping does not work?" unfolds a guide: show the "Elevated" column in the Task Manager (Details), close the
slicer if it says "Yes", clear "Run this program as an administrator" under the program file's Compatibility properties (and, if
you start it from a shortcut, under Shortcut → Advanced), then start the slicer normally. Windows separates programs with
different privileges; this protection is called UIPI.

#### Installed slicers

The app scans known install locations on startup (Bambu Studio, OrcaSlicer, PrusaSlicer,
SuperSlicer, UltiMaker Cura, Creality Print) and adds any it finds automatically; use "Add slicer …" to add others,
including self-built or modified versions. The radio button sets which slicer is used as the
**default** when opening a model.

#### Reporting sliced files automatically

Your slicer can tell the catalog when it has finished a file. The catalog then suggests the matching model, so a print is
recognised by the model you chose and not only by a similar file name. This works on the desktop only (not in the web version,
not in a container) and is **off** until you switch it on.

1. Settings → Slicers & services → Messages from the slicer → switch on "Receive reports of sliced files". One command line per slicer (PrusaSlicer, SuperSlicer,
   OrcaSlicer, Bambu Studio, Creality Print) appears; "Copy" puts it on the clipboard.
2. In the slicer open the print settings, go to the post-processing scripts and paste the command line there. The slicer adds the
   path of the finished file itself.

From then on every finished slicing leaves a small note for the catalog; the program does not have to be open. At the next start,
or when you start the program a second time, the notes are taken over. A notice "Slicers reported … new files" opens the list
**New slicer files** (also under Settings → Slicers & services). For each file it shows the name, time, weight, material, slicer and path, and
the model it suggests, marked **sure** (the names are the same) or **unsure**.

- **Assign** remembers the link. The printer connection then knows the model for prints of that file, without guessing from the
  name. Nothing else happens: the file is not moved and not changed.
- **Choose another model** lets you pick a different model (G-code and resin entries are not offered).
- **Dismiss** removes the report; the file is not touched.
- **Also add to the catalog (moves the file)** is a separate tick. Only with it the file is moved from the slicer's output folder
  into the catalog, like any import.

"Send test report" tries the whole route without a slicer; the test report shows up in the list and can be dismissed. If the
program is moved or reinstalled in another place, the command lines point to the old place: the page then says "The program path
has changed"; "Create command lines again" gives the current ones, which you paste into the slicers again. The AppImage is
recognised by the file you started, not by its temporary mount. If a call from a slicer fails (for example the file is no G-code),
Settings → Slicers & services shows the reason of the last failed call.

*Not checked with real slicers yet: the exact menu names differ between slicers and versions. The command line has been checked
only with the program itself.*

### Catalog

![Settings: Catalog](bilder/en/19-einstellungen-katalog.png)

- **Storage location** — shows the current base directory and lets you change it or open it
  directly in the file manager. Changing it opens the same dialog as the initial setup. The link
  "Hand files over to other programs →" jumps to the drag-out section under Slicers & services.
- **Source folders** — folders that are checked for new models (see
  [Source folders](#source-folders)), with the switch for the check at start and the list of rejected files.
- **On import** — the switch "Rename files on import" (off by default) prefixes new catalog files with the date and
  time (see [Importing files](#importing-files)).
- **Sync the catalog folder** — "Sync catalog folders at start" and "Take over new files and detected renames automatically", plus the remembered copies (see
  [Syncing with the disk](#syncing-with-the-disk)).
- **Automatic tags** — on by default. When it is off, import, syncing with the disk and
  source folders assign no tags automatically (see [Automatic tags](#automatic-tags)). Below it the list of blocked
  automatic tags: tags that the app no longer assigns by itself; "Lift block" ends a block.
- **Print data** — "Read missing print data" reads the print data of imported 3MF and G-code files that were not
  processed yet (see [Reading print data afterwards](#reading-print-data-afterwards)).

The browser version's Catalog tab only has Automatic tags and Print data. Without write access to the catalog, both say
"You only have read access to this catalog." and their controls stay locked.

### Maintenance

- **Check the catalog** — a manually triggered scan finds orphaned file paths (a file listed in the
  catalog but no longer present on disk) and inventory duplicates, with cleanup via a selection
  dialog.
- **Back up and restore** — "Back up catalog …" and "Restore catalog from backup …" (see
  [Backing up and restoring your catalog](#backing-up-and-restoring-your-catalog)). The browser version has the section
  "Back up the catalog" with a download instead ("Download catalog backup"). It states what the backup contains, keeps
  "Requirements for restoring" and "Download failed?" as expandable notes, and, because the app cannot tell when the
  download has finished, asks for 30 seconds between two downloads ("Another download is possible after 30 seconds.").
- **Reset the catalog** — set apart in red at the bottom (not in the browser version).

#### Reset catalog

Under Settings → Maintenance → Reset the catalog, **Reset catalog …** opens a confirmation with the number of models
outside the trash and the total number of catalog folders. **Reset catalog** clears those models and
folders, all tags and collections, and the removed models' metadata, queue entries and print log.
Files and folders on disk stay unchanged.

Trash entries remain, but lose their folder, tag and collection assignments. Filament and resin
stock, printers and their connections, printer jobs, slicers and other settings are kept.
Printer jobs lose their links to catalog models, including models in the trash.

Use **Back up first …** to export a catalog backup before resetting; **✓ Backed up** confirms
success. The backup is optional. After resetting, the setup dialog opens again so you can set up
the catalog location anew.

![Reset catalog confirmation](bilder/en/32-katalog-zuruecksetzen.png)

### Printers

Under Slicers & services → Printers (in the browser version: under General → Printers), "Open Printer Manager" takes you to
the printer area in the left rail. There is no separate Printers tab. The connection switch is at the bottom of the printer list;
addresses and connection tests are in the selected printer's "Connection & network" section
(see [Printer connection](#printer-connection)).

![Settings → General with the hint "You can now find printers in Printer Manager in the left rail." and the link "Open Printer Manager"](bilder/en/28-einstellungen-drucker.png)

### Info

![Settings: Info with update check](bilder/en/20-einstellungen-info-update.png)

Shows the installed version, the MIT license, and links to the source code, Discord and third-party
licenses, and the same update information described in [Updating](#updating) below: whether a
newer version is available, a "Check for updates again" button for a manual check, and — after
installing one from within the app — the date and backup file name of that update.

The check button shows **Checking…** while checking; afterwards the tab shows the result or a
check failure. **Report a bug** and **Detailed log** are in the section "Help and troubleshooting" (see [Reporting a bug](#reporting-a-bug)).

Under **App data and logs**, **Open data folder** opens the folder with your catalog and the backups taken
before updates (`update-backups`), and **Open log folder** opens the folder with the log files.
There are two buttons because on Windows and macOS the log files are kept in a different system
folder than the catalog.

Desktop preferences are saved in the app data folder. Catalog backups include theme, preview preference, language and density; the catalog base directory stays local when restoring a backup. If settings cannot be loaded within three seconds, the app starts with the old WebView values and displays a notice. Files from a newer settings format remain untouched; local fallback preferences stay usable until a compatible app version is used.

In the web version, preferences remain in each browser’s localStorage: language, theme, density, sidebar width, views and dismissed notices do not affect other browsers or devices. There is no server settings migration or settings file access. Web catalog backups do not contain browser preferences. Older backups remain readable.

**Technical note (desktop):** The file is `ui-settings.json`. Theme, language and density also have a synchronous WebView boot cache. A confirmed backend snapshot removes missing boot-cache entries, including after restore; error and incompatible-schema fallback paths preserve them. Other desktop preferences are not normally mirrored back, so their old fallback values may be outdated. With an incompatible schema, edits stay in localStorage and do not modify the backend file. Preview crash guards stay local; obsolete slicer paths are not migrated. The file budget is 1 MiB, with 64 KiB per value or 256 KiB per folder list. Oversized unknown fields in the current schema are discarded from the in-memory snapshot first and from the file on the next successful write.

The following screenshots compare the **light** and **dark** themes:

![Catalog in dark theme](bilder/en/14-dark-mode.png)
![Catalog in light theme](bilder/en/15-hell-mode-bonus.png)

Under Settings → Info → Preview versions, the switch "Receive prerelease versions (Release Candidates)" enables
release candidates and the later final version for your existing catalog. Turning it on opens a
warning: a catalog migration may prevent returning to an older version without a backup. Choose
"Export catalog now", then "Enable now" after the export succeeds; "Enable anyway" proceeds
without that export, and "Cancel" leaves the switch off. Turning it off again does not
uninstall an existing prerelease; it stays installed until a newer stable version is available.

![Warning when enabling prerelease updates](bilder/en/38-update-kanal-warnung.png)

The app runs only once. Launching it again brings the existing window to the front.

### Reporting a bug

![Report a bug](bilder/en/30-fehler-melden.png)

Settings → Info → **Report a bug** (or **Report problem** next to an unexpected error) opens a short dialog. First decide whether to send the log file. With **Yes** you see exactly what will be in it: user name, computer name, home folder and catalog paths, printer and other network addresses, e-mail addresses and — if you tick "Replace file names" — file names are replaced. **Save and open form** puts `3mf-katalog-log-<date>.txt` into your download folder and opens the form on 3mfkatalog.de with version (in the screenshot: 0.16.0) and system filled in; attach the file there under "Log file". The app never sends anything by itself.

Common error messages (creating, renaming, moving and deleting folders, moving and renaming
models, source folders, removing models from the catalog, restoring a backup) appear in the
language you selected. Technical errors keep their original text and the "Report problem" link.

**Detailed log:** only needed if we ask for it. It additionally records every action with file names and turns itself off after 7 days. **Open log folder** (under **App data and logs**, see [Info](#info)) shows the log files.

## Updating

On startup the app checks once in the background whether a newer version is available. The
result shows up in two places with the same content: a dismissible toast in the bottom-right
corner, and the Info tab under Settings (see [Info](#info) above), where "Check for updates
again" repeats the check any time.

**On Windows, macOS, and the Linux AppImage**, when a newer version is found:

1. **"Version X.Y.Z is available"** (in the screenshot: 0.16.1, offered to an installation of
   0.16.0) — "Update now" downloads it; the app checks its
   signature before the update can be installed; "What's new?" opens the release notes on GitHub.

   ![Update available](bilder/en/29-update-verfuegbar.png)

2. **Downloading** — a progress bar shows the download; you can keep working in the app while
   it runs.
3. **"Update X.Y.Z is ready"** — "Restart and install" backs up your catalog database, then
   closes the app, installs the update, and restarts it. On Windows, installation itself just
   shows a small progress bar; you don't need to click anything there.
4. **"Later"** discards the downloaded update without installing it — nothing changes. If you
   decide to update afterwards, click "Update now" again; it downloads the file a second time.
5. If the backup or the install fails, "Update failed" appears with "Nothing was installed;
   your version and your catalog are unchanged." and a "Try again" button. The app never
   installs an update without a successful backup first.

**Package installs on Linux (`.deb`, `.rpm`) and other Linux runs outside an AppImage** can't replace themselves
this way — only the AppImage can. There, the button reads "Go to download page" instead and
opens the release on GitHub, where you install the new version the way you normally would for
your package.

Once an update has installed successfully, the Info tab shows a short note ("Updated on \<date\>
· Backup: \<file\>") until the next update.

**If the check fails** (no internet, or a firewall or antivirus program blocks it), the Info tab
says "Couldn't check for updates. Please check your internet connection or firewall." instead of
"You're on the latest version." Some security programs, for example Kaspersky or TinyWall, block
the request without telling you: allow 3MF Katalog Manager internet access there. The app only
downloads a small file with the current version number. You can also download a new version from
[3mfkatalog.de](https://3mfkatalog.de/) at any time and install it over the old one; your catalog is kept.

### Update notice

After an update, or after a manual install that upgraded the catalog database, a dialog tells you once what happened and how to go
back: version and database schema before and after, name, date and size of the backup copy, its folder (with a button to open it),
a button to download the previous version where known, and the steps to put the copy back. It also says what going back costs:
entries and changes made since the update are lost. If the backup could not be made, the dialog says so and gives no steps. The
app never restores the copy by itself. "Understood" or Escape closes the dialog for this version and schema. In the container version it only names the
backup file and its folder.

### Restoring a backup after an update

Before an in-app update is installed, the app copies the catalog database to `update-backups`
inside its data folder. Settings → Info → App data and logs → "Open data folder" opens the data folder; the copies are in its subfolder `update-backups`:

- Windows: `%APPDATA%\com.thebexxs.mfkatalogmanager\update-backups`
- macOS: `~/Library/Application Support/com.thebexxs.mfkatalogmanager/update-backups`
- Linux: `~/.local/share/com.thebexxs.mfkatalogmanager/update-backups`

Update copies are named `Katalog-Sicherung_<YYYY-MM-DD_HHMM>_vor-Update_<from>_auf_<to>.db`.
The file contains the catalog from before the update; `<from>` is the version you came from,
`<to>` the target version. Before migrating an existing catalog on startup, the app also
attempts a copy named `Katalog-Sicherung_<YYYY-MM-DD_HHMM>_vor-Schema-Migration_<a>_auf_<b>.db`,
where `a` and `b` are schema numbers. This also applies to manual installations. A failed
schema copy is logged and does not prevent startup, so keep a separate export before updating.
If a name already exists, a numbered suffix preserves the earlier copy.

Retention is separate for each kind:

- Normal update copies: the newest three, including legacy update copies.
- Copies made when leaving a stable version: the oldest and newest are always retained by
  automatic cleanup. Intermediate copies in this group can be removed. They do not count
  toward the three normal update copies.
- Schema-migration copies: the newest two, independently of update copies.
- Unrelated files are never deleted by this cleanup. The copy just created is protected.

These automatic `.db` files are database copies, not ZIP catalog exports. "Restore catalog from backup"
accepts only ZIP exports and cannot open them. To return using an automatic database copy:

1. In Settings → Info → App data and logs, use "Open data folder" and open `update-backups`. Find the copy made
   before the update you want to undo. Copy it somewhere safe.
2. Export the current catalog under Settings → Maintenance → Back up and restore → "Back up catalog …" if the app still
   opens, then close the app completely.
3. Install the previous version from the
   [Releases page](https://github.com/Bexxs75/3mf-katalog-manager/releases), without starting it yet.
4. Keep the current `catalog.db` as a separate safety copy. Copy the selected pre-update
   database into the app data folder (one level above `update-backups`) as `catalog.db`.
5. Start the previous version. The catalog is at the time of that copy; later catalog changes
   are not included.

For a ZIP export, use the import steps below in a version compatible with that backup.
Importing into the newer app does not undo a schema migration. If the older app cannot start
with the current catalog, its import dialog is unavailable; use the database-copy route above.

## Backing up and restoring your catalog

"Back up and restore" under Settings → Maintenance exports your complete catalog (database and settings) as a ZIP
file — handy before switching systems or simply as a safety copy. When restoring such a backup,
the app automatically backs up your existing database first, so an accidental import never
overwrites anything irreversibly.

To restore a ZIP export:

1. Open Settings → Maintenance → "Back up and restore". Use "Back up catalog …" first if you want to
   retain the current state separately.
2. Choose "Restore catalog from backup …" and confirm "Replace catalog". This replaces the entire current catalog.
3. Select the ZIP file created with "Back up catalog …". The app validates it before replacement.
   If it is rejected, the current catalog remains unchanged and an error is shown.
4. After a successful import, the interface reloads with the restored catalog.

## Known limitations

- **"Open in slicer" for manually added slicers on macOS**: automatic slicer detection already
  finds the correct, directly executable program file inside the `.app` bundle for known programs
  (Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer, UltiMaker Cura) — "Open in slicer" works
  reliably for those. If you add a slicer manually instead, you need to navigate the macOS file
  picker to `<Name>.app/Contents/MacOS/<Name>` (⌘⇧G lets you type the path directly), since a
  `.app` bundle itself isn't a directly executable thing in the technical sense.
- The macOS and Windows installer packages are **unsigned** — Gatekeeper and SmartScreen
  respectively will warn on first launch (see [Installation](#installation) for the way around
  it).
- There is **no cloud connection** — the catalog is deliberately local-only; an earlier Google
  Drive integration was removed again because it was too unstable in everyday use.
- The **printer connection** currently supports Klipper/Moonraker only. OctoPrint and Bambu Lab
  are planned, PrusaLink later.

## Frequently asked questions (FAQ)

**Why do some models show only a dotted pattern instead of a preview image?**
The model has neither an uploaded image of its own, nor a thumbnail embedded in the file, nor has
a 3D snapshot been generated for it yet. The app renders missing snapshots in the background one
after another, so with many new files this can take a few minutes. To see it right away, open the
model once, or upload your own image via "Upload image" on the detail page.

**I accidentally deleted a file — is it gone?**
No, as long as fewer than 7 days have passed: it sits in the trash and can be restored from
there.

**How do I get my existing folder structure into the catalog?**
Choose "Use existing folder structure" during initial setup (see
[Getting started](#getting-started)), or later via Settings → Catalog → Storage location.

**Can I use the same catalog on multiple computers?**
Not automatically/synced — there's currently no cloud connection for that (see
[Known limitations](#known-limitations)). But "Catalog backup" (export/import) lets you transfer
the catalog to another computer manually.

**Can I go back to the old version after an update?**
Only with a compatible backup. New versions can migrate the catalog database, which an older
version may not be able to open. In-app updates create a database copy before installation;
startup also attempts a copy before a schema migration, including after a manual installation.
Create a ZIP export under Settings → Maintenance before updating as well. See
[Restoring a backup after an update](#restoring-a-backup-after-an-update) for the difference
between automatic database copies and ZIP imports, and the steps back.

**Why does the "Source" field look a bit odd on some systems when no URL is set?**
That's just placeholder text ("https://…") with a small pencil icon next to it for editing —
the interface uses Barlow and SVG icons. Paths and addresses use IBM Plex Mono.

---

### Catalog instance lock (English)

Desktop and web now take an exclusive operating-system lock on `<catalog.db>.lock`
before opening the catalog, including web read-only mode. A second start fails with
`catalogInUse` (the server exits with a nonzero status). Close the other instance
before switching between desktop and web. The catalog directory must be writable
so the sidecar can be created and updated, even for a read-only web catalog.

The sidecar contains the owner (`desktop` or `server`), PID, hostname and start time
for display only. It remains on disk after exit or a crash; the operating system
releases the lock automatically. Do not delete or replace it while an instance is
running. Catalog backup export excludes it, and restoring a catalog leaves it intact.
Older app versions without this lock cannot participate in the coordination.

SMB/NFS mounts remain allowed, but operating-system file locks are not reliable on
every network filesystem or mount configuration. If necessary, set `KATALOG_LOCK=off`
in the environment of each affected desktop/server process (Docker Compose:
`KATALOG_LOCK: "off"` under `environment`). This disables the lock and logs a warning;
you must then ensure that only one instance uses the catalog. Unset the variable to
restore the default locking behavior. No automatic fallback disables the lock.


# Benutzerhandbuch — 3MF Katalog Manager

Dieses Handbuch richtet sich an alle, die den 3MF Katalog Manager zum ersten Mal benutzen und
sich mit der App noch nicht auskennen. Es erklärt Schritt für Schritt, wie du Modelle
importierst, organisierst, druckfertig machst und deine Spulen im Material Manager verwaltest.

> **Hinweis zu den Bildern in diesem Handbuch:** Die Screenshots zeigen die App
> mit einem erfundenen
> Demo-Katalog (Modelle wie "Rakete" oder "Spiralvase", erfundene Filamentspulen, Resin-Flaschen
> und Hersteller) — keine echten Nutzerdaten.

## Inhalt

1. [Was ist der 3MF Katalog Manager?](#was-ist-der-3mf-katalog-manager)
2. [Installation](#installation-1)
3. [Erste Schritte](#erste-schritte)
4. [Die Oberfläche im Überblick](#die-oberfläche-im-überblick)
5. [Dateien importieren](#dateien-importieren)
6. [Katalog durchsuchen und organisieren](#katalog-durchsuchen-und-organisieren)
7. [Ein Modell im Detail ansehen](#ein-modell-im-detail-ansehen)
8. [Schnelle Aktionen: Kontextmenü und Mehrfachauswahl](#schnelle-aktionen-kontextmenü-und-mehrfachauswahl)
9. [Sammlungen](#sammlungen)
10. [Werkzeuge in der Seitenleiste](#werkzeuge-in-der-seitenleiste)
11. [Der Modell-Splitter](#der-modell-splitter)
12. [Modelle direkt im Slicer öffnen](#modelle-direkt-im-slicer-öffnen)
13. [Der Material Manager](#der-material-manager)
14. [Druckprotokoll](#druckprotokoll)
15. [Der Papierkorb](#der-papierkorb)
16. [Thingiverse-Suche (experimentell)](#thingiverse-suche-experimentell)
17. [Einstellungen](#einstellungen)
18. [Aktualisieren](#aktualisieren)
19. [Katalog sichern und wiederherstellen (Backup)](#katalog-sichern-und-wiederherstellen-backup)
20. [Bekannte Einschränkungen](#bekannte-einschränkungen)
21. [Häufige Fragen (FAQ)](#häufige-fragen-faq)

---

## Was ist der 3MF Katalog Manager?

Der 3MF Katalog Manager ist ein Desktop-Programm, mit dem du eine große Sammlung von
3D-Druck-Dateien (`.3mf`, `.stl`, `.obj` sowie CAD-Quelldateien im `.stp`-/`.step`-Format) übersichtlich verwalten kannst: mit Vorschaubildern,
Ordnern, Tags, Suche, einem eigenen Lager für deine Filamentspulen und einem direkten Weg, ein
Modell mit einem Klick in deinem Slicer-Programm zu öffnen. Ab v0.16.0 ist die STEP-Vorschau in jedem Download enthalten: Open CASCADE erzeugt auch für STEP-Dateien eine 3D-Vorschau
und liest Maße, Volumen und Körperzahl aus. Alles läuft lokal auf deinem Rechner — es gibt keine
Cloud-Anbindung, deine Daten verlassen deinen Computer nicht.

## Installation

Die App steht für Linux, Windows und macOS zum Download bereit (siehe die
[Releases-Seite](https://github.com/Bexxs75/3mf-katalog-manager/releases) des Projekts). Ab v0.16.0 gibt es einen Download je Plattform, immer mit STEP-Vorschau
(`.stp`/`.step`). Er ist größer als das bisherige Standardpaket und hat keinen
`-STEP`-Zusatz. Nutzer des bisherigen Standardpakets erhalten ihn beim nächsten Update in der App.

| Plattform | Download |
|---|---|
| Windows | `3MF-Katalog-Manager-0.17.0-Windows-x64.msi` |
| macOS | `3MF-Katalog-Manager-0.17.0-macOS-universal.dmg` |
| Linux | `3MF-Katalog-Manager-0.17.0-Linux-x86_64.AppImage` |

- **Linux:** die `.AppImage`-Datei herunterladen, ausführbar machen (Rechtsklick → Eigenschaften
  oder `chmod +x`) und starten.
- **Windows:** `.msi`-Installer ausführen. Das Paket ist unsigniert (kein
  Windows-Code-Signing-Zertifikat) — SmartScreen warnt beim ersten Start. Über "Weitere
  Informationen" → "Trotzdem ausführen" fortfahren.
- **macOS:** `.dmg`-Datei öffnen und die App in den Programme-Ordner ziehen. Auch hier ist das
  Paket unsigniert (kein Apple-Developer-Zertifikat) — Gatekeeper blockiert den ersten Start.
  Mit Rechtsklick auf die App → "Öffnen" und im Dialog bestätigen lässt sie sich trotzdem
  starten. Meldet macOS, die App sei „beschädigt und kann nicht geöffnet werden“, zieh sie zuerst
  in den Programme-Ordner und führe dann im Terminal
  `xattr -cr "/Applications/3MF Katalog Manager.app"` aus.

Bei Vorabversionen, die zusätzlich einen NSIS-Installer (`…-Windows-x64-Setup.exe`) anbieten,
musst du **vor dem Wechsel zwischen MSI und NSIS in beiden Richtungen** die andere Variante
unter Windows-Einstellungen → Apps deinstallieren. Bei paralleler Installation können ohne
Warnung zwei Einträge unter Apps entstehen. Das stille NSIS-Setup (`/S`) löscht keine
Benutzerdaten. Bei der Vorabversion `0.18.0-2` zeigt Windows die MSI-Version als `0.18.0.2` an.

### Deinstallieren

Beim Deinstallieren wird das Programm entfernt, **Katalog, Einstellungen und Logs bleiben aber
absichtlich erhalten** – so geht bei einer Neuinstallation oder einem Update von Hand nichts
verloren. Willst du alles loswerden, lösch danach diese Ordner (solange die App noch installiert
ist, zeigt Einstellungen → Info → App-Daten und Protokolle → „Datenordner öffnen“ / „Log-Ordner öffnen“ sie dir):

- **Windows:** `%APPDATA%\com.thebexxs.mfkatalogmanager` und
  `%LOCALAPPDATA%\com.thebexxs.mfkatalogmanager` (Logs und Zwischenspeicher der Oberfläche)
- **macOS:** `~/Library/Application Support/com.thebexxs.mfkatalogmanager`,
  `~/Library/Logs/com.thebexxs.mfkatalogmanager` und, falls vorhanden,
  `~/Library/Caches/com.thebexxs.mfkatalogmanager` und `~/Library/WebKit/com.thebexxs.mfkatalogmanager`
- **Linux:** `~/.local/share/com.thebexxs.mfkatalogmanager` (Katalog, Einstellungen, Logs) und,
  falls vorhanden, `~/.cache/com.thebexxs.mfkatalogmanager`

Deine Modelldateien selbst werden nie angefasst – sie bleiben in deinem Katalog-Ordner.

## Erste Schritte

Beim allerersten Start fragt dich die App, wie dein Katalog organisiert sein soll:

![Ersteinrichtungs-Dialog](bilder/01-ersteinrichtung.png)

Seit dieser App-Version entsprechen die Ordner im Katalog echten Verzeichnissen auf deiner
Festplatte — verschiebst du eine Datei im Programm in einen anderen Ordner, wird sie dort auch
tatsächlich abgelegt, nicht nur im Katalog umsortiert. Du hast zwei Möglichkeiten:

- **Bestehende Ordnerstruktur übernehmen** — wenn du deine Druckdateien schon in Ordnern
  organisierst, wählst du den obersten Ordner aus. Der Katalog übernimmt die komplette Struktur
  inklusive Unterordner und importiert alle enthaltenen `.3mf`-/`.stl`-/`.obj`-/`.stp`-/`.step`-Dateien automatisch.
- **Neuen Ort einrichten** — ein Ordner, in dem der Katalog ab jetzt neu importierte Dateien
  ablegt. Unter „Wo soll der Katalog-Ordner liegen?“ ist dein Dokumente-Ordner vorgeschlagen;
  „Ort wählen …“ wählt einen anderen. Unter „Name des neuen Ordners“ tippst du den Namen ein
  (Vorschlag: „3D-Katalog“). Die Zeile darunter zeigt den ganzen Pfad, bevor etwas passiert;
  „Ordner anlegen und einrichten“ legt den Ordner an und verwendet ihn. Gibt es dort schon einen
  Ordner mit diesem Namen, sagt die App das und verwendet ihn so, wie er ist; liegt dort stattdessen eine Datei oder eine Verknüpfung mit diesem
  Namen, musst du einen anderen Namen wählen. Namen mit Zeichen,
  die in Ordnernamen nicht erlaubt sind (`/ \ : * ? " < > |`), lehnt sie mit einem Hinweis ab.
  Willst du lieber einen Ordner nehmen, den du schon hast, klickst du auf „einen vorhandenen
  Ordner direkt wählen“.

Du kannst diese Wahl jederzeit unter Einstellungen → Katalog → Speicherort ändern. Über
dem Knopf "Später einrichten" lässt sich der Dialog auch überspringen.

Bereits gepackte Archive (z. B. `.zip`) werden beim automatischen Einlesen nicht berücksichtigt
und bleiben unverändert liegen — entpacke sie bei Bedarf vorher, oder öffne den Ordner nach der
Einrichtung direkt über den Katalog im Dateimanager.

## Die Oberfläche im Überblick

![Katalog in der Raster-Ansicht](bilder/02-katalog-grid.png)

- **Ganz links, die schmale Navigationsleiste:** wechselt zwischen Katalog, Printer Manager, Material Manager und
  Papierkorb (mit Mengen-Badge). Ganz unten befindet sich das Zahnrad-Symbol für die
  Einstellungen.
- **Seitenleiste (Sidebar):** Suchfeld, darunter dein Ordnerbaum mit Anzahl der Modelle pro
  Ordner, deine Sammlungen, deine Tags und deine Druck-Warteschlange.
- **Hauptbereich:** dein Katalog als Raster (Kacheln mit Vorschaubild) oder als Liste
  umschaltbar, dazu Sortierung und der "Importieren"-Button oben links.
- **Kopfzeile:** nennt den aktuellen Manager-Bereich.
- **Detailbereich rechts:** öffnet sich beim Anklicken eines Modells. Unter Einstellungen →
  Allgemein → Darstellung → "Detailbereich" wählst du "Automatisch (erscheint beim Anklicken)" oder "Immer sichtbar".
  Er zeigt Vorschau, Metadaten und Druckstatus. Je nach vorhandenen Daten zeigen Status-Badges
  außerdem Material, Filament-Prüfung, Favorit, Warteschlange und den zuletzt verwendeten Drucker.

**Breite ändern:** Zieh an der linken Kante des angedockten Detailbereichs (Modell und Bündel).
Du kannst die Kante auch mit Tab fokussieren: Links/Rechts ändert die Breite um 16 px (Umschalt: 64 px),
Pos1/Ende wählt die kleinste/größte Breite, Enter oder Doppelklick stellt die Standardbreite wieder her.
Die gemeinsame Breite wird in diesem Browser gemerkt. Im Overlay bei schmalem Fenster ist sie nicht verstellbar.

## Dateien importieren

Über den roten "+ Importieren"-Button oben links stehen mehrere Wege offen: einzelne Dateien per
Dialog auswählen, einen ganzen Ordner (inklusive Unterordner) importieren, nur den Inhalt eines
Ordners in deinen Katalogordner übernehmen („Ordnerinhalt…“, siehe
[Ordnerinhalt importieren](#ordnerinhalt-importieren)), oder Dateien direkt per
Drag & Drop aus deinem Dateimanager in das Katalog-Fenster ziehen. Beim Import werden Abmessungen,
Volumen, Objektanzahl und (falls in der Datei vorhanden) Materialangaben automatisch ausgelesen,
und die App schlägt passende Hashtags vor, die du danach frei bearbeiten kannst. Automatisch
vergebene Tags wie „mehrteilig“, „miniatur“, „grossformat“ und „mehrfarbig“ erscheinen in der
eingestellten Sprache der Oberfläche; die Suche findet sie unter beiden Namen. Der Schalter „Tags
automatisch vergeben“ unter Einstellungen → Katalog → Automatische Tags (standardmäßig an) steuert das: Ist er aus,
vergeben Import, [Abgleich mit der Festplatte](#mit-der-festplatte-abgleichen) und
[Quellordner](#quellordner) keine Tags automatisch. Vorhandene Tags bleiben, von Hand kannst du
weiterhin Tags vergeben. Wie du einzelne Tags sperrst, steht unter
[Automatische Tags](#automatische-tags).

Importiert die App eine Datei, die inhaltlich bereits im Katalog vorhanden ist (exakter
Duplikat-Abgleich per Inhalts-Hash), wird das erkannt, statt sie ein zweites Mal anzulegen. In der
Ergebnisliste nennt der Grund die Katalogdatei, zu der das Duplikat passt („Gleicher Inhalt wie …“
oder „Schon im Katalog: …“), mit einem Knopf „Anzeigen“. Ist die Katalogdatei nicht eindeutig oder
nicht mehr vorhanden, steht stattdessen der allgemeine Grund.

**Datum im Dateinamen:** Unter Einstellungen → Katalog → Beim Import ist der Schalter „Dateien beim Import
umbenennen“ standardmäßig aus. Ist er an, bekommen neue Modelldateien, die in den Katalog kommen,
das lokale Datum und die Uhrzeit als Präfix, z. B. `2026-10-12_14-41_Modell.3mf` (Format
`JJJJ-MM-TT_HH-MM_`). Externe Dateien, die an ihrem Ort bleiben, werden nicht umbenannt.
Vorhandene Einträge ändern sich dadurch nicht; um Modellen, die schon im Katalog sind, ein Datum
voranzustellen, nutzt du „Mit Datum umbenennen …“ (siehe
[Schnelle Aktionen](#schnelle-aktionen-kontextmenü-und-mehrfachauswahl)).

Das Import-Menü listet „Dateien...“, „Ordner...“ und „Ordnerinhalt…“. Ein Hinweisfeld oben im Menü
erklärt, wo die Dateien landen, sobald du auf einen Eintrag zeigst: Im Dateidialog ausgewählte
Dateien kommen in den aktiven Katalogordner oder den eingerichteten Katalog-Speicherort. Ohne
Speicherort bleiben sie an ihrem Ort. Beim Ordner-Import und beim Ziehen von Dateien von außen
bleiben sie ebenfalls am bisherigen Ort. Das Ziel wird beim Start des Imports festgehalten – ein
Ordnerwechsel danach ändert nichts mehr.

![Import-Menü mit dem Hinweis, wohin Dateien kommen](bilder/43-import-menue.png)

Die Fortschrittszeile zeigt den aktuellen Schritt und bietet "Abbrechen". Bereits importierte
Dateien bleiben im Katalog. Weitere Importe warten in einer Warteschlange. Während der Suche
siehst du die Anzahl der bisher gefundenen Dateien. Öffne nach Abschluss "Details": Dort stehen
nicht importierte Dateien mit Gründen sowie importierte Dateien, die nicht abgelegt werden konnten.
"Liste kopieren" kopiert die Ergebnisliste.
Nach einem Import, der Modelle hinzugefügt hat, bieten die Fortschrittszeile, der Ergebnisdialog
und der Hinweis „Neu hinzugefügt ansehen“ an; das öffnet die Ansicht „Neu hinzugefügt“ (siehe
[Werkzeuge in der Seitenleiste](#werkzeuge-in-der-seitenleiste)).

![Importfortschritt mit „Abbrechen“](bilder/44-import-fortschritt.png)

![Import-Ergebnis mit Dateinamen und Gründen](bilder/36-import-ergebnisliste.png)

Zum Verschieben ziehst du die Karte eines Katalogmodells auf einen Ordner. Eine Vorschau
folgt dem Mauszeiger, passende Ziele werden hervorgehoben. Zugeklappte Ordner mit Unterordnern
öffnen sich beim Drüberhalten. Ziehst du ein Modell auf eine Sammlung, wird es ihr hinzugefügt.
Mehrere Modelle auf einmal zu verschieben steht unter
[Modelle verschieben und Ordner verwalten](#modelle-verschieben-und-ordner-verwalten).

### Ordnerinhalt importieren

„Importieren → Ordnerinhalt…“ übernimmt alle unterstützten Dateien eines gewählten Ordners, auch
die aus seinen Unterordnern, direkt in den aktuellen Zielordner – den aktiven Katalogordner bzw.
den Katalog-Speicherort, wenn „Alle“ gewählt ist. Anders als bei „Ordner...“ wird die Struktur des
Quellordners im Katalog nicht nachgebaut, und der Quellordner selbst wird nicht übernommen. Die
Dateien werden wie bei „Dateien...“ in den Zielordner verschoben (wenn ein Katalog-Speicherort
eingerichtet ist). Dateien mit gleichem Namen werden nicht überschrieben und bleiben im Quellordner.
Leere Quellordner bleiben auf der Festplatte erhalten. Die Fortschrittszeile nennt diesen Import
„Ordnerinhalt“.

### Quellordner

Quellordner sind Ordner, in denen neue Modelle auftauchen, z. B. dein Downloads-Ordner. Die App
schaut auf Anforderung hinein und verschiebt die Dateien, die du auswählst, in den Katalog. Von
selbst passiert nichts.

- **Einrichten:** Einstellungen → Katalog → „Quellordner“. „Ordner hinzufügen …“ fügt einen
  Ordner hinzu, „Entfernen“ nimmt ihn aus der Liste. Ein Quellordner darf nicht der Katalogordner
  selbst oder darin liegen und kein Systemordner sein. Während ein Import läuft, lässt sich die
  Liste nicht ändern.
- **Suchen:** „Importieren → Quellordner nach neuen Dateien durchsuchen“ sucht in allen Quellordnern nach neuen Modellen.
  Ein Hinweis nennt das Ergebnis („N neue Dateien im Quellordner …“, „Keine neuen Dateien in den
  Quellordnern“); „Ansehen“ öffnet die Liste, „Später“ schließt den Hinweis. Vor deiner
  Bestätigung wird nichts verschoben.
- **Beim Start suchen:** Der Schalter „Beim Start nach neuen Dateien suchen“ (standardmäßig aus) lässt die App
  einmal nach dem Start suchen. Sie zeigt dann nur einen Hinweis.
- **Dialog „Neue Dateien im Quellordner“:** Hake die gewünschten Dateien an. „N in den Katalog
  verschieben“ verschiebt sie wie bei einem normalen Import in den Katalogordner. „Ausgewählte
  ablehnen“ lässt die Dateien, wo sie sind, und die App bietet sie nicht mehr an. Dateien mit
  gleichem Inhalt wie ein Modell im Katalog sind nicht vorausgewählt.
- **Abgelehnte Dateien:** Die Einstellungen zeigen „Abgelehnte Dateien: N“. „Abgelehnte Dateien wieder anbieten“
  sorgt dafür, dass die App sie bei der nächsten Quellordnersuche wieder anbietet; sie sucht dabei nicht selbst.
- - **Browser-Version:** „Importieren (Kopie)“ kopiert den ganzen Quellordner flach in den
  Katalogordner; Unterordner werden dabei nicht nachgebaut, die Originale bleiben unverändert.
  Pfade außerhalb der freigegebenen Wurzeln lehnt der Server sofort ab.
- Ein Quellordner, der nicht erreichbar ist, ist mit „nicht erreichbar“ markiert. Bricht die
  Prüfung bei sehr vielen Einträgen ab, weist ein Hinweis darauf hin, dass es weitere Dateien geben
  kann.

### Archive entpacken

Importierst oder ziehst du ein einzelnes Archiv (`.zip`, `.7z`, `.rar`, `.tar`, `.tar.gz`/`.tgz`,
`.tar.bz2`, `.tar.xz`, `.tar.zst`) statt einzelner Modell-Dateien, öffnet sich vor dem eigentlichen
Import ein Dialog:

- **Zielordner** — vorbelegt mit dem aktiven Katalogordner bzw. deinem Speicherort, über
  „Ändern…" änderbar. Jedes Archiv bekommt darin einen eigenen Unterordner. Als Ziel möglich sind
  nur Katalogordner oder ein in einem Ordner-Auswahldialog der App (z. B. über „Ändern…") gewählter
  Ordner; Ordner, die geschützte Bereiche
  enthalten — etwa dein Home-Verzeichnis selbst —, lehnt die App als Ziel ab (wähle dann einen
  Unterordner, z. B. `~/3D-Drucke`).
- **Konflikt, wenn der Unterordner schon existiert** — du wählst zwischen „Neuen Ordner mit
  Nummer anlegen" und „Zusammenführen" (vorhandene Dateien bleiben dabei unverändert, übersprungene
  werden im Ergebnis gezählt).
- **Checkbox „Archive nach dem Entpacken löschen"** — standardmäßig aus. Ist sie aktiv, wird das
  Original-Archiv nur gelöscht, wenn wirklich alles entpackt wurde. Wurde etwas nicht entpackt
  (gesperrte Dateitypen, unsichere Einträge oder beim Zusammenführen bereits vorhandene Dateien),
  bleibt das Archiv liegen — das Ergebnis-Banner nennt den Grund.
- **Ausgegraute Zeilen** — Archive, die keine Modelle enthalten, beschädigt, verschlüsselt oder in
  einem nicht unterstützten Format sind, werden in der Liste grau dargestellt und beim Entpacken
  automatisch übersprungen.

Schlägt bereits die Prüfung des Archivs fehl (z. B. weil es zwischenzeitlich verändert oder
gelöscht wurde), öffnet sich kein Dialog — stattdessen zeigt das Ergebnis-Banner
„<Name> fehlgeschlagen: <Fehler>" an, bis du es wegklickst.

Aus Sicherheitsgründen werden Programme, Skripte und Verknüpfungen aus Archiven nie entpackt;
passwortgeschützte und mehrteilige Archive werden erkannt, aber nicht entpackt. Enthält ein RAR-Archiv
eine einzelne Datei über 1 GB, schlägt das ganze Archiv fehl (bereits Entpacktes wird wieder
entfernt). Datei-Verweise in RAR-Archiven (mit `rar -oi` erzeugt) werden nicht aufgelöst: Sie
werden übersprungen, als leere Datei angelegt oder lassen bei einem Prüfsummenfehler das ganze
Archiv scheitern. Der Ordner-Import entpackt weiterhin keine
enthaltenen Archive.

Enthält ein Archiv auch Dateien, die keine Modelle sind (z. B. TXT oder PDF), werden sie ebenfalls
entpackt. Der Ergebnishinweis und der Reiter „Archive“ unter „Details“ nennen dann, wie viele
weitere Dateien entpackt, aber nicht in den Katalog aufgenommen wurden (der Katalog zeigt nur
Modelle) und dass sie im Zielordner liegen.

![Dialog zum Entpacken von Archiven](bilder/21-archiv-entpacken.png)

### Von außen geöffnete Dateien (nur ansehen)

Eine Modelldatei, die dem Programm von außen übergeben wird (zum Beispiel in der Kommandozeile),
landet nicht von allein im Katalog: Ein Import verschiebt die Datei, und wer eine Datei nur
ansehen will, will nicht, dass sie zum Beispiel aus dem Downloads-Ordner verschwindet.

- Liegt die Datei schon im Katalog (erkannt an ihrem Ort oder ihrem Inhalt), öffnet sich ihre
  Detailseite wie nach einem Doppelklick auf eine Karte.
- Sonst zeigt der Dialog **Nur ansehen** die Datei in der 3D-Ansicht. **Zum Katalog hinzufügen**
  startet den normalen Import in den gerade gewählten Ordner (die Datei wird dorthin verschoben,
  wie bei jedem Import); **Schließen** lässt die Datei unberührt.
- Mehrere Dateien auf einmal öffnen eine Liste statt der 3D-Ansicht. Sie nennt, wie viele davon
  schon im Katalog sind; **Zum Katalog hinzufügen** importiert die neuen und überspringt die übrigen.
- Solange ein Import läuft, ist **Zum Katalog hinzufügen** abgeschaltet.

## Katalog durchsuchen und organisieren

Oben rechts neben "Importieren" wechselst du zwischen drei Ansichten: **Raster** (Bildkacheln,
siehe Screenshot oben), **Ordner** und **Liste**.
Deine Auswahl bleibt pro Browser- bzw. App-Profil unabhängig vom Konto auch nach einem Neustart oder einer erneuten Anmeldung erhalten.

![Katalog in der Listen-Ansicht](bilder/03-katalog-liste.png)

Die Liste zeigt zusätzliche Spalten (Tags, Volumen, Dateigröße) und lässt sich per Klick auf die
Spaltenüberschrift sortieren.

Die Filterleiste über den Modellen zeigt aktive Ordner-, Tag-, Sammlungs- und Suchfilter sowie
die gewählte Werkzeugansicht, Nutzung und Druckstatus. Über die Schließen-Knöpfe entfernst du
Filter einzeln. "Filter zurücksetzen" setzt sie gemeinsam zurück (es werden keine Modelle gelöscht).

![Aktive Filter über den Modellen](bilder/34-filterleiste.png)

In derselben Leiste stehen zwei Auswahlfelder: **Nutzung** („Alle“, „Kommerziell erlaubt“, „Nur
privat“, „Nicht angegeben“ – abgeleitet aus der [Lizenz](#lizenz-und-nutzung) des Modells) und
**Druckstatus** („Alle“, „Gedruckt“, „Noch nicht gedruckt“). Beide lassen sich miteinander und mit
Ordner, Tag, Suche und den übrigen Filtern kombinieren; eine aktive Auswahl erscheint zusätzlich
als Chip, den du entfernen kannst.

![Filter für Nutzung und Druckstatus und das Sortiermenü](bilder/42-filter-sortierung.png)

Ein Auswahlfeld **Ersteller** erscheint, sobald mindestens ein Modell einen Ersteller hat. Es listet die Ersteller mit der Zahl der Modelle in Klammern (gezählt über den ganzen Katalog wie die Ordnerzähler; Schreibweisen, die sich nur in Groß-/Kleinschreibung oder Leerzeichen unterscheiden, zählen als einer und erscheinen in der häufigsten Schreibweise). Es lässt sich mit allen anderen Filtern kombinieren und erscheint als Chip, den du entfernen kannst. Wie du einen Ersteller setzt, steht unter [Ersteller](#ersteller).

Ein weiteres Auswahlfeld, **Passt auf**, erscheint, sobald bei mindestens einem Drucker des Printer
Managers ein Bauraum eingetragen ist. Es listet diese Drucker („Alle“ zeigt alles). Ist ein Drucker
gewählt, bleiben nur Modelle sichtbar, die auf dessen Druckbett passen; Modelle mit unbekannter
Größe bleiben ebenfalls sichtbar. Wie die Passung beurteilt wird, steht unter
[Druckbett](#druckbett).

**Nach Druckdaten filtern.** Die Filterleiste hat außerdem fünf Knöpfe für Werte, die aus den
3MF-Dateien gelesen wurden: **Zieldrucker**, **Düse**, **Layerhöhe**, **Druckzeit** und **Farbe**.
Jeder öffnet eine Liste der Werte, die in deinem Katalog vorkommen, mit der Zahl der Dateien, die
sie haben, und der Zahl der Dateien ohne diese Angabe; du kannst mehrere ankreuzen. Innerhalb eines
Knopfs gelten die Auswahlen als Alternativen (einer der gewählten Drucker); verschiedene Knöpfe
müssen alle zutreffen. Die Druckzeit wählst du in Stufen (unter 1 h, 1–4 h, 4–12 h, ab 12 h; die
Untergrenze zählt mit, die Obergrenze nicht), gerechnet wird die Summe aller Platten. Bei Farben
legst du fest, ob ein Modell **eine** der gewählten Farben (ODER) oder **alle** (UND) haben muss. Die
Layerhöhe ist der Wert der Projekteinstellungen, nicht zwingend die Höhe jedes Objekts.

Filtern lassen sich nur gelesene Dateien. Fehlt einer Datei der Wert eines aktiven Filters (zum
Beispiel eine Datei ohne Druckdaten, eine STL-Datei oder eine noch nicht gelesene 3MF-Datei), gilt
sie weder als passend noch als unpassend: Eine Zeile über den Modellen sagt, wie viele solche
Dateien ausgeblendet sind, und bietet „Einblenden“ an; sie erscheinen dann mit „Angabe fehlt: …“.
Wurden einige der ausgeblendeten Dateien nie gelesen, sagt die Zeile auch, wie viele, und hat einen
Knopf „Nachlesen …“, der Einstellungen → Katalog → Druckdaten öffnet, wo
[Druckdaten nachlesen](#druckdaten-nachlesen) steht. Solange ein Druckdaten-Filter aktiv ist,
zeigen die Karten Zieldrucker, Druckzeit, Layerhöhe, Düse und Farbpunkte sowie einen Zugang zur
[Plattenübersicht](#plattenübersicht). Ein fehlender Wert wird nie als 0 angezeigt. „Filter
zurücksetzen“ setzt auch diese Filter zurück.

Unter "Sortieren" wählst du "Name", "Importdatum", "Änderungsdatum", "Dateigröße", "Volumen",
"Druckstatus" oder "Zuletzt angesehen". Alle lassen sich in beide Richtungen sortieren: etwa
"Älteste zuerst" oder "Neueste zuerst" für Datumswerte, "A → Z" oder "Z → A" für Namen und
"Noch nicht gedruckte zuerst" oder "Gedruckte zuerst" für den Druckstatus. Innerhalb jeder
Druckstatus-Gruppe sind die Modelle nach Name geordnet.

"Tags filtern …" durchsucht die Tag-Liste der Seitenleiste. Der Knopf unter der Liste blendet
auch Tags mit nur einem Modell ein. Beim Hinzufügen von Tags in den
Modelldetails erscheinen vorhandene Tags als Vorschläge. Farbpunkte kennzeichnen die Tags in
Seitenleiste, Detailbereich und Detailseite. Zieh den Rand der Seitenleiste, um ihre Breite zu
ändern. "Alle Ordner zuklappen" klappt den Baum ein. Symbole unterscheiden Ordner, Sammlungen und Tags.

### Ordner mit oder ohne Unterordner

Wählst du in der Seitenleiste einen Ordner, zeigt die Liste seine eigenen Modelle **und** die aller Unterordner. Willst du nur sehen, was direkt in diesem Ordner liegt, schalte in der Kopfzeile **Unterordner einbeziehen** aus (ein Schalter neben Ansicht und Sortierung; er erscheint nur, solange ein Ordner gewählt ist). Die Kopfzeile nennt dann zum Beispiel „8 Modelle · Unterordner ausgeblendet“; bei eingeschaltetem Schalter steht dort „17 Modelle · 8 direkt, 9 aus Unterordnern“.

- Die Wahl gilt für alle Ordner und bleibt nach einem Neustart erhalten. In der Desktop-App wirkt sie sofort in beiden Fenstern. Du kannst sie auch unter Einstellungen → Allgemein → Bedienung ändern und zurücksetzen („Unterordner im Ordner einbeziehen“).
- „Alle Modelle“, Sammlungen und die Werkzeugansichten (etwa „Neu“) bleiben unberührt. Die Zahlen im Ordnerbaum bleiben die Gesamtzahl samt Unterordnern. „Alle auswählen“ (`Strg+A`) markiert wie bisher nur die Modelle direkt im Ordner.
- Auch die Ansichten **Ordner** (unten) und **Liste** bleiben unverändert; sie zeigen immer jeden Ordner als eigenen Abschnitt, samt Unterordnern. Der Schalter erscheint dort nicht, nur im Raster.

### Ordner-Ansicht

Die Ansicht **Ordner** gruppiert deine Modelle nach der echten Ordnerstruktur auf der Festplatte —
wie in einem Datei-Explorer, mit Unterordnern eingerückt und einer durchgehenden Verbindungslinie:

![Ordner-Ansicht als Kachel-Raster](bilder/16-ordner-ansicht.png)

Jede Ordner-Kopfzeile zeigt die Gesamtzahl der enthaltenen Dateien, inklusive aller Unterordner.
Per Klick auf die Kopfzeile klappst du einen Ordner ein oder aus — der Zustand bleibt über einen
Neustart der App erhalten. Dateien ohne Ordner erscheinen als letzte Sektion "Ohne Ordner". Sowohl
Ordner-Kopfzeilen als auch einzelne Dateien lassen sich innerhalb dieser Ansicht direkt per Maus
verschieben, genau wie in der Seitenleiste — das Verschieben wirkt sich sofort auch auf der
Festplatte aus.

Dieselbe Gruppierung funktioniert auch in der Listen-Darstellung:

![Ordner-gruppierte Listen-Ansicht](bilder/17-liste-gruppiert.png)

Zum Organisieren stehen dir insgesamt drei unabhängige Mechanismen zur Verfügung, die du beliebig
kombinieren kannst:

- **Ordner** (Sidebar links) — echte Verzeichnisse auf der Festplatte, siehe oben.
- **Tags** — frei vergebene Hashtags, in der Sidebar unter "Tags" gesammelt, anklickbar zum
  Filtern.
- **Sammlungen** — mehrere Modelle explizit zu einem Projekt zusammenfassen (siehe unten,
  [Sammlungen](#sammlungen)).

Über das Suchfeld oben in der Sidebar filterst du nach Name, Tag, Ersteller oder Dateipfad — ein
Treffer in irgendeinem dieser Felder reicht. Mit `/` springst du außerhalb von Textfeldern in die Suche, wenn Einzeltasten-Kürzel eingeschaltet sind.

**Tastaturkürzel:** `/` fokussiert die Suche, die Pfeiltasten navigieren räumlich im Raster (Hoch/
Runter springt anhand der tatsächlich sichtbaren Kachel-Position zur nächsten Zeile, Links/Rechts
zum nächsten/vorherigen Modell), die Leertaste schaltet die Mehrfachauswahl-Checkbox des gerade
ausgewählten Modells um, und Entf/Rücktaste öffnet bei aktiver Mehrfachauswahl die
Löschen-Bestätigung (siehe [Mehrfachauswahl](#schnelle-aktionen-kontextmenü-und-mehrfachauswahl)).
Keines davon greift, solange du gerade in einem Textfeld tippst.

Beim Navigieren mit Tab ist der Tastaturfokus sichtbar. Strg+A (Cmd+A unter macOS) wählt alle
sichtbaren Modelle aus. Escape hebt die Auswahl auf oder schließt ein Menü oder einen Dialog.
Im Suchfeld verlässt Escape das Feld, ohne den Suchtext zu löschen. "Tastenkürzel und Tipps"
öffnest du mit `?`, dem Hilfesymbol in der Kopfzeile oder unter Einstellungen → Allgemein → Bedienung.
Einstellungen → Allgemein → Bedienung → "Einzeltasten-Kürzel" schaltet Kürzel wie `/` und `?` ab.
Strg/Cmd-Kürzel bleiben verfügbar. Sind Einzeltasten-Kürzel eingeschaltet, verschiebt `M` die
ausgewählten Modelle in einen Ordner. `F2` benennt den fokussierten Ordner im Ordnerbaum um, und
Strg+Z (Cmd+Z unter macOS) macht das letzte Verschieben, Umbenennen eines Ordners oder „In den
Papierkorb“ rückgängig
(siehe [Modelle verschieben und Ordner verwalten](#modelle-verschieben-und-ordner-verwalten)).

Screenreader sagen Modellkarten und Listenzeilen mit Namen und Auswahlstatus an und nennen die
Anzahl der ausgewählten Modelle.

![Tastenkürzel und Tipps](bilder/37-tastenkuerzel-dialog.png)

### Automatische Tags

Beim Import vergibt die App selbst Tags, wo sie etwas an einem Modell erkennt, etwa „mehrteilig“,
„miniatur“, „grossformat“ oder „mehrfarbig“. Weitere dieser automatischen Tags erscheinen jetzt in
der App-Sprache: Deckel, Schublade, Haken, Vase, Box, Organizer, Wandhalterung, Schlüsselanhänger,
Spielzeug, Zahnrad, Werkzeug, Adapter, Ersatzteil, Lampe und klein. Gespeichert wird der deutsche
Name; von Hand getippte Namen wie „lid“ oder „couvercle“ werden mit „deckel“ zusammengeführt.

- **Ausschalten:** Einstellungen → Katalog → Automatische Tags → „Tags automatisch vergeben“. Ist der Schalter aus,
  vergeben Import, Abgleich mit der Festplatte und Quellordner keine Tags automatisch. Vorhandene
  Tags bleiben, von Hand kannst du weiterhin Tags vergeben.
- **Einzelnen Tag sperren:** Bei einem Tag, den die App dem Modell selbst vergeben würde, bietet
  das ✕ in der Detailansicht zwei Möglichkeiten: „Nur entfernen“ (bei anderen Modellen kann der Tag
  wieder automatisch vergeben werden) und „Entfernen und nicht mehr automatisch vergeben“. Der
  gesperrte Tag wird bei neuen Importen und Abgleichen nicht mehr vergeben, in jeder Sprache und
  unabhängig von Groß- und Kleinschreibung. Von Hand kannst du ihn weiterhin vergeben.
- **Sperre aufheben:** Einstellungen → Katalog → Automatische Tags listet alle gesperrten Tags unter „Gesperrte
  automatische Tags“. „Sperre aufheben“ beendet eine Sperre. Die Sperrliste gilt weiter, falls du
  „Tags automatisch vergeben“ aus- und wieder einschaltest.
- **Wenn eine Einstellung nicht gelesen oder gespeichert werden kann:** Einstellungen zeigen
  „Einstellung wird geladen …“, solange sie einen Wert lesen. Scheitert das Lesen, bleibt die
  Einstellung sichtbar, mit der Meldung „Einstellung konnte nicht geladen werden.“ und der Taste
  „Erneut laden“; der Schalter bleibt gesperrt, bis der Wert bekannt ist, und zeigt nie einen
  geratenen Zustand. Scheitert das Speichern, meldet das eine Warnung und der bisherige Wert bleibt
  (beim Startmenü-Eintrag, der Dateien ändert, wirst du gebeten, die Einstellung erneut zu laden).

### Modelle verschieben und Ordner verwalten

- **Mehrere Modelle auf einmal verschieben:** Zieh eine der ausgewählten Karten auf einen Ordner;
  alle ausgewählten Karten wandern mit, und der Ordner zeigt die Anzahl. Alternativ nutzt du
  „Verschieben nach …“ (Auswahlleiste: „Verschieben …“, Kontextmenü oder Taste `M`). Das öffnet
  einen Dialog mit dem Ordnerbaum: Mit den Pfeiltasten einen Ordner wählen, Enter verschiebt, Esc
  bricht ab. Der Hinweis nennt den Ordner und sagt, welche Dateien übersprungen wurden oder
  fehlschlugen (z. B. weil im Zielordner schon eine Datei gleichen Namens liegt oder die Datei auf
  der Festplatte fehlt). Verschobene Dateien behalten Berechtigungen und Änderungszeit der
  Originaldatei.
- **Rückgängig:** „Rückgängig“ im Hinweis oder Strg+Z (Cmd+Z unter macOS) nimmt das Verschieben
  von Modellen, das Verschieben von Ordnern, das Umbenennen von Ordnern und „In den Papierkorb“
  zurück, auch mehrere Schritte hintereinander, solange die App läuft.
- **Ordner umbenennen:** Im Ordnerbaum einen Ordner per Rechtsklick auf „Umbenennen“ wählen oder
  `F2` drücken. Der Ordner wird auch auf der Festplatte umbenannt, seine Modelle wandern mit. Der
  Name darf weder „/“ noch „\“ enthalten. Beim Umbenennen oder Verschieben eines Ordners wandern
  auch Dateien mit, deren Katalogeintrag nicht diesem Ordner zugeordnet ist, sowie Einträge im
  Papierkorb darunter. Ist der neue Pfad schon von einem anderen Eintrag belegt, wird das
  Umbenennen bzw. Verschieben abgebrochen und nichts geändert.
- **Ordner löschen:** Rechtsklick auf einen Ordner und „In den Papierkorb legen …“. Seine Modelle
  kommen in den App-[Papierkorb](#der-papierkorb) (7 Tage, wiederherstellbar). Andere Dateien im
  Ordner, etwa Bilder oder Notizen, bleiben auf der Festplatte liegen und werden nicht angefasst;
  der Ordner selbst wird nur von der Festplatte entfernt, wenn er leer ist. Der Katalogordner und
  die Ordner darüber lassen sich nicht in den Papierkorb legen.
- **Auf der Festplatte fehlende Ordner:** Ein Ordner, den es auf der Festplatte nicht mehr gibt,
  ist im Ordnerbaum mit „fehlt auf der Festplatte“ markiert und wird vom
  [Abgleich mit der Festplatte](#mit-der-festplatte-abgleichen) gemeldet.

### Mit der Festplatte abgleichen

Legst du Dateien in deinen Katalogordnern außerhalb der App an, verschiebst oder löschst du sie
(z. B. im Dateimanager), bringt **Aktualisieren** den Katalog auf den neuesten Stand. Der Knopf
steht in der Kopfzeile neben „Importieren“ und nur in der Katalogansicht; **F5** macht dasselbe,
solange kein Dialog offen ist. Wenn du auf den Knopf zeigst, siehst du, wann zuletzt abgeglichen
wurde („Noch nie“, falls noch nicht). Während ein Import läuft, ist er deaktiviert.

![Knopf „Aktualisieren“ in der Kopfzeile](bilder/39-festplatten-abgleich.png)

Aktualisieren schaut zuerst nur nach – erst nach deiner Bestätigung ändert sich etwas:

- **Alles stimmt überein:** Unten im Fenster erscheint kurz der Hinweis „Alles aktuell“.
- **Sonst** öffnet sich der Dialog „Abgleich mit der Festplatte“. Er zählt „neue Dateien“, „neue
  Ordner“ und „fehlende Dateien“ und listet sie unter „Neu auf der Festplatte“ und „Auf der
  Festplatte nicht mehr vorhanden“ auf (der Pfad innerhalb des Katalogordners, darunter der
  Katalogordner). Neue Ordner erscheinen nur, wenn sie neue unterstützte Dateien enthalten; leere
  Ordner bleiben außen vor. „Änderungen übernehmen“ legt die neuen Dateien und Ordner im Katalog
  an, „Später“ schließt den Dialog, ohne etwas zu ändern.
- **Umbenannt oder verschoben:** Dateien, die außerhalb der App umbenannt oder verschoben wurden
  (z. B. im Dateimanager, auch ein umbenannter Ordner), erkennt die App am identischen Inhalt und
  listet sie unter „Umbenannt oder verschoben“, standardmäßig angehakt. Beim Übernehmen bleibt der
  vorhandene Katalogeintrag mit Tags, Favorit, Notizen, Druckprotokoll und Sammlungen erhalten,
  statt einen zweiten, leeren anzulegen; wurde ein ganzer Ordner umbenannt, folgt der Ordnereintrag.
  Eine Zuordnung erfolgt nur, wenn sie eindeutig und die Datei unverändert ist. Sonst bleibt die
  Datei unter „neu“ und „fehlt“.
- **Gleicher Inhalt wie ein vorhandenes Modell:** Neue Dateien mit dem gleichen Inhalt wie ein
  Modell, das schon im Katalog ist, stehen getrennt und sind standardmäßig nicht angehakt. Sie
  aufzunehmen erzeugt ein zweites Modell mit denselben Daten. Nimmst du sie nicht auf, bleiben sie
  im Ordner, und der Abgleich merkt sie sich (nach Pfad und Größe): Sie werden nicht mehr angeboten
  und nicht erneut gelesen. Sie erscheinen wieder, wenn das Original aus dem Katalog verschwunden ist
  oder die Datei ihre Größe ändert. Sind Kopien gelistet, geht „Änderungen übernehmen“ auch ohne
  Häkchen; so lehnst du sie ab. In den Einstellungen zeigt „Abgleich mit der Festplatte“ die Zeile
  „N gemerkte Kopien“ mit „Anzeigen …“ (die Liste, mit dem Modell, von dem jede eine Kopie ist) und
  „Gemerkte Kopien wieder anbieten“ (alle werden beim nächsten Abgleich wieder angeboten). „Wie werden Kopien erkannt?“ erklärt die Erkennung.
- **Alle auswählen / Keine:** Jeder Eintrag hat ein eigenes Kästchen. „Alle auswählen“ und „Keine“
  haken alle Einträge der Listen für neue Dateien und für Dateien mit gleichem Inhalt wie ein
  vorhandenes Modell an bzw. ab.
- **Dateien im Papierkorb:** Eine neue Datei, deren Pfad noch vom [Papierkorb](#der-papierkorb)
  belegt ist, wird übersprungen. Ein Hinweis zählt diese Dateien: Stelle sie dort wieder her oder
  leere den Papierkorb und gleiche danach erneut ab. Der Dialog öffnet sich auch, wenn das der
  einzige Befund ist.
- **Fehlende Dateien bleiben standardmäßig erhalten.** Ihre Einträge bleiben im Katalog und
  tauchen weiterhin in der Katalogprüfung auf (Einstellungen → Wartung → Katalog prüfen). Zum Entfernen setzt du
  den Haken bei „Fehlende Dateien aus dem Katalog entfernen“; der Knopf heißt dann „Änderungen
  übernehmen“ (mit neuen Dateien) oder „Entfernen“ (nur fehlende Dateien). Entfernte Einträge
  landen im [Papierkorb](#der-papierkorb) und lassen sich dort wiederherstellen; Notizen, Tags und
  Verbrauch gehen verloren, sobald sie von dort endgültig gelöscht werden. Ordner, die es auf der
  Festplatte nicht mehr gibt, werden nur gemeldet („N Ordner fehlen“, im Ordnerbaum mit „fehlt auf
  der Festplatte“ markiert); ist die Option angehakt, wird der Ordnereintrag zusammen mit seinen
  fehlenden Modellen entfernt (in den Papierkorb).
- **Nichts zu übernehmen:** Gibt es weder neue Dateien noch neue Ordner und hast du die
  Entfernen-Option nicht angehakt, bietet der Dialog nur „Schließen“.
- **Nicht lesbare Ordner** werden mit ihren Pfaden aufgelistet („N Ordner konnten nicht gelesen
  werden“); der Rest wird trotzdem abgeglichen. **Nicht lesbare Dateien** werden übersprungen und
  nach dem Übernehmen mit Pfad angezeigt („N Dateien konnten nicht gelesen werden“); alle lesbaren
  Dateien werden trotzdem importiert.
- **Nicht erreichbarer Katalogordner** (z. B. ein nicht verbundenes Netzlaufwerk oder USB-Laufwerk
  oder ein leerer bzw. nicht eingebundener Ordner): Der Abgleich bricht mit „Ein Katalog-Ordner
  ist nicht erreichbar. Bitte die Verbindung prüfen. Entferne den Ordner aus dem Katalog oder
  verbinde ihn neu.“ und dem Pfad ab, und der Katalog bleibt unverändert. Dateien auf einem solchen
  Ordner gelten nie als fehlend. „Erneut versuchen“ wiederholt die Prüfung. Weitere Meldungen: „Der
  Katalog hat sich geändert. Bitte erneut abgleichen.“ (zwischen Vorschau und Übernehmen hat sich
  etwas geändert), „Ein Pfad hat sich geändert. Bitte erneut abgleichen.“, „Eine Datei konnte nicht
  eingelesen werden. Der Katalog bleibt unverändert.“ und „Der Abgleich ist fehlgeschlagen. Bitte
  erneut versuchen.“
- **Nach dem Übernehmen** fasst ein Hinweis „N neue Dateien · N neue Ordner · N Dateien entfernt“
  zusammen, und die neuen Einträge werden kurz hervorgehoben.

**Beim Start abgleichen:** Unter Einstellungen → Katalog → Katalogordner abgleichen lässt
der Schalter „Katalogordner beim Start abgleichen“ die App beim Start im Hintergrund deine Katalogordner prüfen.
Ein Hinweis erscheint nur, wenn sich etwas geändert hat („Beim Start gefunden: …“); sonst passiert
nichts. Bei großen Katalogen oder Netzlaufwerken kann das etwas dauern. Der zweite Schalter, „Neue
Dateien und erkannte Umbenennungen automatisch übernehmen“, übernimmt neue Dateien und erkannte Umbenennungen beim Start ohne
Rückfrage. Er wirkt nur zusammen mit „Katalogordner beim Start abgleichen“, entfernt nie etwas aus dem Katalog und
nimmt keine Dateien mit gleichem Inhalt wie ein vorhandenes Modell auf; die entscheidest du weiter
im Abgleich-Dialog (F5).

![Dialog „Abgleich mit der Festplatte“ mit neuen und fehlenden Dateien](bilder/40-festplatten-abgleich-dialog.png)

## Ein Modell im Detail ansehen

Ein Doppelklick auf ein Modell öffnet die volle Detailseite:

![Modell-Detailseite](bilder/04-modell-detailseite.png)

Oben rechts im Vorschaubereich schaltest du zwischen **3D-Ansicht** (freies Drehen per
Maus-Ziehen, plus Auto-Rotation und 15°-Schritt-Buttons) und dem hinterlegten **Bild** um — welche
der beiden standardmäßig angezeigt wird, legst du in den Einstellungen unter "Modellvorschau"
fest. Rechts siehst du alle Metadaten (Maße, Volumen, geschätztes Gewicht, Material, Dateigröße,
Importdatum, Ersteller), darunter ein Feld für eine **Quelle** (z. B. ein Link zur
Modell-Herkunftsseite) sowie deine Hashtags mit Möglichkeit, weitere hinzuzufügen oder zu
entfernen. Wurde die Datei bereits in OrcaSlicer oder Bambu Studio gesliced, liest die App das
reale Filamentgewicht direkt aus den Slicer-Metadaten statt es nur grob zu schätzen — inklusive
Aufschlüsselung pro Druckplatte und Filament sowie einer geschätzten Materialkosten-Summe, wenn
passende Spulen im Material Manager hinterlegt sind. Bei 3MF-Dateien fasst die Karte
[Druckdaten aus der Datei](#druckdaten-aus-der-datei) diese Werte zusammen mit Druckzeit,
Zieldrucker, Betttyp, Layerhöhe und Düse zusammen. Über den "Metadaten neu einlesen"-Knopf holst du
diese Werte nachträglich nach, falls du eine bereits katalogisierte Datei erst später im Slicer
nachgesliced hast.

Bei Modellen, die von Makerworld heruntergeladen wurden, nennen die Metadaten zusätzlich die
**Plattform**, die **Modell-ID** und die **Profil-ID**. Die App liest sie aus der 3MF-Datei; bei
Dateien ohne Plattform wird nichts angezeigt. Bei Modellen, die schon im Katalog sind, füllt
„Metadaten neu einlesen“ sie nach.

Unten links kannst du das Modell als **gedruckt** markieren und es zur **Warteschlange**
hinzufügen. Mit dem **Herz** markierst du es als Favorit; alle Favoriten findest du unter
„Werkzeuge → Favoriten“.

Mit "Vorheriges Modell" und "Nächstes Modell" oder den Pfeiltasten Links/Rechts außerhalb von
Eingabefeldern wechselst du durch die aktuelle Modellreihenfolge. Neben den Knöpfen steht die
Position. Bei laufenden Eingaben wählst du vor dem Wechsel "Weiter bearbeiten" oder
"Verwerfen und wechseln".

Die 3D-Vorschau bietet bei vorhandenen Farbdaten "Dateifarben" oder "Einfarbig".
Farbdaten sind Standard-3MF-Materialien oder, bei Projekten aus Bambu Studio und OrcaSlicer, das
Filament jedes Teils und bemalte Flächen; ein unterteiltes bemaltes Dreieck zeigt seine
überwiegende Farbe. Hat eine Datei Farben, die die Vorschau nicht darstellen kann, sagt die
3D-Ansicht das in einem kurzen Hinweis.
Die Legende erklärt die Dateifarben. Bei 3MF-Dateien mit mehreren Druckplatten aus Bambu Studio,
OrcaSlicer oder Creality Print lautet die Plattenleiste unter der Vorschau „Alle“, Pfeil zurück,
Plattennummern, Pfeil vor. Zeigst du auf eine Nummer, erscheinen „Platte n“ und der Name der
Platte. Die gewählte Platte wird eingepasst und die Legende zeigt nur ihre Farben; solange die
Leiste den Fokus hat, blättern die Pfeiltasten Links/Rechts durch die Platten, und bei der
ersten oder letzten Platte wird der Pfeil grau. Bei mehr als 12 Platten ersetzt ein Zähler wie
„3 / 14“ mit dem Plattennamen die Nummern.

![3D-Vorschau mit Plattenleiste](bilder/35-platten-leiste.png)

"Im Dateimanager anzeigen" zeigt die Datei von der Detailseite, dem Detailbereich oder dem
Karten-Kontextmenü aus an. Unter macOS heißt die Aktion "Im Finder anzeigen", unter Windows
"Im Explorer anzeigen".

Kann die 3D-Vorschau nicht angezeigt werden, erklärt eine Karte im Vorschaubereich den Grund,
statt ihn leer zu lassen (das hinterlegte Bild bleibt dahinter sichtbar, falls es eines gibt):

- **„Die Datei wurde nicht gefunden“** — prüfe den Speicherort oder entferne den Eintrag aus dem
  Katalog. Die Karte zeigt den Pfad und bietet „Im Dateimanager öffnen“ und „Aus dem Katalog
  entfernen“.
- **„Die Datei lässt sich nicht lesen“** — sie ist beschädigt, gesperrt oder enthält keine
  darstellbare Geometrie; prüfe, ob ein anderes Programm sie geöffnet hat. Die Karte bietet „Im
  Slicer öffnen“.
- **„Das Modell ist für die 3D-Ansicht zu groß“** — es überschreitet die Grenzen der App (zum
  Beispiel binäre STL-Dateien mit mehr als 6 Millionen Dreiecken, ASCII-STL über 256 MiB, OBJ
  über 128 MiB oder 3MF-Modelle mit mehr als 6 Millionen Dreiecken). Nutze das Vorschaubild oder
  öffne es im Slicer.
- **„Die 3D-Ansicht wird auf diesem Rechner nicht unterstützt“** — WebGL ist nicht verfügbar. Nutze
  das Vorschaubild oder öffne die Datei im Slicer.
- Ein Dateityp ohne 3D-Vorschau zeigt „Dieser Dateityp unterstützt keine 3D-Vorschau“. Bei
  unerwarteten Fehlern bietet die Karte zusätzlich „Problem melden“.

![3D-Fehlerkarte „Die Datei wurde nicht gefunden“](bilder/45-3d-fehlerkarte.png)

### Lizenz und Nutzung

Jedes Modell kann eine **Lizenz** tragen. Im Detailbereich und auf der Detailseite hat der
Abschnitt „Lizenz“ ein Auswahlfeld. Zur Wahl stehen „Nicht gesetzt“, die Creative-Commons-Vorgaben
(CC BY, CC BY-SA, CC BY-NC, CC BY-NC-SA, CC BY-ND, CC BY-NC-ND, CC0), „Nur private Nutzung“,
„Kommerzielle Nutzung erlaubt / Lizenz erworben“, „Eigene Konstruktion“ und „Andere…“. „Andere…“
öffnet ein freies Textfeld „Lizenztext“ (bis 200 Zeichen). „Lizenz speichern“ speichert sie; auf
der Detailseite zählt eine geänderte, nicht gespeicherte Lizenz als ungespeicherte Änderung und
fragt nach, bevor „Nächstes Modell“ sie verwirft.

![Lizenz-Abschnitt eines Modells](bilder/41-lizenz.png)

Aus der Lizenz leitet die App ein **Nutzungs**-Badge ab: „Kommerziell erlaubt“ (CC BY, CC BY-SA,
CC BY-ND, CC0, „Kommerzielle Nutzung erlaubt / Lizenz erworben“ und „Eigene Konstruktion“), „Nur
privat“ (CC BY-NC, CC BY-NC-SA, CC BY-NC-ND und „Nur private Nutzung“) oder „Nicht angegeben“
(nichts gesetzt oder ein freier Text). Das Badge erscheint auf Rasterkacheln und Listenzeilen –
nicht bei „Nicht angegeben“ – und, einschließlich „Nicht angegeben“, neben dem Lizenzfeld. Mit dem
Filter **Nutzung** grenzt du den Katalog ein (siehe
[Katalog durchsuchen und organisieren](#katalog-durchsuchen-und-organisieren)).

Um die Lizenz mehrerer Modelle auf einmal zu setzen, wählst du sie aus und nutzt „Lizenz setzen“
in der Aktionsleiste der Mehrfachauswahl (siehe
[Schnelle Aktionen](#schnelle-aktionen-kontextmenü-und-mehrfachauswahl)). Es öffnet dasselbe
Auswahlfeld und übernimmt die Wahl für alle ausgewählten Modelle. Vorhandene Tags bleiben
unverändert.

### Ersteller

Jedes Modell hat einen **Ersteller** (Urheber oder Hersteller). Beim ersten Import wird er bei 3MF-Dateien aus dem Eintrag `Designer` übernommen; STL-, OBJ- und STEP-Dateien haben meist keinen. Du kannst ihn von Hand setzen oder ändern:

- **Detailseite:** das Textfeld „Ersteller“ mit „Ersteller speichern“. Ein leeres Feld entfernt den Ersteller. Nicht gespeicherter Text zählt als ungespeicherte Änderung und fragt nach, bevor „Nächstes Modell“ ihn verwirft.
- **Mehrere Modelle:** markieren und „Ersteller setzen“ im Menü „Mehr“ der Auswahlleiste oder im Rechtsklickmenü unter „Organisieren“ wählen. Der Text gilt für alle markierten Modelle; ein leerer Text entfernt bei allen den Ersteller.
- **Bündelkarten:** „Ersteller setzen“ im Rechtsklickmenü einer Bündelkarte und „Ersteller für alle setzen …“ im Bündelfeld gelten für jedes Mitglied (bzw. für die ganze Auswahl, wenn die Karte markiert ist).

Der Text wird beim Speichern bereinigt: Zeilenumbrüche und Steuerzeichen werden zu Leerzeichen, mehrfache Leerzeichen zusammengefasst und die Ränder entfernt; höchstens 200 Zeichen. Ein von Hand gesetzter (oder gelöschter) Wert wird nie überschrieben: „Metadaten neu einlesen“, ein erneutes Einlesen der Datei und eine wiederhergestellte Sicherung lassen ihn unberührt, und nur der erste Import einer Datei füllt das Feld aus der 3MF. Bereits aus Dateien gelesene Werte bleiben, wie sie sind, und das Suchfeld durchsucht den Ersteller weiterhin. In der Web-Version funktioniert dasselbe, solange Schreiben erlaubt ist. Den Filter **Ersteller** der Filterleiste beschreibt der Abschnitt [Katalog durchsuchen und organisieren](#katalog-durchsuchen-und-organisieren).

### Druckbett

Mehrplatten-3MF werden bei vollständiger lesbarer Objektzuordnung **je Platte** geprüft.
Alle Platten müssen auf den gewählten Drucker passen. Die Größenzeile zeigt die nach Quader-Volumen
größte Platte; das Gesamtmaß im Arbeitsraum enthält die Abstände zwischen den Platten und ist dafür
nicht aussagekräftig. Ältere Einträge über **Metadaten neu einlesen** oder nach Auswahl über
**Mehr → Druckdaten einlesen** aktualisieren. Bis dahin bleiben Mehrplatten-Einträge ohne Einzelmaße
im Filter sichtbar, wenn nur das Gesamtmaß zu groß ist (Passform unbekannt). Bei fehlender oder
unvollständiger Zuordnung gilt derselbe Rückfall. Die automatische Aktion für ungelesene Dateien
wählt bereits gelesene Einträge nicht allein wegen fehlender Plattenmaße aus.

Für jeden Drucker des Printer Managers, bei dem ein Bauraum eingetragen ist (Printer Manager →
„Bearbeiten“ → „Bauraum X × Y × Z“), zeigen Detailbereich und Detailseite unter „Druckbett“, ob das
Modell passt. Die Zeile „Modell“ nennt die Größe des Modells. Jeder Drucker ist mit „passt“ oder
„passt nicht“ markiert; passt ein Modell nicht, wird das Übermaß genannt, z. B. „12 mm zu breit“,
„zu tief“ oder „zu hoch“. Ist die Größe des Modells nicht bekannt, steht dort „Maße unbekannt“.
Die Prüfung erlaubt, das Modell auf der Platte zu drehen, daher können Breite und Tiefe
vertauscht werden; die Höhe bleibt die Höhe. Drucker ohne Bauraum werden nicht aufgeführt. Der
Filter „Passt auf“ in der Filterleiste nutzt dieselbe Prüfung (siehe
[Katalog durchsuchen und organisieren](#katalog-durchsuchen-und-organisieren)).

**Abrasives Filament.** Trägst du bei einem Drucker im Printer Manager das **Düsenmaterial** „Messing“ ein, erscheint unter
„Filament und Düse“ ein Hinweis, wenn die Datei des Modells abrasives Filament nennt (Carbonfaser, Glasfaser, nachleuchtend;
erkannt am Filamenttyp in der Datei, etwa „PLA-CF“ oder „PA-GF“). Holz- oder Metallfüllungen werden bewusst nicht erkannt:
Lieber keine Warnung als eine falsche. Der Hinweis sperrt nichts und ändert nicht das Ergebnis der Druckbett-Prüfung. Bei
„unbekannt“ (Vorgabe), „gehärteter Stahl“, „Hartmetall“ und „Rubin“ gibt es keinen Hinweis.

### Begleitdateien

Unter „Begleitdateien“ im Detailbereich und auf der Detailseite hängst du einem Modell Bilder,
PDFs und Textdateien an, z. B. Bauanleitungen oder Druck-Notizen.

- **Hinzufügen:** „Hinzufügen …“ öffnet einen Dateidialog. Beim Import eines Archivs werden darin
  enthaltene Begleitdateien automatisch ihrem Modell zugeordnet (siehe
  [Archive entpacken](#archive-entpacken)).
- **Anzeigen und öffnen:** Bilder erscheinen als Vorschaubilder; ein Klick zeigt eine Großansicht.
  PDF- und Textdateien öffnen sich über „Öffnen“ mit deinem Standardprogramm. Jeder Eintrag hat
  außerdem ein Menü („Weitere Aktionen für …“) mit „Im Dateimanager zeigen“ und „Entfernen“. Eine
  Datei, die außerhalb der App gelöscht wurde, ist mit „Datei fehlt“ markiert.
- **Wo sie liegen:** Begleitdateien liegen in einem Ordner `Name_extras` neben der Modelldatei und
  wandern zusammen mit dem Modell in den Papierkorb.
- **Versehentlich entfernt:** Eine entfernte Begleitdatei bleibt 7 Tage im App-Papierkorb. Stelle
  sie über den Hinweis oder über die Liste „Entfernt (N)“ des Modells mit „Wiederherstellen“
  wieder her.
- **Docker:** Im Container kann „Öffnen“ kein Programm starten. Die App sagt das und bittet dich,
  die Datei auf dem Docker-Host zu öffnen.

### Druckdaten aus der Datei

Bei einer 3MF-Datei zeigen die Detailseite und der Detailbereich eine Karte **„Druckdaten (aus
Slicer)“**. Alle Werte stammen aus der Datei selbst; die App schätzt hier nichts. Bei einer
geslicten Datei listet die Karte je Platte das Gewicht und das Material mit dem
Filamentverbrauch, die Druckzeit, soweit die Datei sie angibt, und die Summe aller Platten (bei
mehreren Platten wählen die Plattenleiste oder die Plattenknöpfe, welche Platte der Bereich
zeigt). Darunter stehen die gemeinsamen Angaben: **Zieldrucker**, **Betttyp**, **Layerhöhe** und
**Düsendurchmesser**. **Betttemperatur** und **Düsentemperatur** erscheinen nur, wo die Datei sie
hergibt; die bisher unterstützten Dateiarten (Bambu Studio, OrcaSlicer und Creality Print)
enthalten keine Temperaturen, diese Zeilen bleiben dort also leer. Unterscheiden sich Werte
zwischen Platten, steht dort „mehrere“.

Ein **Strich** bedeutet, dass der Wert nicht in der Datei steht; beim Daraufzeigen erscheint „In
der Datei nicht gefunden“. Das ist kein Fehler. Was die Karte zeigt, hängt von der Datei ab:

- **Druckdaten vorhanden** — die oben beschriebenen Werte.
- **„Keine Druckdaten“** — ein Chip auf der Karte. Die Datei enthält keine Slicer-Ergebnisse (wie
  Druckzeit oder Gewicht), zum Beispiel ein Projekt, das ohne Slicen gespeichert wurde. Sie
  entstehen erst in einer exportierten geslicten Datei. Hat die Datei Projekteinstellungen, listet
  die Karte unter „Projekteinstellungen“ trotzdem Zieldrucker, Betttyp, Layerhöhe und Düse, ohne
  Druckzeit und Temperaturen.
  Das gilt auch für ein PrusaSlicer-Projekt (ohne Slicen gespeichert): die Karte zeigt Druckermodell,
  Layerhöhe und Düse; der Betttyp steht dort nicht und erscheint als Strich. Um solche Dateien
  nachzulesen, nutze „Fehlende Druckdaten einlesen“ in den Einstellungen oder
  wähle sie aus und nutze „Druckdaten nachlesen“ im Menü „Mehr“.
- **„Keine Slicer-Druckdaten erkannt.“** — die Datei enthält keine Slicer-Daten, die die App kennt.
- **„Die Slicer-Daten dieser Datei konnten nicht gelesen werden.“** — die Slicer-Daten sind da,
  aber beschädigt oder nicht lesbar.
- **„Die Druckdaten dieser Datei wurden noch nicht gelesen.“** — die Datei wurde importiert, bevor
  es diese Karte gab. Nutze [Druckdaten nachlesen](#druckdaten-nachlesen).

### Plattenübersicht

Die **Plattenübersicht** listet jede Platte einer 3MF-Datei mit Name, Zahl der Objekte, Druckzeit
und Gewicht. Du öffnest sie mit **„Plattenübersicht“** auf der Druckdaten-Karte (Detailseite und
Detailbereich), im Rechtsklick-Menü eines Modells oder auf einer Karte, solange ein
Druckdaten-Filter aktiv ist. Sie lässt sich als **Tabelle** oder als **Kacheln** zeigen; „Vorschau
anzeigen“ blendet das Bild jeder Platte ein. Eine Zeile **Gesamt** addiert die Platten. Hat eine
Platte keinen Wert, steht in der Zelle ein Strich, nie 0, und eine Summe über unvollständige Platten
heißt „mind. …“ mit einem Hinweis. Name, Zeit und Gewicht kommen aus dem Katalog; Objektzahl und
Bilder werden beim Öffnen aus der Datei gelesen. Liegt die Datei nicht mehr an ihrem Platz, bleiben
diese beiden leer und der Dialog sagt es. Die Objektzahl zählt die Platzierungen auf der Platte;
Kopien eines Objekts zählen also mehrfach.

### Druckdaten nachlesen

Dateien, die schon im Katalog sind, werden nicht automatisch erneut gelesen. Es gibt drei Wege,
die Druckdaten nachzulesen; die Dateien selbst werden dabei nie verändert:

- **Ein Modell:** auf der Detailseite „Metadaten neu einlesen“.
- **Alle noch nicht gelesenen 3MF-Dateien:** Einstellungen → Katalog → Druckdaten
  → **„Fehlende Druckdaten einlesen“**. Das liest jede 3MF-Datei, die noch nicht
  gelesen wurde, egal mit welchem Slicer sie erstellt wurde; eine Datei ohne Druckdaten liefert
  trotzdem ihre Projekteinstellungen.
- **Gewählte Modelle:** wählen und im Menü „Mehr“ der Auswahlleiste **„Druckdaten nachlesen“**
  wählen. Das liest jede gewählte 3MF-Datei erneut, egal in welchem Zustand.

Während des Lesens steht der Fortschritt als „Datei n von gesamt“. „Abbrechen“ beendet nach der
aktuellen Datei („Wird nach der aktuellen Datei beendet …“); bereits gelesene Werte bleiben
erhalten. Läuft ein Import, pausiert das Nachlesen („Pausiert: ein Import läuft.“) und macht
danach weiter. Am Ende siehst du, wie viele Dateien gelesen wurden und wie viele nicht gelesen
werden konnten. Es läuft immer nur ein Nachlesen. Slicest du eine bereits katalogisierte Datei
später neu, aktualisiert „Metadaten neu einlesen“ sie.

### Filamentverbrauch fehlt

Auf der Detailseite einer 3MF-Datei erscheint ein Kasten „Filamentverbrauch“ mit dem Hinweis
„Kein Verbrauch angegeben.“, wenn die Datei keine Slicer-Daten enthält und ihre Druckdaten nicht
gelesen wurden. (Eine Datei, die gelesen wurde und keine Druckdaten hat, zeigt stattdessen den Chip
„Keine Druckdaten“ auf der Karte [Druckdaten aus der Datei](#druckdaten-aus-der-datei).) Die App
weiß dann nicht, wie viel Filament das Modell braucht, und zeigt deshalb keinen Verbrauch. Das ist kein Fehler der
App. Ohne Verbrauchsdaten bleibt [Reicht das Filament?](#reicht-das-filament) „unklar“.

Das passiert bei 3MF-Dateien, die nicht als geslicte Platte aus einem Slicer exportiert wurden,
z. B. bei einer Datei, die direkt von einer Modellseite heruntergeladen wurde. Nur 3MF-Dateien
können Slicer-Daten enthalten; bei STL-, OBJ- oder STEP-Dateien erscheint der Hinweis deshalb
nicht.

Um den Verbrauch zu bekommen, öffnest du die Datei in deinem Slicer (z. B. Bambu Studio oder
OrcaSlicer), slicest die Platte und exportierst sie als geslicte Platte, also als 3MF mit
Slicer-Daten. Die Detailseite zeigt dann den echten Verbrauch. Bei einer Datei, die schon im
Katalog ist, liest „Metadaten neu einlesen“ die Werte neu ein.

### G-Code- und Resin-Dateien

Neben Modellen kann der Katalog auch bereits gesliceste Dateien aufnehmen. **G-Code** (`.gcode`, `.bgcode`) und **Resin**-Dateien
(`.ctb`, `.cbddlp`, `.goo`, `.pwmx`, `.pwms`, `.sl1`) werden einzeln hinzugefügt (Import → Dateien oder Ziehen und Ablegen). Ein
Ordner-, Archiv- oder Quellordner-Lauf nimmt sie nie von selbst auf. Projektdateien von Resin-Slicern (`.lys`, `.chitubox`, `.voxl`)
werden nicht angenommen.

- **G-Code**-Einträge zeigen ein Kennzeichen „G-Code“ oder „bgcode“, das eingebettete Vorschaubild (sonst „Keine Vorschau“) und in der
  Detailansicht und im Panel die Karte **Druckdaten (vom Slicer)** statt des 3D-Viewers: Druckzeit, Filamentverbrauch je Filament,
  Schichthöhe, Düse, Temperaturen, Filamentarten und -farben, Zieldrucker, Slicer und Version. Das Programm liest nur, was der Slicer in
  die Datei geschrieben hat (bei Textdateien die ersten und letzten 256 KiB), und rechnet nie etwas aus: Fehlende Werte und Platzhalter
  bleiben unbekannt, eine Datei ohne Slicer-Zeile meldet „Keine Druckdaten erkannt“, eine beschädigte Binärdatei wird als unlesbar
  markiert. „Metadaten neu einlesen“ (oder Einstellungen → Katalog → Druckdaten) liest früher aufgenommene Einträge. „Reicht das
  Filament?“ funktioniert bei G-Code wie bei 3MF; werden nur Längen angegeben (CuraEngine), gibt es kein Gewicht, keine Kosten und keine
  Prüfung. „Im Slicer öffnen“ und ein 3D-Schnappschuss gibt es für G-Code nicht.
- **Resin**-Einträge werden nur katalogisiert: Name, Größe, Ordner, Tags, Notizen und Papierkorb funktionieren wie sonst, die
  Endung (CTB, GOO …) erscheint als Kennzeichen, vom Inhalt wird nichts gelesen. Die Filterleiste bietet „Dateiart: Resin“, sobald es
  solche Dateien gibt. In der Web-Version lassen sich diese Dateien hochladen; eine `.sl1` muss ein ZIP-Container sein, und keine davon
  wird je geöffnet oder entpackt.

### Auf einen Ordner ziehen

Dateien und Ordner, die aus dem Dateimanager auf einen Ordner in der Seitenleiste gezogen werden, landen in diesem Ordner (wie
„Import → Dateien“); ein abgelegter Ordner wird zu einem Unterordner mit seiner Struktur. Der Ordner unter dem Zeiger wird umrahmt und
sagt, wohin die Dateien gehen. Der Katalogordner selbst und ein fehlender Ordner sind keine Ziele: Es wird nichts importiert, und eine
Meldung nennt den Grund. Neben dem Baum abgelegt, bleiben Dateien wie bisher an ihrem Ort.

### Modell als STL speichern

3MF-, OBJ- und STEP-Modelle lassen sich über das Kontextmenü, die Detailseite und das Detailpanel als binäre **STL** speichern (nicht
für STL-Dateien, nicht in der Web-Version). Bei einer 3MF mit mehreren Platten wählst du alles oder eine Platte. STL kennt weder Farben
noch Materialien, und die Positionen folgen dem Druckbett. Eine vorhandene Datei wird nie überschrieben.

#### Teile einer STEP-Datei

Enthält eine STEP-Datei mehrere Körper, zeigt ihr Viewer (Detailseite) im Bild eine einklappbare Liste **Teile**. Ein Kontrollkästchen
zeigt oder verbirgt ein Teil, Überfahren oder Fokus auf einer Zeile färbt das Teil ein, der Name wählt es und zeigt seine Maße.
**Alle zeigen** nimmt jedes Ausblenden zurück. Die Pfeiltasten wechseln zwischen den Kontrollkästchen. Unter der Liste speicherst
du das gewählte Teil, die sichtbaren Teile oder **jedes Teil als eigene Datei** (du wählst einen Ordner; die Dateien heißen
`<Name>_Teil<N>.stl`, nichts wird überschrieben). Mehr als 256 Körper werden zu einem letzten Teil „Weitere Teile“ zusammengefasst.
Eine Datei mit einem Körper zeigt keine Liste.

### Weitere Begleitdatei-Formate

Neben Bildern, PDF und Text kann ein Modell auch FreeCAD- (`.fcstd`), Fusion- (`.f3d`), OpenSCAD- (`.scad`), DXF-, CSV-, Word- (`.docx`) und
OpenDocument-Text-Dateien (`.odt`) als [Begleitdateien](#begleitdateien) behalten. Sie werden gespeichert und zurückgegeben, aber nie vom
Programm geöffnet: Statt „Öffnen“ bietet die App „Im Dateimanager zeigen“ an.

### Womit druckst du?

In Einstellungen → Allgemein → Druckverfahren wählst du **Filament**, **Resin** oder **Beides** (Standard). Eine Neuinstallation fragt einmal beim ersten Start;
eine bestehende zeigt nur einen kleinen Hinweis und zeigt weiter alles, bis du wählst. Bei „Filament“ sind der Resin-Schalter und die
Resin-Drucker ausgeblendet; bei „Resin“ zeigt der Bestand nur Resin, Filament-Prüfung und Kostenschätzung entfallen. Nichts wird gelöscht:
Ausgeblendete Daten kommen mit der Auswahl zurück. Die Browser-Version zeigt die Auswahl, ändert sie aber nur in der Desktop-App.

## Schnelle Aktionen: Kontextmenü und Mehrfachauswahl

Rechtsklick auf ein Modell öffnet ein Kontextmenü mit den wichtigsten Aktionen:

![Kontextmenü](bilder/05-kontextmenu.png)

Über "Umbenennen" änderst du den Dateinamen direkt im Kontextmenü — die Dateiendung wird dabei
fest angezeigt und lässt sich nicht mit wegtippen. Verschiebt der neue Name das Modell
in der Standardsortierung (nach Name) aus dem sichtbaren Bereich, scrollt die Ansicht automatisch
dorthin.

Willst du mehrere Modelle gleichzeitig bearbeiten, markierst du sie über die Checkboxen oben
links auf jeder Kachel (oder "Alle auswählen"). Eine Aktionsleiste erscheint, über die sich die
Auswahl gemeinsam zur Warteschlange oder einer Sammlung hinzufügen, mit einem Tag versehen oder
davon befreien ("Tag hinzufügen" / "Tag entfernen" — Letzteres zeigt ein Dropdown mit allen in
der Auswahl vorkommenden Tags), als gedruckt/nicht gedruckt markieren oder löschen lässt. Bei
aktiver Mehrfachauswahl öffnet auch die Taste Entf/Rücktaste direkt die Löschen-Bestätigung:

![Mehrfachauswahl mit Aktionsleiste](bilder/06-mehrfachauswahl.png)

Die Auswahlleiste ist immer sichtbar und wird nicht mehr vom Detailbereich verdeckt. Ihre Aktionen
sind nach Zweck gruppiert („Auswahl“, „Bearbeiten“, „Ablegen“), selten genutzte stehen im Menü
„Mehr“: „Lizenz setzen“, „Ersteller setzen“, „Nicht gedruckt“, „Mit Datum umbenennen …“, „Druckdaten nachlesen“ und
„Aus Katalog entfernen“.
„Verschieben …“ verschiebt die Auswahl in einen Ordner (siehe
[Modelle verschieben und Ordner verwalten](#modelle-verschieben-und-ordner-verwalten)).
Screenreader nennen die Anzahl der ausgewählten Modelle.

Mehrere Bündel, auch gemischt mit Einzeldateien, verschiebst du in einem Schritt: Karten markieren, dann „Verschieben …“ in der Auswahlleiste, F6 oder „Verschieben nach …“ im Rechtsklickmenü einer markierten Bündelkarte (das Menü weist darauf hin, dass es für alle markierten Modelle gilt). Dateien, die sich nicht verschieben lassen (z. B. weil der Name im Ziel vergeben ist), bleiben liegen; die Meldung nennt beide Zahlen. Eine nicht markierte Bündelkarte verschiebt weiterhin nur ihre eigenen Mitglieder.

„Zur Sammlung hinzufügen“, „Lizenz setzen“ und „Ersteller setzen“ funktionieren bei Bündelkarten ebenso: in der Auswahlleiste für markierte Karten und im Rechtsklickmenü einer Bündelkarte. Sie gelten für jede Datei des Bündels (die Sammlung enthält dann die einzelnen Dateien) oder, wenn die Karte markiert ist, für die ganze Auswahl.

In der Listenansicht hat jeder Ordnerabschnitt in der Kopfzeile ein Kästchen („Alle in diesem Ordner markieren“). Es markiert alle Modelle dieses Abschnitts, nicht die der Unterordner; ein zweiter Klick hebt sie wieder auf, eine teilweise Auswahl zeigt das Kästchen halb gefüllt. Beim Markieren gibt es keine Zusatzfrage.

### Mit Datum umbenennen

„Mehr → Mit Datum umbenennen …“ in der Auswahlleiste stellt den Dateinamen der ausgewählten
Modelle ein Datum voran (`JJJJ-MM-TT_HH-MM_`). Unter „Datum“ wählst du die Quelle:
„Änderungsdatum der Datei“ (Standard) oder „Importdatum“. Eine Vorschau listet zuerst jeden alten
und neuen Namen auf; vor deiner Bestätigung mit „N Dateien umbenennen“ wird nichts umbenannt. Die
Dateien werden auf der Festplatte und im Katalog gemeinsam umbenannt. Programme, die den alten
Namen kennen, finden die Dateien dann nicht mehr.

Manche Dateien werden übersprungen, jeweils mit Grund in der Vorschau: Sie haben schon ein Datum,
der Zielname ist vergeben, die Datei fehlt auf der Festplatte, sie liegt im Papierkorb oder
außerhalb der Katalogordner, der neue Name wäre zu lang, es ist kein Datum vorhanden, oder Name
oder Ort sind nicht erlaubt. Schlägt das Umbenennen bei einer Datei fehl, werden die übrigen
trotzdem umbenannt; der Hinweis nennt, wie viele Dateien umbenannt wurden und wie viele
fehlschlugen. Es lassen sich höchstens 5000 Modelle auf einmal umbenennen; bei einer größeren
Auswahl bittet der Dialog, weniger auszuwählen.

### Aus dem Katalog entfernen

Mit **Aus dem Katalog entfernen** im Modell-Kontextmenü oder **Aus Katalog entfernen** in der
Auswahlleiste entfernst du Katalogeinträge. Die Bestätigung nennt das Modell oder die Anzahl der
ausgewählten Modelle. Bestätige mit **Entfernen**. Die Dateien auf der Festplatte bleiben
unverändert und werden nie verschoben. Die Einträge liegen 7 Tage im Papierkorb (ohne Dateikopie)
und lassen sich mit **Rückgängig** in der Einblendung, mit **Wiederherstellen** oder **Alle
wiederherstellen** zurückholen, samt Tags, Sammlungen, Druckprotokoll und Bündelzugehörigkeit. Im
Papierkorb steht bei solchen Einträgen, dass die Datei weiter auf der Platte liegt; **Endgültig aus
dem Katalog streichen** und das Abräumen nach 7 Tagen entfernen nur den Katalogeintrag, nie die
Datei. Auch das erneute Hinzufügen derselben Datei stellt den Eintrag wieder her.

Klicke mit der rechten Maustaste auf einen Ordner und wähle **Aus dem Katalog entfernen**, um ihn
und seinen Katalog-Unterbaum zu entfernen. Die Bestätigung zeigt den Ordnernamen, die Anzahl der
Unterordner (ohne den gewählten Ordner) und die Anzahl der Modelle im gesamten Unterbaum (ohne
Papierkorb-Einträge). Die Modelle gehen wie oben in den Papierkorb („Rückgängig“ bringt den Ordner
mit ihnen zurück). Ordner und Dateien auf der Festplatte bleiben unverändert. Vorhandene
Papierkorb-Einträge bleiben erhalten. Auf dem Webserver ist das Ordner-Entfernen endgültig, ebenso
„Katalog zurücksetzen“.

Nach den 7 Tagen (oder „Endgültig streichen“) ist der Eintrag weg: Tags, Sammlungen und
Druckprotokoll der entfernten Modelle gehen dann verloren. Als Sicherheitsnetz sichert die Desktop-App den ganzen Katalog automatisch,
bevor sie 20 oder mehr Modelle auf einmal entfernt (Modelle, eine Auswahl oder einen Ordner).
Danach nennt ein Hinweis die Sicherungsdatei; sie liegt im Ordner `update-backups` neben der
Katalog-Datenbank, die neuesten drei dieser Sicherungen bleiben erhalten. Einspielen unter
Einstellungen → Wartung mit „Katalog aus Sicherung wiederherstellen …“. Kann die Sicherung nicht
geschrieben werden (kein Platz, keine Rechte), wird nichts entfernt, und eine Meldung nennt den
Grund.

![Ordner aus dem Katalog entfernen](bilder/31-aus-katalog-entfernen.png)

Der Katalog-Speicherort und seine übergeordneten Ordner im Katalog lassen sich nicht entfernen.
Die Meldung lautet:

> Das ist der Speicherort des Katalogs. Zum Leeren „Katalog zurücksetzen“ in den Einstellungen verwenden.

### Modelle bündeln

Ein **Bündel** fasst zusammengehörige Modelle zusammen, zum Beispiel dasselbe Modell für eine 0,4er- und
eine 0,6er-Düse oder die Teile eines mehrteiligen Projekts. Das Bündeln ändert nur den Katalog: **Es wird
keine Datei verschoben, umbenannt oder gelöscht.** Ein Bündel hat 2 bis 200 Modelle, einen Namen (bis zu 120
Zeichen) und eine **Art**:

- **Varianten** — Alternativen desselben Modells, zum Beispiel 3MF und STL oder zwei Düsengrößen.
- **Teile** — Teile, die zusammen gedruckt oder zusammengebaut werden.

Zwei oder mehr Modelle auswählen und im Kontextmenü **Bündeln …** wählen. Im Dialog legst du Name und Art
fest, ordnest die Modelle (Ziehen oder Pfeiltasten) und vergibst je Modell eine optionale Beschriftung von
bis zu 60 Zeichen, etwa „0,4 mm Düse“. Position 1 ist das **Titelmodell**: Es liefert das Vorschaubild und
den Sortierwert des Bündels. Ein Modell gehört immer nur zu einem Bündel; fügst du es einem anderen hinzu,
sagt der Dialog, aus welchem Bündel es wechselt, und löst ein Bündel auf, das dadurch unter 2 Modelle fiele.

Im Katalog erscheint ein Bündel als eine Karte mit einer Zählung („3 Varianten“, „2 von 5 Teilen gedruckt“)
und lässt sich aufklappen. Der Schalter **Bündel als eine Karte zeigen** (standardmäßig an) schaltet das ab:
Dann steht jedes Modell einzeln da, mit dem Hinweis „Teil von …“. Aktionen auf einem Bündel (alle als
gedruckt markieren, alle zur Warteschlange, alle als Favoriten) gelten für alle Mitglieder.

Auf dem Desktop markierst du im Seitenpanel oder auf der Detailseite einzelne Teile mit
**Strg+Klick** (macOS **Cmd+Klick**). Ein erneuter Klick mit derselben Taste hebt die Markierung auf.
Mit der **Leertaste** schaltest du die Markierung des fokussierten Teils um. **Auswahl im Slicer öffnen (n)**
öffnet alle markierten Dateien zusammen. Ein einfacher Klick oder **Enter** leert die Auswahl und öffnet
das Teil im Katalog. Auch beim Schließen des Panels oder beim Bündelwechsel wird die Auswahl geleert.

- **Bearbeiten** ändert Name, Art, Reihenfolge und Beschriftungen; **Zu Bündel hinzufügen …** hängt Modelle
  an; **Aus Bündel entfernen** nimmt ein Modell heraus (die Datei bleibt).
- **Bündel auflösen** lässt alle Dateien im Katalog; Name, Art, Reihenfolge und Beschriftungen gehen
  verloren, **Rückgängig** stellt das Bündel wieder her, auch mit Mitgliedern, die in diesem Moment im
  Papierkorb liegen. Ein Modell, dessen Datei inzwischen endgültig gelöscht wurde oder das in ein anderes
  Bündel gewechselt ist, kommt nicht zurück; die Meldung nennt, wie viele.
- **Löschen …** fragt, ob nur das Bündel aufgelöst oder auch alle Modelle in den App-Papierkorb gelegt werden.
  Ein Modell im Papierkorb bleibt Mitglied seines Bündels und zeigt „war Teil von Bündel …“; beim
  Wiederherstellen ist es wieder da. Endgültiges Löschen nimmt es aus dem Bündel, und ein Bündel mit
  weniger als 2 Modellen verschwindet.

**Bündel-Vorschläge** (Werkzeuge in der Seitenleiste) listen Gruppen, die zusammengehören könnten: dieselbe
Modell-ID einer Plattform mit verschiedenen Profilen oder ähnliche Namen im selben Ordner. Das Programm
**bündelt nie von selbst**. Du setzt Haken, prüfst die Art und wählst „Ausgewählte bündeln“. „Nicht
vorschlagen“ blendet eine ganze Gruppe dauerhaft aus („Wieder vorschlagen“ holt sie zurück); ein abschaltbarer Hinweis nach einem Import meldet neue Vorschläge.

## Sammlungen

Sammlungen sind ein dritter Organisationsmechanismus neben Ordnern und Tags: Du fasst mehrere
Modelle explizit zu einem Projekt zusammen, mit einer manuell festlegbaren Reihenfolge (Drag &
Drop). Eine neue Sammlung legst du über "+ Neue Sammlung" in der Sidebar an und befüllst sie über
die Mehrfachauswahl. Ein Klick auf eine Sammlung in der Sidebar filtert den Katalog auf ihre
Modelle:

![Sammlung "Weihnachtsmarkt-Projekt"](bilder/07-sammlungen.png)

Per Rechtsklick auf eine Sammlung in der Seitenleiste erreichst du "Umbenennen" und "Löschen".
Zieh Modelle auf eine Sammlung, um sie hinzuzufügen. Der Zurück-Knopf verlässt die Sammlungsgalerie.

In der Detailansicht eines Modells nennt die Zeile „Sammlungen“ die Sammlungen, in denen es liegt. Ein Klick auf einen Namen öffnet die Sammlung. Die Zeile dient nur zur Ansicht (hier wird nichts entfernt) und fehlt, wenn das Modell in keiner Sammlung liegt.

## Werkzeuge in der Seitenleiste

Unten in der Seitenleiste bündelt der Bereich **Werkzeuge** mehrere Hilfen, jeweils mit Anzahl.
Über die Überschrift lässt er sich zuklappen.

![Werkzeuge mit aktiver Ansicht „Favoriten“](bilder/23-werkzeuge.png)

- **Warteschlange** — Modelle, die als Nächstes gedruckt werden sollen. Aufklappbar und per
  Drag & Drop sortierbar; ein Klick auf einen Eintrag zeigt das Modell an. Ein Symbol je Eintrag
  zeigt, ob dein Filament reicht (siehe [Reicht das Filament?](#reicht-das-filament)). Markierst
  du ein Modell als gedruckt, verschwindet es automatisch aus der Warteschlange.
- **Zuletzt angesehen** — die 20 zuletzt geöffneten Modelle, das neueste zuerst.
- **Neu hinzugefügt** — alles, was in den letzten 7 Tagen importiert wurde.
- **Favoriten** — alle Modelle, die du mit dem Herz markiert hast, alphabetisch sortiert.
- **Duplikate** — Modelle mit identischem Dateiinhalt, als Gruppen. In jeder Gruppe wählst du den
  Eintrag, der behalten wird (standardmäßig der älteste; „Jeweils den ältesten behalten“ und
  „Jeweils den neuesten behalten“ stellen alle Gruppen auf einmal ein); genau ein Eintrag bleibt
  immer erhalten. „Abgewählte entfernen …“ fragt vorher nach und legt die übrigen in den
  App-Papierkorb (7 Tage, wiederherstellbar). Tags und Druckprotokoll der entfernten Modelle werden
  **nicht** auf den behaltenen übertragen. Die Ansicht zeigt alle Modelle des Katalogs und ignoriert
  die Filter der Katalogansicht; Dateien, die nur auf der Festplatte liegen, gehören nicht dazu.
  Einträge, deren Datei fehlt, deckt „Aufräum-Vorschläge“ ab.
- **Aufräum-Vorschläge** — prüft den Katalog auf fehlende Dateien und Duplikate.

Eine gewählte Ansicht erscheint oben als Filter-Chip und lässt sich mit Ordnern, Tags und Suche
kombinieren (die Ansicht „Duplikate“ ist die Ausnahme: sie hat eine eigene Seite ohne Filterleiste;
ein zweiter Klick auf „Duplikate“ in der Seitenleiste verlässt sie). Ein zweiter
Klick auf die Ansicht oder das ✕ am Chip hebt sie wieder auf.
Printer Manager, Material Manager und Papierkorb erreichst du über die Symbole in der linken Leiste.

Im Modell-Splitter teilst du ein Modell, passt es an, bemalst und prüfst es; siehe [Der Modell-Splitter](#der-modell-splitter).

## Der Modell-Splitter

Der **Modell-Splitter** teilt ein Modell in druckbare Teile: an Ebenen, nach Farben oder so, dass jedes Teil auf dein Druckbett passt, auf Wunsch mit Verbindern (Stifte, Dübel, Leisten), damit sich die gedruckten Teile zusammensetzen lassen. Außerdem kann er ein 3MF-Modell in mehreren Farben bemalen und ein beschädigtes Netz prüfen und reparieren. Er arbeitet immer mit **einem Modell** und **verändert die Originaldatei nie**: Das Ergebnis entsteht stets als neue Dateien.

Der Splitter gehört zum Desktop-Programm (und zum Desktop-Container). Die Browser-Version hat keinen Splitter. Du öffnest ihn mit dem Symbol **Modell-Splitter** in der linken Leiste oder im Katalog mit **Im Splitter öffnen** im Kontextmenü eines Modells. Der Splitter arbeitet mit 3MF- und STL-Dateien.

### Splitter öffnen und Überblick

Kommst du über die Leiste, fragt der Splitter zuerst **Welches Modell möchtest du teilen?**. Ein Klick darauf (oder später auf **Modell wechseln**) öffnet das Fenster **Modell wählen**, das du verschieben und in der Größe ändern kannst:

- **Links:** die Ordner deines Katalogs mit der Zahl ihrer 3MF- und STL-Modelle. In einem schmalen Fenster öffnet sie eine Schaltfläche über der Liste.
- **Mitte:** die Dateien des Ordners, mit **Unterordner einbeziehen** und wählbarer Sortierung. Die Suche oben geht immer durch den ganzen Katalog, zeigt zu jedem Treffer den Ordner und führt gespeicherte Teile einer früheren Teilung zuletzt auf.
- **Rechts:** eine große drehbare Vorschau (**3D-Ansicht**) oder das Bild des Modells, dazu Maße, Objekte, Druckplatten und Dateigröße.

Ein Klick oder die Pfeiltasten zeigen ein Modell nur an. **Übernehmen**, ein Doppelklick oder Enter wählt es; Escape schließt das Fenster. Die Ränder zwischen den Spalten kannst du ziehen oder mit Tab ansteuern und mit den Pfeiltasten links und rechts verschieben. Das Fenster merkt sich Größe, Spalten, Sortierung und den letzten Ordner. Kann dein System kein zweites Fenster öffnen, erscheint dieselbe Ansicht als Dialog in der App, den du an seiner Kopfzeile verschiebst.

Nach der Wahl, oder mit **Im Splitter öffnen** im Katalog, wird das Modell sofort geladen. Ein großes Modell kann bis zu einer Minute zum Laden brauchen; das Fenster sagt es dir.

![Der Splitter mit geladenem Modell, Werkzeug-Kacheln und Seitenleiste](bilder/46-splitter-oberflaeche.png)

Das Fenster hat zwei Teile:

- **Die 3D-Ansicht** nimmt fast die ganze Fläche ein. Eine kleine Ansichtsleiste schaltet zwischen **3D**, **Oben**, **Vorne** und **Seite** um. Mit den Pfeilen oben links machst du deine letzten Einstellungsschritte **rückgängig** oder **wiederholst** sie. Ein gestrichelter Umriss zeigt das Druckbett des gewählten Druckers unter dem Modell.
- **Die Seitenleiste rechts** enthält die gesamte Bedienung, von oben nach unten:
  - **Geladenes Modell**: Name, Größe und Dreiecke des Modells sowie **Modell wechseln**.
  - Die Karte **Wo teilen?** und, bei mehreren Figuren in der Datei, die Liste **Figuren** (siehe unten).
  - Die **Werkzeuge** als immer sichtbare Kacheln: **Gerader Schnitt**, **Nach Farbe trennen**, **An Drucker anpassen**, **Verbinder**, **Prüfen & reparieren** und **Bemalen**. Ein Werkzeug, das gerade nicht nutzbar ist, ist ausgegraut und sagt, warum.
  - Die Einstellungen des gewählten Werkzeugs; selten gebrauchte Werte stehen unter **Erweitert**.
  - Unten der Hauptknopf des Werkzeugs: **Teilen**, **Verbinder setzen**, **Modell prüfen** oder **Bemalung übernehmen**.

Zum gewählten Werkzeug erscheint ein kurzer Hinweis, zum Beispiel „Zieh die Ebene am Pfeil oder stell ihre Lage in den Einstellungen ein.“ Während gerechnet wird, zeigt ein Fortschrittsbalken die Stufe („Modell wird vorbereitet“, „Modell wird gelesen“, „Modell wird geschnitten“, „Teile werden geschrieben“); **Berechnung abbrechen** stoppt sie.

Ist das Ergebnis fertig, wechselt die Seitenleiste zur Teileliste mit **Teile im Katalog speichern**, **Exportieren …** und, nach einem geraden Schnitt, **Verbinder hinzufügen**. Siehe [Das Ergebnis speichern](#das-ergebnis-speichern).

### Wo teilen?

Oben in der Seitenleiste des Splitters misst die Karte **Wo teilen?** das Modell und sagt, ob es auf das Druckbett des im Splitter gewählten Druckers passt. Die Kopfzeile zeigt das Ergebnis in einer Zeile („Passt aufs Druckbett“ oder „Passt nicht · 3 Schnitte nötig“); ein Klick darauf öffnet die Einzelheiten. Sie öffnet sich von selbst, wenn das Modell nicht passt, und merkt sich deine eigene Wahl für alle Modelle. Die Einzelheiten zeigen Maße, Körper, Dreiecke und Filamente und, wenn das Modell nicht passt, wie viele Millimeter in der besten Lage (aufrecht oder gedreht) noch fehlen. Danach schlägt sie gleichmäßig verteilte Schnittebenen je Achse vor. Jede Achse hat ein Häkchen, mit dem du sie abwählst; die Vorschau zeigt die Ebenen, die angehakt sind. **Ebenen übernehmen** trägt sie in das Werkzeug „Gerader Schnitt“ ein, wo du sie noch verschieben kannst; geteilt wird erst mit „Teilen“. Bei einer Datei mit mehreren Figuren zählen nur die gewählten Figuren. Der Vorschlag wird allein aus den Maßen gerechnet, ohne KI. Schlägt das Messen fehl, bietet die Karte „Erneut versuchen“ an und alles andere funktioniert weiter.

### Gerader Schnitt

**Gerader Schnitt** teilt das Modell mit einer oder mehreren Ebenen. Jede Ebene schneidet das ganze Modell; jede Ebene kann die Zahl der Teile verdoppeln. Möglich sind bis zu 16 Ebenen.

1. Wähle **Gerader Schnitt**. Eine erste Ebene ist schon gesetzt.
2. Stelle die **Achse** (X, Y oder Z (Höhe)) und die **Position** mit dem Schieber oder als Zahl in Millimetern ein. **Mitte** setzt die Ebene in die Mitte der Figur. Unter der Position steht der Bereich des Modells („Modell von … bis … mm“).
3. Oder **zieh die Ebene in der 3D-Ansicht am Pfeil**. Die Pfeiltasten verschieben sie um 1 mm, mit Umschalt um 10 mm. Ziehen neben dem Pfeil dreht die Ansicht.
4. **Ebene hinzufügen** fügt eine weitere Ebene hinzu; jede Ebene in der Liste lässt sich wieder entfernen. Eine Ebene außerhalb des Modells schneidet nichts und wird markiert.
5. Drücke **Teilen**.

![Gerader Schnitt: die Teile A und B in der Vorschau](bilder/47-splitter-gerader-schnitt.png)

In der Vorschau liegt Teil **A** in Pfeilrichtung und Teil **B** auf der Gegenseite; **Teile in der Vorschau auseinanderziehen** rückt sie zur besseren Ansicht auseinander. Bei vielen Ebenen zeigt die Vorschau nur die Ebenen, nicht die Teile.

Weitere Einstellungen:

- **Schräger Schnitt**: Normalerweise steht die Ebene gerade zur Achse. Hier kippst du sie mit **Neigung** (höchstens 80°) und wählst mit **Kipprichtung** die Richtung; **Gerade stellen** setzt sie zurück.
- **Schnittfläche begrenzen**: Normalerweise schneidet eine Ebene das ganze Modell. Hier begrenzt du sie auf ein **Rechteck** (Breite, Höhe, Mitte X und Y, Drehung) oder einen **Kreis** (Radius, Mitte X und Y), alles in mm; **Unbegrenzt** ist die Voreinstellung und schneidet wie bisher. Abgetrennt wird nur, was in dieser Fläche über der Ebene liegt; die orange Ebene in der Vorschau schrumpft auf die Fläche. Mitte X und Y werden auf der Ebene von deren Mitte aus gemessen, das Formular nennt die Modellrichtung, in die X und Y zeigen. Die Einstellung gehört zu einer Ebene. Ist **Nur ganz umschlossene Teile schneiden** aus, werden auch Teile, die über den Rand der Fläche ragen, senkrecht an dieser Kante mitgeschnitten; ist es an, bleiben sie ungeschnitten, und der Splitter sagt dir, wie viele Querschnitte ausgelassen wurden, damit du die Fläche vergrößern oder verschieben kannst. Der Block erscheint nur, wenn das Splitter-Programm das unterstützt; eine ältere Version kennt ihn nicht. **Griffe in der Vorschau:** Solange die Fläche begrenzt ist, zeigt die Vorschau Griffe darauf. Der mittlere verschiebt die Fläche, eine Kante oder Ecke eines Rechtecks ändert Breite und Höhe (immer symmetrisch um die Mitte, wie bei den Feldern), der runde Griff am Rand eines Kreises den Radius, der Griff am Stiel über einem Rechteck dreht es. Die Kamera bleibt beim Ziehen stehen, die Felder im Panel ziehen mit (und die Griffe folgen den Feldern). Mit der Tastatur bedienst du die Felder; die Pfeiltasten verschieben weiter die Ebene. Auch die Teile-Vorschau teilt jetzt an der Fläche: Teil A ist, was über der Ebene innerhalb der Fläche liegt, Teil B der Rest. Mit **Nur ganz umschlossene Teile schneiden** ist die Vorschau eine Näherung: Ein Querschnitt, der den Rand berührt, bleibt mit allem über der Ebene innerhalb seines Umgrenzungsrechtecks beim Rest, was von den genauen Teilen des echten Schnitts abweichen kann. Die Vorschau teilt an höchstens vier begrenzten Flächen gleichzeitig.
- **Schnittflächen schließen** (ab Werk an): Beide Teile sind danach geschlossen und druckbar.
- **Behalten**: **Beide Teile**, **Nur A** oder **Nur B**.

### An Drucker anpassen

**An Drucker anpassen** teilt ein zu großes Modell in Stücke, die auf das Druckbett passen. Der Drucker kommt aus dem [Drucker-Manager](#drucker--ams); dort müssen die Bauraummaße (Breite, Tiefe, Höhe) eingetragen sein, runde Druckbetten und Sperrzonen werden berücksichtigt.

1. Wähle **An Drucker anpassen** und deinen **Drucker**. Passt das Modell schon, sagt der Splitter es („Kein Schnitt nötig“).
2. Stelle den **Randabstand** (0 bis 20 mm) und den **Abstand zwischen Teilen** ein (Teile auf einer Druckplatte liegen immer mindestens 1 mm auseinander, auch bei 0 mm).
3. **Ausrichtung**: **Frei legen** (der Splitter dreht Teile nach Bedarf, damit sie passen) oder **Aufrecht lassen**.
4. **Plan zeigen** zeigt die geplanten Teile, bevor etwas geschnitten wird, entweder **Im Modell** oder **Auf dem Druckbett**, mit der Zahl der **Druckplatten**. Teile, die nur geneigt oder hochkant passen, sind mit „liegt nicht flach“ markiert; alle anderen liegen flach auf ihrer größten Fläche. Passen nicht alle Teile, sagt der Splitter es und rechnet nicht: Ändere Drucker oder Ausrichtung.
5. Drücke **Teilen**.

<!-- Screenshot nötig: bilder/48-splitter-anpassen.png (Plan am Modell mit Druckerwahl; Beleg: /mnt/claude/projekte/3mf-planung/screens-splitter-fit-flat/, nicht in den beiden Belegordnern vom 07.12.) -->

Mit dem Kästchen **Verbinder automatisch setzen** setzt der Splitter im selben Durchgang Verbinder auf alle Schnittflächen (Art und Passung wie unter [Verbinder](#verbinder), Größe aus den Schnittflächen) und legt die Teile danach wieder aufs Druckbett. Stifte und Leisten zeigen dabei nie ins Bett. Die Planzusammenfassung lautet zum Beispiel „4 Teile, 6 Verbinder“. Ein Plan, der mit Verbindern nicht geht (Fläche zu klein, Sockel bricht durch, ein Teil passt nicht mehr aufs Bett), wird gemeldet, bevor etwas geschnitten wird.

### Verbinder

Verbinder halten die Teile nach dem Druck zusammen. Sie kommen auf die Schnittflächen eines **geraden Schnitts**; das Werkzeug **Verbinder** ist deshalb ausgegraut, bis du einen gemacht hast. Nach **An Drucker anpassen** geht es ebenfalls nicht, weil die Teile dann einzeln auf dem Bett liegen; mach vorher einen geraden Schnitt (oder nimm dort „Verbinder automatisch setzen“). Denselben Schritt erreichst du mit **Verbinder hinzufügen** unter dem Ergebnis eines geraden Schnitts.

1. Wähle **Verbinder**. Die Vorschau zeigt Punkte, wo die Verbinder auf den Schnittflächen sitzen, und eine zu kleine Fläche wird sofort gemeldet („So passt es nicht: …“).
2. **Art der Verbindung**:
   - **Stift am Teil**: fest an einem Teil, steckt im Loch des anderen.
   - **Loser Dübel**: ein eigenes kleines Teil, steckt in Löchern beider Teile.
   - **Leiste mit Nut**: läuft am Rand der Schnittfläche entlang und richtet die Teile aus. Mit dem Haken „Zusätzlich umlaufende Leiste“ lässt sie sich mit Stiften kombinieren.
3. **Passung**: **Locker** (0,3 mm Spiel), **Normal** (0,2 mm) oder **Fest** (0,1 mm). Das ist nur ein Startwert: Drucke vor einem großen Teil ein kleines Probestück.
4. Die Größe ergibt sich automatisch aus den Schnittflächen („Größe automatisch“). Unter **Erweitert** stellst du **Eigene Werte** ein: Form (**Dreiecksprisma**, **Zylinder**, **Quader**), Größe, Eingriffslänge je Seite, Fläche je Verbinder, Wand um den Sockel, Abstand zwischen Sockeln sowie die Passung seitlich und am Boden. Die Anzahl ist **Automatisch nach Fläche** oder eine **Feste Anzahl**, und du kannst wählen, welche **Schnittflächen** Verbinder bekommen.
5. **Ausrichtung**: **Senkrecht** (der Stift steht gerade auf der Schnittfläche) oder **Schräg**, für dünne, schräg wachsende Teile. Der Winkel folgt dem Teil automatisch („Winkel automatisch“) oder ist ein **Fester Winkel**. Ein schräger Stift steht über die Schnittfläche hinaus: Drucke das Teil so, dass der Stift nach oben zeigt, sonst braucht er Stützen; ein schräger Dübel hat schräge Enden und wird stehend gedruckt. Passen Verbinder an einem dünnen, schräg wachsenden Teil nicht, bietet der Splitter **Schräg versuchen** an.
6. Drücke **Verbinder setzen**. Das Ergebnis enthält alle Teile mit ihren Verbindern und, bei losen Dübeln, die Dübel als eigene Teile.

![Verbinder: Punkte zeigen auf der Schnittfläche, wo die Verbinder sitzen](bilder/49-splitter-verbinder.png)

### Nach Farbe trennen

**Nach Farbe trennen** teilt ein bemaltes Modell an den Farbgrenzen in einfarbige Teile. Es funktioniert nur bei Modellen mit mehrfarbiger Bemalung (zum Beispiel in Bambu Studio oder mit dem [Bemalen](#bemalen) des Splitters bemalt); sonst sagt der Splitter „Dieses Modell hat keine mehrfarbige Bemalung“. Das Werkzeug zeigt die **Farbflächen** je Objekt und Farbe, wie viele davon winzig sind, und eine Schätzung, wie viele Wechsel, Minuten und Gramm Filament du sparst.

Mit AMS oder anderem Mehrfarbdruck musst du **nicht trennen**: Die bemalte Datei druckt als ein Teil mit Farbwechseln. Trennen lohnt sich, wenn du jede Farbe einzeln druckst und die Teile danach zusammensetzt.

Wähle unter **Auswahl**, ob du **Alle Farben** oder ein Filament trennst, dann die Methode:

- **Druckbare Farbteile (Farbschicht mit Tiefe)**: die Vorgabe. Jede Farbe wird als Körper unter ihrer bemalten Fläche ausgeschnitten, der Rest bleibt als passendes **Grundteil**, ohne Spalt. Alle Flächen einer Farbe kommen in eine Datei und liegen nebeneinander auf dem Druckbett.
  - **Schichttiefe** ist, wie tief die Farbe ins Modell reicht, **Kleinste Wand**, was darunter stehen bleiben muss; bliebe weniger stehen, geht die ganze Wand an die Farbe. Richtwert bei 0,4-mm-Düse: 1,2 mm Tiefe, 0,8 mm Wand. Bei einem Bambu-Studio- oder Orca-Projekt folgen die Startwerte dem Projekt.
  - **Passungsspiel**: **Seitliches Passungsspiel** und **Passungsspiel in der Tiefe** (je 0 bis 1 mm; 0 heißt spaltfrei) vergrößern die Taschen im Grundteil, damit die Farbteile hineinpassen. Die Farbteile behalten ihre Größe; dünne Wände können schwächer werden.
  - **Verbindung** zwischen Farbteil und Grundteil: **Automatisch**, **Zapfen hinzufügen**, **Stege**, **Innenfalz** oder **Keine**. Bei Zapfen stellst du Durchmesser, Einstecktiefe und Zapfenspiel ein (0 mm ist eine Presspassung). Beim Innenfalz stellst du Lippendicke, Falzbreite und axiales Falzspiel ein; das Farbteil wird von innen eingesetzt und bei Bedarf verklebt, Halt und Druckbarkeit müssen am echten Druck geprüft werden.
  - **Kleinstteile zuschlagen unter** (Volumen), **Winzige Farbflächen dem Nachbarn geben** und **Jede Farbinsel als eigene Datei** räumen sehr kleine Stücke auf oder teilen das Ergebnis in mehr Dateien.
- **Glatt füllen**: schließt die Schnittflächen glatt, mit **Einlegetiefe** und **Umgekehrte zusammenfassen**; winzige Inseln können die Nachbarfarbe bekommen (**Kleine Farbinseln der Nachbarfarbe zuschlagen**, **Kleiner als** eine Fläche in mm²).
- **Verzahnen (Zapfen und Aufnahme)**: Auf ebenen Flächen zwischen genau zwei Teilen wächst ein Zapfen (**Zapfenhöhe**, **Spiel**) aus dem einen Teil in eine passende Aufnahme im anderen. Zu kleine oder gewölbte Flächen werden glatt gefüllt. Bietet der verwendete Splitter das nicht an, ist die Option ausgegraut.
- **Teile mit Stiften verbinden** geht nach dem Trennen weiter zum Werkzeug Verbinder, auf den ebenen Schnittflächen zwischen zwei Teilen.

Sind die Farbränder gezackt, gleicht **Ränder glätten** (mit **Stärke**) sie vor dem Trennen aus.

<!-- Screenshot nötig: bilder/50-splitter-farbe.png (Farbwerkzeug mit Methode, Tiefe und Passungsspiel; Belege: vmtest-splitter-0210/belege/kubuntu-kde-4-farbtrennung-mit-spiel.png, ubuntu-gnome-5b-farbtrennung-mit-spiel.png) -->

**Hinweise zum Ergebnis.** Das Ergebnis listet die Farbteile mit Gewicht, Zahl der Körper und dünnster Stelle, und die **Hinweise zum Ergebnis** sagen, worauf du achten musst, zum Beispiel:

- **Kleben**: Teile ohne mechanischen Halt bitte nach dem Druck einkleben (zum Beispiel Sekundenkleber oder Zweikomponentenkleber an den Kontaktflächen). Wo der Splitter an einer Insel keine Zapfen, Stege oder keinen Falz setzen konnte, steht es im Ergebnis („Inseln: 3 mit Zapfen · 1 mit Innenfalz · 2 ohne Verbindung“).
- Ein Farbteil mit Stellen, die dünner sind als die kleinste Wand, wird markiert; der Hinweis sagt, ob das Modell dort selbst so dünn ist oder die Farbgrenze die Ursache ist. Im zweiten Fall hilft es, die Bemalung an einer Kante enden zu lassen statt über sie hinweg.
- Musste das Passungsspiel bei einem Objekt ausgelassen werden, wurden diese Teile ohne Spiel getrennt und behalten ihr Nennmaß: **Prüfe die Passung vor dem Druck.**
- Bereiche, die sich nicht nach Farbe trennen ließen (Löcher oder sich durchdringende Flächen im Netz), bleiben unverändert und werden in ihrer Hauptfarbe gedruckt. Repariere das Modell zuerst mit [Prüfen & reparieren](#prüfen--reparieren).

Farbteile heißen nach ihrer Farbe, zum Beispiel „… – Farbe 3 (Rot)“, das Grundteil heißt „Grundteil“.

### Bemalen

**Bemalen** malt ein 3MF-Modell direkt auf dem Modell in mehreren Farben an. Es geht nur bei 3MF-Dateien („Bemalen geht bei 3MF-Dateien“; bei einer STL sagt das Werkzeug es). Beim Übernehmen entsteht eine **neue** 3MF mit Bemalung für Bambu Studio und OrcaSlicer; das Original bleibt unverändert.

1. Wähle **Bemalen**. Wähle eine **Farbe** (zuerst stehen die Farben der Filamente des Modells; **Farbe hinzufügen** ergänzt eine aus den **Standardfarben** oder als **Eigene Farbe (Hex)** im Format #RRGGBB; **Farbe bearbeiten** ändert sie; höchstens 16 Farben).
2. Wähle den **Malmodus**:
   - **Pinsel**: malt auf der Oberfläche, solange die linke Maustaste gedrückt ist. Das Mausrad über dem Modell ändert die **Pinselgröße**, Umschalt macht feinere Schritte.
   - **Farbfüllung**: Ein Klick färbt alles Zusammenhängende in derselben Farbe um; bei einem unbemalten Modell ist das das ganze Objekt (das Bedienfeld weist dann auf die Smart-Füllung hin).
   - **Fläche füllen (Smart)**: Ein Klick füllt die Fläche bis zu scharfen Kanten (**Kantenwinkel**, zu Beginn 25°; 20–30° trennt Dächer, Türme und Wände, kleinere Werte folgen der Krümmung genauer). Für kleine Stufen erhöhst du den Winkel; sehr große Werte können auch benachbarte Seiten erfassen.
   - **Höhenbereich**: malt ein waagrechtes Band rundum. Ein Klick ins Modell setzt die Höhe, oder du stellst **Höhe (Mitte)** und **Dicke** ein und wählst **Band malen**.
3. Neben dem Modell dreht die linke Maustaste die Ansicht. **Malschritte** zeigt, wie viele Schritte du gemacht hast; **Rückgängig**, **Wiederholen** und **Alles zurücknehmen** nehmen sie zurück. Tasten: 1–9 Farbe, B Pinsel, F Füllung, S Smart, H Höhe, Strg+Z rückgängig, Strg+Umschalt+Z wiederholen.
4. Drücke **Bemalung übernehmen**. Bei einem sehr großen Modell malt die Vorschau gröber; beim Übernehmen wird genau auf allen Dreiecken gemalt. Weicht die übernommene Bemalung von der Vorschau ab, sagt das Ergebnis es und zeigt die Abweichung je Farbe.

<!-- Screenshot nötig: bilder/51-splitter-bemalen.png (Malmodus, Farbpalette und bemaltes Modell; Belege in /mnt/claude/projekte/3mf-planung/screens-splitter-bemalen/ und screens-splitter-bemalen-fix/, nicht in den beiden Belegordnern vom 07.12.) -->

Nach dem Übernehmen kannst du die bemalte Datei so speichern (für Mehrfarbdruck) oder mit **Nach Farben aufteilen** gleich in druckbare Farbteile trennen.

Hinweis zum Slicer: Hat die Datei keine Filamentliste des Slicers, schreibt der Splitter die Farben in eine neue Filamentliste der Datei. **Bambu Studio übernimmt diese Liste bei Dateien aus anderen Programmen nicht**: Ordne die Farben dort einmal den Filamenten zu. Zu den Filamentfarben von PrusaSlicer siehe [Grenzen](#grenzen-des-modell-splitters).

### Prüfen & reparieren

**Prüfen & reparieren** sucht Löcher und offene Kanten im Originalmodell und repariert sie, bevor du teilst. Drücke **Modell prüfen**. Das Urteil ist eines von dreien:

- grün: „Das Modell ist in Ordnung. Du kannst es direkt teilen.“
- gelb: „Das Modell hat kleine Auffälligkeiten (lose Teile oder Selbstdurchdringungen). Teilen geht meist trotzdem, Reparieren ist sicherer.“
- rot: „Das Modell ist nicht geschlossen (… Löcher, … offene Kanten). Das Teilen kann fehlschlagen. Repariere es zuerst.“

**Reparieren und weiter** repariert das Modell und macht mit dem reparierten weiter. Unter **Einzelheiten und Optionen** siehst du **Löcher**, **Offene Kanten**, **Zusätzliche lose Teile**, **Selbstdurchdringungen** und ob das Modell **Wasserdicht** ist, und kannst die Reparatur einstellen: **Löcher füllen**, **Kleine Teile entfernen** (**Teile kleiner als** ein Volumen in mm³) und **Reparieren**; mit **Dreiecke behalten** (Prozent) und **Vereinfachen** verringerst du die Zahl der Dreiecke. Prüfen, Reparieren und Vereinfachen beziehen sich auf das Originalmodell; das Ergebnis ist wieder eine neue Datei. Nach einem Schnitt tun **Teile prüfen** und **Teil reparieren** dasselbe für ein einzelnes Teil.

### Figur wählen

Eine Datei kann mehrere Figuren enthalten (zum Beispiel mehrere Objekte auf mehreren Platten). Die Liste **Figuren** in der Seitenleiste zeigt sie mit Name, Platte und der echten Dreieckszahl der Datei. **Nur die gewählten Figuren werden bearbeitet**: Das Ergebnis enthält nur ihre Teile; die übrigen Figuren bleiben in der Originaldatei unverändert. Ein Klick auf eine Figur in der 3D-Ansicht wählt nur sie, mit Strg oder Umschalt kommt sie dazu. **Alle wählen** wählt alle; mindestens eine Figur bleibt immer gewählt. „Wo teilen?“ folgt den gewählten Figuren. Bei einer sehr großen Datei kann es viel schneller gehen, nur eine Figur zu wählen.

### Das Ergebnis speichern

Unter dem Ergebnis entscheidest du, was mit den Teilen geschieht. In der Teileliste kannst du Teile abwählen: **Abgewählte Teile werden weder gespeichert noch exportiert.**

- **Teile im Katalog speichern** öffnet den Dialog **Als neue Datei im Katalog speichern**. Die Teile werden als neue Dateien angelegt und in den Katalog aufgenommen; der Katalog speichert immer 3MF. Der **Dateiname** wird aus dem Modell und einem Zusatz vorgeschlagen („geteilt“, nach dem Anpassen „angepasst“, nach dem Bemalen „bemalt“) und lässt sich ändern; bei mehreren Teilen wird **_Teil01**, **_Teil02**, … angehängt; derselbe Name ist der Objektname des Teils in der Objektliste des Slicers (eine Datei mit mehreren Objekten nennt jedes „Dateiname – früherer Name“). Der **Zielordner** ist der Ordner der Originaldatei oder ein anderer, den du wählst.
  - Der Splitter prüft den Namen vorab und zeigt die Dateien, die **neu angelegt** werden. Eine Datei, die es schon gibt, wird **nicht überschrieben**, und das Original wird **nie überschrieben**: Wähle einen anderen Namen oder nimm den Vorschlag.
  - **Original und Teile als Bündel zusammenfassen** (ab Werk an): Im Katalog stehen Original und Teile dann gemeinsam auf einer **Bündel-Karte** (siehe [Modelle bündeln](#modelle-bündeln)); den **Namen des Bündels** kannst du ändern. Gehört das Original schon zu einem Bündel, kommen die Teile dazu. Ohne Bündel erscheinen die neuen Dateien als eigene Modelle neben dem Original. „Im Katalog anzeigen“ öffnet die gespeicherten Dateien.
  - Hast du einen geraden Schnitt ohne Verbinder gemacht, fragt der Splitter vorher: „Keine Verbinder gesetzt – jetzt Verbinder setzen?“ Ohne Stifte oder Leiste liegen die gedruckten Teile nur lose aufeinander und müssen geklebt werden. Wähle **Verbinder setzen** oder **Trotzdem speichern**.
- **Exportieren …** öffnet **Als neue Datei exportieren**. Du wählst das Dateiformat: **3MF** (ein 3MF je Teil, öffnet in jedem Slicer) oder **STL** (je Teil eine STL-Datei, ohne Farben). In den Katalog kommt nichts.

**Gespeicherte Teile zusammen im Slicer öffnen.** Sobald die Teile im Katalog gespeichert sind, erscheint unter dem Ergebnis die Liste **Gespeicherte Teile**:

- Ein Klick wählt ein Teil, **Strg+Klick** (Mac: **Cmd+Klick**) fügt eines hinzu oder nimmt es weg, **Umschalt+Klick** wählt einen Bereich ab dem zuletzt angeklickten Teil, **Strg+A** (Mac: **Cmd+A**) wählt alle, **Esc** hebt die Auswahl auf. Per Tastatur bewegen die Pfeiltasten, **Pos1** und **Ende**, **Leertaste** fügt das Teil im Fokus hinzu oder nimmt es weg, **Umschalt+Pfeil** erweitert den Bereich. Ein gewähltes Teil trägt einen Haken und das Wort „gewählt“, nicht nur eine Farbe; die Überschrift zählt „2 von 5 gewählt“.
- **Auswahl im Slicer öffnen** schickt die gewählten Teile an deinen Standard-Slicer; ist nichts gewählt, heißt die Schaltfläche **Alle Teile im Slicer öffnen** und schickt alle. Das Rechtsklick-Menü (oder die Menütaste) hat denselben Eintrag; ein Rechtsklick auf ein Teil außerhalb der Auswahl wählt zuerst nur dieses Teil.
- Wie der Slicer mehrere Dateien annimmt und die Rückfrage bei mehr als fünf Dateien, steht unter [Modelle direkt im Slicer öffnen](#modelle-direkt-im-slicer-öffnen).
- **Teile, die noch nicht im Katalog gespeichert sind, lassen sich nicht öffnen.** Bis du sie speicherst (oder wenn du sie nur in einen Ordner exportiert hast), bleibt die Schaltfläche deaktiviert und sagt warum. Das Speichern bleibt deine Entscheidung: Es wird nichts für dich gespeichert.


Verlässt du den Splitter mit einem nicht gespeicherten Ergebnis, fragt ein Dialog, ob du **Speichern**, **Verwerfen** oder **Bleiben** willst; läuft noch eine Berechnung, kannst du **Abbrechen und gehen**.

![Dialog „Als neue Datei im Katalog speichern“ mit Dateiname, Zielordner und Bündel-Option](bilder/52-splitter-speichern.png)

<!-- Screenshot nötig: bilder/53-splitter-buendel.png (Bündel-Karte im Katalog; Beleg: vmtest-splitter-0210/belege/kubuntu-kde-7-katalog-buendel.png; nicht eingebunden: zeigt ein Drittanbieter-Foto mit ungeklärter Lizenz, und die Oberfläche ist deutsch) -->

### Meldungen und ihre Bedeutung

- **Wenig freier Arbeitsspeicher** (vor dem Schnitt, nur Linux): „Für … Dreiecke braucht der Splitter etwa … GB, frei sind … GB. Der Schnitt kann abbrechen.“ Schließe andere Programme, vereinfache das Modell oder wähle nur eine Figur.
- **Zu wenig Arbeitsspeicher für dieses Modell**: Das System hat den Splitter während der Arbeit beendet. Dieselbe Abhilfe: andere Programme schließen oder mehr Arbeitsspeicher einbauen, das Modell vereinfachen (weniger Dreiecke) oder nur eine Figur wählen.
- **Das Modell ist zu groß für den Splitter**: Ab einer festen Zahl von Dreiecken lehnt der Splitter das Modell ab. Verringere die Dreiecke im Slicer oder in einem 3D-Programm, speichere und öffne es erneut. Bei großen Modellen ist die Vorschau vereinfacht; der Schnitt selbst nutzt die volle Auflösung.
- **Das Modell konnte nicht geladen werden** oder das Laden dauert länger als einige Minuten: Versuche es erneut; hilft das nicht, vereinfache das Modell.
- **Das Modell konnte nicht geteilt werden**: Danach steht der Grund, zum Beispiel Löcher oder sich durchdringende Flächen. Führe **Prüfen & reparieren** aus und versuche es erneut.
- **Modifier-Volumen** von Slicer-Projekten (Einstellungsbereiche, Stützblocker oder -verstärker) werden **nicht übernommen**: Die Teile enthalten nur die druckbare Form; der Splitter sagt, wie viele weggelassen wurden. **Negative Volumen** (zum Beispiel Aussparungen für Magnete) werden vom Modell abgezogen, wie der Slicer es beim Drucken tut. Lässt sich eines nicht abziehen, nennt die Meldung es: Wende es im Slicer mit einer Booleschen Operation an und speichere das Projekt neu, oder exportiere das Modell als STL.
- **Verbinder-Meldungen**, zum Beispiel „Die Schnittfläche ist für die gewählten Verbinder zu klein“ oder „Ein Verbinder käme zu nah an eine andere Fläche des Teils“: Verringere Größe oder Anzahl oder wähle eine andere Art.
- **Ohne 3D-Vorschau**: Ist die 3D-Vorschau nicht verfügbar (kein WebGL), sagt der Splitter es; das Schneiden geht trotzdem.

### Grenzen des Modell-Splitters

Ehrlich gesagt, was der Splitter nicht kann oder noch nicht geprüft ist:

- **Slicer-Abnahme steht noch aus.** Die bemalten Dateien und die Farbteile wurden mit der Kommandozeile von Bambu Studio geöffnet und gesliced. Das Ansehen in der **grafischen** Oberfläche von Bambu Studio und OrcaSlicer steht noch aus, und ein gedruckter Test der Zapfen, Stege und Innenfalze gibt es noch nicht. Prüfe die Passung an einem kleinen Probestück, bevor du ein großes Teil druckst.
- **Bambu Studio übernimmt die Filamentliste** nicht, die der Splitter in Dateien aus anderen Programmen schreibt. Ordne die Farben dort einmal den Filamenten zu.
- **Filamentfarben für PrusaSlicer**: Das Bemalen schreibt die Bemalung, aber nicht die Filamentfarben für PrusaSlicer; ordne sie im Slicer zu.
- **Bemalen geht nur bei 3MF**, nicht bei STL-Dateien. Einen Radierer und „nur über dieser Farbe malen“ gibt es noch nicht.
- **Farbteile und Verbinder gehen nicht überall**: Dachähnliche Flächen lassen sich nicht dauerhaft bis zur Modellkante verbinden (der Splitter rät zum Kleben); das Verzahnen setzt einen Zapfen je ebener Fläche und nur zwischen genau zwei Teilen; sehr dünne Wände sowie zu kleine oder gewölbte Flächen werden glatt gefüllt oder gemeldet.
- **Nach „An Drucker anpassen“ keine Verbinder nachträglich**; nimm dort „Verbinder automatisch setzen“ oder mach vorher einen geraden Schnitt.
- **Große Modelle und die Farbtrennung können lange dauern.** Die Trennung eines großen bemalten Modells mit Passungsspiel kann eine halbe Minute oder mehr brauchen.
- **Der Splitter setzt Teile nicht wieder zusammen** und ändert nicht Größe, Position oder Kopienzahl.
- Modifier und Stützblocker von Slicer-Projekten werden weggelassen (siehe oben).
- **Browser-Version**: kein Splitter.
- Geprüft unter Linux (KDE, GNOME); Windows und macOS sind noch nicht im Einzelnen geprüft.

### Modell-Splitter: KI-Zugang (MCP)

Freiwillig und ab Werk aus. Unter **Einstellungen → KI-Zugang (MCP)** kannst du ein KI-Programm, das du selbst als MCP-Client eingerichtet hast (zum Beispiel Claude Desktop oder Claude Code), mit dem im Splitter geöffneten Modell arbeiten lassen. Die Einstellungen zeigen die Zeile für die Konfiguration des Clients; sie startet das Hilfsprogramm `mf-splitter-mcp`, das mit der App mitgeliefert wird. Beim Einschalten legt die App es an einen festen Ort in ihrem Datenordner (nur für dich lesbar) und die Zeile nennt genau diesen Pfad; du musst nichts in den PATH legen, auch nicht bei einem AppImage. Klappt das Bereitstellen nicht, nennt die Zeile nur den Programmnamen und die Einstellungen weisen darauf hin: Dann legst du `mf-splitter-mcp` selbst in den PATH. Die KI kann Maße, Figuren, Filamente und den Netzzustand des Modells lesen und Schritte vorschlagen. Ein Vorschlag erscheint im Splitter als **Vorschlag von KI wartet**: Du siehst den Schritt mit seinen Werten und den eigenen Text der KI (als solcher gekennzeichnet) und wählst **Freigeben und ausführen** oder **Ablehnen**. Das Ergebnis wird wie jedes andere Splitter-Ergebnis angezeigt und gespeichert. Dateipfade und Druckernamen sieht die KI nie, aber was sie liest, geht an den Anbieter deines KI-Programms. Ausschalten oder Beenden der App trennt die Verbindung und verwirft alle offenen Vorschläge.

#### Einschalten, anbleiben, ausschalten

- **Erstes Mal:** Schaltest du den Zugang zum ersten Mal ein, zeigen die Einstellungen einen Text dazu, was die KI lesen kann und was nicht, und du bestätigst mit **Zustimmen und einschalten**.
- **Der Zugang wird gemerkt.** Einmal eingeschaltet, kommt er bei jedem Start der App wieder, jedes Mal mit einem neuen Schlüssel, bis du ihn ausschaltest. Ein Hinweis in den Einstellungen sagt das.
- **Kennzeichen:** Solange der Zugang läuft, steht in der oberen Leiste das Kennzeichen **KI-Zugang aktiv · n verbunden** (mit Text und Symbol, nicht nur mit Farbe; nur Desktop). n ist die Zahl der verbundenen KI-Programme (höchstens zwei). Ein Klick öffnet die Einstellungen. Ist das Vorschaubild erlaubt, steht zusätzlich „sieht Vorschaubild“ darin.
- **Nicht erreichbar:** Ist der Zugang an, ließ sich aber beim Start nicht öffnen (zum Beispiel weil der private Socket belegt ist), startet die App trotzdem und der Zugang bleibt gemerkt. Die Einstellungen zeigen dann **Der KI-Zugang ist eingeschaltet, aber gerade nicht erreichbar** mit der Fehlermeldung, der Schalter steht auf Aus, und das Kennzeichen erscheint nicht. Schalte den Schalter ein, um es erneut zu versuchen.
- **Ausschalten:** mit demselben Schalter in den Einstellungen. Die Verbindung endet, alle offenen Vorschläge werden verworfen, und der Zugang wird nicht mehr gemerkt.

#### Vorschaubild

Unter **Vorschaubild für die KI** legst du fest, ob die KI ein kleines Bild des Splitters sehen darf:

- **Aus** (Vorgabe): Die KI bekommt kein Bild.
- **Nur diese Sitzung:** erlaubt, bis du den Zugang ausschaltest oder die App beendest. Bei jedem Start der App steht die Einstellung wieder auf Aus.
- **Immer:** erlaubt und über Neustarts hinweg gemerkt.

Das Bild zeigt nur die 3D-Fläche des Splitters, höchstens 512 px an der längsten Kante, ohne Oberfläche, Namen und Pfade. Es lässt sich nur aufnehmen, solange der Splitter geöffnet ist; sonst bekommt die KI gesagt, dass die Vorschau gerade nicht verfügbar ist. Ist ein Bild erlaubt, steht das im Kennzeichen.

#### Was die KI kann

| Werkzeug | Was es tut |
| --- | --- |
| `describe_model` | Liest Größe, Objekte, Filamente und Netzzustand des Modells, die vorgeschlagenen Schnittebenen und die Farben zum Bemalen; mit einem Drucker sagt es, ob das Modell passt. |
| `check_mesh` | Liest den Netzzustand (offene Kanten, Löcher, umgedrehte Flächen). |
| `probe_surface` | Schießt einen Strahl auf das Modell und meldet Treffpunkt, Flächenrichtung und die zusammenhängende Flächengruppe; hilft, Stellen zum Bemalen zu finden. |
| `propose_cut` | Schlägt einen geraden Schnitt entlang einer oder mehrerer Ebenen vor. |
| `propose_fit` | Schlägt vor, das Modell an das Druckbett eines Druckers anzupassen. |
| `propose_connectors` | Schlägt Verbinder (Zapfen, Dübel, Leiste mit Nut) auf den Schnittflächen vor. |
| `propose_repair` | Schlägt Prüfen und Reparieren des Netzes vor. |
| `propose_color_split` | Schlägt vor, das Modell nach Farbe zu trennen. |
| `propose_paint` | Schlägt Bemalen vor, mit den Modi Höhenbereich, Eimer (Fläche füllen) oder Smart-Füllung; einen Pinsel gibt es nicht. |
| `propose_simplify` | Schlägt vor, die Zahl der Dreiecke zu verringern. |
| `propose_plan` | Schlägt eine Kette von Schritten vor (siehe unten). |
| `get_preview` | Holt das Vorschaubild, wenn du es erlaubt hast. |
| `get_proposal_status` | Fragt den Stand eines ihrer Vorschläge ab (zum Beispiel wartet auf deine Freigabe, fertig, abgelehnt, gescheitert) und bei einem fertigen Schnitt das Handle, das ein Verbinder-Schritt braucht. |
| `cancel_proposal` | Zieht einen Vorschlag zurück, den du noch nicht freigegeben hast. |

Das sind 14 Werkzeuge: drei zum Lesen (`describe_model`, `check_mesh`, `probe_surface`), acht zum Vorschlagen (`propose_cut`, `propose_fit`, `propose_connectors`, `propose_repair`, `propose_color_split`, `propose_paint`, `propose_simplify`, `propose_plan`), `get_preview` und die zwei zum Abfragen und Zurückziehen eines Vorschlags. Freigeben, ausführen, speichern oder exportieren kann die KI nie.

#### Ketten und Freigabe

- Eine **Kette** ist ein Schnitt, auf den Verbinder an seinen Teilen folgen, insgesamt höchstens **4 Schritte**. Jeden anderen Schritt (anpassen, reparieren, nach Farbe trennen, bemalen, vereinfachen) sendet die KI als eigenen Vorschlag, nachdem du den Schritt davor freigegeben hast.
- Der Schnitt der KI schreibt immer 3MF-Teile, auch wenn das Modell eine STL-Datei ist, damit Verbinder folgen können. Entstehen bei einem Schnitt keine zusammenpassenden Schnittflächen (zum Beispiel bei einem Schnitt, der die Teile nicht schließt), wird der Verbinder-Schritt verworfen, und die Vorschlagsfläche sagt: „Dieser Schnitt erzeugt keine zusammenpassenden Schnittflächen, daher können keine Verbinder gesetzt werden.“
- **Du gibst jeden Schritt einzeln frei.** Ein „Alle freigeben“ gibt es nicht. Ein späterer Schritt einer Kette wartet („Wartet auf Schritt 1“), bis der Schritt davor erledigt ist. Lehnst du einen Schritt ab oder schlägt er fehl, werden die Schritte danach verworfen; Schritte, die du vorher freigegeben hast, bleiben.
- Alle Zahlen werden streng geprüft: Ein Wert außerhalb des erlaubten Bereichs wird mit Grund abgelehnt, nicht angepasst.
- Die KI speichert oder exportiert nie. Das Speichern bleibt bei dir, im gewohnten Dialog.

#### Bemalen mit den Farben des Druckers

Beim Bemalen (von Hand oder durch die KI) übernimmt das Mal-Werkzeug die Farben der Spulen, die in deinem Drucker geladen sind, wie sie im Printer Manager und im Filament-Manager hinterlegt sind. Die Farben sind so nummeriert, wie der Slicer seine Filamente zählt: nach Position über alle Einheiten (AMS) des Druckers; ein leerer Platz behält seine Nummer, bietet aber keine Farbe an. Hast du mehrere Filament-Drucker, erscheint die Auswahl **Farben vom Drucker**; bei einem Drucker steht sein Name da. Hat die Datei für dieselbe Nummer eine andere Farbe, gilt die Farbe des Druckers, und ein kleiner Punkt zeigt die Farbe in der Datei. Findet sich keine geladene Spule, gelten die Farben des Modells. Die KI erfährt dieselben Farben und Nummern über `describe_model` (ohne den Namen des Druckers); ein Mal-Vorschlag gilt nur für die Farben, die galten, als er gemacht wurde.

#### Mit KI im Splitter bearbeiten (Katalog)

Solange der KI-Zugang läuft, erscheint neben dem Splitter-Knopf im Detailbereich und auf der Detailseite ein Knopf **Mit KI im Splitter bearbeiten**, außerdem ein Eintrag gleichen Namens im Rechtsklick-Menü. Er gilt für genau ein Modell und nur in der Desktop-App; bei ausgeschaltetem Zugang und in der Web-Version wird er nicht angezeigt. Er öffnet den Splitter mit dem Modell und bietet genau dieses Modell der KI an; ein neues Angebot ersetzt das vorige. Den Zugang schaltet er nicht ein. Ist noch kein KI-Programm verbunden, sagt der Splitter das und verweist auf die Anleitung in den Einstellungen.

#### KI-Programm verbinden

Die Anleitung steht in **Einstellungen → KI-Zugang (MCP)**, mit dem Ausschnitt zum Kopieren. Er nennt den echten Pfad des Hilfsprogramms und enthält keinen Schlüssel.

- **Claude Desktop:** Öffne **Einstellungen › Entwickler › Konfiguration bearbeiten**; das öffnet die Datei `claude_desktop_config.json` (macOS `~/Library/Application Support/Claude/`, Windows `%APPDATA%\Claude\`, Linux `~/.config/Claude/`). Füge den Eintrag aus den Einstellungen unter `mcpServers` ein; bestehende Einträge bleiben. Danach **Claude Desktop vollständig beenden und neu starten**.
- **ChatGPT Desktop:** nach der Dokumentation von OpenAI beschrieben und **an keiner echten ChatGPT-Desktop-Installation geprüft**; Menünamen können abweichen. Danach trägst du unter Einstellungen › MCP-Server einen Server vom Typ STDIO mit Befehl und Argumenten aus dem Ausschnitt ein, oder du fügst den Ausschnitt in die Datei `~/.codex/config.toml` ein, die die ChatGPT-Desktop-App mit Codex teilt. Starte die App danach neu.
- **Andere Clients** (zum Beispiel Codex oder Claude Code): Jeder MCP-Client, der lokale Programme über stdio starten kann, braucht denselben Befehl und dieselben Argumente wie im Ausschnitt.

#### Bekannte Grenze

Die Verbindung ist rein lokal (ein privater Socket, unter Windows eine benannte Pipe nur für deinen Benutzer) und durch einen Schlüssel geschützt, der bei jedem Einschalten neu ist und den das Hilfsprogramm selbst liest. Vor einem schädlichen Programm unter deinem eigenen Benutzerkonto schützt das nicht: Ein solches Programm kann tun, was du tun kannst, auch den Zugang nutzen. Schalte den Zugang aus, wenn du ihn nicht brauchst, und denke daran, dass er nach einem Neustart an bleibt.

## Modelle direkt im Slicer öffnen

Über "In Slicer öffnen" (im Detailpanel, auf der Detailseite oder im Kontextmenü) startet die App
direkt dein Slicer-Programm mit der ausgewählten Datei. Welche Slicer zur Auswahl stehen und
welcher davon dein **Standard-Slicer** ist, richtest du in den Einstellungen ein (siehe unten).

> Unter macOS funktioniert das für automatisch erkannte Slicer zuverlässig. Fügst du
> stattdessen einen Slicer manuell hinzu, musst du im Auswahldialog gezielt die Programmdatei
> **innerhalb** des `.app`-Bundles auswählen (nicht das Bundle selbst) — siehe
> [Bekannte Einschränkungen](#bekannte-einschränkungen).

### Mehrere Dateien zusammen öffnen

Sind im Katalog mehrere Modelle gewählt, öffnet der Rechtsklick-Eintrag **Im Slicer öffnen** (er nennt die
Zahl der Modelle) **alle auf einmal** in deinem Standard-Slicer. Dieselbe Aktion gibt es in der Ergebnisansicht
des Splitters für die gespeicherten Teile (siehe [Der Modell-Splitter](#der-modell-splitter)).

- **Bambu Studio, OrcaSlicer, PrusaSlicer, SuperSlicer und UltiMaker Cura** dokumentieren, dass sie mehrere
  Dateien auf der Kommandozeile annehmen; die App startet sie deshalb **einmal** mit allen Dateien. Wie sie
  die Dateien ablegen (auf eine Platte oder nach einer eigenen Rückfrage), entscheidet der Slicer.
- **Jeder andere Slicer**, zum Beispiel Creality Print oder ein selbst eingetragener, ist nicht als
  mehrdateifähig bekannt; die App startet ihn **einmal je Datei**, es öffnen sich also so viele Fenster.
- Bei **mehr als fünf Dateien** (ab sechs) fragt die App bei jedem Slicer vorher („8 Dateien im Slicer
  öffnen?“ mit **Öffnen** und **Abbrechen**). „Abbrechen“ startet nichts; bis fünf Dateien öffnen sich ohne Rückfrage.
- Sind mehrere Teile eines Bündels markiert, wähle nach einem Rechtsklick auf ein markiertes Teil
  oder mit der Menütaste **Auswahl im Slicer öffnen (n)**. Bei einem unmarkierten Teil öffnet
  **Im Slicer öffnen** nur diese Datei.
- Höchstens **50 Dateien** auf einmal. Steht dieselbe Datei doppelt in der Auswahl, fehlt eine Datei (außerhalb
  der App gelöscht oder verschoben) oder ist der Slicer nicht mehr eingetragen, sagt die App warum und
  **startet nichts**.
- Nur in der Desktop-Version. Der KI-Zugang (MCP) kann keine Dateien in einem Slicer öffnen.

## Modelldateien mit dem Programm öffnen (Dateizuordnung)

Der Installer meldet das Programm als zusätzliches Programm für `.3mf`-, `.stl`-, `.obj`-,
`.step`- und `.stp`-Dateien an. Es macht sich **nicht** zum Standardprogramm: Dein Slicer oder
CAD-Programm öffnet diese Dateien bei einem Doppelklick weiterhin. Eine Datei, die du mit
diesem Programm öffnest und die nicht im Katalog liegt, zeigt den Dialog „Nur ansehen“; erst mit
„Zum Katalog hinzufügen“ wird etwas verändert oder verschoben. Die Preview-Variante meldet
dieselben Dateitypen unter ihrem eigenen Namen an, deshalb können in der Liste „Öffnen mit“
beide Varianten erscheinen.

So öffnest du eine Datei mit dem Programm:

- **Windows:** Rechtsklick auf die Datei, „Öffnen mit“, „Andere App auswählen“, das Programm
  wählen. „Immer diese App verwenden“ nur ankreuzen, wenn es dein Standardprogramm werden soll
  (Windows überlässt diese Entscheidung dir). Alternativ: Einstellungen, Apps, Standard-Apps,
  nach dem Dateityp suchen.
- **macOS:** Rechtsklick auf die Datei, „Öffnen mit“, das Programm wählen. Als Standard:
  „Informationen“, „Öffnen mit“, Programm wählen, „Alle ändern ...“. Der Eintrag erscheint,
  sobald macOS das Programm registriert hat (Programm im Ordner „Programme“, manchmal erst nach
  dem ersten Start).
- **Linux:** Veröffentlicht wird ein AppImage, das von selbst nichts registriert: nutze ein Werkzeug wie AppImageLauncher oder starte das
  AppImage mit der Datei als Argument (`./3MF-Katalog-Manager.AppImage modell.3mf`).

## Der Material Manager

Der Material Manager ist eine eigenständige Verwaltung für deine Filamentspulen, unabhängig vom
Modell-Katalog. Du erreichst ihn über das zweite Symbol in der Navigationsleiste ganz links.

![Material Manager Dashboard](bilder/08-filament-dashboard.png)

Oben siehst du eine Statistik-Leiste (Spulen gesamt, Restbestand gesamt, belegte Lagerplätze,
Spulen mit niedrigem/leerem Bestand und die Zahl der „Verschiedenen Sorten“). Jede Spulen-Karte zeigt Material, Hersteller, Farbe,
Lagerort, verbleibendes Gewicht als Balken und Prozentwert sowie einen Status: **Vorrätig**
(grün), **Niedrig** (orange, wenn der Bestand knapp wird) oder **Leer**. Über die
Filterknöpfe "Niedrig"/"Leer" oder das Suchfeld findest du gezielt Spulen, die bald nachbestellt
werden müssen.

**Gruppiert oder einzeln:** Der Schalter „Ansicht“ mit „Gruppiert“ und „Einzeln“ (standardmäßig
gruppiert, deine Wahl wird gemerkt) gilt für Dashboard und Liste. Gruppiert bilden gleiche Spulen
eine Karte mit der Spulenzahl, der gesamten Restmenge und der gesamten Sollmenge; ein Klick auf
„Spulen anzeigen“ zeigt die einzelnen Spulen, jede mit eigenem Balken. Spulen in einem Drucker
bilden je Einheit eine Gruppe (z. B. „X1C · AMS 1“). Die Karten sind nach Restanteil sortiert, der
niedrigste zuerst. „Einzeln“ zeigt jede Spule auf einer eigenen Karte. Spulen im Regal bleiben auch
bei verschiedenen Lagerorten in einer Gruppe: Die Karte nennt die Lagerorte („Regal 1, Regal 3“),
und jede Spule darunter zeigt ihren eigenen Lagerort. Eine Lagerortänderung nimmt eine Spule oder
ihre Zwillingsspule deshalb nie aus der Gruppe. Spulen in einer Drucker-Einheit mischen sich
weiterhin nie mit Regalspulen. In Dashboard und Liste steht im Gruppenkopf für jede Spule ein
Lagerort, auch wenn mehrere Spulen am selben Ort liegen. Bei eingelegten Spulen zeigen der
Gruppenkopf und die aufgeklappten Zeilen zu jedem Fach den Stammplatz, sofern einer angegeben ist.

Alternativ zur Kachel-Ansicht gibt es eine sortierbare Listenansicht ("Liste" neben "Dashboard"):

![Filament-Tabelle](bilder/09-filament-tabelle.png)

Über "+ Spule anlegen" öffnest du das Formular für eine neue Spule:

![Formular zum Anlegen einer neuen Spule](bilder/10-filament-spule-formular.png)

Neben den üblichen Angaben (Material, Hersteller, Farbe, Lagerort, Durchmesser, Preis,
Ursprungs-/Restgewicht, optional ein Foto) lässt sich hier auch die **Anzahl** angeben: Legst du
z. B. drei identische PLA-Spulen gleichzeitig an, erhält jede davon trotzdem ihren eigenen,
unabhängig verfolgten Restbestand. Gewichte speichert die App auf 0,1 g genau. Für Material,
Hersteller und Lagerort schlägt die App beim Tippen bereits verwendete Werte vor (Autocomplete).
Eine neue Spule startet mit dem Gewicht, das zuletzt für denselben Hersteller und dasselbe
Material verwendet wurde (sonst für den Hersteller, sonst 1000 g); das Feld bleibt editierbar.
Das Foto wählst du per Klick auf das Bildfeld aus oder ziehst es direkt aus dem Dateimanager
darauf (eine PNG-, JPG- oder WebP-Datei, höchstens 5 MB). Passt ein Bild nicht, steht der Hinweis
direkt unter dem Bildfeld und das Formular bleibt beim Speichern offen: Wähl ein anderes Bild oder
schließ den Hinweis mit ✕, um ohne dieses Bild zu speichern.

**Mehrfarbige Spulen:** Unter „Farben (max. 4)“ kann eine Spule bis zu vier Farben haben
(„+ Farbe“, „Farbe N entfernen“); sie erscheinen als geteilter Farbpunkt, und eine solche Spule ist
mit „mehrfarbig“ beschriftet. Die erste Farbe gilt für den Abgleich mit den Slicer-Farben.

**Druckgeschwindigkeit:** Unter „Druckwerte“ kann eine Filament-Spule neben Düsen- und
Betttemperatur eine empfohlene **Geschwindigkeit (mm/s)** als Bereich tragen („von“ / „bis“; ganze
Zahlen von 1 bis 1000, „von“ nicht größer als „bis“; ein Ende darf leer bleiben). Die Liste zeigt
sie neben dem Material. Sie wird nur erfasst und angezeigt: Sie ändert keine Zeitschätzung und
keine Druckerwahl. Sie ist Teil der Sicherung, „Nachkaufen“ übernimmt sie, und sie funktioniert
auch in der Web-Version.

**Bearbeiten per Doppelklick:** Ein Doppelklick auf eine Karte oder eine Zeile der Liste öffnet
dasselbe Formular wie der Stift ✎.

**Nachkaufen:** Hast du eine Spule nachgekauft, die du schon im Lager hast, klick auf ihrer Karte
auf „＋ Nachkaufen" (in der Liste auf „＋" in der Zeile). Im kleinen Fenster wählst du die Anzahl
(1 bis 20) und passt bei Bedarf Menge, Preis und Lagerort an. Vorbelegt sind die Werte der
Vorlage, beim Lagerort ihr Stammplatz, falls sie gerade im Drucker steckt. Die neuen Einträge
übernehmen Art, Material, Hersteller, Farbe, Farbwert, Bild und Durchmesser, sind voll und liegen
im Lager. Danach sind sie kurz grün umrandet. Escape oder ein Klick neben das Fenster schließt es,
ohne etwas anzulegen.

**Resin:** Mit „Filament | Resin" oben im Lager wechselst du zu deinen Resin-Flaschen; die App
merkt sich die Auswahl. Übersicht, Liste, Suche und Kennzahlen zeigen dann nur Resin, Mengen in
Milliliter („Flaschen gesamt"). „Flasche anlegen" legt dort immer eine Resin-Flasche an, im
Filament-Bereich entsteht immer eine Spule. Statt des Gewichts gibst du den „Inhalt (ml)" an, einen
Durchmesser gibt es nicht, und Material und Hersteller schlagen Resin-Werte vor. Hast du Resin verbraucht,
klick auf der Flasche auf „− Verbrauch" und trag die Milliliter ein (auf 0,1 ml genau); der Rest
sinkt nie unter 0. Resin-Flaschen kommen nie in ein Filament-Fach, sondern nur in die Harzwanne
eines Resin-Druckers (siehe [Resin-Drucker](#resin-drucker)), und zählen nicht bei „Reicht das
Filament?" und den Materialkosten.

![Resin-Flaschen im Material Manager](bilder/12-resin-flaschen.png)

### Reicht das Filament?

Für 3MF-Dateien, die in Bambu Studio oder OrcaSlicer gesliced wurden, vergleicht die Detailseite
den Filamentbedarf (über alle Druckplatten zusammengezählt) mit deinen Spulen: gleiches Material
und ähnliche Farbe. Pro Filament siehst du einen Status:

- **reicht** — eine passende Spule hat genug Restgewicht,
- **reicht mit Spulenwechsel** — es reicht nur, wenn du unterwegs eine zweite Spule einlegst,
- **reicht nicht** — mit der fehlenden Menge,
- **unklar** — keine passende Spule gefunden oder keine Slicer-Daten.

Dazu nennt die App die passende Spule mit Restgewicht und sagt, ob sie im Drucker steckt
(Drucker · Einheit · Fach) oder wo sie liegt. Die Warteschlange zeigt denselben Status als Symbol
und rechnet von oben nach unten mit dem gemeinsamen Bedarf. Es wird dabei nichts abgebucht.

### Drucker & AMS

Öffne "Printer Manager" in der linken Leiste, um Drucker zu verwalten. Wähle einen Drucker
und ändere über "Bearbeiten" die Felder "Name", "Hersteller", "Modell", "Düse" (bei
Filament-Druckern), "Düsenmaterial" (bei Filament-Druckern; „Messing“ löst den Hinweis auf abrasives Filament aus, siehe
[Druckbett](#druckbett)) und "Bauraum X × Y × Z". Unter "Materialzuordnung" verwaltest du Einheiten,
unter "Anbindung & Netzwerk" richtest du die Verbindung ein. "Letzte Drucke" zeigt den Druckverlauf.
Spulen oder Resin-Flaschen einlegen und neue Drucke bestätigen kannst du weiterhin im Material Manager.

**AMS 2 Pro.** „Einheit hinzufügen“ bietet „Bambu AMS 2 Pro“ (4 Fächer) an. Das Programm spricht nicht mit Bambu-Druckern,
der Typ dient nur der Buchführung. Bestehende Einheiten werden nie automatisch umgestellt; um ein vorhandenes AMS oder
AMS lite zu einem AMS 2 Pro zu machen (oder zurück), nutzt du „Bearbeiten“ → „Typ“. Fächer und eingelegte Spulen bleiben
unverändert. Der Typ lässt sich nur innerhalb dieser Bambu-Familie ändern.

**Vorlage und Foto.** „+ Drucker hinzufügen“ beginnt mit einer durchsuchbaren Liste geprüfter Druckervorlagen. Eine Vorlage
füllt Name, Art, Hersteller, Modell, Bauraum und Bettform und legt die vorgeschlagene Einheit an; unter der Liste siehst du,
woher die Werte stammen (Quelle). Drucker, Angaben und Einheiten werden in einem Schritt gespeichert: Wird etwas abgelehnt,
bleibt kein halber Drucker zurück. Ein Drucker kann ein eigenes Foto bekommen („Foto wählen…“ unter seinem Namen; PNG, JPEG
oder WebP bis 5 MB). Das Foto wird auf höchstens 640 px verkleinert, im Katalog gespeichert (es ist Teil der Sicherung) und
als kleines Bild in der Druckerliste sowie größer im Kopf des Druckers gezeigt. „Bild entfernen“ löscht es nach einer kurzen
Rückfrage; ohne Foto zeigt der Drucker das Symbol seiner Art. Die App liefert keine Herstellerbilder mit; unter
Einstellungen → Info → Über die App stehen der Marken-Hinweis und der Bildnachweis.

**Bilder-Pakete (optional).** Herstellerbilder für die Druckervorlagen kommen, wenn ein Hersteller sie freigegeben hat, als
eigenes Paket, das du selbst installierst: Einstellungen → Dienste → Zusatzpakete → „Verfügbare Pakete suchen“ → „Installieren“.
Erst dieser Klick ruft die Paketliste und das Paket des Katalog-Projekts ab; die App lädt nie Bilder von Herstellerservern, und
die Bilder bleiben lokal auf deinem Rechner. Das Paket ist signiert und wird vor der Installation streng geprüft; schlägt das fehl,
bleibt nichts zurück; geprüft wird mit einem eigenen Signierschlüssel für Bilder-Pakete (nicht dem der Updates). „Entfernen“ löscht das Paket wieder.
Ohne Internet siehst du „Keine Verbindung – Paket später laden oder aus Datei installieren“; schon installierte Bilder und die Symbole
bleiben nutzbar. Hast du ein Paket als Datei (`.zip` mit der gleichnamigen `.sig`-Datei daneben), nimmst du „Aus Datei installieren …“;
fehlt die `.sig`-Datei, ist das Paket verändert oder nicht vom Katalog-Projekt signiert, sagt die App das in einem Satz und installiert nichts. Die Bilder erscheinen in Liste und Kopf des Druckers, wenn du ihn aus
einer Vorlage angelegt hast (Reihenfolge: eigenes Foto, Paketbild, Symbol). Der Bildnachweis unter Einstellungen → Info → Über die
App nennt zu jedem Bild Quelle, Freigabe des Herstellers und „verkleinert“. Die Web-Version kennt keine Bilder-Pakete.

![Printer Manager mit Hardware, Einheiten und Anbindung](bilder/33-printer-manager.png)

![Drucker & AMS-Fächer](bilder/22-drucker-ams.png)

1. Im Printer Manager legst du über "+ Drucker hinzufügen" einen Drucker an — neben dem Namen wählst du dabei
   "Filament" (Standard) oder "Resin"; die Art ist danach fest. Ein Filament-Drucker bekommt
   automatisch einen "Spulenhalter" (1 Fach); bei einem Drucker ohne AMS ist das zunächst sein einziges Fach, du
   kannst ihn aber jederzeit löschen. Über "+ Einheit hinzufügen" fügst du weitere
   Mehrfarbeinheiten hinzu — entweder aus Vorlagen (Bambu AMS/AMS lite/AMS HT/AMS 3H/AMS 3P, Creality CFS,
   Prusa MMU3, Anycubic ACE Pro, Spulenhalter) oder als "Eigene…" mit frei wählbarer
   Fachanzahl. Die Reihenfolge der Einheiten änderst du per Griff. Hat ein Drucker gar keine
   Fächer mehr (z. B. nach dem Löschen des Spulenhalters), zeigt seine Spalte den Hinweis
   "Keine Fächer – im Printer Manager hinzufügen"; ein Klick darauf öffnet direkt die
   Drucker-Verwaltung. Die AMS 3H hat neun Plätze; ihre Trocknungsfunktion wird im Katalog nicht abgebildet. Die AMS 3P hat sieben Plätze.
2. Im Material Manager eine Spule einlegen: Karte oder Zeile aus dem Lager auf ein Fach ziehen — oder das Fach
   anklicken und eine Spule aus der Liste auswählen. Ist das Fach bereits belegt, kehrt die
   Spule, die schon im Fach steckt, an ihren Stammplatz zurück. Vorgeschlagen wird die Spule mit
   dem geringsten Rest, der noch reicht („Vorschlag: geringster Rest“). Dasselbe gilt, wenn du
   Resin von Hand mit „− Verbrauch“ abbuchst: Vorgeschlagen wird die Flasche mit dem geringsten
   Rest, der noch reicht.
3. Herausnehmen: die Spule aus dem Fach zurück in den Lagerbereich ziehen, oder über das
   Fach-Menü "Herausnehmen" wählen. Sie kehrt automatisch an ihren Stammplatz zurück; im
   Hinweis dazu lässt sich der Ort noch ändern.
4. Im Spulen-Formular gibt es jetzt einen **Farbwert** (Palette oder Hex-Eingabe) zusätzlich
   zum Farbnamen; bei einer eingelegten Spule heißt das Lagerort-Feld "Stammplatz".
5. Welche Spule in welchem Fach steckt, trägst du hier weiterhin von Hand ein (Drag & Drop oder
   Fach-Menü). Was die App dir abnehmen kann, ist das Ablesen des Filamentverbrauchs nach einem
   Druck bei angebundenen Klipper/Moonraker-Druckern — siehe [Druckeranbindung](#druckeranbindung).

In der Ansicht "Filament" zeigt die rechte Spalte nur Filament-Drucker, in der Ansicht "Resin"
nur Resin-Drucker.

### Resin-Drucker

![Resin-Ansicht mit Resin-Drucker und Harzwanne](bilder/24-resin-drucker.png)

Wählst du beim Anlegen "Resin", bekommt der Drucker statt des Spulenhalters genau eine
**Harzwanne** mit Platz für eine Flasche. Sie lässt sich weder umbenennen noch löschen, und
weitere Einheiten gibt es bei Resin-Druckern nicht; den Drucker selbst kannst du umbenennen und
löschen wie jeden anderen.

![Printer Manager: die Materialeinheiten eines Druckers unter „Materialzuordnung“, mit „Einheit hinzufügen“ und „Bearbeiten“](bilder/25-drucker-verwalten.png)

- In der Ansicht "Resin" des Lagers steht der Resin-Drucker in der rechten Spalte. Die Wanne
  zeigt die eingesetzte Flasche mit Farbe, Rest in ml und Füllbalken.
- Eine Flasche setzt du ein, indem du ihre Karte oder Zeile auf die Wanne ziehst oder die Wanne
  anklickst und eine Flasche auswählst — das Menü listet nur Resin-Flaschen. Steckt schon eine
  Flasche in der Wanne, kehrt sie an ihren Stammplatz zurück.
- "Herausnehmen" (Menü der Wanne oder zurück in den Lagerbereich ziehen) bringt die Flasche an
  ihren Stammplatz zurück, wie bei Spulen.
- "− Verbrauch" gibt es für eine eingesetzte Flasche im Menü der Wanne.
- Resin-Flaschen passen nur in eine Harzwanne, Filament-Spulen nie. Ein unpassendes Ziel wird
  beim Ziehen nicht hervorgehoben, und dort loslassen bewirkt nichts.
- Resin-Drucker haben keine Druckeranbindung und zählen nicht bei „Reicht das Filament?", den
  Materialkosten und dem Warteschlangen-Symbol.
- Eine Flasche in der Wanne behält ihre Art: Sie lässt sich erst nach dem Herausnehmen zu
  Filament ändern (umgekehrt genauso bei Spulen im Fach).

### Druckeranbindung

Bei einem Klipper-Drucker mit Moonraker (z. B. über Mainsail oder Fluidd bedient) kann die App
den Filamentverbrauch fertiger und abgebrochener Drucke selbst ablesen, statt dass du ihn von
Hand einträgst. Das ist standardmäßig **ausgeschaltet** und rein lesend: Die App sendet nur
Abfragen, nie einen Befehl, und spricht nur mit Adressen, die du selbst im Heimnetz einträgst.
Für Resin-Drucker gibt es keine Anbindung. Unter "Anbindung & Netzwerk" steht dazu ein Hinweis statt der Verbindungsfelder.
Getestet ist die Anbindung mit einem Sovol SV08, einem Anycubic Kobra S1 mit Rinkhals und einem Qidi Smart 3. Andere
Klipper-Drucker sollten genauso funktionieren; wenn du deinen testen möchtest, hilft die
[Testseite](https://3mfkatalog.de/druckertest.html).

1. **Printer Manager** → unten in der Druckerliste "Anbindung" einschalten.
2. Drucker auswählen → "Anbindung & Netzwerk" → Adresse eintragen (dieselbe IP oder denselben Namen, mit dem du z. B. Mainsail im Browser
   öffnest) → "Verbindung testen". Klappt es, zeigt die App Version und Port sowie ab welchem
   Zeitpunkt Drucke abgebucht werden — ältere Drucke bleiben unberührt. Meldet der Drucker
   "Anmeldung nötig", verlangt der Drucker einen API-Schlüssel: Erzeuge einen in den
   Moonraker-Einstellungen (Abschnitt `[authorization]`), trage ihn im Feld "API-Schlüssel"
   ein und teste erneut. Der Schlüssel bleibt nur auf diesem Rechner, steht danach als
   "Schlüssel gespeichert" da (mit "Ersetzen" und "Entfernen") und wird weder in Sicherungen
   noch in Update-Kopien gespeichert; nach dem Wiederherstellen einer Sicherung trägst du ihn
   neu ein. Er geht unverschlüsselt durch dein Heimnetz. Geht die Uhr des Druckers falsch (ohne Zeitabgleich), zeigt der Hinweis "Die Uhr
   des Druckers geht falsch" beide Uhrzeiten: Die App gleicht die Abweichung selbst aus, besser
   ist aber, am Drucker den Zeitabgleich (NTP) einzuschalten.
3. Danach fragt die App den Drucker beim Start, alle 5 Minuten und über den "↻"-Knopf neben
   seinem Status automatisch nach neu beendeten Drucken. Gibt es welche, erscheint im
   Material Manager der Hinweis "N neue Drucke warten auf Bestätigung" mit einem Knopf "Prüfen".
4. Im sich öffnenden Dialog "Neue Drucke" siehst du pro Druck den Verbrauch in Gramm, dazu je
   eine vorgeschlagene Spule (die im Drucker eingelegte, falls bekannt) und ein vorgeschlagenes
   Katalogmodell (über den Dateinamen ermittelt) — beides lässt sich ändern. Erst mit
   "Bestätigen" (einzeln oder über "Alle N bestätigen") wird das Gewicht von der Spule
   abgebucht; mit ausgewähltem Modell entsteht zusätzlich ein Eintrag im Druckprotokoll und das
   Modell wird als gedruckt markiert. "Ignorieren" verwirft den Vorschlag ohne zu buchen.

![Material Manager mit Hinweis auf neue Drucke und Verbindungsstatus](bilder/26-druckeranbindung-lager.png)

![Dialog „Neue Drucke“](bilder/27-neue-drucke.png)

### Druckverlauf, Fehlergründe und Statistik

„Letzte Drucke“ im Druckerverwalter listet die Drucke, die die Druckeranbindung gesehen hat, auch abgebrochene. Drei
Dinge sind wichtig:

- **Drucke ohne Verbrauch.** Ein Druck, für den der Drucker kein Filament (oder 0) meldet, wird nicht mehr verworfen. Er
  steht als „ohne Verbrauch“ im Verlauf, wird nie zur Abbuchung angeboten und zählt nicht zur Grenze von 500 offenen
  Drucken. Der neue Knopf **Älteren Verlauf einbeziehen** (unter „Anbindung & Netzwerk“) übernimmt zusätzlich Drucke, die
  *vor* dem Einrichten der Anbindung endeten, bis zu 2000 pro Klick; sie sind nur Verlauf und werden nie abgebucht. Drucke,
  die vor diesem Update verworfen wurden, kommen nicht nach.
- **Fehlergrund.** Bei einem abgebrochenen Druck kannst du optional einen Grund wählen (Haftung, verstopfte Düse,
  Filament, Strom oder Netz, Slicer-Fehler, Mechanik, Druck vom Bett gelöst, absichtlich gestoppt, Sonstiges) und bei
  „Sonstiges“ eine Kurznotiz mit bis zu 200 Zeichen. Der Grund ist nie Pflicht und nie vorausgewählt, weil der Drucker nur
  meldet, *dass* ein Druck gestoppt wurde, nicht warum. Im Verlauf ergänzt oder ändert der Stift den Grund nachträglich
  (nur am Desktop; die Web-Version zeigt ihn nur an). Der gewählte Grund bestimmt die Zählung: „absichtlich gestoppt“ zählt als
  abgebrochen, jeder andere Grund als fehlgeschlagen.
- **Statistik.** Eine Karte unter den Druckerdetails zeigt Drucke, Erfolgsquote, gesamte Druckzeit, Filament in Gramm
  (nur bestätigte Drucke; Drucke ohne Gramm werden gesondert gezählt), Drucke pro Monat oder pro 5 Tage als Diagramm oder
  Tabelle sowie die Fehlergründe, für einen Drucker oder alle. Sie zählt ab der ersten Druckeranbindung, zeigt höchstens die
  neuesten 5000 Drucke und weist darauf hin, wenn sie kürzt.

## Druckprotokoll

Zusätzlich zum einfachen Gedruckt/Nicht-gedruckt-Status kannst du zu jedem Modell ein Protokoll
mehrerer Druckversuche führen (Datum, eine Notiz, optional ein Foto) — nützlich, wenn du
dasselbe Modell mehrfach druckst und den Überblick behalten willst, welcher Versuch wann
funktioniert hat.

## Der Papierkorb

Gelöschte Modelle werden nicht sofort entfernt, sondern wandern für 7 Tage in den Papierkorb und
lassen sich in dieser Zeit wiederherstellen:

![Papierkorb mit zwei gelöschten Modellen](bilder/13-papierkorb.png)

Über "Papierkorb leeren" oben rechts entfernst du alle enthaltenen Modelle sofort und endgültig.

Versehentlich gelöscht? Direkt nach „In den Papierkorb“ (ein Modell, eine Auswahl oder ein ganzer
Ordner) bietet der Hinweis unten 15 Sekunden lang „Rückgängig“ an, und Strg+Z (Cmd+Z unter macOS)
tut danach dasselbe: Genau diese Modelle kommen in ihre Ordner zurück, mit Tags, Sammlungen,
Bündel, Druckprotokoll und Begleitdateien. Ist der alte Name inzwischen vergeben, holt die
Desktop-App das Modell als „Name (wiederhergestellt)“ zurück und sagt das dazu; in der
Weboberfläche bleibt es im Papierkorb. Ein Modell, das nicht zurückkommen kann, bleibt im
Papierkorb, und der Hinweis nennt den Grund. In der Desktop-App holt „Alle wiederherstellen“
neben „Papierkorb leeren“ alles auf einmal aus dem Papierkorb zurück.

Hier erscheinen auch Modelle eines Ordners, den du mit „In den Papierkorb legen …“ gelöscht hast,
und Modelle, die der Abgleich entfernt hat. Stellst du ein Modell wieder her, legt die App seinen
Ordner neu an, falls es ihn nicht mehr gibt; so lassen sich Modelle eines gelöschten Ordners
zurückholen. Begleitdateien wandern zusammen mit ihrem Modell in den Papierkorb; einzeln entfernte
Begleitdateien stellst du über das Modell wieder her (siehe [Begleitdateien](#begleitdateien)).

## Thingiverse-Suche (experimentell)

Der Bereich „Thingiverse“ ist ein Zusatz, um Modelle bei Thingiverse zu finden. Er ist **standardmäßig aus** und **experimentell**: Er braucht einen eigenen Schlüssel, und es ist noch nicht bestätigt, dass Thingiverse diese Art der Nutzung seiner Schnittstelle erlaubt. Er sucht und zeigt nur; er lädt nie Dateien herunter und schreibt nie in deinen Katalog.

**Einschalten.** Unter Einstellungen → Slicer & Dienste → Thingiverse den Schalter „Thingiverse-Bereich anzeigen“ einschalten. Ein Dialog sagt dir vorher, was geschieht: Deine Suchbegriffe, deine IP-Adresse und dein Schlüssel gehen an Thingiverse (und an Cloudflare, dessen Schutzdienst); es gibt keinen Server von uns dazwischen; ein Thingiverse-Schlüssel hat keine Teilberechtigungen und erlaubt damit vollen Zugriff auf dein Thingiverse-Konto, diese App benutzt ihn nur lesend; du schließt selbst eine Vereinbarung mit Thingiverse, es gelten dessen Bedingungen, und Thingiverse kann deinen Zugang jederzeit sperren. Erst nach deiner Bestätigung erscheint der Eintrag „Thingiverse“ in der Leiste links. Ausschalten entfernt den Eintrag wieder und verwirft alles, was im Arbeitsspeicher liegt.

**Einen Schlüssel besorgen.** Jede Person braucht einen eigenen Schlüssel: Das Programm enthält keinen, und es gibt keinen Server von uns. Der Einstellungsblock hat eine aufklappbare Anleitung („So bekommst du einen Schlüssel“): bei Thingiverse mit deinem Konto anmelden (ein Konto ist nötig), die Seite „App erstellen“ öffnen (dafür gibt es einen Knopf), als Plattform „Desktop App“ wählen, Name und kurze Beschreibung eintragen und den Haken bei den API-Bedingungen von MakerBot setzen. Der App-Name darf nur Buchstaben, Zahlen und Leerzeichen enthalten (keine Bindestriche oder Sonderzeichen); Webadressen sind nicht nötig. Nach dem Anlegen zeigt die Seite unter „API INFORMATION“ drei Werte: Kopiere den **App Token** (nicht das Client Secret und nicht die Client ID) in das Schlüsselfeld. Die App bleibt privat und unveröffentlicht; nur du benutzt sie. Die Schritte wurden am 4. November 2026 an der echten Seite geprüft; Thingiverse kann sie ändern. Gib deinen Token niemandem weiter. „Prüfen und speichern“ testet den Schlüssel mit einer Anfrage und speichert ihn nur, wenn Thingiverse ihn annimmt; danach ist das Feld leer, und der Schlüssel wird nie wieder angezeigt, nur eine Maske mit den letzten vier Zeichen. „Ersetzen“ und „Entfernen“ stehen daneben; Entfernen löscht den Schlüssel nur auf diesem Rechner, bei Thingiverse bleibt er gültig, bis du ihn dort widerrufst.

**Wo der Schlüssel liegt.** In der Katalog-Datenbank auf diesem Rechner, mit dem Schutz, den das Betriebssystem jeder Datei in deinem Benutzerordner gibt (kein Schlüsselbund, keine Verschlüsselung). Er fehlt in jeder Sicherungs-ZIP, jeder Update-Sicherungskopie und dem Katalog, der an die Web-Version geht; ein Schlüssel in einer Sicherung, die du wiederherstellst, wird ignoriert. **Dein Thingiverse-Schlüssel bleibt beim Wiederherstellen einer Sicherung auf diesem Rechner erhalten und ist in keiner Sicherung enthalten:** Der Schlüssel in der Arbeitsdatenbank bleibt samt Schalter bestehen, und der Wiederherstellen-Dialog weist darauf hin. Mehrere Personen sollten sich keine Installation teilen, weil der Schlüssel einer Person gehört.

**Suchen.** Der Bereich hat ein Suchfeld; gesucht wird nur mit Enter oder „Suchen“, nie beim Tippen und nie beim Öffnen des Bereichs. Jeder Treffer zeigt eine Vorschau, den Titel, den Urheber („von …“), den Hinweis „Lizenz: siehe Details“ (Thingiverse nennt die Lizenz nur in der Detailansicht) und drei Knöpfe: „Details“, „Auf Thingiverse öffnen“ und „Link kopieren“. Im Container zeigt „Auf Thingiverse öffnen“ stattdessen die Adresse mit Kopieren-Knopf. „Mehr laden“ holt die nächste Seite. Die Detailseite zeigt das große Bild, Urheber, Lizenz (mit der Erinnerung, sie zu beachten, oder dem Hinweis, dass keine angegeben ist), Datum, Gefällt-Zahl, die Beschreibung als reinen Text und die Tags nur zur Ansicht. Dateien herunterladen kannst du nur bei Thingiverse; um einen Link bei einem Modell aufzuheben, kopiere ihn und füge ihn selbst in das Feld „Quelle (Link)“ ein.

**Grenzen.** Das Programm fragt höchstens einmal pro Sekunde und 60-mal in fünf Minuten an und zählt seine eigenen Anfragen je Tag („etwa N von ungefähr 1000“; eine Schätzung auf diesem Rechner, nicht die Zählung von Thingiverse). Ab etwa 800 warnt es, bei 1000 hält es bis Mitternacht an. Vorschaubilder zählen nicht mit: Sie kommen von den Bildservern von Thingiverse, nicht von der Schnittstelle, brauchen keinen Schlüssel und haben eine eigene, großzügigere Grenze (zehn je Sekunde, 300 in fünf Minuten). Sagt Thingiverse „zu viele Anfragen“, zählt der Bereich die Sekunden herunter und sperrt den Suchknopf. Blockiert der Schutzdienst die Anfrage, wird nichts automatisch wiederholt; warte einige Minuten. Ein VPN oder ein geteiltes Netz kann das auslösen.

**Was gespeichert wird.** Treffer und Vorschaubilder liegen höchstens zehn Minuten im Arbeitsspeicher und werden verworfen, wenn du den Bereich verlässt, ihn ausschaltest, den Schlüssel entfernst oder das Programm beendest. Dieses Programm speichert keine Inhalte von Thingiverse auf deiner Festplatte und benutzt sie weder zum Taggen noch für eine andere automatische Funktion. Gespeichert werden nur der Schalter, der Schlüssel und der Tageszähler.

**Voraussetzungen.** Den Bereich gibt es in der Desktop-Version und in der Desktop-Version im Container; in der Web-Version gibt es ihn nicht. Sperrt Thingiverse den Schlüssel, funktioniert der Bereich nicht mehr, der Rest des Programms ist nicht betroffen. Das Programm steht nicht auf der Seite von Thingiverse: Du bist selbst dafür verantwortlich, dessen Bedingungen einzuhalten, und der Bereich ist nicht für Kinder unter 13 gedacht. Die spanischen und französischen Texte wurden nicht von Muttersprachlern geprüft.

## Einstellungen

Über das Zahnrad-Symbol unten in der Navigationsleiste öffnest du die Einstellungen. Links steht die Übersicht, rechts der Inhalt eines
Abschnitts. Die Übersicht hat fünf Gruppen in dieser Reihenfolge: **Allgemein**, **Katalog**, **Slicer & Dienste**, **Wartung** und **Info**;
unter jeder Gruppe lässt sich jeder Abschnitt sofort anwählen. Die Browserversion hat keine Gruppe „Slicer & Dienste“. In der Container-Version steht dort „Lokale Slicer und Dateiübergabe sind im
Container nicht verfügbar.“, dazu nur Drucker und Thingiverse. Die Suche über der Übersicht filtert die Liste, ein Punkt hinter einem Abschnitt kennzeichnet eine
Einstellung, die seit dem Öffnen geändert wurde, und „Alle zurücksetzen“ unten setzt weiterhin alles zurück.
Nicht gespeicherte Thingiverse-Schlüsselentwürfe bleiben beim Abschnittswechsel erhalten, solange die Einstellungen geöffnet sind; beim Schließen werden sie verworfen.

Auf dem Desktop liegt das Fenster über der Anwendung (bis 960 px breit, sonst die freie Breite minus 48 px) und dunkelt den Hintergrund ab.
Unter 720 px Fensterbreite und auf dem Telefon ist die Übersicht eine Liste; ein Abschnitt öffnet sich auf einer eigenen Ansicht mit dem Knopf „Zurück zur Übersicht“.
In der Übersicht bewegen Pfeiltasten, Pos1 und Ende zwischen den Abschnitten, Enter öffnet einen. Pfade, zum Beispiel der Katalogordner, brechen um statt abgeschnitten zu werden und lassen sich markieren und kopieren.

Im Browser sind die Einstellungen eine eigene Seite statt eines Dialogs, mit der Adresse `#einstellungen` oder `#einstellungen/<Abschnitt>`, zum Beispiel
`#einstellungen/quellordner`. Die Namen sind: `aussehen`, `sprache`, `bedienung`, `druckverfahren`, `drucker`, `programm`,
`speicherort`, `quellordner`, `import`, `abgleich`, `tags`, `druckdaten`, `weitergabe`, `slicer`, `slicer-meldungen`, `thingiverse`, `pruefen`, `sicherung`,
`web-sicherung`, `zuruecksetzen`, `version`, `vorabversion`, `hilfe`, `appdaten`, `ueber`. Ein Name, den die Browserversion nicht hat, öffnet den ersten Abschnitt.
„Fertig“ führt zurück in den Katalog; der Zurück-Knopf des Browsers tut dasselbe, und ein Abschnitt lässt sich als Lesezeichen speichern.

| Gruppe | Abschnitte |
|---|---|
| Allgemein | Darstellung, Sprache, Bedienung, Druckverfahren, Programmverhalten (Browser: Drucker) |
| Katalog | Speicherort, Quellordner, Beim Import, Katalogordner abgleichen, Automatische Tags, Druckdaten (Browser: nur Automatische Tags und Druckdaten) |
| Slicer & Dienste | Dateien weitergeben, Installierte Slicer, Meldungen vom Slicer, Drucker, Thingiverse |
| Wartung | Katalog prüfen, Sichern und wiederherstellen, Katalog zurücksetzen (Browser: Katalog sichern) |
| Info | Version und Updates, Vorab-Versionen, Hilfe und Fehlersuche, App-Daten und Protokolle, Über die App (Browser: nur Version und Über die App; Container: keine Vorab-Versionen) |

Andere Stellen der App, die in die Einstellungen verweisen, springen gleich zum passenden Abschnitt: Er wird in der Übersicht gewählt und der Fokus landet auf dessen Überschrift.

Auf dem Desktop (und im Docker-Desktop) öffnen die Einstellungen in einem eigenen Fenster: Du kannst es verschieben, frei in der Größe ändern und neben dem Katalog offen lassen. Das Zahnrad öffnet es oder holt es nach vorn, wenn es schon offen ist. Änderungen wirken sofort, auch im Katalogfenster. Braucht ein Punkt in den Einstellungen etwas, das nur das Hauptfenster kann (Druckerdialog, Tastenhinweise, „Neuigkeiten“, die Katalog-Einrichtung, der Slicer-Eingang, die Katalogprüfung), kommt das Hauptfenster nach vorn und erledigt es. Hast du die Größe des Fensters geändert und schließt es, fragt das Programm „Fenstergröße beibehalten?“: „Ja, beibehalten“ öffnet das Fenster künftig in dieser Größe, „Nein, Standardgröße“ vergisst sie, „Nicht mehr fragen“ schaltet die Frage ab (nach „Ja“ wird die Größe dann immer gemerkt, nach „Nein“ nie). Escape schließt die Frage, ohne etwas zu ändern. Ändern kannst du das unter Einstellungen > Allgemein > Programmverhalten („Größe des Einstellungsfensters merken“: fragen, immer, nie; die Schaltfläche „Gemerkte Fenstergröße zurücksetzen“ stellt die Standardgröße wieder her). Ein maximiertes, im Vollbild stehendes oder minimiertes Fenster wird nicht gemerkt. Lässt sich das Fenster nicht öffnen, erscheinen die Einstellungen wie bisher als Fläche über dem Katalog. Beendest du das Programm, schließt auch das Einstellungsfenster. Die Browserversion zeigt die Einstellungen als Seite, wie oben beschrieben.
Mit dem Zahnrad geöffnet zeigen die Einstellungen den in dieser Sitzung zuletzt benutzten Abschnitt (beim ersten Mal Darstellung). Als Fenster über der Anwendung
bleibt der Fokus darin, der Hintergrund ist nicht bedienbar, und Escape schließt zuerst eine Rückfrage und dann die Einstellungen. Beim Schließen kehrt der Fokus zum Zahnrad zurück.

### Allgemein

![Einstellungen: Allgemein](bilder/18-einstellungen-allgemein.png)

- **Darstellung** — das „Farbschema“ folgt automatisch deiner Systemeinstellung, oder ist
  fest auf Hell/Dunkel gestellt. Direkt darunter die „Darstellungsdichte“: "Kompakt" (dicht, kleine Schrift, viel auf
  einen Blick) oder "Komfort" (größere Schrift, Grafiken und Bedienelemente, deutlich lesbarer). Die „Modellvorschau“ legt fest,
  ob Katalog und Detailseite standardmäßig das hinterlegte Vorschaubild
  oder die gerenderte 3D-Ansicht zeigen. Fehlende Schnappschüsse werden automatisch im Hintergrund
  nachgerendert, eine Datei nach der anderen. Bei „Bild“ passiert das für Dateien ohne eigenes Bild
  (z. B. STL, OBJ). Die „Modellfarbe in der 3D-Ansicht“ ist „Farben der Datei“ (Standard), „Einheitlich grau“ oder
  „Eigene Farbe“ (Palette oder Hex-Wert wie #d0603f). Sie gilt nur für die 3D-Ansicht und wirkt sofort auf eine
  offene Ansicht; mehrfarbige oder bemalte Modelle erscheinen bei Grau oder eigener Farbe einfarbig. Gespeicherte
  Vorschaubilder (Thumbnails) ändern sich dadurch nicht. Der „Detailbereich“ ist „Automatisch (erscheint beim Anklicken)“ oder „Immer sichtbar“.
- **Sprache** — Deutsch, Englisch, Spanisch oder Französisch, sofort wirksam ohne Neustart.
- **Bedienung** — der Schalter für Einzeltasten-Kürzel und der Knopf „Tastenkürzel und Tipps“ (die Browserversion hat nur den Knopf).
- **Druckverfahren** — Filament, Resin oder Beides (siehe [Womit druckst du?](#womit-druckst-du)).
- **Programmverhalten** (nur Desktop-App), **beim Schließen des Fensters** — „Programm beenden“ (Standard) oder „In den
  Infobereich minimieren“ (auf macOS: die Menüleiste). Bei der zweiten Wahl versteckt das Schließen
  das Fenster nur: Importe und Druckeranbindung laufen weiter. Zum Wiederöffnen klickst du auf das
  Symbol (ein Klick auf „Öffnen“ in seinem Menü tut dasselbe) oder startest das Programm erneut;
  „Beenden“ im Menü des Symbols beendet das Programm. Lässt sich das Symbol nicht erzeugen, beendet
  das Schließen das Programm, und die Einstellung sagt es; bis zum nächsten Start gibt es keinen neuen
  Versuch. Unter Linux braucht das Symbol Unterstützung deines Desktops (bei GNOME zum Beispiel die
  AppIndicator-Erweiterung). Ohne sie siehst du das Symbol nicht: Starte das Programm erneut, um das
  Fenster zurückzuholen, und stelle die Einstellung wieder auf „Beenden“. Im Container steht die Wahl
  nicht zur Verfügung. Bekannte Einschränkung: Unter GNOME (Wayland) bekommt das Fenster nach „Öffnen“
  im Menü des Symbols keinen Tastaturfokus, weil der Fokus-Stehlschutz des Desktops ihn verhindert;
  klicke ins Fenster, um weiterzumachen.
  Der Abschnitt enthält unter Linux (AppImage) auch den Schalter für den Eintrag im Startmenü, wo er unterstützt wird.

### Slicer & Dienste

![Einstellungen: Slicer-Verwaltung](bilder/11-einstellungen-slicer.png)

#### Dateien weitergeben (experimentell)

Ganz oben in diesem Reiter steht der Abschnitt „Dateien weitergeben“ mit der Plakette „Experimentell“ und einem Schalter
„Dateien aus dem Katalog ziehen“ (standardmäßig **aus**). Ziehst du eine Karte oder Listenzeile im Fenster auf einen Ordner, wird die Datei dorthin verschoben, auch auf der Festplatte.
Bei eingeschaltetem Schalter ziehst du die Karte aus dem Fenster in einen Slicer, Dateimanager oder auf den Desktop, um eine 3MF-, STL- oder OBJ-Datei zu übergeben.
Dabei werden temporäre Kopien übergeben; die Dateien im Katalog bleiben erhalten. Ob das Ablegen funktioniert, hängt vom Betriebssystem und vom Zielprogramm ab.
Nur die Detailseite behält den Ziehgriff mit dem Pfeil aus einem Rahmen. Per Tastatur stehen „Im Slicer öffnen“ und „Verschieben nach …“ zur Verfügung.
Bündelkarten und das Umsortieren in Sammlungen unterstützen kein Herausziehen; während eines Imports lassen sich Karten nicht ziehen.

**Windows:** Läuft der Ziel-Slicer (etwa Bambu Studio oder OrcaSlicer) als Administrator, blockiert Windows das Ablegen aus dem
normal gestarteten Katalog Manager. Starte den Slicer ohne Administratorrechte. Dieser Hinweis erscheint unter Windows auch bei
ausgeschaltetem Schalter. „Funktioniert das Ablegen nicht?“ klappt eine Anleitung auf: im Task-Manager (Details) die Spalte
„Erhöht“ einblenden, den Slicer beenden, wenn dort „Ja“ steht, in den Eigenschaften der Programmdatei unter „Kompatibilität“ den
Haken bei „Programm als Administrator ausführen“ entfernen (bei Start über eine Verknüpfung auch unter Verknüpfung → Erweitert),
dann den Slicer normal starten. Windows trennt Programme mit unterschiedlichen Berechtigungen; diese Schutzfunktion heißt UIPI.

#### Installierte Slicer

Die App durchsucht beim Start bekannte Installationsorte (Bambu Studio, OrcaSlicer, PrusaSlicer,
SuperSlicer, UltiMaker Cura, Creality Print) und trägt gefundene Slicer automatisch ein; über "Slicer hinzufügen …"
ergänzt du weitere, auch selbst kompilierte oder abgewandelte Versionen. Der Radiobutton legt
fest, welcher Slicer beim Öffnen eines Modells als **Standard** verwendet wird.

#### Geslichte Dateien automatisch melden

Dein Slicer kann dem Katalog melden, wenn er eine Datei fertig geslict hat. Der Katalog schlägt dann das passende Modell vor, sodass
ein Druck am gewählten Modell erkannt wird und nicht nur an einem ähnlichen Dateinamen. Das gibt es nur auf dem Desktop (nicht in der
Web-Version, nicht im Container) und ist **aus**, bis du es einschaltest.

1. Einstellungen → Slicer & Dienste → Meldungen vom Slicer → „Meldungen geslichter Dateien empfangen“ einschalten. Es erscheint je Slicer (PrusaSlicer, SuperSlicer,
   OrcaSlicer, Bambu Studio, Creality Print) eine Befehlszeile; „Kopieren“ legt sie in die Zwischenablage.
2. Im Slicer die Druckeinstellungen öffnen, zu den Nachbearbeitungsskripten gehen und die Befehlszeile dort einfügen. Den Pfad der
   fertigen Datei hängt der Slicer selbst an.

Danach hinterlässt jedes fertige Slicen eine kleine Notiz für den Katalog; das Programm muss dafür nicht geöffnet sein. Beim nächsten
Start oder wenn du das Programm ein zweites Mal startest, werden die Notizen übernommen. Ein Hinweis „Slicer haben … neue Dateien
gemeldet“ öffnet die Liste **Neue Slicer-Dateien** (auch unter Einstellungen → Slicer & Dienste). Sie zeigt je Datei Name, Zeit, Gewicht,
Material, Slicer und Pfad sowie das vorgeschlagene Modell, gekennzeichnet als **sicher** (gleicher Name) oder **unsicher**.

- **Zuordnen** merkt die Verknüpfung. Die Druckeranbindung kennt das Modell dann für Drucke dieser Datei, ohne am Namen zu raten.
  Sonst passiert nichts: Die Datei wird weder verschoben noch verändert.
- **Anderes Modell wählen** lässt dich ein anderes Modell aussuchen (G-Code- und Resin-Einträge werden nicht angeboten).
- **Verwerfen** entfernt die Meldung; die Datei bleibt unberührt.
- **Auch in den Katalog aufnehmen (verschiebt die Datei)** ist ein eigener Haken. Nur damit wird die Datei wie bei jedem Import aus
  dem Ausgabeordner des Slicers in den Katalog verschoben.

„Testmeldung senden“ probiert den ganzen Weg ohne Slicer aus; die Testmeldung erscheint in der Liste und kann verworfen werden. Wird
das Programm verschoben oder an anderer Stelle neu installiert, zeigen die Befehlszeilen auf den alten Ort: Die Seite meldet dann
„Der Programmpfad hat sich geändert“; „Befehlszeilen neu erzeugen“ liefert die aktuellen, die du in den Slicern erneut einfügst. Ein
AppImage wird an der gestarteten Datei erkannt, nicht an seinem temporären Einhängepunkt. Schlägt ein Aufruf eines Slicers fehl (zum
Beispiel weil die Datei kein G-Code ist), zeigt Einstellungen → Slicer & Dienste den Grund des letzten fehlgeschlagenen Aufrufs.

*Mit echten Slicern noch nicht geprüft: Die Menünamen unterscheiden sich je Slicer und Version. Die Befehlszeile ist bisher nur mit
dem Programm selbst geprüft.*

### Katalog

![Einstellungen: Katalog](bilder/19-einstellungen-katalog.png)

- **Speicherort** — zeigt den aktuellen Basisordner und erlaubt, ihn zu ändern oder direkt
  im Dateimanager zu öffnen. Ändern öffnet denselben Dialog wie bei der Ersteinrichtung. Der Verweis
  „Dateien an andere Programme übergeben →“ springt zum Abschnitt zum Herausziehen unter Slicer & Dienste.
- **Quellordner** — Ordner, die auf neue Modelle geprüft werden (siehe
  [Quellordner](#quellordner)), mit dem Schalter für die Prüfung beim Start und der Liste abgelehnter Dateien.
- **Beim Import** — der Schalter „Dateien beim Import umbenennen“ (standardmäßig aus) stellt neuen Katalogdateien Datum und
  Uhrzeit voran (siehe [Dateien importieren](#dateien-importieren)).
- **Katalogordner abgleichen** — „Katalogordner beim Start abgleichen“ und „Neue Dateien und erkannte Umbenennungen automatisch
  übernehmen“ samt gemerkter Kopien (siehe [Mit der Festplatte abgleichen](#mit-der-festplatte-abgleichen)).
- **Automatische Tags** — standardmäßig an. Ist der Schalter aus, vergeben Import,
  Abgleich mit der Festplatte und Quellordner keine Tags automatisch (siehe
  [Automatische Tags](#automatische-tags)). Darunter die Liste der gesperrten automatischen Tags: Tags, die die App nicht mehr selbst
  vergibt; „Sperre aufheben“ beendet eine Sperre.
- **Druckdaten** — „Fehlende Druckdaten einlesen“ liest die Druckdaten bereits importierter 3MF- und G-Code-Dateien,
  die noch nicht verarbeitet wurden (siehe [Druckdaten nachlesen](#druckdaten-nachlesen)).

Der Reiter Katalog der Browserversion hat nur Automatische Tags und Druckdaten. Ohne Schreibrecht für den Katalog steht dort
„Du hast für diesen Katalog nur Leserechte.“, und die Bedienelemente bleiben gesperrt.

### Wartung

- **Katalog prüfen** — ein manuell auslösbarer Scan findet verwaiste Dateipfade (Datei im Katalog
  eingetragen, aber auf der Festplatte nicht mehr vorhanden) und Bestands-Duplikate, mit
  Bereinigung per Auswahl-Dialog.
- **Sichern und wiederherstellen** — „Katalog sichern …“ und „Katalog aus Sicherung wiederherstellen …“ (siehe
  [Katalog sichern und wiederherstellen](#katalog-sichern-und-wiederherstellen-backup)). Die Browserversion hat stattdessen den Abschnitt
  „Katalog sichern“ mit einem Download („Katalog-Sicherung herunterladen“). Er nennt den Inhalt der Sicherung, hält
  „Voraussetzungen für die Wiederherstellung“ und „Download fehlgeschlagen?“ als aufklappbare Hinweise bereit und bittet,
  weil die App das Ende des Downloads nicht erkennt, zwischen zwei Downloads 30 Sekunden zu warten („Ein weiterer Download
  ist nach 30 Sekunden möglich.“).
- **Katalog zurücksetzen** — rot abgesetzt ganz unten (nicht in der Browserversion).

#### Katalog zurücksetzen

Unter Einstellungen → Wartung → Katalog zurücksetzen öffnet **Katalog zurücksetzen …** eine Bestätigung mit der Anzahl
der Modelle außerhalb des Papierkorbs und aller Katalogordner. **Katalog zurücksetzen** entfernt diese
Modelle und Ordner, alle Tags und Sammlungen sowie die Metadaten, Warteschlangen-Einträge und das
Druckprotokoll der entfernten Modelle. Dateien und Ordner auf der Festplatte bleiben unverändert.

Papierkorb-Einträge bleiben erhalten, verlieren aber ihre Ordner-, Tag- und Sammlungszuordnungen.
Filament- und Resin-Lager, Drucker samt Anbindungen, Druckeraufträge, Slicer und andere Einstellungen
bleiben erhalten. Druckeraufträge verlieren ihre Verknüpfung zu Katalogmodellen, auch zu Modellen
im Papierkorb.

Mit **Erst sichern …** exportierst du vor dem Zurücksetzen ein Katalog-Backup; **✓ Gesichert**
bestätigt den Erfolg. Die Sicherung ist optional. Nach dem Zurücksetzen öffnet sich der
Einrichtungsdialog erneut, damit du den Katalog-Speicherort neu einrichten kannst.

![Bestätigung zum Zurücksetzen des Katalogs](bilder/32-katalog-zuruecksetzen.png)

### Drucker

Unter Slicer & Dienste → Drucker (in der Browserversion: unter Allgemein → Drucker) führt "Printer Manager öffnen" zum
Druckerbereich in der linken Leiste. Einen eigenen Reiter Drucker gibt es nicht. Der Schalter für die Anbindung steht unten in der
Druckerliste. Adresse und Verbindungstest findest du beim gewählten Drucker unter
"Anbindung & Netzwerk" (siehe [Druckeranbindung](#druckeranbindung)).

![Einstellungen → Allgemein mit dem Hinweis „Drucker findest du jetzt im Printer Manager in der linken Leiste.“ und dem Link „Printer Manager öffnen“](bilder/28-einstellungen-drucker.png)

### Info

![Einstellungen: Info mit Update-Check](bilder/20-einstellungen-info-update.png)

Zeigt die installierte Version, die MIT-Lizenz sowie Links zu Quellcode, Discord und den Lizenzen der
Drittanbieter-Komponenten, außerdem dieselben Update-Informationen wie im Abschnitt
[Aktualisieren](#aktualisieren) weiter unten: ob eine neuere Version verfügbar ist, den Knopf
„Erneut nach Updates suchen“ für eine manuelle Prüfung, und – nach einem Update aus der App –
Datum und Sicherungsdatei dieses Updates.

Während der Prüfung zeigt der Knopf **Suche läuft…**; danach zeigt der Reiter das Ergebnis oder
einen Fehler bei der Prüfung. Im Abschnitt „Hilfe und Fehlersuche“ findest du **Fehler melden** und **Ausführliches Protokoll**
(siehe [Fehler melden](#fehler-melden)).

Unter **App-Daten und Protokolle** öffnet **Datenordner öffnen** den Ordner mit deinem Katalog und den Sicherungen
vor Updates (`update-backups`), **Log-Ordner öffnen** den Ordner mit den Logdateien. Es sind zwei
Knöpfe, weil Windows und macOS die Logdateien in einem anderen Systemordner ablegen als den
Katalog.

Desktop-Einstellungen werden im App-Datenordner gespeichert. Katalogsicherungen enthalten Farbschema, Vorschaupräferenz, Sprache und Dichte; das Katalog-Basisverzeichnis bleibt beim Wiederherstellen lokal erhalten. Antworten die Einstellungen nicht innerhalb von drei Sekunden, startet die App mit den alten WebView-Werten und zeigt einen Hinweis. Dateien eines neueren Einstellungsformats bleiben unverändert; lokale Rückfallwerte bleiben bis zur Verwendung einer passenden App-Version nutzbar.

Im Web bleiben Einstellungen im localStorage jedes Browsers: Sprache, Design, Dichte, Seitenleiste, Ansichten und weggeklickte Hinweise wirken sich nicht auf andere Browser oder Geräte aus. Es gibt weder eine Einstellungsmigration zum Server noch Zugriffe auf eine serverseitige Einstellungsdatei. Web-Katalogsicherungen enthalten keine Browser-Einstellungen. Ältere Sicherungen bleiben lesbar.

**Technischer Hinweis (Desktop):** Die Datei heißt `ui-settings.json`. Farbschema, Sprache und Dichte besitzen zusätzlich einen synchronen WebView-Startcache. Ein bestätigter Backendstand entfernt dort fehlende Einträge, auch nach einer Wiederherstellung; bei Fehlern oder inkompatiblem Schema bleiben Rückfallwerte erhalten. Andere Desktop-Einstellungen werden normalerweise nicht zurückgespiegelt; ihre alten Rückfallwerte können veraltet sein. Bei inkompatiblem Schema bleiben Änderungen im localStorage und verändern die Backenddatei nicht. Vorschau-Absturzmarker bleiben lokal; veraltete Slicer-Pfade werden nicht migriert. Die Dateigrenze beträgt 1 MiB, mit 64 KiB pro Wert beziehungsweise 256 KiB pro Ordnerliste. Überzählige unbekannte Felder des aktuellen Schemas werden zuerst im Speicherstand und erst beim nächsten erfolgreichen Schreiben in der Datei verworfen.

Die folgenden Screenshots zeigen das **Hell**- und **Dunkel**-Theme im Vergleich:

![Katalog im Dunkel-Theme](bilder/14-dark-mode.png)
![Katalog im Hell-Theme](bilder/15-hell-mode-bonus.png)

Unter Einstellungen → Info → Vorab-Versionen schaltet der Schalter "Vorab-Versionen (Release Candidates)
erhalten" den Empfang von Release Candidates und der späteren finalen Version für deinen
vorhandenen Katalog frei. Beim Einschalten erscheint eine Warnung: Eine Katalog-Migration kann den
Rückweg ohne Sicherung verhindern. Wähle "Katalog jetzt exportieren" und nach erfolgreichem Export
"Jetzt aktivieren". "Trotzdem aktivieren" fährt ohne diesen Export fort. "Abbrechen" lässt den
Schalter aus. Schaltest du ihn wieder aus, entfernt das eine installierte
Vorab-Version nicht. Sie bleibt installiert, bis eine neuere stabile Version verfügbar ist.

![Warnung beim Aktivieren von Vorab-Versionen](bilder/38-update-kanal-warnung.png)

Die App läuft nur einmal. Ein zweiter Start holt das vorhandene Fenster nach vorn.

### Fehler melden

![Fehler melden](bilder/30-fehler-melden.png)

Einstellungen → Info → **Fehler melden** (oder **Problem melden** neben einem unerwarteten Fehler) öffnet einen kurzen Dialog. Zuerst entscheidest du, ob die Logdatei mitgeht. Bei **Ja** siehst du genau, was drinsteht: Benutzername, Rechnername, Pfade im Benutzerordner und im Katalog, Drucker- und andere Netzwerkadressen, E-Mail-Adressen und – wenn du „Dateinamen ersetzen“ anhakst – Dateinamen werden ersetzt. **Speichern und Formular öffnen** legt `3mf-katalog-log-<Datum>.txt` in deinen Download-Ordner und öffnet das Formular auf 3mfkatalog.de mit eingetragener Version (im Bild: 0.16.0) und System; dort hängst du die Datei unter „Logdatei“ an. Die App selbst verschickt nichts.

Häufige Fehlermeldungen (Ordner anlegen, umbenennen, verschieben und löschen, Modelle verschieben
und umbenennen, Quellordner, Modelle aus dem Katalog entfernen, Sicherung wiederherstellen)
erscheinen in der gewählten Sprache. Technische Fehler behalten ihren Originaltext und den Link
„Problem melden“.

**Ausführliches Protokoll:** nur nötig, wenn wir dich darum bitten. Es schreibt zusätzlich jede Aktion mit Dateinamen mit und schaltet sich nach 7 Tagen selbst aus. **Log-Ordner öffnen** (unter **App-Daten und Protokolle**, siehe [Info](#info-1)) zeigt die Protokolldateien.

## Aktualisieren

Beim Start prüft die App einmalig im Hintergrund, ob eine neuere Version verfügbar ist. Das
Ergebnis zeigt sich an zwei Stellen mit demselben Inhalt: als wegklickbarer Hinweis unten rechts
und im Info-Tab der Einstellungen (siehe [Info](#info-1) weiter oben), wo „Erneut nach Updates
suchen“ die Prüfung jederzeit wiederholt.

**Unter Windows, macOS und der Linux-AppImage** läuft ein gefundenes Update so ab:

1. **„Version X.Y.Z ist verfügbar“** (im Bild: 0.16.1, angeboten für eine Installation von
   0.16.0) — „Jetzt aktualisieren“ lädt es herunter; die App prüft
   die Signatur, bevor das Update installiert werden kann; „Was ist neu?“ öffnet die Release-Notes auf GitHub.

   ![Update verfügbar](bilder/29-update-verfuegbar.png)

2. **Download** — ein Fortschrittsbalken zeigt den Ladevorgang; du kannst währenddessen
   weiterarbeiten.
3. **„Update X.Y.Z ist bereit“** — „Neu starten und installieren“ sichert zuerst deinen
   Katalog, schließt dann die App, installiert das Update und startet neu. Unter Windows zeigt
   die Installation selbst nur einen kleinen Fortschrittsbalken; dort musst du nichts anklicken.
4. **„Später“** verwirft das heruntergeladene Update, ohne es zu installieren — es ändert sich
   nichts. Willst du danach doch aktualisieren, klick erneut auf „Jetzt aktualisieren“; die App
   lädt die Datei dann noch einmal herunter.
5. Schlägt die Sicherung oder die Installation fehl, erscheint „Update fehlgeschlagen“ mit „Es
   wurde nichts installiert, deine Version und dein Katalog sind unverändert.“ und einem Knopf
   „Erneut versuchen“. Ohne erfolgreiche Sicherung installiert die App nie ein Update.

**Paket-Installationen unter Linux (`.deb`, `.rpm`) und andere Linux-Starts außerhalb einer AppImage** können sich nicht
selbst ersetzen — das kann nur die AppImage. Dort steht statt „Jetzt aktualisieren“ der Knopf
„Zur Download-Seite“, der das Release auf GitHub öffnet; dort installierst du die neue Version
wie für dein Paket üblich.

Nach einem erfolgreichen Update zeigt der Info-Tab bis zum nächsten Update einen kurzen Hinweis
(„Aktualisiert am \<Datum\> · Sicherung: \<Datei\>“).

**Klappt die Prüfung nicht** (kein Internet, oder eine Firewall bzw. ein Virenschutz blockiert sie),
steht im Info-Tab „Update-Prüfung nicht möglich. Bitte Internetverbindung oder Firewall prüfen.“
statt „Du hast die aktuelle Version.“. Manche Schutzprogramme, zum Beispiel Kaspersky oder TinyWall,
blockieren die Anfrage, ohne es zu melden: Gib dort dem 3MF Katalog Manager den Internetzugriff frei.
Die App lädt dabei nur eine kleine Datei mit der aktuellen Versionsnummer. Eine neue Version kannst du
auch jederzeit auf [3mfkatalog.de](https://3mfkatalog.de/) herunterladen und einfach über die alte
installieren; dein Katalog bleibt erhalten.

### Hinweis nach einem Update

Nach einem Update oder nach einer manuellen Installation, die die Katalogdatenbank aktualisiert hat, erklärt dir ein Dialog einmalig, was
passiert ist und wie du zurückkommst: Version und Datenbankschema davor und danach, Name, Datum und Größe der Sicherungskopie, ihr
Ordner (mit Knopf zum Öffnen), bei bekannter Version ein Knopf zum Herunterladen der vorherigen Version und die Schritte, um die Kopie
zurückzuspielen. Er sagt auch, was ein Zurückgehen kostet: Einträge und Änderungen seit dem Update gehen verloren. Konnte die
Sicherung nicht angelegt werden, sagt der Dialog das und nennt keine Schritte. Das Programm spielt die Kopie nie selbst zurück.
„Verstanden“ oder Escape schließt den Dialog für diese Version und dieses Schema. In der Container-Version nennt er nur die Sicherungsdatei und ihren Ordner.

### Wiederherstellen einer Sicherung nach einem Update

Vor der Installation eines Updates aus der App kopiert sie die Katalog-Datenbank nach
`update-backups` im Datenordner. Einstellungen → Info → App-Daten und Protokolle → "Datenordner öffnen" öffnet den Datenordner; die Kopien liegen im Unterordner `update-backups`:

- Windows: `%APPDATA%\com.thebexxs.mfkatalogmanager\update-backups`
- macOS: `~/Library/Application Support/com.thebexxs.mfkatalogmanager/update-backups`
- Linux: `~/.local/share/com.thebexxs.mfkatalogmanager/update-backups`

Update-Sicherungen heißen `Katalog-Sicherung_<JJJJ-MM-TT_HHMM>_vor-Update_<von>_auf_<nach>.db`.
Die Datei enthält den Katalog vor dem Update. `<von>` ist die Ausgangsversion, `<nach>` die
Zielversion. Vor einer Migration des vorhandenen Katalogs beim Start versucht die App außerdem,
eine Kopie namens `Katalog-Sicherung_<JJJJ-MM-TT_HHMM>_vor-Schema-Migration_<a>_auf_<b>.db`
anzulegen. `a` und `b` sind Schema-Nummern. Das gilt auch bei einer Installation von Hand.
Scheitert diese Schema-Sicherung, wird das protokolliert; der Start läuft trotzdem weiter.
Lege deshalb vor einem Update zusätzlich einen eigenen Export an. Existiert ein Dateiname
schon, erhält die weitere Kopie einen nummerierten Zusatz. Die frühere Kopie bleibt erhalten.

Die Aufbewahrung erfolgt getrennt nach Art der Sicherung:

- Normale Update-Sicherungen: die neuesten drei, einschließlich älterer Update-Sicherungsformate.
- Sicherungen beim Verlassen einer stabilen Version: Die älteste und die neueste bleiben bei
  der automatischen Bereinigung immer erhalten. Dazwischenliegende Kopien dieser Gruppe können
  entfernt werden. Sie zählen nicht zu den drei normalen Update-Sicherungen.
- Schema-Sicherungen: die neuesten zwei, unabhängig von den Update-Sicherungen.
- Fremde Dateien löscht diese Bereinigung nie. Die gerade erstellte Kopie ist geschützt.

Diese automatischen `.db`-Dateien sind Datenbankkopien, keine ZIP-Katalogexporte.
"Katalog aus Sicherung wiederherstellen" akzeptiert nur ZIP-Exporte und kann sie nicht öffnen.
So gehst du mit einer automatischen Datenbankkopie zurück:

1. Öffne unter Einstellungen → Info → App-Daten und Protokolle über "Datenordner öffnen" den Ordner `update-backups`.
   Suche die Kopie vor dem Update, das du rückgängig machen möchtest. Kopiere sie an einen
   sicheren Ort.
2. Exportiere den aktuellen Katalog unter Einstellungen → Wartung → Sichern und wiederherstellen → "Katalog sichern …",
   falls die App noch startet. Schließe die App anschließend vollständig.
3. Installiere die vorherige Version von der
   [Releases-Seite](https://github.com/Bexxs75/3mf-katalog-manager/releases), ohne sie schon zu starten.
4. Bewahre die aktuelle `catalog.db` als separate Sicherheitskopie auf. Kopiere die gewählte
   Datenbank von vor dem Update als `catalog.db` in den Datenordner der App, eine Ebene über
   `update-backups`.
5. Starte die vorherige Version. Der Katalog hat den Stand der Kopie. Spätere Katalogänderungen
   sind darin nicht enthalten.

Für einen ZIP-Export nutze die folgenden Import-Schritte in einer Version, die mit der Sicherung
kompatibel ist. Ein Import in die neuere App macht eine Schema-Migration nicht rückgängig.
Startet die ältere App mit dem aktuellen Katalog nicht, ist auch ihr Import-Dialog nicht erreichbar.
Nutze dann den Weg mit der Datenbankkopie oben.

## Katalog sichern und wiederherstellen (Backup)

Über „Sichern und wiederherstellen“ unter Einstellungen → Wartung exportierst du deinen kompletten Katalog (Datenbank
und Einstellungen) als ZIP-Datei — praktisch vor einem Systemwechsel oder einfach als
Sicherheitskopie. Beim Wiedereinspielen einer solchen Sicherung legt die App automatisch vorher
eine Sicherung deiner bestehenden Datenbank an, sodass ein versehentlicher Import nichts
unwiderruflich überschreibt.

So spielst du einen ZIP-Export ein:

1. Öffne Einstellungen → Wartung → "Sichern und wiederherstellen". Nutze zuerst "Katalog sichern …", wenn
   du den aktuellen Stand separat behalten möchtest.
2. Wähle "Katalog aus Sicherung wiederherstellen …" und bestätige mit "Katalog ersetzen". Das ersetzt den gesamten
   aktuellen Katalog.
3. Wähle die mit "Katalog sichern …" erstellte ZIP-Datei. Die App prüft sie vor dem Ersetzen.
   Wird sie abgelehnt, bleibt der aktuelle Katalog unverändert und eine Fehlermeldung erscheint.
4. Nach erfolgreichem Import lädt die Oberfläche mit dem wiederhergestellten Katalog neu.

## Bekannte Einschränkungen

- **"In Slicer öffnen" bei manuell hinzugefügten Slicern unter macOS**: die automatische
  Slicer-Erkennung findet bei bekannten Programmen (Bambu Studio, OrcaSlicer, PrusaSlicer,
  SuperSlicer, UltiMaker Cura) bereits die richtige, direkt ausführbare Programmdatei innerhalb
  des `.app`-Bundles — für diese funktioniert "In Slicer öffnen" zuverlässig. Fügst du stattdessen
  einen Slicer manuell hinzu, musst du im macOS-Dateidialog gezielt zur Programmdatei
  `<Name>.app/Contents/MacOS/<Name>` navigieren (mit ⌘⇧G lässt sich der Pfad direkt eintippen),
  da ein `.app`-Bundle selbst kein direkt ausführbares Ding im technischen Sinn ist.
- Die macOS- und Windows-Installationspakete sind **unsigniert** — Gatekeeper bzw. SmartScreen
  warnen beim ersten Start (siehe [Installation](#installation-1) für den Weg drumherum).
- Es gibt **keine Cloud-Anbindung** — der Katalog ist bewusst rein lokal, eine frühere
  Google-Drive-Anbindung wurde wieder entfernt, weil sie im Alltag zu instabil war.
- Die **Druckeranbindung** gibt es bisher nur für Klipper/Moonraker. OctoPrint und Bambu Lab sind
  geplant, PrusaLink später.

## Häufige Fragen (FAQ)

**Warum sehe ich bei manchen Modellen nur ein gepunktetes Muster statt eines Vorschaubilds?**
Das Modell hat weder ein eigenes hochgeladenes Bild, noch ein in der Datei eingebettetes
Thumbnail, noch wurde bisher ein 3D-Schnappschuss dafür erzeugt. Die App rendert fehlende
Schnappschüsse nacheinander im Hintergrund, bei vielen neuen Dateien kann das ein paar Minuten
dauern. Sofort geht es, wenn du das Modell einmal öffnest oder unter "Bild hochladen" auf der
Detailseite ein eigenes Bild hochlädst.

**Ich habe eine Datei versehentlich gelöscht — ist sie weg?**
Nein, solange keine 7 Tage vergangen sind: Sie liegt im Papierkorb und lässt sich von dort
wiederherstellen.

**Wie bekomme ich meine vorhandene Ordnerstruktur in den Katalog?**
Bei der Ersteinrichtung "Bestehende Ordnerstruktur übernehmen" wählen (siehe
[Erste Schritte](#erste-schritte)), oder später über Einstellungen → Katalog → Speicherort.

**Kann ich denselben Katalog auf mehreren Rechnern nutzen?**
Nicht automatisch/synchronisiert — dafür gibt es aktuell keine Cloud-Anbindung (siehe
[Bekannte Einschränkungen](#bekannte-einschränkungen)). Über „Sichern und wiederherstellen“ (Export/Import)
lässt sich der Katalog aber manuell auf einen anderen Rechner übertragen.

**Kann ich nach einem Update wieder zur alten Version zurück?**
Nur mit einer kompatiblen Sicherung. Neue Versionen können die Katalog-Datenbank migrieren,
sodass eine ältere Version sie nicht mehr öffnen kann. Updates aus der App erstellen vor der
Installation eine Datenbankkopie. Beim Start versucht die App außerdem vor einer Schema-Migration
eine Kopie anzulegen, auch nach einer Installation von Hand. Exportiere vor dem Update zusätzlich
eine ZIP-Sicherung unter Einstellungen → Wartung. Unter
[Wiederherstellen einer Sicherung nach einem Update](#wiederherstellen-einer-sicherung-nach-einem-update)
findest du den Unterschied zwischen automatischen Datenbankkopien und ZIP-Importen sowie den Rückweg.

**Warum wirkt das Feld "Quelle" auf manchen Systemen etwas seltsam, wenn keine URL hinterlegt
ist?** Das ist lediglich ein Platzhaltertext ("https://…") mit einem kleinen Stift-Symbol zum
Bearbeiten daneben. Die Oberfläche nutzt Barlow und SVG-Symbole. Für Pfade und Adressen wird
IBM Plex Mono verwendet.

### Webserver: Hinweise für Betreiber

Den optionalen Webserver nur im Heimnetz oder VPN betreiben; keine Portweiterleitung und keinen öffentlichen Tunnel verwenden. Eigenen Hostnamen und für verschlüsselten Zugriff einen HTTPS-Proxy einsetzen. Hinter einem Proxy teilen sich Nutzer die Anmeldesperre, sofern Client-Adressen nicht korrekt weitergereicht werden. `KATALOG_TRUST_PROXY=1` nur hinter einem abschirmenden Proxy setzen, der `X-Forwarded-For` überschreibt oder ergänzt; direkter Zugriff auf den Server muss ausgeschlossen sein. Ein vollständiges Beispiel (`KATALOG_TRUST_PROXY=1`, IP des Proxy-Containers in `KATALOG_TRUSTED_PROXIES`, `KATALOG_ALLOWED_HOSTS`, Header `Host` und `X-Forwarded-Proto`) und die Fehlersuche, wenn die Anmeldung an „Origin“ scheitert, stehen in [docker-web/README.md](../../docker-web/README.md#hinter-einem-reverse-proxy-mit-https-deutsch). Falsch geschriebene `KATALOG_*`-Variablen meldet der Start mit einer `WARNUNG:`-Zeile im Log. Das erzeugte Erstpasswort steht nicht im Protokoll, sondern in `web-initial-password.txt` neben der Passwortdatei (nur für den Besitzer lesbar); nach der ersten Anmeldung ändern, die Datei wird dann entfernt. Die Anmeldesperre ist ein bewusster Kompromiss: Fehlversuche werden je Client-Adresse und zusätzlich über alle Clients gezählt (100 pro Minute); wer die Anmeldeseite erreicht, kann deshalb alle, auch den Besitzer, jeweils eine Minute lang am Anmelden hindern, ohne etwas zu erfahren. Darum gehört der Server ins Heimnetz oder VPN, und hinter einem Proxy muss `KATALOG_TRUST_PROXY=1` korrekt gesetzt sein, sonst zählen alle Nutzer als die eine Adresse des Proxys. Modell-, Upload- und Konfigurationsordner dürfen nicht von nicht vertrauenswürdigen lokalen Benutzern beschrieben werden; Pfadprüfungen schützen nicht vor Hardlinks oder gleichzeitigem Austausch von Verzeichnissen. Siehe [SECURITY.md](../../SECURITY.md).

### Katalog-Instanzsperre

Desktop und Web nehmen vor dem Öffnen des Katalogs eine exklusive Betriebssystem-
Sperre auf `<catalog.db>.lock`, auch im Web-Lesemodus. Ein zweiter Start scheitert mit
`catalogInUse` (der Server endet mit einem Exit-Code ungleich null). Beende die andere
Instanz vor dem Wechsel zwischen Desktop und Web. Das Katalogverzeichnis muss auch
im Web-Lesemodus zum Anlegen und Aktualisieren der Sperrdatei beschreibbar sein.

Die Datei enthält Eigentümer (`desktop` oder `server`), PID, Hostname und Startzeit
nur zur Anzeige. Sie bleibt nach dem Beenden oder einem Absturz bestehen; das
Betriebssystem gibt die Sperre automatisch frei. Lösche oder ersetze sie nicht bei
laufender Instanz. Katalog-Sicherungen exportieren sie nicht, und beim Einspielen
einer Sicherung bleibt sie erhalten. Ältere App-Versionen ohne diese Sperre können
nicht an der Koordination teilnehmen.

SMB/NFS bleiben erlaubt, aber Betriebssystem-Dateisperren funktionieren nicht bei
jedem Netzwerkdateisystem und jeder Mount-Konfiguration zuverlässig. Falls nötig,
setze `KATALOG_LOCK=off` in der Umgebung jedes betroffenen Desktop-/Serverprozesses
(Docker Compose: `KATALOG_LOCK: "off"` unter `environment`). Das schaltet die Sperre
ab und protokolliert eine Warnung. Du musst dann selbst sicherstellen, dass nur eine
Instanz den Katalog nutzt. Entferne die Variable, um die Standardsperre wieder zu
aktivieren. Fehler schalten die Sperre nicht automatisch ab.
