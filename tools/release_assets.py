#!/usr/bin/env python3
"""Release assets: readable file names, updater manifests and a version check.

Used by .github/workflows/release.yml; see .github/RELEASE_TEMPLATE.md for the names.
"""
import datetime, hashlib, json, pathlib, re, shutil, stat, sys, zipfile

REPO = "Bexxs75/3mf-katalog-manager"
PRODUCT = "3MF-Katalog-Manager"
PRODUCT_PREVIEW = "3MF-Katalog-Manager-Preview"
PREVIEW_TAG = "preview"
# Numeric build number keeps the Windows MSI happy (it rejects non-numeric pre-release parts).
# ASCII digits only (\d also matches other-script decimal digits) and no leading
# zeros other than a bare "0", matched with fullmatch so stray characters -
# including a trailing newline - can't sneak past the check.
PREVIEW_VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)-(0|[1-9][0-9]*)")
# (artifact name from the build workflows, extension, platform part of the name)
ARTIFACTS = [
    ("3mf-katalog-manager-windows-msi-step", ".msi", "Windows-x64"),
    ("3mf-katalog-manager-macos-dmg-universal-step", ".dmg", "macOS-universal"),
    ("3mf-katalog-manager-macos-updater-step", ".app.tar.gz", "macOS-universal"),
    ("3mf-katalog-manager-linux-appimage-step", ".AppImage", "Linux-x86_64"),
]
# The NSIS installer comes in addition to the MSI (not part of ARTIFACTS: the release
# workflow passes --require-nsis for every version, so the file must be there).
NSIS_ARTIFACT = ("3mf-katalog-manager-windows-nsis-step", ".exe", "Windows-x64-Setup")
# Updater platform key -> (platform part, extension). Apple Silicon and Intel share the universal bundle.
UPDATE_TARGETS = {
    "windows-x86_64": ("Windows-x64", ".msi"),
    "darwin-x86_64": ("macOS-universal", ".app.tar.gz"),
    "darwin-aarch64": ("macOS-universal", ".app.tar.gz"),
    "linux-x86_64": ("Linux-x86_64", ".AppImage"),
}

# Extra updater keys written only when the NSIS installer is part of the release.
# An app installed from the MSI asks for "windows-x86_64-msi", one installed from
# the NSIS setup for "windows-x86_64-nsis" (the installer type is built into the
# program); both fall back to "windows-x86_64", which stays the MSI. They are
# deliberately not in UPDATE_TARGETS: rc_manifest requires that set, and already
# published releases do not have these keys.
OPTIONAL_TARGETS = {
    "windows-x86_64-msi": ("Windows-x64", ".msi"),
    "windows-x86_64-nsis": ("Windows-x64-Setup", ".exe"),
}

# Add-on "model splitter": a separate program the catalog downloads from the release.
SPLITTER_NAME = "mf-splitter-engine"
SPLITTER_PLATFORMS = ("linux-x86_64", "windows-x86_64", "macos-universal")
# Fixed timestamp (the zip format cannot go below 1980) so equal input gives equal bytes.
ZIP_EPOCH = (1980, 1, 1, 0, 0, 0)

def fail(msg):
    print(f"release_assets: {msg}", file=sys.stderr)
    raise SystemExit(1)

def asset_name(version, platform, ext, preview=False):
    product = PRODUCT_PREVIEW if preview else PRODUCT
    return f"{product}-{version}-{platform}{ext}"

def rename(version, artifacts_dir, out_dir, preview=False, require_nsis=False):
    out = pathlib.Path(out_dir); out.mkdir(parents=True, exist_ok=True)
    artifacts = list(ARTIFACTS)
    # Without the flag the NSIS installer is optional: taken along if the build
    # delivered it, ignored otherwise (a stable release is still MSI only).
    if require_nsis or pathlib.Path(artifacts_dir, NSIS_ARTIFACT[0]).is_dir():
        artifacts.append(NSIS_ARTIFACT)
    for art, ext, platform in artifacts:
        found = [p for p in pathlib.Path(artifacts_dir, art).glob(f"*{ext}")] if pathlib.Path(artifacts_dir, art).is_dir() else []
        if len(found) != 1:
            fail(f"expected exactly one *{ext} in {art}, found {len(found)}")
        shutil.copy2(found[0], out / asset_name(version, platform, ext, preview=preview))

