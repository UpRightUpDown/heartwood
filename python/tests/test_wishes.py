"""What engineers asked for: patterns, names, picking, lengths, densities, units,
and assemblies that survive being read and written."""

import math
import tempfile
import unittest
import warnings
from pathlib import Path

import heartwood as hw

PI = math.pi


class Shapes(unittest.TestCase):
    def test_patterns(self):
        drill = hw.cylinder(1, 4, at=(5, 5, -1))
        row = drill.linear_pattern(4, (10, 0, 0))
        self.assertIs(row[0], drill)
        self.assertEqual([round(d.centroid.x, 9) for d in row], [5, 15, 25, 35])
        plate = hw.block(40, 10, 2)
        self.assertAlmostEqual(plate.subtract(row).volume, 800 - 8 * PI)
        self.assertAlmostEqual(plate.subtract(*row).volume, 800 - 8 * PI)
        self.assertAlmostEqual(plate.subtract(row[:2], row[2], row[3:]).volume, 800 - 8 * PI)
        ring = hw.cylinder(1, 2, at=(9, 0, 0)).round_pattern(6)
        self.assertEqual(len(ring), 6)
        self.assertAlmostEqual(sum((d.centroid for d in ring), hw.Vec3(0, 0, 0)).length, 6)
        few = hw.cylinder(1, 2, at=(9, 0, 0)).round_pattern(3, (0, 0, -1), angle=PI / 2)
        self.assertAlmostEqual(few[1].centroid.y, -9)
        self.assertAlmostEqual(few[2].centroid.x, -9)
        self.assertEqual((drill.linear_pattern(0, (1, 0, 0)), drill.round_pattern(0)), ([], []))

    def test_union_of_many(self):
        balls = hw.sphere(1).linear_pattern(30, (3, 0, 0))
        self.assertAlmostEqual(hw.union(balls).volume, 40 * PI)
        self.assertAlmostEqual(hw.union(*balls).volume, 40 * PI)
        self.assertAlmostEqual(balls[0].union(balls[1:]).volume, 40 * PI)
        self.assertTrue(hw.union().is_empty)
        with self.assertRaisesRegex(TypeError, "only bodies can be united, not Mesh"):
            hw.union(balls[0], balls[0].mesh())

    def test_lengths_of_edges(self):
        self.assertEqual({e.length for e in hw.block(1, 2, 3).edges}, {1, 2, 3})
        for e in hw.cylinder(2, 3).edges:
            self.assertAlmostEqual(e.length, 4 * PI)

    def test_mass_of_a_material(self):
        block = hw.block(100, 20, 10)
        self.assertEqual(block.mass.mass, block.volume)
        steel = block.mass.of_density(7850)
        self.assertAlmostEqual(steel.mass, 0.157)
        self.assertAlmostEqual(steel.volume, 20000)
        self.assertAlmostEqual(steel.inertia[0][0], 0.157 * (20**2 + 10**2) / 12)
        self.assertAlmostEqual(steel.of_density(2700).inertia[0][0], 0.054 * 500 / 12)
        self.assertEqual(hw.empty().mass.of_density(1).mass, 0)
        with self.assertRaisesRegex(hw.ArgumentError, "the density is -1"):
            block.mass.of_density(-1)

    def test_named_frames(self):
        profile = hw.Profile(hw.Frame.XZ).rectangle((0, 0), (3, 2))
        self.assertEqual(hw.extrude(profile, 1).bounds, ((0, -1, 0), (3, 0, 2)))
        profile = hw.Profile(hw.Frame.YZ.at((5, 0, 0))).rectangle((0, 0), (3, 2))
        self.assertEqual(hw.extrude(profile, 1).bounds, ((5, 0, 0), (6, 3, 2)))
        self.assertEqual(hw.Frame.XY, hw.Frame())
        self.assertEqual((hw.Frame.XZ.y, hw.Frame.YZ.y), ((0, 0, 1), (0, 0, 1)))

    def test_picking(self):
        part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
        top = part.find_face(facing=(0, 0, 1))
        self.assertEqual((top.kind, top.point.z), ("plane", 5))
        self.assertEqual(part.find_face(near=(3, 3, 1), facing=(0, 0, 1)), top)
        hole = part.find_face(near=(10, 5, 2))
        self.assertEqual(hole.kind, "cylinder")
        self.assertEqual(part.find_face(facing=(1, 0.2, 0)).point.x, 20)
        rim = part.find_edge(near=(10, 5, 5))
        self.assertEqual((rim.kind, rim.point().z), ("circle", 5))
        for along in ((1, 0, 0), (0, 1, 0), (0, 0, -1)):
            edge = part.find_edge(near=(20, 10, 5), along=along)
            self.assertAlmostEqual(abs(edge.tangent().dot(along)), 1)
            self.assertIn((20, 10, 5), (edge.start, edge.end))
        with self.assertRaises(hw.ArgumentError):
            part.find_face()
        with self.assertRaisesRegex(hw.NotFoundError, "no face of the body points that way"):
            hw.empty().find_face(facing=(0, 0, 1))

    def test_the_flat_top_comes_before_what_leans_next_to_it(self):
        """A chamfer and a round reach as high as the top that they end at."""
        outline = hw.Profile(hw.Frame.XZ).move_to(0, 0).line_to(20, 0).line_to(20, 8)
        outline.arc_to((18, 8), (18, 10)).line_to(3, 10).line_to(0, 9).close()
        part = hw.extrude(outline, 7)
        top = part.find_face(facing=(0, 0, 1))
        self.assertAlmostEqual(top.normal.z, 1)
        self.assertAlmostEqual(top.area, 15 * 7)
        self.assertEqual(part.find_face(near=(20, -3, 10), facing=(1, 0, 1)).kind, "cylinder")
        lying = hw.cylinder(2, 9, at=hw.Frame((0, 0, 5), z=(1, 0, 0)))
        self.assertEqual(lying.find_face(facing=(0, 0, 1)).kind, "cylinder")


