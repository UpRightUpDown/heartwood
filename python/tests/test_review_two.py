"""What a second review of the Python package found, and two random tests with judges of
their own. An expected failure shows a fault, and its text says what is wrong. The report is
docs/research/review-interfaces-2.md."""

import math
import os
import random
import re
import struct
import tempfile
import unittest
import warnings
import zlib
from pathlib import Path

import heartwood as hw


def said(action):
    """What an action gives, and the texts of its warnings."""
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        result = action()
    return result, [str(w.message) for w in caught]


class Holes(unittest.TestCase):
    @unittest.expectedFailure
    def test_a_counterbore_in_the_air_is_noticed(self):
        """A place of two numbers starts at the top of the whole body. Over a lower face the
        room for the head is cut into the air, and nothing says so."""
        part = hw.block(40, 20, 5) + hw.block(10, 20, 20)
        drilled, notes = said(lambda: part.hole((30, 10), 4, counterbore=(8, 3)))
        want = math.pi * (16 * 3 + 4 * 2)
        self.assertTrue(notes or abs(part.volume - drilled.volume - want) < 1e-6)

    @unittest.expectedFailure
    def test_a_blind_hole_is_as_deep_as_asked(self):
        """The top is that of `bounds`, which is too high over a piece of a ring. This one ends
        at 12 and its box at 12.0146, so the hole is 0.0146 too shallow."""
        ring = hw.torus(10, 5, at=hw.Frame.XZ) - hw.block(40, 40, 40, at=(-20, -20, 12))
        depth = 4 * (ring.volume - ring.hole((0, 0), 1, depth=1).volume) / math.pi
        self.assertAlmostEqual(depth, 1, 6)


class Words(unittest.TestCase):
    @unittest.expectedFailure
    def test_every_operation_gives_a_report(self):
        """`union`, `intersect` and `subtract` take `report=True`, and the help of `Report`
        says that they give one. All of them refuse it."""
        a, b = hw.block(4, 4, 4), hw.block(4, 4, 4, at=(1, 1, 1))
        for name in ("union", "subtract", "intersect"):
            body, report = getattr(a, name)(b, report=True)
            self.assertIs(report.result, body)

    @unittest.expectedFailure
    def test_closest_means_the_same_everywhere(self):
        """For a point inside, `Body.closest` measures to the boundary and `Group.closest`
        gives 0."""
        cube = hw.block(4, 4, 4)
        there = hw.Group(cube).closest((2, 2, 2))
        self.assertEqual(cube.closest((2, 2, 2)).distance, there[1].distance)

    @unittest.expectedFailure
    def test_points_of_a_grid_fit_every_function_that_moves(self):
        """`grid_points` gives points of two numbers. `hole` and `at_points` take them, and
        `translate` and the `at` of a body do not."""
        first = hw.grid_points((2, 2), (5, 5))[1]
        self.assertEqual(hw.block(1, 1, 1).translate(first).bounds.min, (5, 0, 0))
        self.assertEqual(hw.block(1, 1, 1, at=first).bounds.min, (5, 0, 0))

    def test_a_check_with_a_tolerance_means_it(self):
        """A gap that an edge knows about counts like any other. It did not when the review
        began, and the command line called the same body faulty."""
        text = hw.block(5, 5, 5).to_bytes("step").decode()
        lines = text.splitlines()

        def after(start):
            return next(i for i, line in enumerate(lines) if line.startswith(start))

        plane = next(line for line in lines if "=PLANE(" in line)
        place = lines[after(plane.split(",")[1].rstrip(");") + "=")]
        point = after(place.split(",")[1] + "=")
        lines[point] = lines[point].replace("(0.,0.,0.)", "(0.,0.,0.02)")
        file, _ = said(lambda: hw.from_bytes("\n".join(lines)))
        self.assertTrue(len(file) == 0 or not file[0].is_valid)