def latest_json(version, out_dir, now=None, preview=False, require_nsis=False):
    now = now or datetime.datetime.now(datetime.timezone.utc)
    out = pathlib.Path(out_dir)
    # Preview builds live on their own tag, separate from tagged releases, so
    # neither manifest nor asset URLs overlap between the two update channels.
    tag = PREVIEW_TAG if preview else f"v{version}"
    files = ("latest-preview.json", "latest-preview-step.json") if preview else ("latest.json", "latest-step.json")
    platforms = {}
    targets = dict(UPDATE_TARGETS)
    nsis_name = asset_name(version, NSIS_ARTIFACT[2], NSIS_ARTIFACT[1], preview=preview)
    if require_nsis or (out / nsis_name).is_file():
        targets.update(OPTIONAL_TARGETS)
    for key, (platform, ext) in targets.items():
        name = asset_name(version, platform, ext, preview=preview)
        sig = out / f"{name}.sig"
        if not (out / name).is_file() or not sig.is_file():
            fail(f"missing {name} or its signature")
        platforms[key] = {
            "signature": sig.read_text().strip(),
            "url": f"https://github.com/{REPO}/releases/download/{tag}/{name}",
        }
    manifest = {
        "version": version,
        "notes": f"https://github.com/{REPO}/releases/tag/{tag}",
        "pub_date": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    # Installed standard and STEP builds retain their original manifest URLs.
    content = json.dumps(manifest, indent=2) + "\n"
    for file in files:
        (out / file).write_text(content)

def _package_section(cargo_text, path):
    """Returns (name, version) of the [package] table of a Cargo.toml."""
    package = cargo_text.split("[package]", 1)[1].split("\n[", 1)[0] if "[package]" in cargo_text else ""
    name = re.search(r'^name\s*=\s*"([^"]+)"', package, re.M)
    ver = re.search(r'^version\s*=\s*"([^"]+)"', package, re.M)
    if not name:
        fail(f"{path} has no [package] name")
    return name.group(1), ver.group(1) if ver else None

def _read(root, *parts):
    path = pathlib.Path(root, *parts)
    if not path.is_file():
        fail(f"{'/'.join(parts)} is missing")
    return path.read_text(encoding="utf-8")

def check_version(version, root="."):
    # Every place set_version writes must agree; a stale one (e.g. the lock
    # files) otherwise only shows up after the packages are built.
    found = {}
    names = {}
    for label, parts in [("src-tauri/Cargo.toml", ("src-tauri", "Cargo.toml"))] + [
            (f"crates/{c.parent.name}/Cargo.toml", ("crates", c.parent.name, "Cargo.toml"))
            for c in sorted(pathlib.Path(root, "crates").glob("*/Cargo.toml"))]:
        name, ver = _package_section(_read(root, *parts), label)
        found[label] = ver
        names[label] = name
    found["src-tauri/tauri.conf.json"] = json.loads(_read(root, "src-tauri", "tauri.conf.json")).get("version")
    found["package.json"] = json.loads(_read(root, "package.json")).get("version")
    lock = json.loads(_read(root, "package-lock.json"))
    found["package-lock.json"] = lock.get("version")
    found["package-lock.json packages[\"\"]"] = (lock.get("packages") or {}).get("", {}).get("version")
    cargo_lock = _read(root, "Cargo.lock")
    for label, name in names.items():
        m = re.search(r'name = "' + re.escape(name) + r'"\nversion = "([^"]+)"', cargo_lock)
        found[f"Cargo.lock ({name})"] = m.group(1) if m else None
    wrong = {k: v for k, v in found.items() if v != version}
    if wrong:
        fail(f"version {version} does not match {wrong}")

def check_release_texts(version, root="."):
    """The changelog section and the in-app release notes (all four languages) must exist.

    A pre-release x.y.z-n has no texts of its own: they are written for the final
    x.y.z, so that base version is checked (skipping the check would let a RC pass
    even when the texts for the coming release are missing).
    """
    version = re.sub(r"-\d+$", "", version)
    changelog = _read(root, "CHANGELOG.md")
    if not re.search(r"^## \[" + re.escape(version) + r"\]", changelog, re.M):
        fail(f"CHANGELOG.md has no section '## [{version}]'")
    notes = _read(root, "src", "lib", "releaseNotes.ts")
    # The entry runs from its key to the closing "  }," at two spaces of indent.
    entry = re.search(r'^  "' + re.escape(version) + r'": \{(.*?)\n  \},?\n', notes, re.M | re.S)
    if not entry:
        fail(f"src/lib/releaseNotes.ts has no entry for {version}")
    missing = [lang for lang in ("de", "en", "es", "fr") if f'"{lang}": {{' not in entry.group(1)]
    if missing:
        fail(f"src/lib/releaseNotes.ts entry {version} lacks {', '.join(missing)}")

def version_key(version):
    # A build with no "-n" is a stable version, which always outranks any
    # preview build of the same x.y.z, hence the infinite build number.
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)(?:-(\d+))?$", version)
    if not m:
        fail(f"invalid version {version}")
    x, y, z, n = m.groups()
    return (int(x), int(y), int(z), int(n) if n is not None else float("inf"))

