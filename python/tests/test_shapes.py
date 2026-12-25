"""Holes, round corners, patterns, points in every form, and the choosing of faces and
edges, against closed forms."""

import math
import random
import unittest

import heartwood as hw

PI = math.pi
#: What a round corner of a square with the radius 1 takes away.
CORNER = 1 - PI / 4


def turned(point, angle, far):
    """A point, turned about z and moved far away."""
    x, y, *rest = point
    c, s = math.cos(angle), math.sin(angle)
    return (x * c - y * s + far, x * s + y * c - far, *rest)


class Holes(unittest.TestCase):
    def test_volumes(self):
        plate = hw.block(60, 40, 10)
        cone = PI * 2.5 / 3 * (2.5**2 + 2.5 * 5 + 5**2)
        for options, gone in (
            ({"diameter": 5}, 62.5 * PI),
            ({"radius": 2.5}, 62.5 * PI),
            ({"diameter": 5, "depth": 4}, 25 * PI),
            ({"diameter": 5, "counterbore": (10, 4)}, PI * (100 + 37.5)),
            ({"diameter": 5, "depth": 8, "counterbore": (10, 4)}, PI * (100 + 25)),
            ({"diameter": 5, "countersink": 10}, cone + PI * 2.5**2 * 7.5),
            ({"diameter": 5, "countersink": (10, PI / 2)}, cone + PI * 2.5**2 * 7.5),
        ):
            for at, count in (((20, 20), 1), ((20, 20, 10), 1), ([(20, 20), (45, 9)], 2)):
                with self.subTest((options, at)):
                    part = plate.hole(at, **options)
                    part.check()
                    self.assertAlmostEqual(plate.volume - part.volume, count * gone, 6)

    def test_from_any_side_and_anywhere(self):
        random.seed(3)
        for far in (0, 1e3, 1e5):
            angle = random.uniform(0, 6)
            frame = hw.Frame((far, far, -far), z=(math.sin(angle), 0.3, math.cos(angle)))
            body = hw.block(30, 20, 10, at=frame)
            front = hw.Frame(frame.point(15, 0, 5), z=-frame.y, x=frame.x)
            top = hw.Frame(frame.point(5, 5, 10), z=frame.z)
            part = body.hole([front, top], 4, depth=6)
            part.check()
            self.assertAlmostEqual(body.volume - part.volume, 48 * PI, 3)
        # At the front of the plane XZ, which looks to -y.
        part = hw.block(30, 20, 10).hole(hw.Frame.XZ.at(15, 0, 5), 4)
        self.assertAlmostEqual(part.volume, 6000 - 80 * PI, 6)

    def test_it_is_one_call_for_many(self):
        places = hw.grid_points((8, 8), (10, 10), first=(5, 5))
        part = hw.block(80, 80, 3).hole(places, 3)
        self.assertEqual(len(part.faces), 70)
        self.assertEqual(part.named("Plate").hole((40, 40), 2).name, "Plate")


