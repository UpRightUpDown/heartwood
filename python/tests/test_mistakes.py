"""Wrong arguments give exceptions with the kernel's words, never a crash."""

import doctest
import inspect
import math
import os
import random
import re
import subprocess
import sys
import tempfile
import unittest
import warnings
from pathlib import Path

import heartwood as hw

ROOT = Path(__file__).resolve().parents[1]


class Mistakes(unittest.TestCase):
    def fails(self, kind, words, call):
        with self.assertRaises(kind) as caught:
            call()
        self.assertIsInstance(caught.exception, hw.HeartwoodError)
        self.assertRegex(str(caught.exception), words)

    def test_arguments(self):
        a = hw.block(1, 1, 1)
        self.fails(ValueError, "radius", lambda: hw.sphere(-1))
        self.fails(ValueError, "height", lambda: hw.cylinder(1, math.nan))
        self.fails(ValueError, "larger|beyond", lambda: a.translate(1e30, 0, 0))
        self.fails(ValueError, "direction", lambda: hw.Frame(z=(0, 0, 0)))
        self.fails(ValueError, "same way", lambda: hw.Frame(z=(0, 0, 1), x=(0, 0, 2)))
        self.fails(ValueError, "chord", lambda: a.mesh(chord=0))
        self.fails(hw.TooLargeError, "too fine", lambda: hw.sphere(1).mesh(chord=1e-12))
        self.fails(hw.TooLargeError, "million", lambda: hw.sphere(1).mesh(chord=1e-8))
        slanted = [[1, 1, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]
        self.fails(ValueError, "shear", lambda: a.transform(slanted))
        self.fails(ValueError, "tolerance", lambda: a.check(-1))
        self.fails(LookupError, "face", lambda: a.face(77))
        self.fails(LookupError, "edge", lambda: a.edge(77))
        self.fails(LookupError, "vertex", lambda: a.vertex(77))
        self.fails(LookupError, "face", lambda: hw.Face(a, 77).area)

    def test_shapes(self):
        p = hw.Profile().move_to(0, 0).line_to(1, 0)
        self.fails(hw.ProfileError, "wire|close", lambda: p.area)
        bow = hw.Profile().polygon([(0, 0), (1, 1), (1, 0), (0, 1)])
        self.fails(hw.ProfileError, "area|cross", lambda: hw.extrude(bow, 1))
        flat = hw.Profile().circle((0, 0), 1)
        self.fails(hw.SweepError, "plane|flat|along", lambda: hw.extrude(flat, (1, 0, 0)))
        self.fails(hw.SweepError, "axis", lambda: hw.revolve(flat, (0, 1, 0)))
        self.fails(ValueError, "draft", lambda: hw.extrude(flat, (0, 0, 1), draft=0.1))

    def test_kinds(self):
        a = hw.block(1, 1, 1)
        self.fails(TypeError, "bodies", lambda: a.union(a.mesh()))
        mesh = a.mesh()
        self.fails(TypeError, "only bodies can be intersected, not Mesh", lambda: a.intersect(mesh))
        # Python 3.10 says less here than later ones.
        self.fails(TypeError, "real number, not str|wrong type", lambda: hw.sphere("wide"))
        self.fails(TypeError, "bodies", lambda: a.subtract(a, 3))
        self.fails(TypeError, "Profile", lambda: hw.extrude(a, 3))
        self.fails(TypeError, "Path", lambda: hw.pipe(hw.Profile().circle((0, 0), 1), a))
        for wrong in (lambda: a + 1, lambda: a - None, lambda: a & a.mesh(), lambda: 1 + a):
            self.assertRaises(TypeError, wrong)
        for wrong in ("x", None, (1, 2)):
            with self.assertRaises((TypeError, ValueError)):
                hw.sphere(1, at=wrong or (1,))
            with self.assertRaises((TypeError, ValueError)):
                hw.sphere(wrong)
            with self.assertRaises((TypeError, ValueError)):
                a.locate_many([wrong])

    def test_random_arguments(self):
        """Calls everything with whatever is at hand."""
        random.seed(1)
        a = hw.block(2, 2, 2) - hw.cylinder(0.5, 2)
        profile = hw.Profile().circle((1, 0), 0.5)
        path = hw.Path().line_to(0, 0, 5)
        frame = hw.Frame((1, 0, 0), z=(1, 1, 1))
        file = hw.from_bytes(a.to_bytes("step"))
        things = [a, a.mesh(), profile, path, frame, a.faces[0], a.edges[0], "stl", b"x", None]
        things += [file, file.bodies, "step"]
        things += [0, 1, -1, 3, 0.5, 1e-9, 1e300, math.nan, math.inf, 2**80, True, [], {}, object()]
        things += [(1, 2, 3), (0, 0, 0), (1, 2), (math.nan,) * 3, [(1, 2, 3), (4, 5, 6)], [a], "ü"]
        owners = [a, a.mesh(), a.faces[0], a.edges[0], a.vertices[0], hw.Profile, hw.Path, hw]
        failed = worked = 0
        with tempfile.TemporaryDirectory() as place, warnings.catch_warnings():
            warnings.simplefilter("ignore")
            model = hw.Versions(Path(place, "model.hw"))
            model.append(a)
            report = hw.Report.same(a)
            owners += [model, hw.Group(a, a), a.section((0, 0, 1)), report, report.faces]
            things += [report, hw.Group(a), model]
            for _ in range(25000):
                owner = random.choice(owners)
                if owner in (hw.Profile, hw.Path):
                    owner = owner()
                name = random.choice([n for n in dir(owner) if not n.startswith("_")])
                try:
                    call = getattr(owner, name)
                    if not callable(call) or inspect.isclass(call):
                        continue
                    count = len(inspect.signature(call).parameters)
                    arguments = [random.choice(things) for _ in range(random.randint(0, count))]
                    if name in ("save", "load"):
                        file = random.choice(["a.stl", "b.step", "c", "d/e"])
                        arguments[:1] = [Path(place, file)]
                    call(*arguments)
                    worked += 1
                except hw.InternalError:
                    raise
                except Exception:
                    failed += 1
        self.assertGreater(worked, 1000)
        self.assertGreater(failed, 1000)


class Documents(unittest.TestCase):
    def test_readme(self):
        text = (ROOT / "README.md").read_text("utf8")
        blocks = re.findall(r"```python\n(.*?)```", text, re.S)
        self.assertEqual(len(blocks), 12)
        with tempfile.TemporaryDirectory() as place:
            for code in blocks:
                run = subprocess.run(
                    [sys.executable, "-W", "error", "-c", code],
                    cwd=place,
                    env={**os.environ, "PYTHONPATH": str(ROOT)},
                    capture_output=True,
                    text=True,
                )
                self.assertEqual((run.returncode, run.stderr), (0, ""))
                said = run.stdout.strip()
                if "\n" in said:
                    self.assertIn(f"It prints this:\n\n```text\n{said}\n```", text)
                elif said:
                    self.assertIn(f"It prints `{said}`", text)
            files = {"part.step", "part.stl", "part.dxf", "part.svg", "kit.step", "again.step"}
            files |= {"bracket.hw", "rack.step"}
            self.assertEqual({p.name for p in Path(place).iterdir()}, files)

    def test_docstring(self):
        self.assertEqual(doctest.testmod(hw).failed, 0)

    def test_everything_public_is_there(self):
        for name in hw.__all__:
            self.assertTrue(hasattr(hw, name), name)

    def test_version(self):
        text = (ROOT / "pyproject.toml").read_text("utf8")
        self.assertIn(f'version = "{hw.__version__}"', text)

    def test_a_missing_library_is_explained(self):
        run = subprocess.run(
            [sys.executable, "-c", "import heartwood"],
            env={**os.environ, "PYTHONPATH": str(ROOT), "HEARTWOOD_LIBRARY": "nope"},
            capture_output=True,
            text=True,
        )
        self.assertIn("ImportError: cannot load the shared library nope", run.stderr)