class Files(unittest.TestCase):
    @unittest.expectedFailure
    def test_a_picture_is_saved_like_every_other_file(self):
        """`Picture.save` writes over the old file at once, and its errors are none of
        Heartwood's."""
        with tempfile.TemporaryDirectory() as folder:
            with self.assertRaises(hw.FileError):
                hw.block(1, 1, 1).draw().save(Path(folder, "no folder", "a.svg"))

    @unittest.expectedFailure
    def test_a_picture_leaves_a_link_and_the_file_behind_it_whole(self):
        """Another name of the old file sees the new contents while they are written. The other
        writers make a new file and rename it."""
        with tempfile.TemporaryDirectory() as folder:
            path, other = Path(folder, "a.svg"), Path(folder, "b.svg")
            path.write_text("old")
            os.link(path, other)
            hw.block(1, 1, 1).draw().save(path)
            self.assertEqual(other.read_text(), "old")


def pixels(png):
    """Whether each pixel of an image is covered, as rows. The file has one block of data, and
    every row is the difference from the one above."""
    width, height = struct.unpack(">II", png[16:24])
    start = png.index(b"IDAT")
    size = struct.unpack(">I", png[start - 4 : start])[0]
    data = zlib.decompress(png[start + 4 : start + 4 + size])
    above, out = bytes(4 * width), []
    for y in range(height):
        row = data[y * (4 * width + 1) + 1 : (y + 1) * (4 * width + 1)]
        above = bytes((a + b) & 255 for a, b in zip(above, row))
        out.append([above[4 * x + 3] > 127 for x in range(width)])
    return out


class Untested(unittest.TestCase):
    """Promises that no test noticed when the code was broken on purpose."""

    def test_touching_stops_at_the_border(self):
        part = hw.block(20, 10, 5) - hw.block(6, 6, 5, at=(7, 2, 0))
        top = part.find_face(facing=(0, 0, 1))
        self.assertIn(top, part.find_faces(touching=(1, 1, 5)))
        # In the plane of the top, but in the opening.
        self.assertEqual(part.find_faces(touching=(10, 5, 5)), [])

    def test_a_radius_is_compared_to_a_millionth(self):
        for radius in (0.01, 3.0, 4000.0):
            pin = hw.cylinder(radius, 5)
            self.assertEqual(len(pin.find_faces(radius=radius * (1 + 1e-8))), 1)
            off = 1e-5 * max(radius, 1)
            self.assertEqual(pin.find_faces(radius=radius + off), [])
            self.assertEqual(pin.find_edges(radius=radius + off), [])

    def test_the_numbers_of_an_arc_lead_from_its_start_to_its_end(self):
        shape = hw.Profile().rectangle((0, 0), (30, 20), radius=4)
        arcs = 0
        for view in ("top", "bottom", "iso", (1, 2, -3)):
            for line in hw.extrude(shape, 5).draw(view).lines:
                if line.shape not in ("circle", "ellipse"):
                    continue
                arcs += 1
                for angle, want in ((line.angle, line.start), (line.angle + line.turn, line.end)):
                    x, y = line.radius * math.cos(angle), line.minor_radius * math.sin(angle)
                    c, s = math.cos(line.tilt), math.sin(line.tilt)
                    self.assertAlmostEqual(line.center[0] + c * x - s * y, want[0], 6)
                    self.assertAlmostEqual(line.center[1] + s * x + c * y, want[1], 6)
        self.assertGreater(arcs, 8)

    def test_faces_that_lie_back_to_back_have_no_bend(self):
        """The body ends in a feather edge under an arc that leaves the line smoothly."""
        shape = hw.Profile().move_to(0, 0).line_to(4, 0).line_to(4, 2)
        sliver = hw.extrude(shape.arc_to((0, 5), (0, 0), clockwise=True).close(), 2)
        bends = [sliver.find_edges(bend=b) for b in ("convex", "concave", "smooth")]
        self.assertEqual(list(map(len, bends)), [8, 0, 0])
        tip = sliver.find_edge((0, 0, 1), along=(0, 0, 1))
        self.assertNotIn(tip, bends[0])

    def test_the_deviation_of_a_mesh_is_a_bound(self):
        """Points of the triangles against the formula, also for a body that was scaled."""
        dice = random.Random(1225)
        for _ in range(60):
            size, factor = 10 ** dice.uniform(-1, 3), 10 ** dice.uniform(-1, 1)
            thin = dice.uniform(0.1, 0.9) * size
            chord = size * 10 ** dice.uniform(-2.5, -0.5)
            ring = hw.torus(size / factor, thin / factor).scale(factor)
            mesh = ring.mesh(chord, dice.choice((0.5, 1.5, 3)))
            with self.subTest(size=size, thin=thin, chord=chord):
                points = mesh.positions.tolist()
                off = 0.0
                for triangle in mesh.triangles.tolist():
                    for weights in ((1 / 3, 1 / 3, 1 / 3), (0.5, 0.5, 0), (0, 0.5, 0.5)):
                        corners = [points[i] for i in triangle]
                        x, y, z = (
                            sum(w * c[k] for w, c in zip(weights, corners)) for k in range(3)
                        )
                        off = max(off, abs(math.hypot(math.hypot(x, y) - size, z) - thin))
                self.assertLessEqual(off, mesh.deviation + 1e-9 * size)
                self.assertLessEqual(mesh.deviation, chord * (1 + 1e-9))

    def test_an_image_keeps_the_proportions(self):
        for size in ((200, 100), (100, 200)):
            rows = pixels(hw.block(30, 20, 5).image(*size, eye=(0, 0, 1)))
            wide = max(map(sum, rows))
            high = sum(map(any, rows))
            self.assertAlmostEqual(wide / high, 1.5, 1)


