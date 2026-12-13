#!/usr/bin/env bash
#
# Builds OCCT from source into a relocatable prefix for the macOS Intel runner.
# Homebrew no longer ships bottles for Intel macOS, and its source build of the
# formula (python, swig, tbb) fails there. Only the parts the STEP preview links
# against are needed, so the optional third-party backends are switched off.
#
# Usage: ./src-tauri/scripts/build-occt-macos-intel.sh <version, e.g. 7.9.3> <prefix>

set -euo pipefail

VERSION="${1:?Usage: $0 <occt-version> <install-prefix>}"
PREFIX="${2:?Usage: $0 <occt-version> <install-prefix>}"
TAG="V${VERSION//./_}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

curl --fail --silent --show-error --location --retry 5 \
    -o "$WORK/occt.tar.gz" \
    "https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/${TAG}.tar.gz"
tar -xzf "$WORK/occt.tar.gz" -C "$WORK"

cmake -S "$WORK"/OCCT-* -B "$WORK/build" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DBUILD_LIBRARY_TYPE=Shared \
    -DBUILD_MODULE_Draw=OFF \
    -DBUILD_DOC_Overview=OFF \
    -DBUILD_SAMPLES_QT=OFF \
    -DUSE_TBB=OFF -DUSE_FREETYPE=OFF -DUSE_FREEIMAGE=OFF \
    -DUSE_RAPIDJSON=OFF -DUSE_VTK=OFF -DUSE_OPENVR=OFF -DUSE_FFMPEG=OFF \
    -DUSE_TK=OFF -DUSE_XLIB=OFF

cmake --build "$WORK/build" --parallel "$(sysctl -n hw.ncpu)"
cmake --install "$WORK/build"

# The cmake probe in the vendored crate reads this version from the installed headers.
test -f "$PREFIX/include/opencascade/Standard_Version.hxx"
ls "$PREFIX/lib" | grep -c '^libTKernel' >/dev/null
