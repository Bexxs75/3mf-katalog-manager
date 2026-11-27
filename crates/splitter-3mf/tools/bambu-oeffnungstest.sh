#!/bin/bash
# Opening test with the Bambu Studio command line, without a window and without touching the
# user's Bambu Studio settings (own HOME and --datadir below the work dir).
#
#   bambu-oeffnungstest.sh <folder with .3mf> <work dir> [jobs] [resave]
#
# For every file: `bambu-studio --info` must exit with 0 and list the objects. With "resave"
# as fourth argument the project is also loaded and saved again by Bambu Studio
# (`--export-3mf`), into <work dir>/resaved, so the result can be read back and compared.
# Output: <work dir>/bambu-info.tsv  (exit code, objects, facets, file)  and a summary.
set -uo pipefail
dir=$(realpath "$1"); work=$(realpath -m "$2"); jobs=${3:-3}; resave=${4:-}
bin=${BAMBU_STUDIO:-bambu-studio}
command -v "$bin" >/dev/null || { echo "bambu-studio not found (set BAMBU_STUDIO)" >&2; exit 2; }
mkdir -p "$work/home" "$work/data" "$work/logs" "$work/resaved"
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config" XDG_DATA_HOME="$work/home/.local/share" XDG_CACHE_HOME="$work/home/.cache"
unset DISPLAY WAYLAND_DISPLAY
one() {
  f="$1"; work="$2"; bin="$3"; resave="$4"
  key=$(printf '%s' "$f" | md5sum | cut -c1-12)
  log="$work/logs/$key.log"
  timeout 600 nice -n 10 "$bin" --datadir "$work/data" --debug 1 --info "$f" > "$log" 2>&1
  code=$?
  objects=$(grep -c '^number_of_facets' "$log")
  facets=$(awk -F' = ' '/^number_of_facets/ {s+=$2} END {print s+0}' "$log")
  rcode=-
  if [ "$resave" = resave ]; then
    out="$work/resaved/$(basename "$f")"
    timeout 600 nice -n 10 "$bin" --datadir "$work/data" --debug 1 --export-3mf "$out" "$f" > "$work/logs/$key.resave.log" 2>&1
    rcode=$?
    [ -s "$out" ] || rcode="$rcode(no file)"
  fi
  printf '%s\t%s\t%s\t%s\t%s\n' "$code" "$objects" "$facets" "$rcode" "$f"
}
export -f one
find "$dir" -iname '*.3mf' -print0 | sort -z | xargs -0 -P "$jobs" -I{} bash -c 'one "$@"' _ {} "$work" "$bin" "$resave" > "$work/bambu-info.tsv"
total=$(wc -l < "$work/bambu-info.tsv")
ok=$(awk -F'\t' '$1==0 && $2>0' "$work/bambu-info.tsv" | wc -l)
echo "Bambu Studio: $("$bin" --help 2>/dev/null | head -1)"
echo "opened without error: $ok of $total"
awk -F'\t' '!($1==0 && $2>0) {print "FAILED\t" $0}' "$work/bambu-info.tsv" | head -50
if [ "$resave" = resave ]; then
  echo "saved again by Bambu Studio: $(awk -F'\t' '$4==0' "$work/bambu-info.tsv" | wc -l) of $total"
fi
