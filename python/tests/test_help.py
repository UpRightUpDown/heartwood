"""The help texts: every public name is in the list, every function has an example that is
run, and the type hints hold for the fifty parts."""

import contextlib
import doctest
import inspect
import io
import os
import pydoc
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

import heartwood as hw
from heartwood import _body, _files, _mesh, _relate, _sweep, _values

ROOT = Path(__file__).resolve().parents[1]
MODULES = [hw, _body, _files, _mesh, _relate, _sweep, _values]


def public():
    """The names that a user sees."""
    return {n: x for n, x in vars(hw).items() if not n.startswith("_") and not inspect.ismodule(x)}


def methods(kind):
    """The methods and properties that a class of the package has itself."""
    for name, thing in vars(kind).items():
        if name.startswith("_"):
            continue
        if isinstance(thing, (staticmethod, classmethod)):
            thing = thing.__func__
        if inspect.isfunction(thing) or isinstance(thing, property):
            yield name, thing


class Texts(unittest.TestCase):
    def test_the_list_has_every_name(self):
        words = set(re.findall(r"\w+", hw.__doc__))
        self.assertEqual({n for n in public() if n not in words}, set())
        # What the list says is there.
        for line in hw.__doc__.splitlines():
            name = re.fullmatch(r"    ([A-Za-z_.]+) +.{10,}", line)
            if name and not line.startswith("    >>>") and "Error" not in line:
                thing = hw
                for part in name[1].split("."):
                    thing = getattr(thing, part)

    def test_help_is_short(self):
        text = pydoc.plain(pydoc.render_doc(hw))
        self.assertLess(len(text.splitlines()), 130)
        self.assertIn("Body.hole       drills holes", text)

    def test_everything_has_a_text_and_every_function_an_example(self):
        for name, thing in public().items():
            with self.subTest(name):
                self.assertTrue(thing.__doc__, "has no text")
                if inspect.isfunction(thing):
                    self.assertIn(">>>", thing.__doc__)
                if not inspect.isclass(thing):
                    continue
                for method, code in methods(thing):
                    with self.subTest(f"{name}.{method}"):
                        self.assertTrue(code.__doc__, "has no text")
                        if inspect.isfunction(code):
                            self.assertIn(">>>", code.__doc__)

    def test_examples(self):
        before = os.getcwd()
        with tempfile.TemporaryDirectory() as place:
            os.chdir(place)
            try:
                count = 0
                for module in MODULES:
                    result = doctest.testmod(module, extraglobs={"hw": hw})
                    self.assertEqual(result.failed, 0, module.__name__)
                    count += result.attempted
            finally:
                os.chdir(before)
        self.assertGreater(count, 180)


class Types(unittest.TestCase):
    """These need the programs, which are no part of the package. `pip install mypy pyright`
    gets them."""

    def run_on(self, *command):
        if not shutil.which(command[0]):
            self.skipTest(f"{command[0]} is not installed")
        env = {**os.environ, "MYPYPATH": str(ROOT)}
        for place in ("heartwood", "examples/parts"):
            run = subprocess.run(
                [*command, place], cwd=ROOT, env=env, capture_output=True, text=True, check=False
            )
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    def test_mypy(self):
        self.run_on("mypy", "--strict", "--cache-dir", os.devnull)

    def test_pyright(self):
        self.run_on("pyright")

    def test_the_package_says_that_it_has_types(self):
        self.assertTrue((ROOT / "heartwood/py.typed").exists())


class Pictures(unittest.TestCase):
    def pixels(self, data):
        """Width, height and the unpacked rows, by way of Python's own zlib."""
        self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
        size, chunks, at = {}, b"", 8
        while at < len(data):
            count, kind = int.from_bytes(data[at : at + 4], "big"), data[at + 4 : at + 8]
            body = data[at + 8 : at + 8 + count]
            crc = int.from_bytes(data[at + 8 + count : at + 12 + count], "big")
            self.assertEqual(zlib.crc32(kind + body), crc)
            if kind == b"IHDR":
                size = int.from_bytes(body[:4], "big"), int.from_bytes(body[4:8], "big")
            if kind == b"IDAT":
                chunks += body
            at += 12 + count
        return (*size, zlib.decompress(chunks))

    def test_a_notebook_gets_a_picture(self):
        part = hw.block(40, 20, 5).hole((10, 10), 6) + hw.torus(6, 2, at=(28, 10, 6))
        width, height, rows = self.pixels(part._repr_png_())
        self.assertEqual((width, height), (640, 480))
        self.assertEqual(len(rows), 480 * (1 + 4 * 640))
        self.assertIsNone(hw.empty()._repr_png_())
        file = hw.from_bytes(hw.to_bytes([part, hw.sphere(5)], "step"))
        self.assertIsNotNone(file._repr_png_())

    def test_sizes_and_views(self):
        cube = hw.block(1, 1, 1)
        for eye in ((0, 0, 1), (0, 0, -1), (1, 0, 0), (0, -1, 0), (1, 2, 3)):
            width, height, rows = self.pixels(cube.picture(60, 50, eye=eye))
            self.assertEqual((width, height, len(rows)), (60, 50, 50 * 241))
        for wrong in ({"width": 0}, {"height": 10**5}, {"eye": (0, 0, 0)}, {"width": -1}):
            self.assertRaises(ValueError, lambda w=wrong: cube.picture(**w))
        self.assertRaises(ValueError, lambda: cube.picture(eye=(1, 0, 0), up=(1, 0, 0)))
        with contextlib.redirect_stdout(io.StringIO()):
            self.pixels(hw.picture([cube, [cube.translate(2, 0, 0)]], 50, 50))


if __name__ == "__main__":
    unittest.main()
