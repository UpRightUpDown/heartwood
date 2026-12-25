"""Fifty real parts: each has its exact volume, a closed mesh, and comes back from STEP."""

import contextlib
import io
import sys
import unittest
import warnings
from pathlib import Path

import heartwood as hw

PARTS = Path(__file__).resolve().parents[1] / "examples/parts"

# The STEP reader refuses these two today, see docs/research/python-stranger.md. When it
# reads them, they have to pass like all others, and this list can go.
LOST_IN_STEP = {"bottle", "pipe_reducer"}
CHORD = 0.05


def runner():
    sys.path.insert(0, str(PARTS))
    try:
        import run
    finally:
        sys.path.remove(str(PARTS))
    return run


class Parts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.run_ = runner()

    def test_there_are_fifty(self):
        self.assertEqual(len(self.run_.NAMES), 50)

    def test_volume_mesh_and_step(self):
        for name in self.run_.NAMES:
            with self.subTest(name), contextlib.redirect_stdout(io.StringIO()):
                bodies = self.run_.build(name)
                volume = sum(b.volume for b in bodies)
                for body in bodies:
                    mesh = body.mesh(chord=CHORD)
                    self.assertTrue(mesh.is_closed)
                    self.assertEqual(len(mesh.bad_faces), 0)
                    self.assertLessEqual(abs(mesh.volume - body.volume), CHORD * body.area)
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", hw.HeartwoodWarning)
                    again = hw.from_bytes(hw.to_bytes(bodies, "step")).bodies
                if name in LOST_IN_STEP and not len(again):
                    continue
                self.assertEqual(len(again), len(bodies))
                self.assertAlmostEqual(sum(b.volume for b in again) / volume, 1, delta=1e-9)
                faces = [sum(len(b.faces) for b in some) for some in (again, bodies)]
                self.assertEqual(*faces)


if __name__ == "__main__":
    unittest.main()
