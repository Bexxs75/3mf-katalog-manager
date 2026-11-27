#!/usr/bin/env bash
# Regenerates the signed add-on packages the install tests use. The key is a
# throwaway one made here and deleted again; only its public half is kept
# (test-key.pub). Signing uses the same Tauri CLI as the release workflow.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cli="npx --yes @tauri-apps/cli@2.11.4"
$cli signer generate --ci -p "" -w "$tmp/test.key" >/dev/null
cp "$tmp/test.key.pub" test-key.pub
python3 - <<'PY'
import json, zipfile

def make(name, version, extra=None, platform="linux-x86_64"):
    with zipfile.ZipFile(name, "w", zipfile.ZIP_DEFLATED) as z:
        def add(entry, data, mode=0o644):
            info = zipfile.ZipInfo(entry, (2020, 1, 1, 0, 0, 0))
            info.external_attr = (0o100000 | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)
        manifest = {"binary": "mf-splitter-engine", "name": "mf-splitter-engine", "platform": platform, "version": version}
        add("addon.json", json.dumps(manifest, sort_keys=True) + "\n")
        add("mf-splitter-engine", "#!/bin/sh\necho test engine\n", 0o755)
        add("LICENSE", "MIT test fixture\n")
        if extra:
            add(extra, "evil\n")

make("ok.zip", "9.9.0")
make("wrong-version.zip", "9.8.0")
make("traversal.zip", "9.9.0", extra="../evil.txt")
PY
for f in ok.zip wrong-version.zip traversal.zip; do
  $cli signer sign -k "$(cat "$tmp/test.key")" -p "" "$f" >/dev/null
done