class Drawings(unittest.TestCase):
    def area(self, profile, want):
        self.assertAlmostEqual(profile.area, want, 9)

    def test_round_corners(self):
        P = hw.Profile
        square = [(0, 0), (10, 0), (10, 10), (0, 10)]
        self.area(P().polygon(square, radius=2), 100 - 16 * CORNER)
        self.area(P().polygon([(0, 0), (10, 0, 2), (10, 10, 3), (0, 10)]), 100 - 13 * CORNER)
        self.area(P().polygon([(0, 0, 0), (10, 0), (10, 10), (0, 10)], 2), 100 - 12 * CORNER)
        drawn = P().move_to(0, 0).line_to((10, 0), radius=2).line_to(10, 10, radius=1)
        self.area(drawn.line_to(0, 10).close(), 100 - 5 * CORNER)
        # The same as a rectangle, and with an inner corner, which adds.
        self.area(P().rectangle((0, 0), (10, 10), radius=2), 100 - 16 * CORNER)
        step = [(0, 0), (10, 0), (10, 5), (5, 5, 1), (5, 10), (0, 10)]
        self.area(P().polygon(step), 75 + CORNER)

    def test_arcs_by_radius(self):
        cap = 25 * math.acos(0.8) - 12
        for large, want in ((False, cap), (True, 25 * PI - cap)):
            for clockwise in (False, True):
                p = hw.Profile().move_to(0, 0)
                p.arc_to((6, 0), radius=5, clockwise=clockwise, large=large).close()
                self.area(p, want)
        self.area(hw.Profile().move_to(0, 0).arc_to(6, 0, radius=3).close(), 4.5 * PI)
        self.area(hw.Profile().move_to(0, 0).arc_to(end=(6, 0), radius=3).close(), 4.5 * PI)

    def test_an_arc_that_meets_the_axis_at_an_angle(self):
        """The dented bottom of a bottle."""
        outline = hw.Profile(hw.Frame.XZ).move_to(0, 4).arc_through((16, 2.5), (26, 0))
        cup = hw.revolve(outline.line_to(26, 20).line_to(0, 20).close(), (0, 0, 1))
        cup.check()
        # The circle through the three points, and rings below the arc by Simpson's rule.
        x, z, r = -0.1, -83.15, math.hypot(0.1, 87.15)
        ring = lambda q: q * (20 - z - math.sqrt(r**2 - (q - x) ** 2))
        n = 200
        parts = [ring(26 * i / n) * (1 if i in (0, n) else 2 + 2 * (i % 2)) for i in range(n + 1)]
        self.assertAlmostEqual(cup.volume, 2 * PI * 26 / (3 * n) * sum(parts), 5)

    def test_regular_polygons(self):
        for turn in (0, 0.3):
            p = hw.Profile().regular_polygon((5, 5), 6, across_flats=18, tilt=turn)
            self.area(p, 162 * 3**0.5)
            p = hw.Profile().regular_polygon((5, 5), 6, across_corners=10, tilt=turn)
            self.area(p, 37.5 * 3**0.5)
        self.area(hw.Profile().regular_polygon((0, 0), 4, across_flats=10, radius=2), 100 - 16 * CORNER)
        bounds = hw.extrude(hw.Profile().regular_polygon((0, 0), 6, across_corners=10), 1).bounds
        self.assertAlmostEqual(bounds.max.x, 5)

    def test_points_are_tuples_or_loose(self):
        P = hw.Profile
        for a, b in (
            (P().move_to((1, 2)).line_to((5, 2)).line_to((5, 8)).close(),
             P().move_to(1, 2).line_to(5, 2).line_to(5, 8).close()),
            (P().circle((1, 2), 3), P().circle(1, 2, 3)),
            (P().circle((1, 2), diameter=6), P().circle(1, 2, radius=3)),
            (P().circle(center=(1, 2), radius=3), P().circle(1, 2, diameter=6)),
            (P().rectangle((1, 2), (5, 6), 1), P().rectangle(1, 2, 5, 6, radius=1)),
            (P().rectangle(corner=(1, 2), opposite=(5, 6)), P().rectangle(1, 2, 5, 6)),
            (P().slot((1, 2), (5, 6), 1), P().slot(1, 2, 5, 6, 1)),
            (P().slot((1, 2), (5, 6), width=2), P().slot(1, 2, 5, 6, width=2)),
            (P().slot(start=(1, 2), end=(5, 6), radius=1), P().slot(1, 2, 5, 6, radius=1)),
            (P().ellipse((1, 2), (5, 3), 0.2), P().ellipse(1, 2, 5, 3, 0.2)),
            (P().ellipse((1, 2), radii=(5, 3)), P().ellipse(1, 2, 5, 3)),
            (P().move_to(5, 0).arc_through((0, 5), (-5, 0)).close(),
             P().move_to(5, 0).arc_through(0, 5, -5, 0).close()),
            (P().move_to(5, 0).arc_to((0, 0), (0, 5)).close(),
             P().move_to(5, 0).arc_to(0, 0, 0, 5).close()),
            (P().move_to(5, 0).arc_to((0, 0), (0, 5), True).close(),
             P().move_to(5, 0).arc_to(center=(0, 0), end=(0, 5), clockwise=True).close()),
            (P().move_to(0, 0).line_to(9, 0).tangent_arc_to((9, 4)).close(),
             P().move_to(0, 0).line_to(9, 0).tangent_arc_to(9, 4).close()),
        ):
            self.assertEqual(a.area, b.area)
        body = hw.block(1, 2, 3)
        self.assertEqual(body.translate((4, 5, 6)).bounds, body.translate(4, 5, 6).bounds)
        self.assertEqual(body.translate(x=4, y=5, z=6).bounds, body.translate(4, 5, 6).bounds)
        self.assertEqual(hw.Frame.YZ.at((1, 2, 3)), hw.Frame.YZ.at(1, 2, 3))
        self.assertEqual(body.section((0, 0, 1)).area, body.section(0, 0, 1).area)
        self.assertEqual(body.split((0, 0, 1))[0].volume, body.split(0, 0, 1)[0].volume)
        a = hw.Path((1, 0, 0)).line_to((1, 0, 5)).tangent_arc_to((3, 0, 7))
        b = hw.Path(1, 0, 0).line_to(1, 0, 5).tangent_arc_to(3, 0, 7)
        self.assertEqual(a.length, b.length)

    def test_diameters(self):
        for a, b in (
            (hw.cylinder(diameter=6, height=2), hw.cylinder(3, 2)),
            (hw.cylinder(radius=3, height=2), hw.cylinder(3, 2)),
            (hw.sphere(diameter=6), hw.sphere(3)),
            (hw.cone(bottom_diameter=6, top_diameter=2, height=4), hw.cone(3, 1, 4)),
            (hw.torus(major_diameter=20, minor_diameter=4), hw.torus(10, 2)),
            (hw.tube(outer_diameter=20, inner_diameter=16, height=4), hw.tube(10, 8, 4)),
        ):
            self.assertEqual(a.volume, b.volume)
        self.assertAlmostEqual(hw.tube(10, 8, 4).volume, 144 * PI)


