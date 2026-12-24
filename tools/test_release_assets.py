import json, tempfile, unittest, pathlib, datetime
import release_assets as ra   # run with -s tools, so tools/ is on sys.path

class CiGate(unittest.TestCase):
    def gate(self, runs):
        import io
        ra.check_ci_run("0123456789abcdef", io.StringIO(json.dumps(runs)))
    def run_(self, i, status, conclusion, at):
        return {"databaseId": i, "status": status, "conclusion": conclusion, "createdAt": at}
    def test_newest_green_passes(self):
        self.gate([self.run_(1, "completed", "failure", "2026-11-22T10:00:00Z"), self.run_(2, "completed", "success", "2026-11-22T11:00:00Z")])
    def test_empty_fails(self):
        with self.assertRaises(SystemExit): self.gate([])
    def test_old_green_does_not_outweigh_newer_running(self):
        with self.assertRaises(SystemExit): self.gate([self.run_(1, "completed", "success", "2026-11-22T10:00:00Z"), self.run_(2, "in_progress", "", "2026-11-22T11:00:00Z")])
    def test_old_green_does_not_outweigh_newer_red(self):
        with self.assertRaises(SystemExit): self.gate([self.run_(2, "completed", "failure", "2026-11-22T11:00:00Z"), self.run_(1, "completed", "success", "2026-11-22T10:00:00Z")])
    def test_cancelled_fails(self):
        with self.assertRaises(SystemExit): self.gate([self.run_(1, "completed", "cancelled", "2026-11-22T10:00:00Z")])

class CiGateMacPending(unittest.TestCase):
    def job(self, name, status="completed", conclusion="success", steps=("success",)):
        return {"name": name, "status": status, "conclusion": conclusion, "steps": [{"conclusion": c} for c in steps]}
    def gate(self, mac, linux=None, status="completed", conclusion="failure", drop=None):
        import io
        jobs = [linux or self.job("ci-checks"), self.job("desktop-compile (windows-latest, x)"), mac]
        jobs = [j for j in jobs if not (drop and j["name"].startswith(drop))]
        run = {"databaseId": 1, "status": status, "conclusion": conclusion, "createdAt": "2026-12-23T10:00:00Z", "jobs": jobs}
        ra.check_ci_run("0123456789abcdef", io.StringIO(json.dumps([run])))
    def mac(self, *a, **k):
        return self.job("desktop-compile (macos-latest, y)", *a, **k)
    def refused(self, *a, **k):
        with self.assertRaises(SystemExit): self.gate(*a, **k)
    def test_mac_queued_or_running_passes(self):
        self.gate(self.mac("queued", "", ()), status="in_progress", conclusion="")
        self.gate(self.mac("in_progress", "", ("success", "")), status="in_progress", conclusion="")
    def test_mac_runner_not_acquired_passes(self):
        self.gate(self.mac("completed", "cancelled", ()))
    def test_mac_failed_or_cancelled_while_running_refused(self):
        self.refused(self.mac("completed", "failure", ("failure",)))
        self.refused(self.mac("completed", "failure", ()))
        self.refused(self.mac("completed", "cancelled", ("success", "cancelled")))
        self.refused(self.mac("in_progress", "", ("failure", "")), status="in_progress", conclusion="")
    def test_linux_red_or_running_refused(self):
        self.refused(self.mac("queued", "", ()), linux=self.job("ci-checks", conclusion="failure"))
        self.refused(self.mac("queued", "", ()), linux=self.job("ci-checks", "in_progress", ""))
    def test_missing_job_refused(self):
        for name in ("ci-checks", "desktop-compile (windows", "desktop-compile (macos"):
            self.refused(self.mac("queued", "", ()), drop=name)

class Names(unittest.TestCase):
    def test_asset_names(self):
        self.assertEqual(ra.asset_name("0.15.0", "Windows-x64", ".msi"), "3MF-Katalog-Manager-0.15.0-Windows-x64.msi")
        self.assertEqual(ra.asset_name("0.15.0", "macOS-universal", ".app.tar.gz"), "3MF-Katalog-Manager-0.15.0-macOS-universal.app.tar.gz")