def check_preview(version, manifest_path=None):
    m = PREVIEW_VERSION.fullmatch(version)
    if not m:
        fail(f"invalid preview version {version}")
    major, minor, patch, pre = (int(g) for g in m.groups())
    # The Windows MSI version field packs major/minor into 8 bits each and
    # patch into 16 bits; the pre-release build number is stored separately
    # but is also capped at 16 bits. A version outside these bounds would
    # fail (or silently truncate) when the MSI is built.
    if major > 255 or minor > 255 or patch > 65535 or pre > 65535:
        fail(f"preview version {version} is out of range for an MSI version (major/minor <= 255, patch/build <= 65535)")
    if manifest_path is None:
        return
    manifest_path = pathlib.Path(manifest_path)
    # Missing or empty: nothing published yet under this channel (a failed
    # download may still leave an empty file), so anything goes.
    if not manifest_path.is_file() or not manifest_path.read_text().strip():
        return
    try:
        published = json.loads(manifest_path.read_text())["version"]
        published_key = version_key(published)
    except (ValueError, KeyError, TypeError) as e:
        fail(f"cannot read the published preview manifest {manifest_path}: {e}")
    if version_key(version) < published_key:
        fail(f"version {version} is older than the published preview {published}")

def rc_version_key(version):
    # The release channel accepts the project's numeric SemVer subset only.
    # Reject leading zeros and trailing whitespace instead of normalizing them.
    numeric = r"(0|[1-9][0-9]*)"
    if not isinstance(version, str) or not re.fullmatch(
            rf"{numeric}\.{numeric}\.{numeric}(?:-{numeric})?", version):
        fail(f"invalid RC version {version!r}")
    return version_key(version)


def read_rc_json(path):
    try:
        data = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise ValueError("expected a JSON object")
        return data
    except (OSError, ValueError) as e:
        fail(f"cannot read RC input {path}: {e}")


def check_rc(version, manifest_path=None):
    candidate = rc_version_key(version)
    # Only an explicitly absent argument means first run. A failed download or
    # broken existing manifest must never disable rollback protection.
    if manifest_path is not None:
        published = read_rc_json(manifest_path).get("version")
        if candidate < rc_version_key(published):
            fail(f"version {version} is older than the published RC {published}")


def rc_manifest(tag, source_path, release_path, output_path, current_path=None):
    if not isinstance(tag, str) or not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9]+)?", tag):
        fail(f"invalid release tag {tag!r}")
    version = tag[1:]
    check_rc(version, current_path)
    manifest = read_rc_json(source_path)
    release = read_rc_json(release_path)
    if release.get("tag_name") != tag or release.get("draft") is not False:
        fail("source must be the requested published release")
    if manifest.get("version") != version:
        fail("manifest version does not match release tag")
    assets = release.get("assets")
    if not isinstance(assets, list):
        fail("release asset inventory is missing")
    urls = {a.get("browser_download_url") for a in assets
            if isinstance(a, dict) and a.get("state") == "uploaded"
            and isinstance(a.get("browser_download_url"), str)}
    platforms = manifest.get("platforms")
    if not isinstance(platforms, dict) or not set(UPDATE_TARGETS).issubset(platforms):
        fail("manifest is missing updater platforms")
    prefix = f"https://github.com/{REPO}/releases/download/{tag}/"
    for platform, package in platforms.items():
        if not isinstance(package, dict):
            fail(f"invalid platform {platform}")
        signature = package.get("signature")
        url = package.get("url")
        if not isinstance(signature, str) or not signature.strip():
            fail(f"missing signature for {platform}")
        if not isinstance(url, str) or not url.startswith(prefix) or url not in urls:
            fail(f"URL for {platform} is not an asset of {tag}")
    # Preserve signatures, URLs, notes and timestamps byte for byte; only the
    # manifest's filename changes, while packages stay on the versioned release.
    shutil.copyfile(source_path, output_path)


