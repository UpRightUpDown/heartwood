import copy
import math
import unittest

import heartwood as hw

PI = math.pi


class Volumes(unittest.TestCase):
    def near(self, body, volume, area=None):
        self.assertAlmostEqual(body.volume, volume, delta=1e-9 * volume)
        if area is not None:
            self.assertAlmostEqual(body.area, area, delta=1e-9 * area)
        body.check()

    def test_primitives(self):
        self.near(hw.block(2, 3, 4), 24, 52)
        self.near(hw.cylinder(2, 5), 20 * PI, 28 * PI)
        self.near(hw.cone(3, 0, 4), 12 * PI, 24 * PI)
        self.near(hw.cone(1, 2, 3), 7 * PI)
        self.near(hw.sphere(3), 36 * PI, 36 * PI)
        self.near(hw.torus(5, 1), 10 * PI**2, 20 * PI**2)
        self.near(hw.prism([(0, 0), (4, 0), (0, 3)], 2), 12)
        self.near(hw.prism([(0, 0), (0, 3), (4, 0)], 2), 12)
        self.assertEqual(hw.empty().volume, 0)
        self.assertTrue(hw.empty().is_empty)
        self.assertIsNone(hw.empty().bounds)

    def test_booleans(self):
        a, b = hw.block(4, 4, 4), hw.block(4, 4, 4, at=(2, 2, 2))
        self.near(a + b, 120)
        self.near(a | b, 120)
        self.near(a - b, 56)
        self.near(a & b, 8)
        self.near(a.union(b), 120)
        self.near(a.intersect(b), 8)
        self.near(a.subtract(b), 56)
        self.near(a, 64)
        self.near(b, 64)
        hw.audit_boolean(a, b, a - b, "subtract")
        with self.assertRaises(hw.InvalidBodyError):
            hw.audit_boolean(a, b, a + b, "subtract")

    def test_many_tools(self):
        drills = [hw.cylinder(1, 2, at=(5 * i + 3, 3, 0)) for i in range(20)]
        part = hw.block(110, 6, 2).subtract(*drills)
        self.near(part, 1320 - 40 * PI)
        self.near(hw.block(1, 1, 1).subtract(), 1)
        self.near(sum(drills), 40 * PI)

    def test_transforms(self):
        a = hw.block(1, 2, 3)
        self.assertEqual(a.translate(1, 2, 3).bounds, ((1, 2, 3), (2, 4, 6)))
        self.assertEqual(a.place((5, 0, 0)).bounds.min, (5, 0, 0))
        self.near(a.scale(2), 48)
        self.near(a.scale(2, about=(1, 1, 1)), 48)
        turned = a.rotate(PI / 2, (0, 0, 5), about=(1, 0, 0))
        self.assertAlmostEqual(turned.bounds.max.x, 1)
        self.assertAlmostEqual(turned.bounds.min.y, -1)
        mirrored = a.mirror((1, 0, 0))
        self.near(mirrored, 6)
        self.assertEqual(mirrored.bounds.min.x, -1)
        matrix = [[0, -2, 0, 7], [2, 0, 0, 0], [0, 0, 2, 0]]
        moved = a.transform(matrix)
        self.near(moved, 48)
        self.assertEqual(moved.bounds, ((3, 0, 0), (7, 2, 6)))
        self.assertEqual(a.transform([*matrix, [0, 0, 0, 1]]).bounds, moved.bounds)
        on_frame = a.place(hw.Frame((0, 0, 1), z=(1, 0, 0), x=(0, 1, 0)))
        self.assertAlmostEqual(on_frame.bounds.max.x, 3)

    def test_mass(self):
        m = hw.block(2, 4, 6).mass
        self.assertAlmostEqual(m.volume, 48)
        for got, want in zip(m.centroid, (1, 2, 3)):
            self.assertAlmostEqual(got, want)
        for i, want in enumerate((208, 160, 80)):
            self.assertAlmostEqual(m.inertia[i][i], want)
            self.assertAlmostEqual(m.inertia[i][i - 1], 0)

    def test_a_body_is_its_own_copy(self):
        a = hw.block(1, 1, 1)
        self.assertIs(copy.copy(a), a)
        self.assertIs(copy.deepcopy([a])[0], a)
        self.assertEqual(repr(a), "<Body with 6 faces, 12 edges, 8 vertices>")

    def test_values(self):
        a = hw.Vec3(1, 2, 2)
        self.assertEqual(2 * a + (1, 0, 0) - a / 2, (2.5, 3, 3))
        self.assertEqual((1, 1, 1) - a, (0, -1, -1))
        self.assertEqual((a.length, a.dot((1, 1, 1)), a.cross((0, 0, 1))), (3, 5, (2, -1, 0)))
        f = hw.Frame((1, 2, 3), z=(0, 0, 9), x=(1, 1, 1))
        self.assertAlmostEqual(f.x.dot(f.z), 0)
        self.assertAlmostEqual(f.point(1, 0).y, 2 + math.sqrt(0.5))
        self.assertEqual(hw.block(2, 4, 6).bounds.center, (1, 2, 3))


