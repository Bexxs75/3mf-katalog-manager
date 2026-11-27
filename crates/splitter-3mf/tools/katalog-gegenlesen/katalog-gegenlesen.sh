#!/bin/bash
# Reads files written by splitter-3mf with the catalogue's 3MF parser (katalog-core) and
# compares them with the originals. Builds a small throw-away program for that.
#
#   katalog-gegenlesen.sh <katalog repo or source tree> <originals> <written files> [work dir]
#
# <katalog ...> must contain crates/katalog-core, src/lib (JSON files the core embeds) and
# Cargo.lock, e.g. from: git archive <commit> crates/katalog-core src/lib Cargo.lock. Nothing is written into it or into the
# folders with the files; the build happens in the work dir (default: ./katalog-gegenlesen-build).
set -euo pipefail
katalog=$(realpath "$1"); originals=$(realpath "$2"); written=$(realpath "$3")
work=$(realpath -m "${4:-./katalog-gegenlesen-build}")
here=$(cd "$(dirname "$0")" && pwd)
crate=$(realpath "$here/../..")
test -f "$katalog/crates/katalog-core/Cargo.toml" || { echo "no crates/katalog-core in $katalog" >&2; exit 2; }
mkdir -p "$work/src"
cp "$here/main.rs" "$work/src/main.rs"
cat > "$work/Cargo.toml" <<TOML
[package]
name = "katalog-gegenlesen"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[dependencies]
katalog-core = { path = "$katalog/crates/katalog-core" }
splitter-3mf = { path = "$crate" }
TOML
if [ -f "$katalog/Cargo.lock" ] && [ ! -f "$work/Cargo.lock" ]; then cp "$katalog/Cargo.lock" "$work/Cargo.lock"; fi
cd "$work"
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/target}" nice -n 10 cargo build -j "${JOBS:-6}" --release 2>&1 | tail -3
"${CARGO_TARGET_DIR:-$work/target}/release/katalog-gegenlesen" "$originals" "$written"
