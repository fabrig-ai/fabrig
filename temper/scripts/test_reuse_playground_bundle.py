"""Run the assembly cache against a fake bundler, without building the playground."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


HELPER = Path(__file__).with_name("reuse-playground-bundle.py")
BUNDLER = '''#!/usr/bin/env python3
from pathlib import Path
import sys

root = Path(__file__).parent
with (root / "calls").open("a") as log:
    log.write("bundled\\n")
out = Path(sys.argv[-1])
directory = out / "0123456789abcdef"
directory.mkdir(parents=True)
if (root / "fail").exists():
    sys.exit(7)
(out / "index.html").write_text("playground")
(directory / "worker.js").write_text("worker")
print(directory)
'''


class ReuseTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(dir=HELPER.parents[2])
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.bundler = self.root / "bundler"
        self.bundler.write_text(BUNDLER)
        self.bundler.chmod(0o755)
        self.out = self.root / "assembled playground"
        self.worker = self.out / "0123456789abcdef/worker.js"
        self.headers = self.root / "headers"
        self.headers.write_text("{bundle}/*\n")
        self.module = self.root / "page.wasm"
        self.module.write_bytes(b"first module")
        self.assets = self.root / "assets"
        self.assets.mkdir()
        (self.assets / "asset.css").write_text("initial asset")

    def invoke(self):
        return subprocess.run([sys.executable, "-I", "-B", str(HELPER), str(self.out), str(self.headers),
                               str(self.bundler), "--module", str(self.module), "--prefix", "/bundle/",
                               "--files", str(self.assets)], capture_output=True, text=True)

    def built(self):
        result = self.invoke()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), str(self.worker.parent))
        return result

    def calls(self):
        return len((self.root / "calls").read_text().splitlines())

    def test_identical_preparation_uses_one_assembly(self):
        self.built()
        self.assertIn("Reusing assembled playground bundle", self.built().stderr)
        self.assertEqual(self.calls(), 1)
        self.assertEqual((self.out / "headers").read_text(), "/bundle/0123456789abcdef/*\n")

    def test_new_source_or_asset_invalidates_a_warm_bundle(self):
        self.built()
        self.module.write_bytes(b"second module")
        self.built()
        (self.assets / "asset.css").write_text("changed asset")
        self.built()
        self.assertEqual(self.calls(), 3)

    def test_missing_output_rebuilds_and_failed_rebuild_keeps_the_bundle(self):
        self.built()
        self.worker.unlink()
        self.built()
        self.assertEqual(self.worker.read_text(), "worker")
        self.headers.write_text("changed {bundle}\n")
        (self.root / "fail").touch()
        self.assertNotEqual(self.invoke().returncode, 0)
        self.assertEqual((self.out / "headers").read_text(), "/bundle/0123456789abcdef/*\n")
        self.assertEqual(self.worker.read_text(), "worker")


if __name__ == "__main__":
    unittest.main()