def set_version(version, root="."):
    root = pathlib.Path(root)

    cargo_path = root / "src-tauri" / "Cargo.toml"
    prefix, _, rest = cargo_path.read_text(encoding="utf-8").partition("[package]")
    package, sep, suffix = rest.partition("\n[")
    name_match = re.search(r'^name\s*=\s*"([^"]+)"', package, re.M)
    if not name_match:
        fail(f"{cargo_path} has no [package] name")
    package_name = name_match.group(1)
    package = re.sub(r'^version\s*=\s*"[^"]+"', f'version = "{version}"', package, count=1, flags=re.M)
    cargo_path.write_text(prefix + "[package]" + package + sep + suffix, encoding="utf-8", newline="\n")

    conf_path = root / "src-tauri" / "tauri.conf.json"
    conf = json.loads(conf_path.read_text(encoding="utf-8"))
    conf["version"] = version
    # ensure_ascii=False keeps non-ASCII text (e.g. an umlaut in productName)
    # as literal UTF-8 instead of \uXXXX escapes, matching how the file
    # already reads before this rewrite.
    conf_path.write_text(json.dumps(conf, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")

    pkg_path = root / "package.json"
    pkg = json.loads(pkg_path.read_text(encoding="utf-8"))
    pkg["version"] = version
    pkg_path.write_text(json.dumps(pkg, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")

    # The npm lock file repeats the version twice (top level and the root package entry).
    npm_lock_path = root / "package-lock.json"
    if npm_lock_path.is_file():
        npm_lock = json.loads(npm_lock_path.read_text(encoding="utf-8"))
        npm_lock["version"] = version
        npm_lock.get("packages", {}).get("", {})["version"] = version
        npm_lock_path.write_text(json.dumps(npm_lock, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")

    # Only the root package's version line is rewritten; dependency entries
    # that happen to share a version string (e.g. "1.0.0") must stay put.
    lock_path = root / "Cargo.lock"
    pattern = re.compile(r'(name = "' + re.escape(package_name) + r'"\nversion = ")[^"]+(")')
    lock_text, count = pattern.subn(lambda m: m.group(1) + version + m.group(2), lock_path.read_text(encoding="utf-8"), count=1)
    if count != 1:
        fail(f"could not find root package {package_name} in {lock_path}")

    # The workspace crates (katalog-core, katalog-server) carry the same version as the app.
    for crate_path in sorted((root / "crates").glob("*/Cargo.toml")):
        prefix, _, rest = crate_path.read_text(encoding="utf-8").partition("[package]")
        package, sep, suffix = rest.partition("\n[")
        name_match = re.search(r'^name\s*=\s*"([^"]+)"', package, re.M)
        if not name_match:
            fail(f"{crate_path} has no [package] name")
        package = re.sub(r'^version\s*=\s*"[^"]+"', f'version = "{version}"', package, count=1, flags=re.M)
        crate_path.write_text(prefix + "[package]" + package + sep + suffix, encoding="utf-8", newline="\n")
        crate_pattern = re.compile(r'(name = "' + re.escape(name_match.group(1)) + r'"\nversion = ")[^"]+(")')
        lock_text, count = crate_pattern.subn(lambda m: m.group(1) + version + m.group(2), lock_text, count=1)
        if count != 1:
            fail(f"could not find workspace package {name_match.group(1)} in {lock_path}")
    lock_path.write_text(lock_text, encoding="utf-8", newline="\n")

def _splitter_version(version):
    # Same numeric SemVer subset as the other commands; the name ends up in file names.
    numeric = r"(0|[1-9][0-9]*)"
    if not isinstance(version, str) or not re.fullmatch(rf"{numeric}\.{numeric}\.{numeric}(?:-{numeric})?", version):
        fail(f"invalid version {version!r}")

def splitter_package(version, platform, binary_path, out_dir, root="."):
    """Packs the splitter engine of one platform into a reproducible zip.

    Top level holds exactly addon.json, the binary and LICENSE. Entries are sorted,
    timestamps fixed and the binary is marked executable, so the catalog can run it
    after unpacking and a rebuild of the same input yields the same file.
    """
    _splitter_version(version)
    if platform not in SPLITTER_PLATFORMS:
        fail(f"unknown splitter platform {platform!r}")
    binary = pathlib.Path(binary_path)
    if not binary.is_file():
        fail(f"splitter binary {binary} is missing")
    license_path = pathlib.Path(root, "LICENSE")
    if not license_path.is_file():
        fail("LICENSE is missing")
    meta = {"name": SPLITTER_NAME, "version": version, "platform": platform, "binary": binary.name}
    entries = {
        "addon.json": (json.dumps(meta, indent=2, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8"),
        binary.name: binary.read_bytes(),
        "LICENSE": license_path.read_bytes(),
    }
    modes = {"addon.json": 0o644, binary.name: 0o755, "LICENSE": 0o644}
    out = pathlib.Path(out_dir); out.mkdir(parents=True, exist_ok=True)
    target = out / f"{SPLITTER_NAME}-{version}-{platform}.zip"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as zf:
        for name in sorted(entries):
            info = zipfile.ZipInfo(name, ZIP_EPOCH)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3  # Unix, so external_attr carries the mode
            info.external_attr = (stat.S_IFREG | modes[name]) << 16
            zf.writestr(info, entries[name])

def splitter_manifest(version, dist_dir):
    """Writes mf-splitter-engine-<version>.json: size, hash and signature of each platform zip.

    Fails when a platform is missing or its signature is missing/empty: the catalog
    refuses unsigned add-ons, so a manifest without one would be a dead download.
    """
    _splitter_version(version)
    dist = pathlib.Path(dist_dir)
    platforms = {}
    for platform in SPLITTER_PLATFORMS:
        name = f"{SPLITTER_NAME}-{version}-{platform}.zip"
        archive, sig = dist / name, dist / f"{name}.sig"
        if not archive.is_file():
            fail(f"missing {name}")
        signature = sig.read_text(encoding="utf-8").strip() if sig.is_file() else ""
        if not signature:
            fail(f"missing or empty signature for {name}")
        data = archive.read_bytes()
        platforms[platform] = {"file": name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest(), "signature": signature}
    manifest = {"name": SPLITTER_NAME, "version": version, "platforms": platforms}
    (dist / f"{SPLITTER_NAME}-{version}.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8", newline="\n")

def check_ci_run(sha, stream=None):
    """Build gate: the newest CI-checks run for the commit decides.

    Reads from stdin the JSON list of "gh run view --json databaseId,status,conclusion,createdAt,jobs",
    one object per run of the commit. A green run passes. So does a run in which only macOS is
    missing: every other job succeeded and the macOS job is unfinished or never got a runner
    (cancelled without a single step). That allows a DRAFT only; publishing still needs a fully
    green run (release-preflight.sh draft). An older run never outweighs a newer one.
    """
    runs = json.load(stream or sys.stdin)
    short = sha[:8]
    if not runs:
        fail(f"No ci-checks.yml run exists for {short}. Push the commit to the release branch and wait for the run before building.")
    latest = max(runs, key=lambda r: (r.get("createdAt") or "", r.get("databaseId") or 0))
    run_id = latest.get("databaseId")
    if latest.get("status") == "completed" and latest.get("conclusion") == "success":
        print(f"CI checks are green for {short} (run {run_id}).")
        return
    jobs = latest.get("jobs") or []
    mac = [j for j in jobs if j["name"].startswith("desktop-compile (macos")]
    others = [j for j in jobs if j not in mac]
    # Without these an incomplete or renamed job list would pass.
    for prefix in ("ci-checks", "desktop-compile (windows"):
        if not any(j["name"].startswith(prefix) for j in others):
            fail(f"CI checks run {run_id} for {short} is not green and lists no job \"{prefix}\".")
    for j in others:
        if (j.get("status"), j.get("conclusion")) != ("completed", "success"):
            fail(f"CI checks run {run_id} for {short}: job \"{j['name']}\" is {j.get('conclusion') or j.get('status')}. Wait until it is green.")
    if len(mac) != 1:
        fail(f"CI checks run {run_id} for {short} is not green and has no single macOS job.")
    steps = mac[0].get("steps") or []
    if mac[0].get("status") == "completed":
        waiting = mac[0].get("conclusion") == "success" or (mac[0].get("conclusion") == "cancelled" and not steps)
    else:
        waiting = not any(s.get("conclusion") == "failure" for s in steps)
    if not waiting:
        fail(f"CI checks run {run_id} for {short}: the macOS job failed or was cancelled while running.")
    print(f"::warning::Draft only: macOS CI is still missing for {short} (run {run_id}). Do not publish before the whole run is green.")

def main(argv):
    cmd, *args = argv
    preview = "--preview" in args
    require_nsis = "--require-nsis" in args
    args = [a for a in args if a not in ("--preview", "--require-nsis")]
    unknown = [a for a in args if a.startswith("--")]
    if unknown:
        fail(f"unknown option {' '.join(unknown)}")
    commands = {
        "rename": lambda *a: rename(*a, preview=preview, require_nsis=require_nsis),
        "latest-json": lambda *a: latest_json(*a, preview=preview, require_nsis=require_nsis),
        "check-version": check_version,
        "check-release-texts": check_release_texts,
        "check-ci-run": check_ci_run,
        "check-preview": check_preview,
        "rc-manifest": rc_manifest,
        "set-version": set_version,
        "splitter-package": splitter_package,
        "splitter-manifest": splitter_manifest,
    }
    if cmd not in commands:
        fail(f"unknown command {cmd}")
    commands[cmd](*args)

if __name__ == "__main__":
    main(sys.argv[1:])
