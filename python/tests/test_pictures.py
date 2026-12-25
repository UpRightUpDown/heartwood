"""Pictures with visible and hidden lines."""

import math
import tempfile
import unittest
from pathlib import Path

import heartwood as hw


class Pictures(unittest.TestCase):
    def test_a_block_from_a_corner(self):
        block = hw.block(3, 4, 5)
        picture = block.draw()
        self.assertEqual([x.visible for x in picture.lines].count(True), 9)
        self.assertEqual(repr(picture), "<Picture with 12 lines, 3 of them hidden>")
        self.assertTrue(all(x.kind == "sharp" and x.shape == "line" for x in picture.lines))
        self.assertIs(picture.lines[0].on.body, block)
        self.assertEqual(len(block.draw(hidden=False).lines), 9)

    def test_a_rod(self):
        rod = hw.cylinder(2, 5)
        [circle] = rod.draw("top").lines
        self.assertEqual((circle.shape, circle.center, circle.radius), ("circle", (0, 0), 2))
        self.assertAlmostEqual(abs(circle.turn), 2 * math.pi)
        side = hw.draw(rod, rod.translate(9, 0, 0), view=(0, 1, 0))
        outlines = [x for x in side.lines if x.kind == "outline"]
        self.assertEqual([round(x.start[0], 9) for x in outlines], [2, -2, 11, 7])
        self.assertIsInstance(outlines[0].on, hw.Face)
        points = rod.draw("top", tolerance=0.001).points(0)
        self.assertTrue(len(points) > 50)
        self.assertTrue(all(abs(math.hypot(*p) - 2) < 1e-9 for p in points))

    def test_files(self):
        picture = hw.torus(5, 1).draw((1, 2, -1))
        self.assertTrue(picture.to_bytes().startswith(b"<svg "))
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "ring.dxf"
            picture.save(file)
            self.assertEqual(file.read_bytes(), picture.to_bytes("dxf"))
            with self.assertRaisesRegex(hw.ArgumentError, "svg or dxf"):
                picture.save(file.with_suffix(".png"))

    def test_mistakes(self):
        block = hw.block(1, 1, 1)
        for view, words in [("above", "there is no view 'above'"), ((0, 0, 0), "no direction")]:
            with self.assertRaisesRegex(hw.ArgumentError, words):
                block.draw(view)
        with self.assertRaises(hw.ArgumentError):
            block.draw(tolerance=0)
        with self.assertRaisesRegex(hw.KindError, "only bodies can be drawn"):
            hw.draw(3)
