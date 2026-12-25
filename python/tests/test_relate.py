"""Distances, clashes, sections and splits, files with versions, and reports."""

import math
import tempfile
import unittest
from pathlib import Path

import heartwood as hw

PI = math.pi


class Relations(unittest.TestCase):
    def test_distance(self):
        block, ball = hw.block(2, 2, 1), hw.sphere(1.5, at=(1, 1, 5))
        d = block.distance(ball)
        self.assertEqual((d, d.clash, d.points), (2.5, None, ((1, 1, 1), (1, 1, 3.5))))
        self.assertEqual(d.on[0], block.find_face(facing=(0, 0, 1)))
        self.assertIs(d.on[1].body, ball)
        self.assertTrue(2 < d < 3 and "2.5: apart" in repr(d), repr(d))
        self.assertTrue(block.closer_than(ball, 2.6))
        self.assertFalse(block.closer_than(ball, 2.5))
        with self.assertRaisesRegex(hw.ArgumentError, "the clearance is -1"):
            block.closer_than(ball, -1)

        corner = block.distance(hw.block(1, 1, 1, at=(3, 3, 2)))
        self.assertAlmostEqual(corner, math.sqrt(3))
        self.assertEqual([type(x) for x in corner.on], [hw.Vertex, hw.Vertex])
        # `if a.clash(b)` says whether they meet.
        self.assertIsNone(block.clash(ball))
        self.assertEqual(block.clash(hw.block(1, 1, 1, at=(2, 0, 0))), "touch")
        inner = hw.block(0.5, 0.5, 0.5, at=(0.5, 0.5, 0.2))
        self.assertEqual(block.clash(inner), "overlap")
        self.assertEqual(block.distance(inner), 0)
        with self.assertRaisesRegex(hw.RelateError, "has no faces"):
            block.distance(hw.empty())

    def test_group(self):
        bricks = hw.block(1, 1, 1).linear_pattern(5, (1.5, 0, 0))
        wide = hw.block(1.4, 1, 1, at=(3, 0, 1))
        group = hw.Group(bricks, wide)
        self.assertEqual(len(group.bodies), 6)
        [pair] = group.clashes()
        self.assertEqual((pair.a, pair.b, pair.clash, pair.distance), (2, 5, "touch", 0))
        pairs = group.clashes(0.6)
        near = [(0, 1), (1, 2), (1, 5), (2, 3), (2, 5), (3, 4), (3, 5)]
        self.assertEqual([p[:2] for p in pairs], near)
        self.assertAlmostEqual(pairs[0].distance, 0.5)
        self.assertIs(pairs[0].distance.on[1].body, bricks[1])
        index, d = group.nearest(hw.sphere(1, at=(6.5, 0.5, -9)))
        self.assertEqual((index, d), (4, 8))
        index, c = group.closest((0.5, 0.5, -3))
        self.assertEqual((index, c.distance, c.kind), (0, 3, "face"))
        index, c = group.closest((0.5, 0.5, 0.5))
        self.assertEqual((index, c.distance, c.kind, c.id), (0, 0, None, None))
        self.assertEqual((hw.Group().closest((0, 0, 0)), hw.Group([]).clashes()), (None, []))
        self.assertIsNone(hw.Group(hw.empty()).nearest(wide))

    def test_section(self):
        part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
        cut = part.section((0, 0, 2))
        self.assertAlmostEqual(cut.area, 200 - 4 * PI)
        outer, hole = cut.outlines
        self.assertEqual((len(outer.curves), outer.is_hole), (4, False))
        self.assertTrue(hole.is_hole)
        [ring] = hole.curves
        self.assertEqual((ring.kind, ring.curve.radius, ring.face.kind), ("circle", 2, "cylinder"))
        self.assertEqual(ring.curve.frame.z, (0, 0, -1))
        self.assertGreater(len(ring.line(0.001)), len(ring.line(0.1)))
        for a, b in zip(outer.curves, outer.curves[1:] + outer.curves[:1]):
            self.assertEqual(a.end, b.start)
            self.assertAlmostEqual((a.end - a.start).unit().dot(a.curve.frame.z), 1)
        self.assertEqual(cut.frame.z, (0, 0, 1))
        self.assertIn("2 outlines", repr(cut))
        # A frame says which plane, and a section can be used again.
        side = part.section(hw.Frame.YZ.at((10, 0, 0)))
        self.assertAlmostEqual(side.area, 5 * (10 - 4))
        plate = hw.extrude(side.profile(), 1)
        self.assertAlmostEqual(plate.volume, 30)
        moved = hw.extrude(side.profile().placed((0, 0, 0)), 1)
        self.assertAlmostEqual(moved.volume, 30)
        with self.assertRaisesRegex(hw.ArgumentError, "is complete"):
            side.profile().circle((0, 0), 1)
        self.assertTrue(part.section((0, 0, 9)).is_empty)

    def test_split(self):
        ball = hw.sphere(3).named("Ball")
        below, above = ball.split((0, 0, 1))
        self.assertAlmostEqual(below.volume + above.volume, ball.volume)
        self.assertAlmostEqual(above.volume, PI * 4 * (9 - 2) / 3)
        self.assertEqual((below.name, above.name), ("Ball", "Ball"))
        below, above = ball.split(hw.Frame.YZ.at((9, 0, 0)))
        self.assertTrue(above.is_empty)


