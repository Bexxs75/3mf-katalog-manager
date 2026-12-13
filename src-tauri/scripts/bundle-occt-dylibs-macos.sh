#!/usr/bin/env bash
#
# Relocates the OCCT (and transitive Homebrew) .dylibs that
# `cargo build --features step-preview` linked against their absolute
# Homebrew install path into the .app bundle itself, so the resulting
# .app/.dmg runs on a machine without Homebrew OCCT installed.
#
# Unlike Windows (which just needs the DLLs copied next to the .exe -
# see stage-occt-dlls.ps1), macOS bakes the *absolute* link path into
# the binary at compile time. `dylibbundler` copies every (transitive)
# non-system dependency into Contents/Frameworks and rewrites the
# binary's and each copied dylib's load commands to
# @executable_path/../Frameworks/<name> via install_name_tool.
#
# Run this AFTER `npm run tauri build -- --bundles app` (the .app must
# already exist) and BEFORE packaging a .dmg - re-running
# `npm run tauri build -- --bundles app` afterwards would recreate the
# .app from the cargo-built binary and wipe this step's changes, so
# package the .dmg directly from the already-fixed .app (see
# vendor/opencascade-sys/VENDORING.md for the `hdiutil` invocation used
# instead of a second `tauri build` call).
#
# Usage:
#   ./src-tauri/scripts/bundle-occt-dylibs-macos.sh <path-to-.app>

set -euo pipefail

APP_PATH="${1:?Usage: $0 <path-to-.app>}"

if [ ! -d "$APP_PATH" ]; then
    echo "Error: '$APP_PATH' is not a directory (expected a .app bundle)." >&2
    exit 1
fi

if ! command -v dylibbundler >/dev/null 2>&1; then
    echo "Error: dylibbundler not found. Install it via 'brew install dylibbundler'." >&2
    exit 1
fi

BINARY="$(find "$APP_PATH/Contents/MacOS" -maxdepth 1 -type f -perm -u+x | head -n1)"
if [ -z "$BINARY" ]; then
    echo "Error: no executable found under '$APP_PATH/Contents/MacOS'." >&2
    exit 1
fi

FRAMEWORKS_DIR="$APP_PATH/Contents/Frameworks"
mkdir -p "$FRAMEWORKS_DIR"

# A self-built OCCT is linked via @rpath, which dylibbundler cannot resolve
# on its own; OCCT_LIB_DIR points it at that prefix. stdin comes from
# /dev/null because dylibbundler otherwise prompts for a missing library
# in an endless loop and hangs the job instead of failing.
# bash 3.2 (macOS) treats an empty array as unset under set -u, hence the
# ${arr[@]+...} expansion below.
SEARCH_ARGS=()
if [ -n "${OCCT_LIB_DIR:-}" ]; then
    SEARCH_ARGS=(-s "$OCCT_LIB_DIR")
fi

dylibbundler -od -b \
    -x "$BINARY" \
    -d "$FRAMEWORKS_DIR/" \
    -p "@executable_path/../Frameworks/" \
    ${SEARCH_ARGS[@]+"${SEARCH_ARGS[@]}"} </dev/null

# dylibbundler writes the -p rpath twice into some libraries (libtbb);
# macOS refuses to load a library with a duplicate LC_RPATH.
"$(dirname "$0")/dedupe-rpaths-macos.sh" "$APP_PATH"

count=$(find "$FRAMEWORKS_DIR" -name '*.dylib' | wc -l | tr -d ' ')
echo "Bundled $count dylibs into '$FRAMEWORKS_DIR'."