class Names(unittest.TestCase):
    def setUp(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        self.place = Path(place.name)

    def test_a_name_stays_with_a_body(self):
        plate = hw.block(4, 4, 1).named("Plate")
        self.assertEqual((plate.name, hw.block(1, 1, 1).name), ("Plate", ""))
        pin = hw.cylinder(1, 1, at=(2, 2, 0)).named("Pin")
        for body in (plate - pin, plate + pin, plate & pin, plate.translate(1, 0, 0), plate.tag(3)):
            self.assertEqual(body.name, "Plate")
        self.assertEqual(plate.union(pin, pin).name, "Plate")
        self.assertEqual(repr(plate), "<Body 'Plate' with 6 faces, 12 edges, 8 vertices>")
        with self.assertRaises(hw.ArgumentError):
            plate.named("a\0b")
        with self.assertRaises(hw.KindError):
            plate.named(3)

    def names(self, objects, **options):
        return hw.from_bytes(hw.to_bytes(objects, "step", **options)).names

    def test_names_in_files(self):
        a, b, c = (hw.block(1, 1, i + 1) for i in range(3))
        self.assertEqual(self.names([a, b, c], names=["A", "B", "Käse"]), ["A", "B", "Käse"])
        self.assertEqual(self.names([a.named("A"), b.named("B")]), ["A", "B"])
        self.assertEqual(self.names(a.named("A")), ["A"])
        self.assertEqual(self.names(a.named("A"), name="Other"), ["Other"])
        self.assertEqual(self.names([a, b]), ["Part", "Part"])
        with self.assertRaisesRegex(hw.ArgumentError, "there are 2 names for 3 bodies"):
            self.names([a, b, c], names=["A", "B"])

    def test_units(self):
        body = hw.block(25.4, 10, 10)
        for unit, sign in {"mm": b".MILLI.", "cm": b".CENTI.", "in": b"INCH"}.items():
            data = body.to_bytes("step", unit=unit)
            self.assertIn(sign, data)
            self.assertAlmostEqual(hw.from_bytes(data).bodies[0].volume, 2540)
        self.assertIn(b"(1.,", body.to_bytes("step", unit="in").replace(b" ", b""))
        with self.assertRaisesRegex(hw.ArgumentError, "the unit must be one of mm, cm, m, in"):
            body.to_bytes("step", unit="feet")

    def test_an_import_is_written_as_it_is(self):
        """Its parts are in the file once, with all their places."""
        bolts = hw.cylinder(1, 5).named("Bolt").linear_pattern(3, (9, 0, 0))
        data = hw.to_bytes([hw.block(9, 9, 1).named("Plate"), *bolts], "step", name="Kit")
        # The file format places parts, and this makes one of them stand twice.
        file = hw.from_bytes(data)
        self.assertEqual(file.names, ["Plate", "Bolt", "Bolt", "Bolt"])
        again = hw.from_bytes(hw.to_bytes(file, "step"))
        self.assertEqual(again.names, file.names)
        for a, b in zip(file.bodies, again.bodies):
            self.assertEqual(a.name, b.name)
            self.assertAlmostEqual(a.centroid.x, b.centroid.x)
        hw.save(self.place / "kit.step", file, unit="in")
        self.assertEqual(hw.load(self.place / "kit.step").names, file.names)
        hw.save(self.place / "kit.stl", file)
        self.assertGreater((self.place / "kit.stl").stat().st_size, 1000)
        with self.assertRaisesRegex(hw.ArgumentError, "names of its own"):
            hw.to_bytes(file, "step", names=["x"] * 4)

    def test_bodies_of_an_import(self):
        file = hw.from_bytes(hw.to_bytes(hw.sphere(1).linear_pattern(5, (3, 0, 0)), "step"))
        self.assertEqual(repr(file), "<Import with 5 bodies, 0 warnings>")
        bodies = file.bodies
        self.assertEqual((len(bodies), len(bodies[1:4]), len(list(bodies))), (5, 3, 5))
        self.assertIs(bodies[-1], file.bodies[4])
        self.assertEqual(bodies[-1].faces, file.bodies[4].faces)
        self.assertRaises(IndexError, lambda: bodies[5])
        self.assertEqual(len(file.tolerances), 5)
        self.assertLess(max(file.tolerances), 1e-9)
        del file
        self.assertAlmostEqual(bodies[2].centroid.x, 6)

    def test_a_thousand_copies(self):
        plate = hw.block(40, 40, 5)
        places = [(5 + 10 * x, 5 + 10 * y, 0) for x in range(4) for y in range(4)]
        holes = [hw.cylinder(1.5, 5, at=place) for place in places]
        plate = plate.subtract(holes).named("Plate")
        one = len(plate.to_bytes("step"))
        mirrored = plate.mirror((1, 2, 3)).scale(2)
        rack = [plate.rotate(0.006 * i, (1, 2, 3)).translate(0, 0, 9 * i) for i in range(1000)]
        self.assertEqual([f.id for f in rack[7].faces], [f.id for f in plate.faces])
        self.assertAlmostEqual(sum(p.volume for p in rack), 1000 * plate.volume, 4)
        data = hw.to_bytes([*rack, mirrored], "step", name="Rack")
        self.assertLess(len(data), one + 1000 * 700)
        file = hw.from_bytes(data)
        self.assertEqual((len(file.bodies), set(file.names)), (1001, {"Plate"}))
        self.assertAlmostEqual(file.bodies[1000].volume, 8 * plate.volume, 5)
        for i in (0, 500, 999):
            a, b = file.bodies[i], rack[i]
            self.assertLess((a.centroid - b.centroid).length, 1e-6)
            self.assertLess((a.bounds.max - b.bounds.max).length, 1e-6)
            with warnings.catch_warnings():
                # Nothing is left, which is what this shows.
                warnings.simplefilter("ignore", hw.HeartwoodWarning)
                self.assertAlmostEqual((a - b).volume, 0, 5)
        # Without names they are an assembly too, because one part has a solid once.
        plain = [plate.named("").translate(50 * i, 0, 0) for i in range(100)]
        self.assertLess(len(hw.to_bytes(plain, "step")), one + 100 * 700)
        self.assertEqual(hw.Group(plain).clashes(), [])
        self.assertEqual(len(hw.Group(plain).clashes(11)), 99)

    def test_a_solid_that_is_less_exact_says_so(self):
        data = Path(__file__).parents[2] / "crates/heartwood-step/tests/data/loose.step"
        words = "away from its faces, because the file is less exact than usual"
        with self.assertWarnsRegex(hw.HeartwoodWarning, words):
            file = hw.load(data)
        [body], [off] = file.bodies, file.tolerances
        self.assertTrue(1e-6 < off < 3e-5)
        # The usual tolerance is finer than that, and its own is enough.
        with self.assertRaisesRegex(hw.InvalidBodyError, "off its faces"):
            body.check()
        body.check(off)
        self.assertRegex(file.warnings[0], words)


class Failures(unittest.TestCase):
    def fails(self, kind, words, call):
        with self.assertRaises(kind) as caught:
            call()
        self.assertIsInstance(caught.exception, hw.HeartwoodError)
        self.assertIn(words, str(caught.exception))

    def test_numbers_are_not_cut_off(self):
        body, kind = hw.block(1, 1, 1), hw.ArgumentError
        mesh = body.mesh()
        self.fails(kind, "the number of the face is 4294967296, but", lambda: body.face(2**32))
        self.fails(kind, "the number of the edge is -1, but", lambda: body.edge(-1))
        self.fails(kind, "the number of the vertex is", lambda: body.vertex(2**32))
        self.fails(kind, "the number of the face is", lambda: hw.Face(body, 2**32))
        self.fails(kind, "the number of the face is", lambda: mesh.triangles_of(2**32))
        self.fails(kind, "the tag is -1, but must be from 0 to", lambda: body.tag(-1))
        self.fails(kind, "the tag is", lambda: body.tag(2**64))
        self.fails(kind, "the number of the face is", lambda: body.tag(1, [2**32]))
        self.fails(hw.KindError, "whole number, not 1.5", lambda: body.tag(1.5))
        for wrong in ({"samples": -1}, {"samples": 2**64}, {"seed": -1}, {"seed": 2**64}):
            self.fails(
                kind,
                "must be from 0 to",
                lambda: hw.audit_boolean(body, body, body, "union", **wrong),
            )
        other = hw.block(2, 2, 2)
        self.fails(kind, "belongs to another body", lambda: body.tag(1, other.faces))

    def test_a_zero_in_a_text(self):
        body, words = hw.block(1, 1, 1), "has a zero character in it"
        with tempfile.TemporaryDirectory() as place:
            path = str(Path(place, "out.stl\0.step"))
            self.fails(hw.ArgumentError, "the path " + words, lambda: body.save(path))
            self.fails(hw.ArgumentError, "the path " + words, lambda: hw.load(path))
            self.assertEqual(list(Path(place).iterdir()), [])
        for option in ("name", "time"):
            self.fails(
                hw.ArgumentError, words, lambda: body.to_bytes("step", **{option: "a\0b"})
            )
        self.fails(hw.ArgumentError, words, lambda: body.to_bytes("step", names=["a\0b"]))

    def test_messages(self):
        body, mesh = hw.block(1, 1, 1), hw.block(1, 1, 1).mesh()
        circle = hw.Profile().circle((5, 0), 1)
        rounded = hw.Profile().rectangle((0, 0), (9, 5), radius=3)
        bow = hw.Profile().polygon([(0, 0), (2, 2), (2, 0), (0, 2)])
        argument = hw.ArgumentError
        cases = [
            (argument, "the tolerance is -1, but must be zero or more", lambda: body.check(-1)),
            (argument, "the tolerance is NaN, but must be", lambda: body.check(math.nan)),
            (
                hw.SweepError,
                "the angle is 360 radians, but a full turn is 6.28",
                lambda: hw.revolve(circle, (0, 1, 0), angle=360),
            ),
            (
                hw.ProfileError,
                "(9, 5) is 3, but may be at most half of the shorter side, which is 2.5",
                lambda: rounded.area,
            ),
            (hw.ProfileError, "wire 0 crosses itself", lambda: bow.area),
            (
                TypeError,
                "object 0 is a mesh, and STEP holds bodies",
                lambda: hw.to_bytes(mesh, "step"),
            ),
            (argument, "the shift is 1e300, beyond", lambda: body.translate(1e300, 0, 0)),
            (argument, "`at` needs three numbers, not (1, 2)", lambda: hw.sphere(1, at=(1, 2))),
            (argument, "`at` needs three numbers, not 5", lambda: hw.sphere(1, at=5)),
            (argument, "`center` needs two numbers", lambda: hw.Profile().circle((1, 2, 3), 1)),
            (argument, "`about` needs three numbers", lambda: body.rotate(1, about=(1,))),
            (argument, "`normal` needs three numbers", lambda: body.mirror("x")),
            (argument, "`points` needs three numbers", lambda: body.locate_many([(1, 2)])),
            (argument, "the matrix must have rows of 4", lambda: body.transform([[1, 2]])),
        ]
        for kind, words, call in cases:
            with self.subTest(words):
                self.fails(kind, words, call)

    def test_a_turn_with_seven_digits(self):
        body = hw.sphere(3, at=(5, 0, 0))
        turn = [[0.8660254, -0.5, 0, 0], [0.5, 0.8660254, 0, 0], [0, 0, 1, 0]]
        turned = body.transform(turn)
        # The size is that of the body and not a little off.
        self.assertEqual(turned.faces[0].surface.radius, 3)
        turn[0][0] = 0.867
        self.fails(hw.ArgumentError, "at most 1e-6 is allowed", lambda: body.transform(turn))

    def test_a_failed_save_leaves_the_old_file(self):
        with tempfile.TemporaryDirectory() as place:
            path = Path(place, "part.stl")
            hw.block(1, 1, 1).save(path)
            before = path.read_bytes()
            with self.assertRaises(hw.HeartwoodError):
                hw.sphere(1).save(path, chord=1e-9)
            path.chmod(0o444)
            self.fails(hw.FileError, "read-only", lambda: hw.sphere(1).save(path))
            self.assertEqual(path.read_bytes(), before)
            path.chmod(0o666)
            self.fails(hw.FileError, "this is a folder", lambda: hw.load(place))
            self.assertEqual([p.name for p in Path(place).iterdir()], ["part.stl"])

    def test_a_file_without_solids_says_so(self):
        with warnings.catch_warnings(record=True) as found:
            warnings.simplefilter("always")
            data = hw.to_bytes([], "step")
            file = hw.from_bytes(data)
        self.assertEqual(file.warnings, ["the file holds no solids"])
        self.assertIn("nothing or only empty bodies", str(found.pop(0).message))
        self.assertEqual([str(w.message) for w in found], file.warnings)
        self.assertEqual(found[0].filename, __file__)
