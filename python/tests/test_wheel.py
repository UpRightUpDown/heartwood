"""Builds the wheel with the library of this run, and installs it into an empty directory."""

import base64
import hashlib
import os
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from heartwood._library import library

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "build_wheel"))
import heartwood_wheel  # noqa: E402

PROGRAM = """
import heartwood as hw
part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
part.check()
print(round(part.volume, 6), hw.__file__)
"""


class Wheel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.dir.cleanup)
        with patch.dict(os.environ, HEARTWOOD_LIBRARY=library.path):
            cls.name = heartwood_wheel.build_wheel(cls.dir.name)
        cls.path = Path(cls.dir.name, cls.name)

    def test_the_name_says_which_system_it_is_for(self):
        self.assertRegex(self.name, r"^heartwood-0\.1\.0-py3-none-(manylinux|linux|macosx|win)\w+\.whl$")

    def test_the_record_lists_every_file_with_its_hash(self):
        with zipfile.ZipFile(self.path) as z:
            names = z.namelist()
            [record] = [n for n in names if n.endswith("RECORD")]
            lines = [line.split(",") for line in z.read(record).decode().splitlines()]
            self.assertEqual([line[0] for line in lines], names)
            for name, digest, size in lines[:-1]:
                data = z.read(name)
                hashed = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).decode()
                self.assertEqual((digest, size), ("sha256=" + hashed.rstrip("="), str(len(data))))
        sources = {f"heartwood/{p.name}" for p in (ROOT / "heartwood").glob("*.py")}
        self.assertLessEqual(sources | {"heartwood/py.typed"}, set(names))
        self.assertIn(f"heartwood/{heartwood_wheel.LIBRARY}", names)

    def test_pip_installs_it_and_it_works_without_the_project(self):
        pip = [sys.executable, "-m", "pip"]
        if subprocess.run([*pip, "--version"], capture_output=True).returncode:
            self.skipTest("no pip found")
        with tempfile.TemporaryDirectory() as place:
            install = ["install", "--no-index", "--no-deps", "--target", place, str(self.path)]
            done = subprocess.run([*pip, *install], capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)
            env = {k: v for k, v in os.environ.items() if k != "HEARTWOOD_LIBRARY"}
            env["PYTHONPATH"] = place
            command = [sys.executable, "-W", "error", "-c", PROGRAM]
            out = subprocess.run(command, capture_output=True, text=True, env=env, cwd=place)
            self.assertEqual(out.returncode, 0, out.stderr)
            volume, file = out.stdout.split(maxsplit=1)
            self.assertEqual(float(volume), 937.168147)
            self.assertTrue(Path(file.strip()).resolve().is_relative_to(Path(place).resolve()))

    def test_the_editable_wheel_leads_to_this_directory(self):
        with tempfile.TemporaryDirectory() as place:
            name = heartwood_wheel.build_editable(place)
            with zipfile.ZipFile(Path(place, name)) as z:
                self.assertEqual(z.read("heartwood.pth").decode().strip(), str(ROOT))

    def test_the_version_is_that_of_the_project(self):
        manifest = (ROOT.parent / "Cargo.toml").read_text("utf8")
        found = re.search(r'^version = "(.*)"', manifest, re.M)
        assert found
        self.assertIn(f"-{found[1]}-", self.name)


if __name__ == "__main__":
    unittest.main()
