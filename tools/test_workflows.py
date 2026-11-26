"""Guards for workflow settings that only misbehave in a real release run."""
import pathlib, re, unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent

class E2eConcurrency(unittest.TestCase):
    def setUp(self):
        self.text = (ROOT / ".github/workflows/e2e.yml").read_text(encoding="utf-8")

    def test_called_run_is_never_cancelled(self):
        # e2e.yml is also called by release.yml and preview.yml; there github.workflow
        # is the caller's name. cancel-in-progress must depend on it, and the group of a
        # called run must be unique (run id), or a second dispatch cancels the release E2E.
        cancel = re.search(r"^\s*cancel-in-progress:\s*(.+)$", self.text, re.M).group(1)
        group = re.search(r"^\s*group:\s*(.+)$", self.text, re.M).group(1)
        name = re.search(r"^name:\s*(.+)$", self.text, re.M).group(1).strip()
        self.assertNotEqual(cancel.strip(), "true")
        self.assertIn("github.workflow", cancel)
        self.assertIn(name, cancel)
        self.assertIn("github.run_id", group)

class DockerWebPublish(unittest.TestCase):
    def test_publish_jobs_are_serialised_and_never_cancelled(self):
        text = (ROOT / ".github/workflows/docker-web.yml").read_text(encoding="utf-8")
        job = text[text.index("\n  publish:"):]
        self.assertRegex(job, r"concurrency:\s*\n\s+group:\s*docker-web-publish\s*\n\s+cancel-in-progress:\s*false")
        # The latest decision sits in the same job as the push, after the serialisation.
        self.assertLess(job.index("HIGHEST="), job.index("docker push"))

class SplitterEngine(unittest.TestCase):
    def test_release_builds_and_signs_the_add_on(self):
        text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertRegex(text, r"(?m)^  splitter-engine:\n\s+needs: verify\n\s+uses: \./\.github/workflows/build-splitter-engine\.yml")
        needs = re.search(r"(?ms)^  assemble:\n\s+needs: \[([^\]]*)\]", text).group(1)
        self.assertIn("splitter-engine", [n.strip() for n in needs.split(",")])
        loop = re.search(r"for f in (.*); do", text).group(1)
        self.assertIn("dist/mf-splitter-engine-*.zip", loop)
        # The manifest needs the signatures and must be part of the checksums.
        self.assertLess(text.index("signer sign"), text.index("splitter-manifest"))
        self.assertLess(text.index("splitter-manifest"), text.index("sha256sum"))

    def test_build_workflow_platforms_and_timeouts(self):
        text = (ROOT / ".github/workflows/build-splitter-engine.yml").read_text(encoding="utf-8")
        for key in ("linux-x86_64", "windows-x86_64", "macos-universal"):
            self.assertIn(key, text)
        jobs = text[text.index("\njobs:"):]
        blocks = re.split(r"(?m)^  (?=[a-z][a-z0-9-]*:\s*$)", jobs)[1:]
        self.assertGreaterEqual(len(blocks), 4)
        for block in blocks:
            self.assertIn("timeout-minutes:", block, block.splitlines()[0])
        mac = next(b for b in blocks if b.startswith("build-macos"))
        self.assertLessEqual(int(re.search(r"timeout-minutes:\s*(\d+)", mac).group(1)), 35)

if __name__ == "__main__":
    unittest.main()