class Questions(unittest.TestCase):
    def setUp(self):
        self.body = hw.block(10, 10, 10) - hw.cylinder(2, 10, at=(5, 5, 0))

    def test_points(self):
        sides = [p.side for p in self.body.locate_many([(1, 1, 1), (5, 5, 5), (0, 5, 5)])]
        self.assertEqual(sides, ["inside", "outside", "boundary"])
        self.assertEqual(self.body.face(self.body.locate((0, 5, 5)).face).kind, "plane")
        self.assertIsNone(self.body.locate((1, 1, 1)).face)
        self.assertTrue(self.body.contains((0, 0, 0)))
        self.assertFalse(self.body.contains((5, 5, 5)))
        self.assertEqual(self.body.locate_many([]), [])

    def test_closest(self):
        c = self.body.closest((-3, 5, 5))
        self.assertEqual((c.point, c.distance, c.kind), ((0, 5, 5), 3, "face"))
        c = self.body.closest((-3, -4, -12))
        self.assertEqual((c.point, c.distance, c.kind), ((0, 0, 0), 13, "vertex"))
        self.assertEqual(self.body.vertex(c.id).point, (0, 0, 0))
        c = self.body.closest((-3, -4, 5))
        self.assertEqual((c.distance, c.kind), (5, "edge"))
        self.assertIsNone(hw.empty().closest((0, 0, 0)))

    def test_rays(self):
        hits = self.body.raycast((-1, 5, 5), (2, 0, 0))
        self.assertEqual([h.t for h in hits], [0.5, 2, 4, 5.5])
        self.assertEqual([h.enters for h in hits], [True, False, True, False])
        self.assertEqual(self.body.face(hits[1].face).kind, "cylinder")
        rays = [((-1, 5, 5), (1, 0, 0)), ((5, 5, -1), (0, 0, 1))]
        self.assertEqual([len(h) for h in self.body.raycast_many(rays)], [4, 0])
        first = self.body.first_hits(rays)
        self.assertEqual(first[0].point, (0, 5, 5))
        self.assertIsNone(first[1])

    def test_buffers_of_points(self):
        from array import array

        view = memoryview(array("d", [1, 1, 1, 5, 5, 5])).cast("B").cast("d", [2, 3])
        self.assertEqual([p.side for p in self.body.locate_many(view)], ["inside", "outside"])
        flat = memoryview(array("d", [1, 1, 1]))
        with self.assertRaises(hw.ArgumentError):
            self.body.locate_many(flat)

    def test_numpy(self):
        try:
            import numpy as np
        except ImportError:
            self.skipTest("numpy is not installed")
        grid = np.random.default_rng(1).uniform(-1, 11, (500, 3))
        inside = np.array([p.side == "inside" for p in self.body.locate_many(grid)])
        want = ((grid > 0) & (grid < 10)).all(1) & (np.hypot(*(grid[:, :2] - 5).T) > 2)
        self.assertTrue((inside == want).all())
        for other in (grid.astype("f"), np.asfortranarray(grid), grid[::2]):
            self.assertEqual(len(self.body.locate_many(other)), len(other))
        rays = np.zeros((4, 2, 3))
        rays[:, 0] = [-1, 5, 5]
        rays[:, 1, 0] = 1
        self.assertEqual(len(self.body.raycast_many(rays)[3]), 4)
        self.assertEqual(len(self.body.raycast_many(rays.reshape(4, 6))[3]), 4)

    def test_checks(self):
        self.body.check()
        self.assertEqual(self.body.audit(), 0)
        self.assertTrue(self.body.is_valid)


