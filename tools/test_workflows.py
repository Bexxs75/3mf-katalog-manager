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

class CiGateJobNames(unittest.TestCase):
    def test_ci_checks_has_the_jobs_the_release_gate_looks_for(self):
        # check_ci_run tells the jobs apart by name; a renamed or new job needs a look there.
        text = (ROOT / ".github/workflows/ci-checks.yml").read_text(encoding="utf-8")
        jobs = text[text.index("\njobs:"):]
        self.assertEqual(re.findall(r"^  ([\w-]+):$", jobs, re.M), ["ci-checks", "desktop-compile"])
        self.assertEqual(re.findall(r"- os: (\w+)-latest", jobs), ["windows", "macos"])

class SplitterEngine(unittest.TestCase):
    """The engine ships inside the app as a sidecar (E2): every build stages it, no add-on download."""

    def test_every_build_stages_the_engine_next_to_the_app(self):
        for name in ("build-linux", "build-windows-step", "build-macos-step"):
            text = (ROOT / f".github/workflows/{name}.yml").read_text(encoding="utf-8")
            self.assertIn("stage-splitter-engine", text, name)

    def test_release_has_no_separate_add_on_job(self):
        text = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertNotIn("build-splitter-engine", text)
        self.assertFalse((ROOT / ".github/workflows/build-splitter-engine.yml").exists())

if __name__ == "__main__":
    unittest.main()