class Cells:
    """Boxes along the axes, as cells of the grid that all their sides make together."""

    def __init__(self, boxes, inside):
        self.lines = [sorted({v for b in boxes for v in b[a]}) for a in range(3)]
        sizes = [range(len(line) - 1) for line in self.lines]
        self.full = {
            (i, j, k): inside([self._middle(a, n) for a, n in enumerate((i, j, k))])
            for i in sizes[0]
            for j in sizes[1]
            for k in sizes[2]
        }

    def _middle(self, axis, n):
        return (self.lines[axis][n] + self.lines[axis][n + 1]) / 2

    def _length(self, axis, n):
        return self.lines[axis][n + 1] - self.lines[axis][n]

    @property
    def volume(self):
        sizes = (math.prod(map(self._length, range(3), c)) for c, full in self.full.items() if full)
        return math.fsum(sizes)

    def edges(self):
        """The lengths of all convex and of all concave edges, or None where cells meet along a
        line only."""
        out = [0.0, 0.0]
        for axis in range(3):
            b, c = (axis + 1) % 3, (axis + 2) % 3
            for n in range(len(self.lines[axis]) - 1):
                for j in range(len(self.lines[b])):
                    for k in range(len(self.lines[c])):
                        around = []
                        for u, v in ((-1, -1), (-1, 0), (0, -1), (0, 0)):
                            cell = [0, 0, 0]
                            cell[axis], cell[b], cell[c] = n, j + u, k + v
                            around.append(self.full.get(tuple(cell), False))
                        if sum(around) in (1, 3):
                            out[sum(around) == 3] += self._length(axis, n)
                        elif sum(around) == 2 and around[0] == around[3]:
                            return None
        return out


def holds(box, p):
    return all(low < x < high for (low, high), x in zip(box, p))


