"""What nobody asked for and everybody has to hear: cuts that did nothing, results with
nothing in them, angles in degrees, and objects that go to other places and threads."""

import copy
import math
import os
import pickle
import subprocess
import sys
import tempfile
import threading
import unittest
import warnings
from pathlib import Path

import heartwood as hw


class Heard(unittest.TestCase):
    """Collects the warnings of the package."""

    def said(self, action):
        with warnings.catch_warnings(record=True) as found:
            warnings.simplefilter("always")
            self.result = action()
        for w in found:
            self.assertIs(w.category, hw.HeartwoodWarning)
            # The line of the user is named, and not one of the package.
            self.assertEqual(w.filename, __file__)
        return [str(w.message) for w in found]


class Booleans(Heard):
    plate = hw.block(40, 20, 5)

    def drill(self, x, y=10, z=0):
        return hw.cylinder(1.5, 5, at=(x, y, z))

    def test_a_tool_that_misses(self):
        for tool in (self.drill(90), self.drill(10, z=5), hw.block(3, 3, 3, at=(40, 0, 0))):
            for cut in (
                lambda: self.plate - tool,
                lambda: self.plate.subtract(tool),
                lambda: self.plate - [tool],
                lambda: self.plate.subtract([tool, tool]),
            ):
                [text] = self.said(cut)
                self.assertIn("the cut changed nothing", text)
                self.assertIn("from (0, 0, 0) to (40, 20, 5)", text)
                self.assertEqual(self.result.volume, self.plate.volume)
        self.assertEqual(self.said(lambda: self.plate - self.drill(10)), [])
        self.assertEqual(self.said(lambda: self.plate - []), [])
        self.assertEqual(self.said(lambda: self.plate + self.drill(90)), [])

    def test_only_the_idle_tools_are_named(self):
        tools = [self.drill(4 * i + 2) for i in range(12)]
        [text] = self.said(lambda: self.plate - tools)
        self.assertIn("2 of 12 tools cut nothing: numbers 10, 11, counted from 0", text)
        self.assertEqual(len(self.result.faces), 16)
        self.assertEqual(self.said(lambda: self.plate - tools[:10]), [])
        many = hw.block(400, 400, 5)
        grid = hw.cylinder(2, 5, at=(6, 6, 0)).grid_pattern((32, 32), (12, 12))
        [text] = self.said(lambda: many - [*grid, self.drill(-10)])
        self.assertIn("tool 1024 of 1025, counted from 0, cut nothing", text)

    def test_nothing_is_left(self):
        [text] = self.said(lambda: self.plate - hw.cylinder(200, 5))
        self.assertIn("the cut left nothing", text)
        [text] = self.said(lambda: self.plate & hw.sphere(1, at=(99, 0, 0)))
        self.assertIn("the intersection left nothing", text)
        [text] = self.said(lambda: self.plate & hw.sphere(100))
        self.assertIn("the intersection changed nothing", text)
        self.assertEqual(self.said(lambda: self.plate & hw.sphere(10)), [])
        [text] = self.said(lambda: self.plate & [hw.sphere(10), hw.sphere(1, at=(99, 0, 0))])
        self.assertIn("the 3 bodies have no space in common", text)

    def test_a_hole_says_where_it_goes(self):
        [text] = self.said(lambda: self.plate.hole((5, 5, 0), 3))
        self.assertIn("goes against the z axis of its frame", text)
        self.assertEqual(self.said(lambda: self.plate.hole((5, 5), 3)), [])

    def test_a_warning_can_be_an_error(self):
        with warnings.catch_warnings():
            warnings.simplefilter("error", hw.HeartwoodWarning)
            with self.assertRaises(hw.HeartwoodWarning):
                self.plate - self.drill(90)

    def test_files_without_a_solid(self):
        none = hw.empty()
        for format in ("step", "heartwood", "stl", "glb"):
            [text] = self.said(lambda f=format: none.to_bytes(f))
            self.assertIn("the file holds no solid", text)
            self.assertEqual(self.said(lambda f=format: hw.to_bytes([none, self.plate], f)), [])
        with tempfile.TemporaryDirectory() as place:
            path = Path(place, "none.step")
            self.assertEqual(len(self.said(lambda: hw.save(path, []))), 1)
            self.assertTrue(path.exists())

    def test_an_empty_body_has_no_centroid(self):
        self.assertIsNone(hw.empty().centroid)
        self.assertIsNone(hw.empty().mass.of_density(7850).centroid)
        self.assertEqual(self.plate.centroid, (20, 10, 2.5))


class Angles(unittest.TestCase):
    def test_degrees_are_refused(self):
        body = hw.block(3, 2, 1)
        words = "is 90 radians, but a full turn is 6.28. Angles are in radians, not in degrees"
        circle = hw.Profile().circle((5, 0), 1)
        for call in (
            lambda: body.rotate(90),
            lambda: body.rotate(-90),
            lambda: body.round_pattern(3, angle=90),
            lambda: hw.revolve(circle, (0, 1, 0), angle=90),
        ):
            with self.assertRaises(hw.HeartwoodError) as caught:
                call()
            self.assertIn(words.replace("is 90", ""), str(caught.exception))
        self.assertAlmostEqual(body.rotate(math.tau).volume, 6)
        self.assertAlmostEqual(body.rotate(-math.tau).bounds.max.x, 3)

    def test_a_pattern_may_go_around_more_than_once(self):
        copies = hw.block(1, 1, 1, at=(5, 0, 0)).round_pattern(10, angle=math.radians(100))
        self.assertEqual(len(copies), 10)
        # The tenth stands at 900 degrees, which is half a turn.
        self.assertAlmostEqual(copies[9].bounds.min.x, -6)