class Topology(unittest.TestCase):
    def test_a_block(self):
        body = hw.block(2, 3, 4)
        self.assertEqual((len(body.faces), len(body.edges), len(body.vertices)), (6, 12, 8))
        self.assertAlmostEqual(sum(f.area for f in body.faces), 52)
        for f in body.faces:
            self.assertEqual((f.kind, len(f.loops), len(f.edges)), ("plane", 1, 4))
            self.assertEqual(len(f.neighbors), 4)
            out = f.normal.dot(f.point - (1, 1.5, 2))
            self.assertAlmostEqual(out, abs(f.normal.dot((1, 1.5, 2))))
            self.assertEqual(f.normal, f.normal_at((50, 60, 70)))
            sign = 1 if f.is_outward else -1
            self.assertEqual(f.surface.frame.z * sign, f.normal)
        for e in body.edges:
            self.assertEqual(e.kind, "line")
            self.assertEqual((len(e.faces), len(e.vertices)), (2, 2))
            self.assertEqual(e.vertices[0].point, e.start)
            self.assertEqual(e.point(0), e.start)
            self.assertEqual(e.point(1), e.end)
            self.assertEqual(e.point(), (e.start + e.end) / 2)
            self.assertEqual(e.tangent(), (e.end - e.start).unit())
            self.assertEqual(e.line(), [e.start, e.end])
            for f in e.faces:
                self.assertIn(e, f.edges)

    def test_kinds(self):
        def surfaces(body):
            return {f.kind: f.surface for f in body.faces}

        self.assertEqual(surfaces(hw.cylinder(2, 3))["cylinder"].radius, 2)
        cone = surfaces(hw.cone(1, 2, 1))["cone"]
        self.assertAlmostEqual(cone.half_angle, PI / 4)
        torus = surfaces(hw.torus(5, 2))["torus"]
        self.assertEqual((torus.radius, torus.minor_radius), (5, 2))
        ball = hw.sphere(3).faces[0]
        self.assertEqual((ball.surface.radius, ball.loops), (3, []))
        rim = hw.cylinder(2, 3).edges[0]
        self.assertEqual((rim.kind, rim.curve.radius, rim.vertices), ("circle", 2, []))
        self.assertGreater(len(rim.line(chord=0.001)), 60)
        slanted = hw.cylinder(1, 9).intersect(
            hw.block(50, 50, 50, at=hw.Frame((0, 0, 4), z=(1, 0, 1))).translate(0, -25, 0)
        )
        ellipse = next(e.curve for e in slanted.edges if e.kind == "ellipse")
        self.assertAlmostEqual(ellipse.radius, math.sqrt(2))
        self.assertAlmostEqual(ellipse.minor_radius, 1)
        crossed = hw.cylinder(1, 9) - hw.cylinder(0.5, 9, at=hw.Frame((-4, 0, 4), z=(1, 0, 0)))
        curves = [e.curve for e in crossed.edges if e.kind == "intersection"]
        self.assertTrue(curves)
        self.assertIsNone(curves[0].frame)

    def test_shells(self):
        hollow = hw.block(9, 9, 9) - hw.sphere(2, at=(4, 4, 4))
        self.assertEqual(sorted(len(s) for s in hollow.shells), [1, 6])
        self.assertEqual(hw.empty().shells, [])

    def test_untouched_faces_keep_their_numbers(self):
        """The header promises this for the first body of a cut, and for the body
        with more faces in a union."""

        def planes(body):
            """Faces by number, as far as their surface and size go."""
            return {
                f.id: (tuple(f.normal), round(f.normal.dot(f.point), 9), round(f.area, 9))
                for f in body.faces
            }

        block = hw.block(10, 20, 30)
        corner = hw.block(5, 5, 5, at=(8, 17, 27))
        ridged = hw.block(4, 4, 4, at=(8, 8, 28)) - hw.block(1, 1, 9, at=(11, 11, 27))
        cases = {
            "cut": (block, block - corner),
            "many": (block, block.subtract(corner, hw.block(1, 1, 1, at=(-0.5, 4, 4)))),
            "union": (block, block + corner),
            # The second body has more faces, so its numbers stay.
            "second": (ridged, block + ridged),
        }
        for name, (before, after) in cases.items():
            with self.subTest(name):
                old, new = planes(before), planes(after)
                same = [i for i, f in old.items() if f in new.values()]
                self.assertTrue(same)
                for i in same:
                    self.assertEqual(new.get(i), old[i])

    def test_tags_are_inherited(self):
        block = hw.block(4, 4, 4).tag(7)
        pin = hw.cylinder(1, 9, at=(2, 2, -1)).tag(9)
        tags = sorted(f.tag for f in (block - pin).faces)
        self.assertEqual(tags, [7] * 6 + [9])
        common = block & hw.block(4, 4, 4, at=(1, 1, 1)).tag(9)
        self.assertEqual(sorted(f.tag for f in common.faces), [7] * 3 + [9] * 3)
        some = block.tag(2**64 - 1, [block.faces[2], block.faces[3].id])
        self.assertEqual([f.tag for f in some.faces].count(2**64 - 1), 2)
        self.assertEqual([f.id for f in some.faces], [f.id for f in block.faces])

    def test_parts_compare_by_body_and_number(self):
        a, b = hw.block(1, 1, 1), hw.block(1, 1, 1)
        self.assertEqual(a.face(0), a.faces[0])
        self.assertNotEqual(a.face(0), b.face(0))
        self.assertNotEqual(a.face(0), a.edge(0))
        self.assertEqual(len({*a.faces, *a.faces}), 6)