class Random(unittest.TestCase):
    def test_cuts_of_boxes_agree_with_a_grid_of_cells(self):
        """The volume, the lengths of convex and concave edges, the face that reaches farthest,
        and which tools cut nothing. Tools with a side in one plane may go unnamed, which is a
        known fault, so then only a wrong name counts."""
        dice, strict = random.Random(20261225), 0
        for case in range(250):
            size = 10 ** dice.uniform(-2, 4)

            def box():
                pairs = [sorted(dice.sample(range(7), 2)) for _ in range(3)]
                return [(low * size, high * size) for low, high in pairs]

            def solid(b):
                return hw.block(*(high - low for low, high in b), at=[low for low, _ in b])

            add = [box() for _ in range(dice.randint(1, 3))]
            tools = [box() for _ in range(dice.randint(1, 4))]
            before = Cells(add + tools, lambda p, add=add: any(holds(b, p) for b in add))
            inside = {c for c, full in before.full.items() if full}
            middles = [[before._middle(a, n) for a, n in enumerate(c)] for c in inside]
            idle = [i for i, t in enumerate(tools) if not any(holds(t, p) for p in middles)]
            after = Cells(
                add + tools,
                lambda p, add=add, tools=tools: any(holds(b, p) for b in add)
                and not any(holds(t, p) for t in tools),
            )
            with self.subTest(case=case, add=add, tools=tools):
                body = hw.union([solid(b) for b in add])
                part, notes = said(lambda b=body: b - [solid(t) for t in tools])
                self.assertAlmostEqual(part.volume / size**3, after.volume / size**3, 5)
                text = "".join(notes)
                if part.is_empty:
                    self.assertIn("left nothing", text)
                    continue
                planes = [{(a, x) for a in range(3) for x in t[a]} for t in tools]
                if len(set().union(*planes)) < sum(map(len, planes)):
                    several = r"\d+ of \d+ tools cut nothing: numbers ([\d, ]+)"
                    listed = re.match(rf"tool (\d+) of|{several}", text)
                    named = re.findall(r"\d+", listed[1] or listed[2]) if listed else []
                    self.assertLessEqual(set(map(int, named)), set(idle))
                elif len(idle) == len(tools):
                    self.assertIn("changed nothing", text)
                elif len(idle) == 1:
                    self.assertTrue(text.startswith(f"tool {idle[0]} of {len(tools)}"), text)
                elif idle:
                    self.assertIn(f"numbers {', '.join(map(str, idle))}, counted", text)
                else:
                    self.assertEqual(text, "")
                strict += bool(idle)
                want = after.edges()
                if want:
                    for bend, length in zip(("convex", "concave"), want):
                        found = math.fsum(e.length for e in part.find_edges(bend=bend))
                        self.assertAlmostEqual(found / size, length / size, 4)
                for way in ((1, 0, 0), (0, -1, 0), (0, 0, 1)):
                    top = part.find_face(facing=way).point
                    most = max(hw.Vec3(*way).dot(v.point) for v in part.vertices)
                    self.assertAlmostEqual(hw.Vec3(*way).dot(top) / size, most / size, 5)
        self.assertGreater(strict, 50)

    def test_holes_have_the_volume_of_the_formula(self):
        """On a block in any place, with every head, over six decades of size."""
        dice = random.Random(251226)
        for case in range(400):
            size = 10 ** dice.uniform(-2, 4)
            far = 1e5 * size if case % 3 == 0 else 0
            if far > 1e6:
                far = 1e6

            def three(s):
                return [dice.uniform(-s, s) for _ in range(3)]

            frame = hw.Frame(three(far), z=three(1), x=three(1)) if case % 4 else hw.Frame()
            x, y, z = (size * dice.uniform(0.3, 3) for _ in range(3))
            d = min(x, y) * dice.uniform(0.05, 0.3)
            depth = None if dice.random() < 0.5 else z * dice.uniform(0.2, 0.9)
            deep = depth or z
            wide, angle = d * dice.uniform(1.1, 1.6), dice.uniform(0.8, 2.5)
            sink = (wide - d) / 2 / math.tan(angle / 2)
            options, head = {}, 0.0
            if case % 3 == 1:
                options["counterbore"] = (wide, 0.4 * deep)
                head = math.pi / 4 * (wide**2 - d**2) * 0.4 * deep
            elif case % 3 == 2 and sink < 0.9 * deep:
                options["countersink"] = (wide, angle)
                head = math.pi / 12 * sink * (wide**2 + wide * d - 2 * d**2)
            at = frame.point(dice.uniform(wide, x - wide), dice.uniform(wide, y - wide), z)
            place = hw.Frame(at, z=frame.z, x=frame.x)
            with self.subTest(case=case, size=size, far=far, options=options):
                block = hw.block(x, y, z, at=frame)
                part, notes = said(lambda b=block: b.hole(place, d, depth, **options))
                self.assertEqual(notes, [])
                part.check()
                want = math.pi / 4 * d * d * deep + head
                near = 1e-6 * (x * y + y * z + z * x) + 1e-9 * x * y * z
                self.assertLess(abs(block.volume - part.volume - want), near)
                walls = part.find_faces("cylinder", diameter=d, outward=False, axis=frame.z)
                self.assertEqual(len(walls), 1)
                again, notes = said(lambda p=part: p.hole(place, 0.9 * d, depth))
                self.assertEqual(len(notes), 1)
                self.assertLess(abs(again.volume - part.volume), near)


if __name__ == "__main__":
    unittest.main()