class Copies(unittest.TestCase):
    def test_bodies_can_be_pickled(self):
        body = (hw.block(4, 4, 4) - hw.sphere(2)).tag(7).named("Dent")
        moved = body.rotate(0.3, (1, 2, 3)).translate(1e5, 0, 3)
        for one in (body, moved):
            again = pickle.loads(pickle.dumps(one))
            self.assertEqual(again.name, one.name)
            self.assertAlmostEqual(again.volume, one.volume, 9)
            self.assertEqual([f.tag for f in again.faces], [7] * len(one.faces))
            self.assertEqual(again.bounds, one.bounds)
        self.assertTrue(pickle.loads(pickle.dumps(hw.empty())).is_empty)
        self.assertEqual(body.to_bytes("hw"), body.to_bytes("heartwood"))
        # What belongs together stays together.
        face, whole = pickle.loads(pickle.dumps((body.faces[2], body)))
        self.assertIs(face.body, whole)
        self.assertEqual(pickle.loads(pickle.dumps(body.vertices[1])).point, body.vertices[1].point)

    @unittest.skipUnless(hasattr(os, "fork"), "this system has no fork")
    def test_a_forked_process_goes_on(self):
        """The threads of the kernel are not there in the new process."""
        row = hw.cylinder(2, 5, at=(5, 5, 0)).linear_pattern(30, (6, 0, 0))
        part = hw.block(200, 20, 5) - row
        want = len(part.mesh(chord=0.001)), part.volume
        code = f"""
import os, signal, threading, heartwood as hw
row = hw.cylinder(2, 5, at=(5, 5, 0)).linear_pattern(30, (6, 0, 0))
part = hw.block(200, 20, 5) - row
want = len(part.mesh(chord=0.001)), part.volume
def work():
    again = hw.block(200, 20, 5) - row
    if (len(again.mesh(chord=0.001)), again.volume) == want == {want}:
        right.append(1)
right = []
child = os.fork()
if child == 0:
    signal.alarm(30)  # ends a process that waits forever
    work()
    other = threading.Thread(target=work)
    other.start()
    other.join()
    os._exit(0 if len(right) == 2 else 1)
work()
assert os.waitpid(child, 0)[1] == 0 and right == [1]
"""
        # Python itself warns about threads and fork from 3.12 on.
        command = [sys.executable, "-W", "ignore", "-c", code]
        env = {**os.environ, "PYTHONPATH": os.pathsep.join(sys.path)}
        subprocess.run(command, env=env, check=True, timeout=60)

    def test_drawings_can_be_pickled_and_copied(self):
        profile = hw.Profile(hw.Frame.XZ).circle((3, 0), 1)
        path = hw.Path.through([(0, 0, 0), (0, 0, 9), (9, 0, 9)], radius=2)
        self.assertAlmostEqual(profile.area, math.pi)
        for make in (copy.copy, copy.deepcopy, lambda x: pickle.loads(pickle.dumps(x))):
            other = make(profile)
            self.assertAlmostEqual(other.area, math.pi)
            # A step for the copy is not one for the original.
            other.circle((0, 0), 1)
            self.assertAlmostEqual(profile.area, math.pi)
            self.assertAlmostEqual(other.area, 2 * math.pi)
            self.assertAlmostEqual(make(path).length, path.length)

    def test_what_cannot_be_pickled_says_so(self):
        body = hw.block(1, 1, 1)
        file = hw.from_bytes(body.to_bytes("step"))
        things = [body.mesh(), body.section(0, 0, 0.5), hw.Group(body), hw.Report.same(body), file]
        things.append(body.section(0, 0, 0.5).profile())
        for thing in things:
            with self.subTest(type(thing).__name__):
                with self.assertRaisesRegex(TypeError, "cannot be pickled"):
                    pickle.dumps(thing)
                self.assertIsNotNone(copy.copy(thing))
                self.assertIsNotNone(copy.deepcopy(thing))
        with tempfile.TemporaryDirectory() as place:
            model = hw.Versions(Path(place, "a.hw"))
            self.assertRaises(TypeError, copy.copy, model)
            self.assertRaises(TypeError, pickle.dumps, model)

    def test_nothing_is_released_twice_or_never(self):
        alive = hw._body.library.hw_live_objects
        before = alive()
        body = hw.block(2, 2, 2)
        mesh = body.mesh()
        others = [copy.copy(mesh), copy.deepcopy(mesh), copy.copy(body)]
        del body, mesh
        self.assertAlmostEqual(others[0].volume, 8)
        with self.assertRaises(hw.HeartwoodError):
            hw.sphere(-1)
        del others
        self.assertEqual(alive(), before)

    def test_threads_that_share_an_import(self):
        """The same as in the review, with bodies that several threads hold and drop."""
        file = hw.from_bytes(hw.to_bytes([hw.block(1, 2, 3), hw.sphere(1)], "step"))
        wrong = []

        def work(k):
            try:
                for i in range(2000):
                    body = file[(i + k) % 2]
                    if body.is_empty or file[(i + k) % 2] is not body:
                        wrong.append("another body")
            except Exception as error:  # noqa: BLE001, a thread would only print it
                wrong.append(repr(error))

        threads = [threading.Thread(target=work, args=(k,)) for k in range(6)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
