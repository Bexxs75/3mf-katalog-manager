#!/usr/bin/env bash
#
# Combines two separately built and dylib-bundled single-arch .app bundles
# (arm64 + x86_64, each prepared via bundle-occt-dylibs-macos.sh) into a real
# universal .app bundle: every program in Contents/MacOS (main binary, sidecars) AND every OCCT/Homebrew .dylib in
# Contents/Frameworks are combined into a fat file via `lipo -create`.
#
# Needed because Homebrew ships OCCT single-architecture only (there is no
# universal-apple-darwin bottle) - so unlike the STEP-free build, the STEP build
# can't simply be built in one go with `tauri build --target universal-apple-darwin`.
# Instead: build once for aarch64-apple-darwin (native Homebrew OCCT under
# /opt/homebrew), once for x86_64-apple-darwin (Homebrew OCCT under /usr/local,
# separate Intel runner), bundle the dylibs both times, and only then merge them
# here into a real universal bundle.
#
# Usage:
#   ./src-tauri/scripts/merge-universal-step-macos.sh \
#       <arm64.app> <x86_64.app> <output.app>
#
# <arm64.app> serves as the template (Info.plist/Resources/icons are identical
# across architectures) - only the programs in Contents/MacOS and the Frameworks/*.dylib files
# are replaced.

set -euo pipefail

ARM64_APP="${1:?Usage: $0 <arm64.app> <x86_64.app> <output.app>}"
X64_APP="${2:?Usage: $0 <arm64.app> <x86_64.app> <output.app>}"
OUTPUT_APP="${3:?Usage: $0 <arm64.app> <x86_64.app> <output.app>}"

for app in "$ARM64_APP" "$X64_APP"; do
    if [ ! -d "$app" ]; then
        echo "Error: '$app' ist kein Verzeichnis (erwartet wurde ein .app-Bundle)." >&2
        exit 1
    fi
done

rm -rf "$OUTPUT_APP"
mkdir -p "$(dirname "$OUTPUT_APP")"
cp -R "$ARM64_APP" "$OUTPUT_APP"

# Every program in Contents/MacOS is joined: the main binary and the sidecars (mf-splitter-engine,
# mf-splitter-mcp), each built once per architecture. Copying the arm64 side alone would ship
# sidecars that do not start on an Intel Mac.
merged_bins=0
for ARM64_BIN in "$ARM64_APP"/Contents/MacOS/*; do
    [ -f "$ARM64_BIN" ] || continue
    name="$(basename "$ARM64_BIN")"
    X64_BIN="$X64_APP/Contents/MacOS/$name"
    if [ ! -f "$X64_BIN" ]; then
        echo "Error: '$name' fehlt im x86_64-Bundle." >&2
        exit 1
    fi
    echo "Fuege Programm zu Universal zusammen: $name"
    lipo -create "$ARM64_BIN" "$X64_BIN" -output "$OUTPUT_APP/Contents/MacOS/$name"
    chmod 755 "$OUTPUT_APP/Contents/MacOS/$name"
    lipo -info "$OUTPUT_APP/Contents/MacOS/$name"
    merged_bins=$((merged_bins + 1))
done
[ "$merged_bins" -gt 0 ] || { echo "Error: keine Programme in Contents/MacOS gefunden." >&2; exit 1; }

ARM64_FRAMEWORKS="$ARM64_APP/Contents/Frameworks"
X64_FRAMEWORKS="$X64_APP/Contents/Frameworks"
OUT_FRAMEWORKS="$OUTPUT_APP/Contents/Frameworks"
mkdir -p "$OUT_FRAMEWORKS"

# Union of all dylib names from both sides - normally identical (the same
# OCCT/tbb transitive dependencies on both architectures), but handled
# defensively as a union.
ALL_DYLIBS="$(
    { find "$ARM64_FRAMEWORKS" -maxdepth 1 -name '*.dylib' -exec basename {} \; 2>/dev/null; \
      find "$X64_FRAMEWORKS" -maxdepth 1 -name '*.dylib' -exec basename {} \; 2>/dev/null; } \
    | sort -u
)"

merged_count=0
single_arch_count=0
for dylib in $ALL_DYLIBS; do
    arm64_path="$ARM64_FRAMEWORKS/$dylib"
    x64_path="$X64_FRAMEWORKS/$dylib"
    out_path="$OUT_FRAMEWORKS/$dylib"

    if [ -f "$arm64_path" ] && [ -f "$x64_path" ]; then
        lipo -create "$arm64_path" "$x64_path" -output "$out_path"
        merged_count=$((merged_count + 1))
    elif [ -f "$arm64_path" ]; then
        echo "WARNUNG: '$dylib' existiert nur in der arm64-Frameworks-Kopie - als Single-Arch uebernommen (fehlt der x86_64-Seite entsprechendes Gegenstueck)." >&2
        cp "$arm64_path" "$out_path"
        single_arch_count=$((single_arch_count + 1))
    else
        echo "WARNUNG: '$dylib' existiert nur in der x86_64-Frameworks-Kopie - als Single-Arch uebernommen (fehlt der arm64-Seite entsprechendes Gegenstueck)." >&2
        cp "$x64_path" "$out_path"
        single_arch_count=$((single_arch_count + 1))
    fi
done

echo "Universal-Bundle fertig: $merged_count Dylibs zu Fat-Dateien zusammengefuehrt, $single_arch_count nur einzelarchitektur-rein uebernommen (siehe Warnungen oben, falls > 0)."

if [ "$single_arch_count" -gt 0 ]; then
    echo "Achtung: ein Single-Arch-Dylib in einem Universal-Bundle kann auf der jeweils anderen Architektur zur Laufzeit fehlschlagen - Warnungen oben pruefen." >&2
fi