class Rename(unittest.TestCase):
    def test_copies_each_artifact_under_its_new_name(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as o:
            for art, ext, _ in ra.ARTIFACTS:
                d = pathlib.Path(a, art); d.mkdir()
                (d / f"whatever{ext}").write_bytes(b"x")
            ra.rename("0.15.0", a, o)
            names = sorted(p.name for p in pathlib.Path(o).iterdir())
            self.assertIn("3MF-Katalog-Manager-0.15.0-Linux-x86_64.AppImage", names)
            self.assertEqual(len(names), len(ra.ARTIFACTS))
            self.assertFalse(any("-STEP" in name for name in names))
    def test_missing_artifact_fails(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as o:
            with self.assertRaises(SystemExit):
                ra.rename("0.15.0", a, o)

class LatestJson(unittest.TestCase):
    def test_identical_manifests_with_signatures(self):
        with tempfile.TemporaryDirectory() as o:
            for plat, ext in (("Windows-x64", ".msi"), ("macOS-universal", ".app.tar.gz"), ("Linux-x86_64", ".AppImage")):
                n = ra.asset_name("0.15.0", plat, ext)
                pathlib.Path(o, n).write_bytes(b"x")
                pathlib.Path(o, n + ".sig").write_text(f"SIG-{n}")
            ra.latest_json("0.15.0", o, now=datetime.datetime(2026, 10, 3, 12, 0, tzinfo=datetime.timezone.utc))
            plain = json.loads(pathlib.Path(o, "latest.json").read_text())
            step = json.loads(pathlib.Path(o, "latest-step.json").read_text())
            self.assertEqual(plain["version"], "0.15.0")
            self.assertEqual(plain["pub_date"], "2026-10-03T12:00:00Z")
            self.assertEqual(plain["notes"], "https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/v0.15.0")
            self.assertEqual(set(plain["platforms"]), {"windows-x86_64", "darwin-x86_64", "darwin-aarch64", "linux-x86_64"})
            w = plain["platforms"]["windows-x86_64"]
            self.assertEqual(w["url"], "https://github.com/Bexxs75/3mf-katalog-manager/releases/download/v0.15.0/3MF-Katalog-Manager-0.15.0-Windows-x64.msi")
            self.assertEqual(w["signature"], "SIG-3MF-Katalog-Manager-0.15.0-Windows-x64.msi")
            self.assertEqual(plain["platforms"]["darwin-aarch64"], plain["platforms"]["darwin-x86_64"])
            self.assertEqual(plain, step)
            self.assertEqual(pathlib.Path(o, "latest.json").read_bytes(), pathlib.Path(o, "latest-step.json").read_bytes())
            self.assertFalse(any("-STEP" in p.name for p in pathlib.Path(o).iterdir()))
    def test_missing_signature_fails(self):
        with tempfile.TemporaryDirectory() as o:
            for platform, ext in set(ra.UPDATE_TARGETS.values()):
                name = ra.asset_name("0.16.0", platform, ext)
                pathlib.Path(o, name).write_bytes(b"x")
                pathlib.Path(o, name + ".sig").write_text("SIG")
            pathlib.Path(o, "3MF-Katalog-Manager-0.16.0-Linux-x86_64.AppImage.sig").unlink()
            with self.assertRaises(SystemExit):
                ra.latest_json("0.16.0", o)
            self.assertFalse(pathlib.Path(o, "latest.json").exists())

def write_tree(r, version="0.15.0", notes_langs=("de", "en", "es", "fr"), changelog=True, notes=True):
    """A minimal checkout with every place that carries the version."""
    r = pathlib.Path(r)
    (r / "src-tauri").mkdir(); (r / "crates/katalog-core").mkdir(parents=True); (r / "src/lib").mkdir(parents=True)
    (r / "src-tauri/Cargo.toml").write_text(f'[package]\nname = "x"\nversion = "{version}"\n\n[dependencies]\nfoo = {{ version = "1" }}\n')
    (r / "crates/katalog-core/Cargo.toml").write_text(f'[package]\nname = "core"\nversion = "{version}"\n')
    (r / "src-tauri/tauri.conf.json").write_text(json.dumps({"version": version}))
    (r / "package.json").write_text(json.dumps({"version": version}))
    (r / "package-lock.json").write_text(json.dumps({"version": version, "packages": {"": {"version": version}}}))
    (r / "Cargo.lock").write_text(f'[[package]]\nname = "foo"\nversion = "1.0.0"\n\n[[package]]\nname = "x"\nversion = "{version}"\n\n[[package]]\nname = "core"\nversion = "{version}"\n')
    if changelog:
        (r / "CHANGELOG.md").write_text(f"# Changelog\n\n## [Unreleased]\n\n## [{version}] - 2026-01-01\n- x\n")
    if notes:
        langs = "".join(f'      "{l}": {{ "new": [] }},\n' for l in notes_langs)
        (r / "src/lib/releaseNotes.ts").write_text(
            f'export const releaseNotes = {{\n  "{version}": {{\n    "date": "2026-01-01",\n    "notes": {{\n{langs}    }}\n  }},\n  "0.14.0": {{\n    "notes": {{\n      "de": {{}}, "en": {{}}, "es": {{}}, "fr": {{}}\n    }}\n  }},\n}};\n')

class Version(unittest.TestCase):
    def test_reads_versions(self):
        with tempfile.TemporaryDirectory() as r:
            write_tree(r)
            ra.check_version("0.15.0", r)
            with self.assertRaises(SystemExit):
                ra.check_version("0.15.1", r)

    def test_every_version_place_is_checked(self):
        # One stale file at a time must fail the check.
        stale = {
            "src-tauri/Cargo.toml": ('version = "0.15.0"', 'version = "0.14.0"'),
            "crates/katalog-core/Cargo.toml": ('version = "0.15.0"', 'version = "0.14.0"'),
            "src-tauri/tauri.conf.json": ('0.15.0', '0.14.0'),
            "package.json": ('0.15.0', '0.14.0'),
            "package-lock.json": ('"version": "0.15.0", "packages"', '"version": "0.14.0", "packages"'),
            "Cargo.lock": ('name = "core"\nversion = "0.15.0"', 'name = "core"\nversion = "0.14.0"'),
        }
        for rel, (a, b) in stale.items():
            with self.subTest(file=rel), tempfile.TemporaryDirectory() as t:
                write_tree(t)
                f = pathlib.Path(t, rel); f.write_text(f.read_text().replace(a, b, 1))
                self.assertNotEqual(f.read_text(), "")
                with self.assertRaises(SystemExit):
                    ra.check_version("0.15.0", t)

    def test_npm_lock_package_entry_is_checked(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            pathlib.Path(t, "package-lock.json").write_text(json.dumps({"version": "0.15.0", "packages": {"": {"version": "0.14.0"}}}))
            with self.assertRaises(SystemExit):
                ra.check_version("0.15.0", t)

    def test_missing_file_fails(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            pathlib.Path(t, "package-lock.json").unlink()
            with self.assertRaises(SystemExit):
                ra.check_version("0.15.0", t)

class ReleaseTexts(unittest.TestCase):
    def test_complete_texts_pass(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            ra.check_release_texts("0.15.0", t)

    def test_changelog_section_missing_fails(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t, changelog=False)
            pathlib.Path(t, "CHANGELOG.md").write_text("# Changelog\n\n## [Unreleased]\n\n## [0.14.0] - 2026-01-01\n")
            with self.assertRaises(SystemExit):
                ra.check_release_texts("0.15.0", t)

    def test_release_notes_entry_missing_fails(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            # 0.14.0 has an entry, 0.16.0 does not (the changelog alone is not enough).
            pathlib.Path(t, "CHANGELOG.md").write_text("## [0.16.0] - 2026-01-01\n")
            with self.assertRaises(SystemExit):
                ra.check_release_texts("0.16.0", t)

    def test_each_language_is_required(self):
        for lang in ("de", "en", "es", "fr"):
            with self.subTest(lang=lang), tempfile.TemporaryDirectory() as t:
                write_tree(t, notes_langs=tuple(l for l in ("de", "en", "es", "fr") if l != lang))
                with self.assertRaises(SystemExit):
                    ra.check_release_texts("0.15.0", t)

    def test_language_of_another_version_does_not_count(self):
        # The older entry has all four languages; the new one only de: must still fail.
        with tempfile.TemporaryDirectory() as t:
            write_tree(t, notes_langs=("de",))
            with self.assertRaises(SystemExit):
                ra.check_release_texts("0.15.0", t)

    def test_pre_release_checks_the_base_version(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            ra.check_release_texts("0.15.0-6", t)

    def test_pre_release_still_fails_without_base_texts(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            with self.assertRaises(SystemExit):
                ra.check_release_texts("0.16.0-2", t)

    def test_cli_command(self):
        with tempfile.TemporaryDirectory() as t:
            write_tree(t)
            ra.main(["check-release-texts", "0.15.0", t])

class Preview(unittest.TestCase):
    def test_preview_names(self):
        self.assertEqual(ra.asset_name("0.15.0-2", "Windows-x64", ".msi", preview=True),
                         "3MF-Katalog-Manager-Preview-0.15.0-2-Windows-x64.msi")

    def _files(self, d, version, preview):
        for plat, ext in (("Windows-x64", ".msi"), ("macOS-universal", ".app.tar.gz"), ("Linux-x86_64", ".AppImage")):
            n = ra.asset_name(version, plat, ext, preview=preview)
            (d / n).write_text("x"); (d / (n + ".sig")).write_text("SIG-" + n)

    def test_preview_manifest_urls_and_names(self):
        with tempfile.TemporaryDirectory() as t:
            d = pathlib.Path(t); self._files(d, "0.15.0-2", True)
            ra.latest_json("0.15.0-2", d, now=datetime.datetime(2026, 10, 3, tzinfo=datetime.timezone.utc), preview=True)
            m = json.loads((d / "latest-preview.json").read_text())
            self.assertEqual((d / "latest-preview.json").read_bytes(), (d / "latest-preview-step.json").read_bytes())
            self.assertEqual(m["notes"], "https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/preview")
            self.assertEqual(m["platforms"]["linux-x86_64"]["url"],
                "https://github.com/Bexxs75/3mf-katalog-manager/releases/download/preview/3MF-Katalog-Manager-Preview-0.15.0-2-Linux-x86_64.AppImage")
            self.assertFalse((d / "latest.json").exists())

    def test_missing_package_with_signature_fails(self):
        with tempfile.TemporaryDirectory() as t:
            d = pathlib.Path(t)
            self._files(d, "0.16.0-1", True)
            next(d.glob("*.msi")).unlink()
            with self.assertRaises(SystemExit):
                ra.latest_json("0.16.0-1", d, preview=True)

    def test_check_preview(self):
        ra.check_preview("0.15.0-2")
        for bad in ("0.15.0", "0.15.0-rc.1", "v0.15.0-2", "0.15.0-01", "0.15.0-1\n", "256.0.0-1", "0.15.0-70000"):
            with self.assertRaises(SystemExit): ra.check_preview(bad)
        with tempfile.TemporaryDirectory() as t:
            p = pathlib.Path(t, "latest-preview.json"); p.write_text(json.dumps({"version": "0.15.0-3"}))
            with self.assertRaises(SystemExit): ra.check_preview("0.15.0-2", p)
            ra.check_preview("0.15.0-3", p)   # rebuilding the same version is allowed
            ra.check_preview("0.15.1-1", p)
            self.assertLess(ra.version_key("0.15.0-10"), ra.version_key("0.15.1-1"))
            self.assertLess(ra.version_key("0.15.0-2"), ra.version_key("0.15.0-10"))

    def test_check_preview_manifest_edge_cases(self):
        with tempfile.TemporaryDirectory() as t:
            p = pathlib.Path(t, "latest-preview.json")
            p.write_text("")
            ra.check_preview("0.15.0-2", p)   # empty file = nothing published yet
            for broken in ("<html>404</html>", json.dumps({"pub_date": "x"}), json.dumps({"version": "abc"})):
                p.write_text(broken)
                with self.assertRaises(SystemExit): ra.check_preview("0.15.0-2", p)

    def test_each_old_preview_manifest_prevents_a_downgrade(self):
        with tempfile.TemporaryDirectory() as t:
            for name in ("latest-preview.json", "latest-preview-step.json"):
                path = pathlib.Path(t, name)
                path.write_text(json.dumps({"version": "0.16.0-3"}))
                with self.assertRaises(SystemExit):
                    ra.check_preview("0.16.0-2", path)
                ra.check_preview("0.16.0-3", path)

    def test_unknown_option_fails(self):
        with self.assertRaises(SystemExit): ra.main(["rename", "--foo", "0.15.0", "a", "b"])

    def test_set_version_updates_workspace_crates(self):
        with tempfile.TemporaryDirectory() as t:
            r = pathlib.Path(t); (r / "src-tauri").mkdir(); (r / "crates/katalog-core").mkdir(parents=True)
            (r / "src-tauri/Cargo.toml").write_text('[package]\nname = "mf-katalog-manager"\nversion = "0.14.0"\n', encoding="utf-8")
            (r / "src-tauri/tauri.conf.json").write_text(json.dumps({"version": "0.14.0"}), encoding="utf-8")
            (r / "package.json").write_text(json.dumps({"version": "0.14.0"}), encoding="utf-8")
            (r / "crates/katalog-core/Cargo.toml").write_text('[package]\nname = "katalog-core"\nversion = "0.14.0"\n\n[dependencies]\nserde = { version = "1" }\n', encoding="utf-8")
            (r / "Cargo.lock").write_text('[[package]]\nname = "katalog-core"\nversion = "0.14.0"\n\n[[package]]\nname = "mf-katalog-manager"\nversion = "0.14.0"\n', encoding="utf-8")
            ra.set_version("0.15.0-2", r)
            self.assertIn('version = "0.15.0-2"', (r / "crates/katalog-core/Cargo.toml").read_text(encoding="utf-8"))
            self.assertIn('serde = { version = "1" }', (r / "crates/katalog-core/Cargo.toml").read_text(encoding="utf-8"))
            lock = (r / "Cargo.lock").read_text(encoding="utf-8")
            self.assertIn('name = "katalog-core"\nversion = "0.15.0-2"', lock)
            self.assertIn('name = "mf-katalog-manager"\nversion = "0.15.0-2"', lock)

    def test_set_version(self):
        with tempfile.TemporaryDirectory() as t:
            r = pathlib.Path(t); (r / "src-tauri").mkdir()
            (r / "src-tauri/Cargo.toml").write_text('[package]\nname = "mf-katalog-manager"\nversion = "0.14.0"\n\n[dependencies]\nserde = { version = "1" }\n', encoding="utf-8")
            (r / "src-tauri/tauri.conf.json").write_text(
                json.dumps({"productName": "3MF Katalog Manager – Prüfung", "version": "0.14.0"}, indent=2, ensure_ascii=False),
                encoding="utf-8",
            )
            (r / "package.json").write_text(json.dumps({"name": "mf-katalog-manager", "version": "0.14.0"}, indent=2), encoding="utf-8")
            (r / "Cargo.lock").write_text('[[package]]\nname = "serde"\nversion = "1.0.0"\n\n[[package]]\nname = "mf-katalog-manager"\nversion = "0.14.0"\n', encoding="utf-8")
            (r / "package-lock.json").write_text(json.dumps({"version": "0.14.0", "packages": {"": {"version": "0.14.0"}, "node_modules/a": {"version": "0.14.0"}}}), encoding="utf-8")
            ra.set_version("0.15.0-2", r)
            ra.check_version("0.15.0-2", r)
            npm_lock = json.loads((r / "package-lock.json").read_text(encoding="utf-8"))
            self.assertEqual(npm_lock["packages"]["node_modules/a"]["version"], "0.14.0")
            self.assertEqual(json.loads((r / "package.json").read_text(encoding="utf-8"))["version"], "0.15.0-2")
            lock = (r / "Cargo.lock").read_text(encoding="utf-8")
            self.assertIn('name = "mf-katalog-manager"\nversion = "0.15.0-2"', lock)
            self.assertIn('name = "serde"\nversion = "1.0.0"', lock)
            self.assertIn('serde = { version = "1" }', (r / "src-tauri/Cargo.toml").read_text(encoding="utf-8"))
            # ensure_ascii=False: the umlaut/en dash stay literal UTF-8, not \uXXXX escapes.
            conf_text = (r / "src-tauri/tauri.conf.json").read_text(encoding="utf-8")
            self.assertIn("3MF Katalog Manager – Prüfung", conf_text)
            self.assertNotIn("\\u", conf_text)


class RcManifest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = pathlib.Path(self.temp.name)
        self.source = self.root / 'latest.json'
        self.release = self.root / 'release.json'
        self.output = self.root / 'latest-rc.json'
        self.current = self.root / 'current.json'
        self.manifest, self.metadata = self.fixture('0.16.0-2')

    def fixture(self, version):
        platforms = {}
        for key, (platform, ext) in ra.UPDATE_TARGETS.items():
            url = f'https://github.com/{ra.REPO}/releases/download/v{version}/{ra.asset_name(version, platform, ext)}'
            platforms[key] = {'url': url, 'signature': 'signed'}
        manifest = {'version': version, 'platforms': platforms, 'notes': 'unchanged'}
        metadata = {'tag_name': 'v' + version, 'draft': False,
                    'assets': [{'browser_download_url': p['url'], 'state': 'uploaded'} for p in platforms.values()]}
        return manifest, metadata

    def run_copy(self, current=None, tag='v0.16.0-2'):
        self.source.write_text(json.dumps(self.manifest))
        self.release.write_text(json.dumps(self.metadata))
        args = ['rc-manifest', tag, str(self.source), str(self.release), str(self.output)]
        if current is not None:
            self.current.write_text(json.dumps({'version': current}))
            args.append(str(self.current))
        ra.main(args)

    def test_first_run_copies_bytes(self):
        self.run_copy()
        self.assertEqual(self.source.read_bytes(), self.output.read_bytes())

    def test_numeric_order_and_stable(self):
        versions = ['0.15.4', '0.16.0-2', '0.16.0-10', '0.16.0', '0.16.1-1']
        self.assertEqual(sorted(reversed(versions), key=ra.rc_version_key), versions)

    def test_equal_and_newer_rc_allowed(self):
        for current in ['0.16.0-1', '0.16.0-2', '0.15.4']:
            self.run_copy(current)

    def test_downgrade_preserves_output(self):
        for current in ['0.16.0-10', '0.16.0', '0.17.0-1']:
            self.output.write_text('keep')
            with self.assertRaises(SystemExit):
                self.run_copy(current)
            self.assertEqual(self.output.read_text(), 'keep')

    def test_stable_after_rc(self):
        self.manifest, self.metadata = self.fixture('0.16.0')
        self.run_copy('0.16.0-10', 'v0.16.0')

    def test_lower_stable_hotfix_rejected(self):
        self.manifest, self.metadata = self.fixture('0.15.4')
        with self.assertRaises(SystemExit):
            self.run_copy('0.16.0-2', 'v0.15.4')
        self.assertFalse(self.output.exists())

    def test_invalid_signature(self):
        for sig in [None, '', '  ', 42]:
            self.manifest['platforms']['linux-x86_64']['signature'] = sig
            with self.assertRaises(SystemExit):
                self.run_copy()
        del self.manifest['platforms']['linux-x86_64']['signature']
        with self.assertRaises(SystemExit):
            self.run_copy()

    def test_wrong_url_or_nonexistent_asset(self):
        for url in ['https://example.org/pkg',
                    f'https://github.com/{ra.REPO}/releases/download/v0.16.0-1/pkg',
                    f'https://github.com/{ra.REPO}/releases/download/v0.16.0-2/missing']:
            self.manifest['platforms']['linux-x86_64']['url'] = url
            with self.assertRaises(SystemExit):
                self.run_copy()

    def test_missing_platform(self):
        del self.manifest['platforms']['linux-x86_64']
        with self.assertRaises(SystemExit):
            self.run_copy()

    def test_invalid_release(self):
        for field, value in [('draft', True), ('tag_name', 'preview'), ('assets', [])]:
            self.manifest, self.metadata = self.fixture('0.16.0-2')
            self.metadata[field] = value
            with self.assertRaises(SystemExit):
                self.run_copy()

    def test_version_must_match_tag(self):
        self.manifest['version'] = '0.16.0-3'
        with self.assertRaises(SystemExit):
            self.run_copy()

    def test_invalid_tags_and_versions(self):
        for tag in ['preview', 'rc', 'v0.16.0-2\n', 'v0.16.0;echo x', 'v0.16.0-rc.1', 'v00.16.0', 'v0.16.0-02']:
            with self.assertRaises(SystemExit):
                self.run_copy(tag=tag)

    def test_unreadable_current_is_not_first_run(self):
        self.run_copy()
        for content in ['', '{}', 'null', '{"version": "invalid"}']:
            self.current.write_text(content)
            with self.assertRaises(SystemExit):
                ra.rc_manifest('v0.16.0-2', self.source, self.release, self.output, self.current)
        self.current.unlink()
        with self.assertRaises(SystemExit):
            ra.rc_manifest('v0.16.0-2', self.source, self.release, self.output, self.current)

class Nsis(unittest.TestCase):
    """The NSIS installer is an addition: without it everything behaves as before."""
    NSIS_KEYS = {"windows-x86_64-msi", "windows-x86_64-nsis"}

    def packages(self, out, version, nsis, preview=False, sig=True):
        names = [ra.asset_name(version, p, e, preview=preview) for p, e in set(ra.UPDATE_TARGETS.values())]
        if nsis:
            names.append(ra.asset_name(version, ra.NSIS_ARTIFACT[2], ra.NSIS_ARTIFACT[1], preview=preview))
        for n in names:
            pathlib.Path(out, n).write_bytes(b"x")
            if sig:
                pathlib.Path(out, n + ".sig").write_text(f"SIG-{n}")

    def test_name_of_the_setup_file(self):
        self.assertEqual(ra.asset_name("0.18.0-1", "Windows-x64-Setup", ".exe"), "3MF-Katalog-Manager-0.18.0-1-Windows-x64-Setup.exe")
        self.assertEqual(ra.asset_name("0.18.0-1", "Windows-x64-Setup", ".exe", preview=True), "3MF-Katalog-Manager-Preview-0.18.0-1-Windows-x64-Setup.exe")

    def test_rename_takes_the_installer_along_when_present(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as o:
            for art, ext, _ in ra.ARTIFACTS + [ra.NSIS_ARTIFACT]:
                d = pathlib.Path(a, art); d.mkdir()
                (d / f"x{ext}").write_bytes(b"x")
            ra.rename("0.18.0-1", a, o, require_nsis=True)
            names = {p.name for p in pathlib.Path(o).iterdir()}
            self.assertIn("3MF-Katalog-Manager-0.18.0-1-Windows-x64-Setup.exe", names)
            self.assertIn("3MF-Katalog-Manager-0.18.0-1-Windows-x64.msi", names)
            self.assertEqual(len(names), len(ra.ARTIFACTS) + 1)

    def test_rename_without_installer_is_unchanged_unless_required(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as o:
            for art, ext, _ in ra.ARTIFACTS:
                d = pathlib.Path(a, art); d.mkdir()
                (d / f"x{ext}").write_bytes(b"x")
            ra.rename("0.18.0", a, o)
            self.assertEqual(len(list(pathlib.Path(o).iterdir())), len(ra.ARTIFACTS))
            with self.assertRaises(SystemExit):
                ra.rename("0.18.0", a, o, require_nsis=True)

    def test_rename_two_exe_files_fail(self):
        with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as o:
            for art, ext, _ in ra.ARTIFACTS + [ra.NSIS_ARTIFACT]:
                d = pathlib.Path(a, art); d.mkdir()
                (d / f"x{ext}").write_bytes(b"x")
            (pathlib.Path(a, ra.NSIS_ARTIFACT[0]) / "y.exe").write_bytes(b"x")
            with self.assertRaises(SystemExit):
                ra.rename("0.18.0-1", a, o)

    def test_manifest_without_installer_has_the_four_old_keys(self):
        with tempfile.TemporaryDirectory() as o:
            self.packages(o, "0.18.0", nsis=False)
            ra.latest_json("0.18.0", o)
            platforms = json.loads(pathlib.Path(o, "latest.json").read_text())["platforms"]
            self.assertEqual(set(platforms), set(ra.UPDATE_TARGETS))

    def test_manifest_with_installer_adds_msi_and_nsis_keys(self):
        for preview in (False, True):
            with tempfile.TemporaryDirectory() as o:
                self.packages(o, "0.18.0-1", nsis=True, preview=preview)
                ra.latest_json("0.18.0-1", o, preview=preview, require_nsis=True)
                f = "latest-preview.json" if preview else "latest.json"
                platforms = json.loads(pathlib.Path(o, f).read_text())["platforms"]
                self.assertEqual(set(platforms), set(ra.UPDATE_TARGETS) | self.NSIS_KEYS)
                # The MSI keys keep pointing at the one MSI, the NSIS key at the setup file.
                self.assertEqual(platforms["windows-x86_64-msi"], platforms["windows-x86_64"])
                self.assertTrue(platforms["windows-x86_64-nsis"]["url"].endswith("-Windows-x64-Setup.exe"))
                self.assertEqual(platforms["windows-x86_64-nsis"]["signature"], "SIG-" + platforms["windows-x86_64-nsis"]["url"].rsplit("/", 1)[1])

    def test_required_installer_missing_or_unsigned_fails(self):
        with tempfile.TemporaryDirectory() as o:
            self.packages(o, "0.18.0-1", nsis=False)
            with self.assertRaises(SystemExit):
                ra.latest_json("0.18.0-1", o, require_nsis=True)
            self.assertFalse(pathlib.Path(o, "latest.json").exists())
        with tempfile.TemporaryDirectory() as o:
            self.packages(o, "0.18.0-1", nsis=True)
            pathlib.Path(o, "3MF-Katalog-Manager-0.18.0-1-Windows-x64-Setup.exe.sig").unlink()
            with self.assertRaises(SystemExit):
                ra.latest_json("0.18.0-1", o)

    def test_cli_flag(self):
        with tempfile.TemporaryDirectory() as o:
            self.packages(o, "0.18.0-1", nsis=True)
            ra.main(["latest-json", "0.18.0-1", o, "--require-nsis"])
            self.assertIn("windows-x86_64-nsis", json.loads(pathlib.Path(o, "latest.json").read_text())["platforms"])

    def test_rc_manifest_accepts_old_and_new_manifests(self):
        for with_nsis in (False, True):
            with tempfile.TemporaryDirectory() as r:
                root = pathlib.Path(r)
                version = "0.18.0-1"
                prefix = f"https://github.com/{ra.REPO}/releases/download/v{version}/"
                targets = dict(ra.UPDATE_TARGETS)
                if with_nsis:
                    targets.update(ra.OPTIONAL_TARGETS)
                platforms = {k: {"url": prefix + ra.asset_name(version, p, e), "signature": "s"} for k, (p, e) in targets.items()}
                (root / "m.json").write_text(json.dumps({"version": version, "platforms": platforms}))
                (root / "r.json").write_text(json.dumps({"tag_name": "v" + version, "draft": False, "assets": [
                    {"browser_download_url": p["url"], "state": "uploaded"} for p in platforms.values()]}))
                ra.rc_manifest("v" + version, root / "m.json", root / "r.json", root / "out.json")
                self.assertEqual((root / "m.json").read_bytes(), (root / "out.json").read_bytes())
                if with_nsis:  # an extra key is held to the same URL rule
                    platforms["windows-x86_64-nsis"]["url"] = prefix + "missing.exe"
                    (root / "m.json").write_text(json.dumps({"version": version, "platforms": platforms}))
                    with self.assertRaises(SystemExit):
                        ra.rc_manifest("v" + version, root / "m.json", root / "r.json", root / "out2.json")

class SplitterAddon(unittest.TestCase):
    def package(self, version, platform, out, root, binary_name="mf-splitter-engine"):
        binary = pathlib.Path(root, binary_name)
        binary.write_bytes(b"binary-bytes")
        pathlib.Path(root, "LICENSE").write_text("license text")
        ra.splitter_package(version, platform, binary, out, root=root)
        return pathlib.Path(out, f"mf-splitter-engine-{version}-{platform}.zip")

    def test_package_content_and_mode(self):
        import zipfile
        with tempfile.TemporaryDirectory() as r, tempfile.TemporaryDirectory() as o:
            z = self.package("0.19.0", "windows-x86_64", o, r, "mf-splitter-engine.exe")
            with zipfile.ZipFile(z) as zf:
                self.assertEqual(zf.namelist(), ["LICENSE", "addon.json", "mf-splitter-engine.exe"])
                meta = json.loads(zf.read("addon.json"))
                self.assertEqual(meta, {"name": "mf-splitter-engine", "version": "0.19.0", "platform": "windows-x86_64", "binary": "mf-splitter-engine.exe"})
                self.assertTrue(zf.read("addon.json").endswith(b"\n"))
                self.assertEqual((zf.getinfo("mf-splitter-engine.exe").external_attr >> 16) & 0o777, 0o755)
                self.assertEqual(zf.read("mf-splitter-engine.exe"), b"binary-bytes")

    def test_package_is_deterministic(self):
        with tempfile.TemporaryDirectory() as r, tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
            first = self.package("0.19.0", "linux-x86_64", a, r).read_bytes()
            second = self.package("0.19.0", "linux-x86_64", b, r).read_bytes()
            self.assertEqual(first, second)

    def test_package_rejects_bad_platform_and_version(self):
        with tempfile.TemporaryDirectory() as r, tempfile.TemporaryDirectory() as o:
            with self.assertRaises(SystemExit): self.package("0.19.0", "linux-arm64", o, r)
            with self.assertRaises(SystemExit): self.package("v0.19.0", "linux-x86_64", o, r)

    def sign_all(self, dist, version, skip=None, empty=None):
        for p in ra.SPLITTER_PLATFORMS:
            name = f"mf-splitter-engine-{version}-{p}.zip"
            if p != skip:
                pathlib.Path(dist, name).write_bytes(b"zip-" + p.encode())
                if p != empty:
                    pathlib.Path(dist, name + ".sig").write_text(f"SIG-{p}\n")
                else:
                    pathlib.Path(dist, name + ".sig").write_text("\n")

    def test_manifest(self):
        import hashlib
        with tempfile.TemporaryDirectory() as d:
            self.sign_all(d, "0.19.0")
            ra.main(["splitter-manifest", "0.19.0", d])
            m = json.loads(pathlib.Path(d, "mf-splitter-engine-0.19.0.json").read_text())
            self.assertEqual(m["name"], "mf-splitter-engine")
            self.assertEqual(m["version"], "0.19.0")
            self.assertEqual(set(m["platforms"]), set(ra.SPLITTER_PLATFORMS))
            e = m["platforms"]["macos-universal"]
            self.assertEqual(e["file"], "mf-splitter-engine-0.19.0-macos-universal.zip")
            self.assertEqual(e["size"], len(b"zip-macos-universal"))
            self.assertEqual(e["sha256"], hashlib.sha256(b"zip-macos-universal").hexdigest())
            self.assertEqual(e["signature"], "SIG-macos-universal")

    def test_manifest_fails_on_missing_platform_or_signature(self):
        for kwargs in ({"skip": "linux-x86_64"}, {"empty": "windows-x86_64"}):
            with tempfile.TemporaryDirectory() as d:
                self.sign_all(d, "0.19.0", **kwargs)
                with self.assertRaises(SystemExit): ra.splitter_manifest("0.19.0", d)
        with tempfile.TemporaryDirectory() as d:
            self.sign_all(d, "0.19.0")
            pathlib.Path(d, "mf-splitter-engine-0.19.0-linux-x86_64.zip.sig").unlink()
            with self.assertRaises(SystemExit): ra.splitter_manifest("0.19.0", d)

if __name__ == "__main__":
    unittest.main()
