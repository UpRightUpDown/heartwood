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
        self.assertEqual((gap.at_start, gap.other_end), (False, "start"))
        r = s.regions(close=0.01)
        self.assertEqual((len(r), r.gaps[0].closed), (1, True))
        self.assertAlmostEqual(r.area(0), 6, places=2)

    def test_shapes_and_names_reach_the_program(self):
        r = plate().regions()
        self.assertEqual(len(r.segments), len(r.pieces))
        self.assertEqual(r.segments[r.piece_at(6, 1)].curve, 4)
        self.assertIsNone(r.piece_at(1, 1))
        p = r.profile(r.at(1, 1))
        self.assertEqual(sorted(s.curve for s in p.segments), [0, 2, 3, 4, 5])
        (hole,) = (s for s in p.segments if s.hole)
        self.assertEqual((hole.kind, hole.center, hole.radii), ("circle", (3, 2.5), (1,)))
        # Four sides, and an arc for each corner with the name of the side before it.
        out = p.offset(1).segments
        corners = [s for s in out if s.corner]
        self.assertEqual({s.curve for s in corners}, {0, 2, 3, 4})
        for s in corners:
            self.assertEqual(s.kind, "arc")
            self.assertAlmostEqual(s.radii[0], 1)
            self.assertFalse(s.clockwise)
        # The sides of the second profile have names of their own.
        a = hw.Profile().rectangle((0, 0), (4, 4))
        b = hw.Profile().rectangle((2, 2), (6, 6))
        names = {(s.curve, s.segment) for s in (a + b).segments}
        self.assertEqual(names, {(w, k) for w in (0, 1) for k in range(4)})

    def test_shapes_of_ellipses_and_splines(self):
        s = hw.Sketch()
        s.ellipse((0, 0), (3, 2), 0.5)
        s.spline([(5, 0), (6, 1), (8, 0)])
        s.line((8, 0), (5, 0))
        ellipse, spline, line = s.regions().segments
        self.assertEqual((ellipse.kind, spline.kind, line.kind), ("ellipse", "nurbs", "line"))
        self.assertAlmostEqual(ellipse.tilt, 0.5)
        self.assertAlmostEqual(ellipse.angles[1] - ellipse.angles[0], 2 * PI)
        degree, knots, points = spline.nurbs
        self.assertEqual(len(knots), degree + len(points) + 1)
        self.assertEqual(points[0], (5, 0, 1))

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
