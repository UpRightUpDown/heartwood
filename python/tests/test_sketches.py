import math
import unittest

import heartwood as hw

PI = math.pi


def plate():
    """A rectangle of lines that run over at the corners, cut in two, and a circle."""
    s = hw.Sketch()
    s.line((-1, 0), (11, 0))
    s.line((10, -1), (10, 6))
    s.line((11, 5), (-1, 5))
    s.line((0, 6), (0, -1))
    s.line((6, 0), (6, 5))
    s.circle((3, 2.5), 1)
    return s


class Sketches(unittest.TestCase):
    def test_regions(self):
        r = plate().regions()
        self.assertEqual(len(r), 3)
        left, right, disc = r.at(1, 1), r.at(9, 1), r.at(3, 2.5)
        self.assertEqual({left, right, disc}, {0, 1, 2})
        self.assertIsNone(r.at(20, 1))
        self.assertIsNone(r.at(6, 1))
        self.assertAlmostEqual(r.area(left), 30 - PI)
        self.assertAlmostEqual(hw.extrude(r.profile(left, right), 2).volume, 100 - 2 * PI)
        self.assertAlmostEqual(r.profile().area, 50)
        self.assertEqual(sum(p.loose for p in r.pieces), 8)
        with self.assertRaises(hw.NotFoundError):
            r.profile(3)

    def test_overlaps_name_all_curves(self):
        s = hw.Sketch()
        a = s.circle((0, 0), 2)
        b = s.arc_around((0, 0), (0, 2), (2, 0), clockwise=True)
        (shared,) = (p for p in s.regions().pieces if len(p.curves) == 2)
        self.assertEqual({c for c, _ in shared.curves}, {a, b})
        self.assertNotEqual(shared.curves[0][1], shared.curves[1][1])

    def test_all_kinds_of_curves(self):
        s = hw.Sketch((0, 0, 5))
        s.spline([(0, 0), (2, -1), (4, 0)])
        s.bezier([(4, 0), (5, 1), (4, 2)])
        s.arc_through((4, 2), (3, 3), (2, 2))
        s.line((2, 2), (0, 2))
        s.ellipse_arc((0, 1), (2, 1), 0, PI / 2, 3 * PI / 2)
        s.spline([(1, 1), (2, 0.5), (2, 1.5)], closed=True)
        s.ellipse((3, 1), (0.4, 0.2), 0.5)
        r = s.regions()
        self.assertEqual(len(r), 3)
        body = hw.extrude(r.profile(r.at(-0.5, 1)), 1)
        body.check()
        self.assertAlmostEqual(body.volume, r.area(r.at(-0.5, 1)))
        self.assertAlmostEqual(body.bounds.min.z, 5)

    def test_gaps(self):
        s = hw.Sketch()
        s.line((0, 0), (4, 0))
        s.line((4, 0), (4, 3))
        s.line((4, 3.001), (0, 0))
        r = s.regions()
        self.assertEqual(len(r), 0)
        (gap,) = r.gaps
        self.assertAlmostEqual(gap.size, 0.001)
        self.assertFalse(gap.closed)
        r = s.regions(close=0.01)
        self.assertEqual((len(r), r.gaps[0].closed), (1, True))
        self.assertAlmostEqual(r.area(0), 6, places=2)

    def test_offsets_and_booleans(self):
        p = hw.Profile().rectangle((0, 0), (10, 5))
        self.assertAlmostEqual(p.offset(1).area, 50 + 30 + PI)
        self.assertAlmostEqual(p.offset(1, sharp=True).area, 84)
        self.assertAlmostEqual(p.offset(-1).area, 24)
        self.assertIsNone(p.offset(-3))
        hole = hw.Profile().circle((5, 2.5), 1)
        ring = p - hole
        self.assertAlmostEqual(ring.area, 50 - PI)
        self.assertAlmostEqual((ring + hole).area, 50)
        self.assertAlmostEqual((p & hole).area, PI)
        self.assertIsNone(hole - p)
        self.assertAlmostEqual(hw.extrude(ring.placed((0, 0, 3)), 1).bounds.min.z, 3)
        with self.assertRaises(hw.ArgumentError):
            ring.circle((0, 0), 1)
        with self.assertRaises(TypeError):
            p + 1

    def test_mistakes(self):
        s = hw.Sketch()
        s.line((1, 1), (1, 1))
        with self.assertRaisesRegex(hw.ProfileError, "curve 0 has no length"):
            s.regions()
        with self.assertRaises(ValueError):
            s.line((1, 2, 3), (4, 5))
        s = hw.Sketch()
        s.circle((0, 0), math.nan)
        with self.assertRaisesRegex(hw.ArgumentError, "curve 0"):
            s.regions()
