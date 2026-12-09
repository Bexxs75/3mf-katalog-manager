#!/usr/bin/env bash
# Regression check for the sidecar placeholder race (issue #172): when src-tauri/build.rs runs again,
# tauri-build copies the empty placeholders in src-tauri/binaries/ over the real programs in
# target/debug/, and tests that start them fail with PermissionDenied. Run from the repository root
# (needs the Tauri system libraries, i.e. the build host). Exit 0 = the real programs survive.
set -euo pipefail
export CARGO_INCREMENTAL=0
build() { cargo test --offline --no-default-features --no-run -p splitter-engine -p mf-splitter-mcp -p mf-katalog-manager >/dev/null 2>&1; }
dir="${CARGO_TARGET_DIR:-src-tauri/target}/debug"   # target-dir of .cargo/config.toml
size() { stat -c %s "$dir/$1"; }
build
for name in mf-splitter-engine mf-splitter-mcp; do echo "before: $name $(size "$name") bytes"; done
touch src-tauri/binaries            # forces src-tauri/build.rs to run again
build
status=0
for name in mf-splitter-engine mf-splitter-mcp; do
  s=$(size "$name"); echo "after:  $name $s bytes"
  [ "$s" -gt 0 ] || status=1
done
[ "$status" -eq 0 ] && echo "OK: sidecars intact" || echo "FAIL: sidecar was replaced by the empty placeholder"
exit "$status"
