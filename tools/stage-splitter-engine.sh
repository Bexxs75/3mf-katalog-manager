#!/usr/bin/env bash
# Builds the model splitter engine and stages it where the Tauri bundler expects the sidecar:
# src-tauri/binaries/mf-splitter-engine-<target triple>[.exe]. Run before `tauri build`.
# Usage: tools/stage-splitter-engine.sh <target triple> [universal-apple-darwin]
#   universal-apple-darwin: build aarch64 and x86_64 and join them with lipo.
set -euo pipefail
cd "$(dirname "$0")/.."
TARGET="${1:?target triple}"
OUT=src-tauri/binaries
mkdir -p "$OUT"
# CMake builds Manifold for the host architecture unless told otherwise; on an arm64 Mac the x86_64 half
# would link an arm64 library. The CMake environment variable seeds CMAKE_OSX_ARCHITECTURES.
build() {
  case "$1" in
    aarch64-apple-darwin) arch=arm64 ;;
    x86_64-apple-darwin) arch=x86_64 ;;
    *) arch= ;;
  esac
  if [ -n "$arch" ]; then
    # Manifold's build script calls CMake directly; the flags make clang compile for the target
    # architecture whatever the host is. A cached build of the other architecture must not be reused.
    export CMAKE_OSX_ARCHITECTURES="$arch" CFLAGS="-arch $arch" CXXFLAGS="-arch $arch"
    cargo clean --release -p manifold-csg-sys --target "$1" || true
  fi
  cargo build --release --locked -p splitter-engine --features manifold --target "$1"
}
bin() { echo "src-tauri/target/$1/release/mf-splitter-engine$2"; }
case "$TARGET" in
  universal-apple-darwin)
    build aarch64-apple-darwin
    build x86_64-apple-darwin
    rm -f "$OUT/mf-splitter-engine-universal-apple-darwin"
    lipo -create "$(bin aarch64-apple-darwin '')" "$(bin x86_64-apple-darwin '')" -output "$OUT/mf-splitter-engine-universal-apple-darwin"
    chmod 755 "$OUT/mf-splitter-engine-universal-apple-darwin"
    ;;
  *windows*)
    build "$TARGET"
    install -m 755 "$(bin "$TARGET" .exe)" "$OUT/mf-splitter-engine-$TARGET.exe"
    ;;
  *)
    build "$TARGET"
    install -m 755 "$(bin "$TARGET" '')" "$OUT/mf-splitter-engine-$TARGET"
    ;;
esac
# A staged engine must answer hello, otherwise the release would ship a broken program.
if [ "$TARGET" != "universal-apple-darwin" ] || [ "$(uname -m)" = "arm64" ]; then
  EXE="$OUT/mf-splitter-engine-$TARGET"; [[ "$TARGET" == *windows* ]] && EXE="$EXE.exe"
  echo '{"id":1,"cmd":"hello","args":{"protocol":{"min":1,"max":2},"client":"ci","clientVersion":"0"}}' | "$EXE" | grep -q '"type":"result"'
fi
ls -l "$OUT"