class Patterns(unittest.TestCase):
    def test_points(self):
        self.assertEqual(hw.grid_points((2, 2), (3, 4)), [(0, 0), (3, 0), (0, 4), (3, 4)])
        points = hw.grid_points((1, 2), (3, 4), first=(1, 1, 7))
        self.assertEqual(points, [(1, 1, 7), (1, 5, 7)])
        self.assertEqual(len(hw.grid_points((2, 3, 4), (1, 1, 1))), 24)
        self.assertEqual(hw.grid_points((2, 1, 2), (1, 1, 5))[3], (1, 0, 5))
        ring = hw.round_points(4, 5, center=(1, 2, 3))
        for got, want in zip(ring, [(6, 2, 3), (1, 7, 3), (-4, 2, 3), (1, -3, 3)]):
            for a, b in zip(got, want):
                self.assertAlmostEqual(a, b)
        self.assertEqual(hw.round_points(0, 5), [])
        self.assertAlmostEqual(hw.round_points(6, diameter=4, start=PI / 2)[0][1], 2)

    def test_copies(self):
        pin = hw.cylinder(1, 5, at=(2, 2, 0)).named("Pin")
        grid = pin.grid_pattern((3, 2), (10, 20))
        self.assertEqual([b.name for b in grid], ["Pin"] * 6)
        self.assertAlmostEqual(grid[5].bounds.min.x, 21)
        self.assertAlmostEqual(grid[5].bounds.min.y, 21)
        placed = pin.at_points([(1, 2), (1, 2, 3), hw.Frame.YZ])
        self.assertAlmostEqual(placed[0].bounds.min.z, 0)
        self.assertAlmostEqual(placed[1].bounds.min.z, 3)
        self.assertAlmostEqual(placed[2].bounds.max.x, 5)
        self.assertEqual(pin.at_points([]), [])

    def test_lists_of_tools(self):
        plate, drills = hw.block(40, 10, 5), hw.cylinder(2, 5, at=(5, 5, 0))
        row = drills.linear_pattern(4, (10, 0, 0))
        self.assertAlmostEqual((plate - row).volume, 2000 - 80 * PI)
        self.assertAlmostEqual((plate - (row[:2], [row[2:]])).volume, 2000 - 80 * PI)
        self.assertAlmostEqual((plate - (b for b in row)).volume, 2000 - 80 * PI)
        self.assertAlmostEqual((plate + [b.translate(0, 0, 5) for b in row]).volume, 2000 + 80 * PI)
        common = plate & [hw.block(20, 10, 5), hw.block(20, 10, 5, at=(10, 0, 0))]
        self.assertAlmostEqual(common.volume, 500)
        file = hw.from_bytes(hw.to_bytes(row, "step", names=["a", "b", "c", "d"]))
        self.assertAlmostEqual((plate - file).volume, 2000 - 80 * PI)


class Choices(unittest.TestCase):
    """A block of 20 x 10 x 5 with a boss of radius 3 and a hole of radius 1 through both,
    in any place."""

    def test_faces_and_edges(self):
        base = hw.block(20, 10, 5) + hw.cylinder(3, 9, at=(10, 5, 0)) - hw.cylinder(1, 9, at=(10, 5, 0))
        frames = [hw.Frame(), hw.Frame((1e4, -5, 7), z=(1, 2, -1), x=(0, 1, 3)), hw.Frame.XZ]
        for frame in frames:
            part = base.place(frame)
            up, p = frame.z, frame.point
            self.assertEqual(len(part.find_faces()), 9)
            self.assertEqual(len(part.find_faces("cylinder", axis=-up)), 2)
            [wall] = part.find_faces("cylinder", outward=False)
            self.assertAlmostEqual(wall.surface.radius, 1)
            self.assertEqual(part.find_faces(diameter=2), [wall])
            self.assertEqual(len(part.find_faces(normal=up)), 2)
            [top] = part.find_faces(normal=up, touching=p(1, 1, 5))
            self.assertEqual(len(part.find_edges(parallel=up)), 4)
            self.assertEqual(len(part.find_edges(of=top)), 5)
            self.assertEqual(len(part.find_edges("line", of=top)), 4)
            [foot] = part.find_edges(bend="concave")
            self.assertEqual(part.find_edges(between=[top, part.find_faces(radius=3)]), [foot])
            self.assertEqual(part.find_edges(between=top), [])
            self.assertEqual(part.find_edges(of=[]), [])
            self.assertEqual(len(part.find_edges(axis=up, radius=1)), 2)
            self.assertEqual(len(part.find_edges(touching=p(0, 0, 5))), 3)
            tagged = part.tag(5, [top, wall.id])
            self.assertEqual({f.id for f in tagged.find_faces(tag=5)}, {top.id, wall.id})
            self.assertEqual(len(tagged.find_faces(tag=0)), 7)

    def test_smooth_edges(self):
        pill = hw.extrude(hw.Profile().slot((0, 0), (10, 0), 3), 5)
        self.assertEqual(len(pill.find_edges(bend="smooth")), 4)
        self.assertEqual(len(pill.find_edges(bend="convex")), 8)
        self.assertEqual(pill.find_edges(bend="concave"), [])


if __name__ == "__main__":
    unittest.main()