class Files(unittest.TestCase):
    def setUp(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        self.place = Path(place.name)

    def test_own_format(self):
        part = (hw.block(9, 9, 3) - hw.cylinder(2, 3, at=(4, 4, 0))).tag(7).named("Part")
        ids = [f.id for f in part.faces]
        part.save(self.place / "part.hw")
        [again] = hw.load(self.place / "part.hw").bodies
        self.assertEqual((again.name, again.volume), ("Part", part.volume))
        self.assertEqual([(f.id, f.tag) for f in again.faces], [(i, 7) for i in ids])
        # The same bytes, so nothing was lost.
        data = part.to_bytes("heartwood")
        self.assertEqual(again.to_bytes("heartwood"), data)
        self.assertEqual(hw.from_bytes(data).names, ["Part"])

        # From STEP and back.
        hw.save(self.place / "kit.step", [part, hw.sphere(2).named("Ball")])
        hw.save(self.place / "kit.hw", hw.load(self.place / "kit.step"))
        kit = hw.load(self.place / "kit.hw")
        self.assertEqual((kit.names, kit.warnings), (["Part", "Ball"], []))
        hw.save(self.place / "again.step", kit)
        self.assertEqual(hw.load(self.place / "again.step").names, ["Part", "Ball"])
        hw.save(self.place / "two.hw", [again, again], names=["a", ""])
        self.assertEqual(hw.load(self.place / "two.hw").names, ["a", ""])
        with self.assertRaisesRegex(TypeError, "no option 'unit'"):
            part.to_bytes("heartwood", unit="mm")
        with self.assertRaisesRegex(hw.ArgumentError, "1 names for 2 bodies"):
            hw.to_bytes([part, part], "heartwood", names=["x"])
        with self.assertRaisesRegex(hw.KindError, "is a mesh, and a file of Heartwood"):
            hw.to_bytes(part.mesh(), "heartwood")

    def test_versions(self):
        path = self.place / "model.hw"
        model = hw.Versions(path)
        self.assertEqual((len(model), path.exists()), (0, False))
        plate = hw.block(60, 60, 5).named("Plate")
        model.append(plate)
        for i in range(20):
            [plate] = model[-1].bodies
            size = path.stat().st_size
            model.append(plate - hw.cylinder(1, 5, at=(5 + 5 * (i % 10), 5 + 9 * (i // 10), 0)))
        # The last step, however large the plate is by now.
        self.assertLess(path.stat().st_size - size, 2500)
        model.append([plate, hw.sphere(3)], names=["A", "B"])

        again = hw.Versions(path)
        self.assertEqual((len(again), again[-1].names, again[0].names), (22, ["A", "B"], ["Plate"]))
        self.assertEqual([len(v.bodies[0].faces) for v in again[:3]], [6, 7, 8])
        self.assertEqual(len(again[20].bodies[0].faces), 26)
        self.assertEqual(hw.load(path).names, ["A", "B"])
        self.assertIn("22 in ", repr(again))
        self.assertRaises(IndexError, lambda: again[22])

        # Somebody else was there.
        again.append(plate)
        with self.assertRaisesRegex(hw.FileError, "has changed since it was opened"):
            model.append(plate)
        # The power failed while a version was written.
        path.write_bytes(path.read_bytes()[:-9])
        torn = hw.Versions(path)
        with self.assertWarnsRegex(hw.HeartwoodWarning, "damaged or not complete"):
            self.assertEqual(torn[-1].names, ["A", "B"])
        torn.append(plate)
        self.assertEqual(len(hw.Versions(path)), 23)

        path.write_bytes(b"HWOOD, but not really")
        with self.assertRaisesRegex(hw.DamagedError, "not a file of Heartwood"):
            hw.load(path)


class Reports(unittest.TestCase):
    def test_a_step_that_keeps_all_numbers(self):
        block = hw.block(1, 2, 3)
        moved = block.translate(1, 0, 0)
        report = hw.Report.same(block, moved)
        top = block.find_face(facing=(0, 0, 1))
        [after] = report.faces.after(top)
        self.assertEqual((after, after.body), (moved.face(top.id), moved))
        self.assertEqual(report.faces.before(after), [top])
        self.assertEqual(report.edges.after(block.edge(3)), [moved.edge(3)])
        self.assertEqual(report.vertices.before(moved.vertex(5)), [block.vertex(5)])
        self.assertEqual((report.faces.added, report.edges.gone, report.changed), ([], [], []))
        self.assertEqual(report.tolerance, 1e-7)

        turned = moved.rotate(1)
        both = report.then(hw.Report.same(moved, turned))
        self.assertEqual((both.inputs, both.result), ((block,), turned))
        self.assertEqual(both.faces.after(top), [turned.face(top.id)])
        with self.assertRaisesRegex(hw.ArgumentError, "did not work on the result"):
            report.then(hw.Report.same(block))
        report.then(hw.Report.same(block), input=0)
        with self.assertRaisesRegex(hw.ArgumentError, "does not belong to an input"):
            report.faces.after(after)
        with self.assertRaisesRegex(hw.KindError, "a face is needed here, not Edge"):
            report.faces.after(block.edges[0])

    def test_operations_take_a_report(self):
        # The kernel gives none for them yet, and says so.
        a, b = hw.block(1, 2, 3), hw.sphere(1)
        for call in [a.union, a.intersect, a.subtract, lambda *x, **k: hw.union(a, *x, b, **k)]:
            self.assertGreater(call(b).volume, 0)
            with self.assertRaisesRegex(hw.ArgumentError, "no report yet"):
                call(b, report=True)
