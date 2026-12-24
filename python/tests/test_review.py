"""What a review of the Python package found. A test that is an expected failure shows a
fault, and its text says what is wrong."""

import copy
import gc
import pickle
import subprocess
import sys
import threading
import unittest
import warnings
from pathlib import Path

import heartwood as hw

PACKAGE = str(Path(hw.__file__).resolve().parent.parent)


def refused(action):
    """Whether something fails with an error of its own kind instead of going on."""
    try:
        action()
    except (TypeError, hw.HeartwoodError):
        return True
    return False


class Copies(unittest.TestCase):
    @unittest.expectedFailure
    def test_a_pickle_is_not_another_body_in_another_process(self):
        """A pickle holds only the number of the handle. In another process, such as a
        worker of `multiprocessing`, that number stands for whatever has it there: this
        cube of 125 mm3 arrives as a block of another size, without an error."""
        cube = hw.block(5, 5, 5)
        try:
            data = pickle.dumps(cube)
        except TypeError:
            return  # That is what the package should do as long as it cannot do better.
        code = (
            "import sys, pickle\n"
            f"sys.path.insert(0, {PACKAGE!r})\n"
            "import heartwood as hw\n"
            "others = [hw.block(1, 1, i + 1) for i in range(5000)]\n"
            "print(pickle.loads(bytes.fromhex(sys.argv[1])).volume)\n"
        )
        run = subprocess.run(
            [sys.executable, "-c", code, data.hex()], capture_output=True, text=True, check=False
        )
        self.assertAlmostEqual(float(run.stdout), 125)

    @unittest.expectedFailure
    def test_a_copy_does_not_take_the_original_with_it(self):
        """`copy.copy` gives two objects with one handle, and the first that goes frees
        it for both. Only `Body` has a `__copy__`."""
        cube = hw.block(1, 2, 3)
        things = {
            "mesh": (cube.mesh(), lambda x: x.volume),
            "import": (hw.from_bytes(cube.to_bytes("step")), lambda x: x.bodies[0].volume),
        }
        # Without this the second release prints an error that nobody can catch.
        hook, sys.unraisablehook = sys.unraisablehook, lambda _: None
        try:
            for name, (thing, volume) in things.items():
                with self.subTest(name):
                    try:
                        other = copy.copy(thing)
                    except TypeError:
                        continue
                    del other
                    gc.collect()
                    self.assertAlmostEqual(volume(thing), 6)
            del thing, things
        finally:
            sys.unraisablehook = hook

    @unittest.expectedFailure
    def test_copies_of_one_body_keep_their_names(self):
        """Both come back as "left", because they share a solid with that name."""
        one = hw.block(1, 1, 1)
        data = hw.to_bytes([one, one.translate(5, 0, 0)], "step", names=["left", "right"])
        self.assertEqual(hw.from_bytes(data).names, ["left", "right"])


class Files(unittest.TestCase):
    @unittest.expectedFailure
    def test_a_face_that_is_inside_out_is_noticed(self):
        """The file has one face whose normal contradicts its loops. The body passes
        `check` and comes without a warning, but a ray that enters it leaves it."""
        lines = hw.block(10, 20, 30).to_bytes("step").decode().splitlines()
        first = next(i for i, line in enumerate(lines) if "=ADVANCED_FACE(" in line)
        lines[first] = lines[first].replace(".T.);", ".F.);")
        with warnings.catch_warnings(record=True) as said:
            warnings.simplefilter("always")
            file = hw.from_bytes("\n".join(lines).encode())
        if said or not file.bodies:
            return
        body = file.bodies[0]
        body.check()
        for axis in ((1, 0, 0), (0, 1, 0), (0, 0, 1)):
            origin = tuple(c - 100 * d for c, d in zip((5, 5, 5), axis, strict=True))
            hits = body.raycast(origin, axis)
            self.assertEqual([h.enters for h in hits], [True, False])

    def in_threads(self, work):
        """Runs something in six threads and returns what went wrong there."""
        wrong = []

        def safely(k):
            try:
                work(k)
            except Exception as error:  # noqa: BLE001, a thread would only print it
                wrong.append(f"{type(error).__name__}: {error}")

        threads = [threading.Thread(target=safely, args=(k,)) for k in range(6)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        return wrong

    def test_threads_share_a_body(self):
        """ctypes lets other threads run during a call, so they are in the library at
        the same time."""
        part = hw.block(10, 10, 10) - hw.cylinder(2, 30, hw.Frame((5, 5, -5)))
        want = part.volume

        def work(k):
            for i in range(30):
                again = hw.from_bytes(part.translate(k, i, 0).to_bytes("step"))
                self.assertAlmostEqual(again.bodies[0].volume, want, 6)

        self.assertEqual(self.in_threads(work), [])

    @unittest.expectedFailure
    def test_threads_share_an_import(self):
        """`_Bodies` keeps bodies in a `WeakValueDictionary`. Python calls `__del__`
        before it clears weak references, and `hw_free` lets other threads run. One of
        them then finds the body whose handle is already gone: "the body is null"."""
        file = hw.from_bytes(hw.block(1, 2, 3).to_bytes("step"))

        def work(k):
            for _ in range(5000):
                file.bodies[0].translate(k, 0, 0)

        self.assertEqual(self.in_threads(work), [])

    def test_wrong_arguments_never_reach_a_file(self):
        cube = hw.block(1, 1, 1)
        for options in (
            {"tolerance": -1.0},
            {"tolerance": float("nan")},
            {"unit": "km"},
            {"schema": "AP203"},
            {"names": ["a", "b"]},
            {"names": [3]},
            {"colour": "red"},
        ):
            with self.subTest(options):
                self.assertTrue(refused(lambda o=options: cube.to_bytes("step", **o)))


if __name__ == "__main__":
    unittest.main()
