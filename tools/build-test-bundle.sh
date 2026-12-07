#!/usr/bin/env bash
# Builds a TEST bundle of an unreleased branch that cannot harm real data.
#
# Every pre-release / test AppImage or installer must be built with this script
# and nothing else. It applies src-tauri/tauri.test.conf.json (own identifier
# ending in ".test", so own catalog, settings, trash, backups, logs and
# single-instance lock) and sets VITE_TESTBUILD=1 (visible "test version"
# banner). The app itself refuses start-menu integration and self-update when
# its identifier ends in ".test".
#
# Usage: tools/build-test-bundle.sh [--bundles <list>] [-- <extra cargo args>]
#   default bundles: appimage on Linux, app on macOS, nsis on Windows (git bash)
# Never start the result against real data; use an empty XDG_DATA_HOME to try it.
set -euo pipefail
cd "$(dirname "$0")/.."

bundles=""
if [ "${1:-}" = "--bundles" ]; then bundles="${2:?--bundles needs a value}"; shift 2; fi
[ "${1:-}" = "--" ] && shift
if [ -z "$bundles" ]; then
  case "$(uname -s)" in
    Linux) bundles=appimage ;;
    Darwin) bundles=app ;;
    *) bundles=nsis ;;
  esac
fi

conf=src-tauri/tauri.test.conf.json
id=$(sed -n 's/.*"identifier": *"\([^"]*\)".*/\1/p' "$conf")
case "$id" in
  *.test) ;;
  *) echo "refusing to build: $conf must have an identifier ending in .test (found '$id')" >&2; exit 1 ;;
esac

# A stale Vite cache gives old builds.
rm -rf node_modules/.vite dist

# The splitter engine and the MCP bridge program are sidecars the bundle needs. An empty file is only
# the placeholder src-tauri/build.rs writes for development builds: stage again then.
host=$(rustc -vV | sed -n 's/^host: //p')
staged() { [ -s "src-tauri/binaries/$1-$host" ] || [ -s "src-tauri/binaries/$1-$host.exe" ]; }
if ! staged mf-splitter-engine || ! staged mf-splitter-mcp; then
  tools/stage-splitter-engine.sh "$host"
fi

VITE_TESTBUILD=1 npm run tauri build -- --bundles "$bundles" --config "$conf" -- "$@"

echo
echo "TEST bundle built with identifier $id. Own data folder; no menu entry, no updates."