class Sweeps(unittest.TestCase):
    def test_profiles(self):
        p = hw.Profile().rectangle((0, 0), (10, 10)).circle((5, 5), 2)
        self.assertAlmostEqual(p.area, 100 - 4 * PI)
        self.assertAlmostEqual(hw.extrude(p, 3).volume, 300 - 12 * PI)
        self.assertAlmostEqual(hw.extrude(p, -3).bounds.min.z, -3)
        self.assertAlmostEqual(hw.extrude_between(p, 1, 2).bounds.min.z, 1)
        square = hw.Profile().rectangle((-5, -5), (5, 5))
        self.assertAlmostEqual(hw.extrude(square, (3, 0, 3)).volume, 300)
        slope = hw.extrude(square, 5, draft=math.atan(0.5))
        self.assertAlmostEqual(slope.volume, 5 * (100 + 25 + 50) / 3)
        self.assertAlmostEqual(hw.Profile().rectangle((0, 0), (4, 4), radius=1).area, 12 + PI)
        self.assertAlmostEqual(hw.Profile().slot((0, 0), (4, 0), 1).area, 8 + PI)
        self.assertAlmostEqual(hw.Profile().ellipse((0, 0), (3, 2), 0.5).area, 6 * PI)
        self.assertAlmostEqual(hw.Profile().polygon([(0, 0), (4, 0), (0, 3)]).area, 6)

    def test_arcs(self):
        half = PI / 2
        drawings = {
            "through": hw.Profile().move_to(-1, 0).arc_through((0, 1), (1, 0)),
            "around": hw.Profile().move_to(-1, 0).arc_to((0, 0), (1, 0), clockwise=True),
            "back": hw.Profile().move_to(1, 0).arc_to((0, 0), (-1, 0)),
            "ellipse": hw.Profile().move_to(1, 0).ellipse_arc_to((0, 0), (1, 1), 0, (-1, 0)),
        }
        for name, p in drawings.items():
            with self.subTest(name):
                self.assertAlmostEqual(p.close().area, half)
        round_end = hw.Profile().move_to(0, 0).line_to(4, 0).tangent_arc_to(4, 2)
        self.assertAlmostEqual(round_end.line_to(0, 2).close().area, 8 + half)

    def test_a_profile_can_grow_after_use(self):
        p = hw.Profile().rectangle((0, 0), (4, 4))
        self.assertAlmostEqual(p.area, 16)
        p.circle((2, 2), 1)
        self.assertAlmostEqual(p.area, 16 - PI)
        moved = p.placed((0, 0, 9))
        p.circle((0.5, 0.5), 0.1)
        self.assertAlmostEqual(hw.extrude(moved, 1).bounds.min.z, 9)
        self.assertAlmostEqual(moved.area, 16 - PI)

    def test_revolve(self):
        p = hw.Profile().rectangle((2, 0), (3, 1))
        self.assertAlmostEqual(hw.revolve(p, (0, 1, 0)).volume, 5 * PI)
        self.assertAlmostEqual(hw.revolve(p, (0, 1, 0), angle=PI).volume, 2.5 * PI)
        self.assertAlmostEqual(hw.revolve(p, (0, 1, 0), about=(1, 0, 0)).volume, 3 * PI)

    def test_pipe(self):
        path = hw.Path.through([(0, 0, 0), (0, 0, 20), (20, 0, 20)], radius=5)
        length = 30 + 2.5 * PI
        self.assertAlmostEqual(path.length, length)
        tube = hw.pipe(hw.Profile(path.start_frame).circle((0, 0), 1), path)
        self.assertAlmostEqual(tube.volume, PI * length)
        same = hw.Path((0, 0, 0)).line_to(0, 0, 15).tangent_arc_to(5, 0, 20).line_to(20, 0, 20)
        self.assertAlmostEqual(same.length, length)
        bent = hw.Path((0, 0, 0)).arc_through((1, 0, 1), (2, 0, 0)).close()
        self.assertAlmostEqual(bent.length, PI + 2)
        with self.assertRaises(hw.ArgumentError):
            path.line_to(0, 0, 0)
