"""What the package says about a mistake: the argument, the value, the limit and the place.

The first cases are the lines of the tables in docs/research/python-stranger.md."""

import math
import tempfile
import unittest
import warnings
from pathlib import Path

import heartwood as hw

P = hw.Profile
LOOSE = Path(__file__).resolve().parents[2] / "crates/heartwood-step/tests/data/loose.step"


def bottle_bottom():
    outline = P(hw.Frame.XZ).move_to(0, 4).arc_through((16, 2.5), (26, 0))
    return hw.revolve(outline.line_to(26, 20).line_to(0, 20).close(), (0, 0, 1))


class Messages(unittest.TestCase):
    #: Words of ctypes and of Python's own conversions, which say nothing to a caller.
    FOREIGN = ("ctypes", "c_double", "argument 1", "argument 2", "Array_", "real number")

    def says(self, kind, words, call):
        with self.subTest(words), self.assertRaises(kind) as caught:
            call()
        text = str(caught.exception)
        self.assertIsInstance(caught.exception, hw.HeartwoodError)
        self.assertIn(words, text)
        for foreign in self.FOREIGN:
            self.assertNotIn(foreign, text)

    def test_drawings(self):
        square = P().rectangle((0, 0), (5, 5))
        gear = [(9 * math.cos(0.07 * i), 9 * math.sin(0.07 * i)) for i in range(88)]
        gear[50] = (gear[50][0], 4)
        for kind, words, call in [
            (ValueError, "the radius of the circle around (0, 0) is 0, but must be larger than 1e-7",
             lambda: P().circle((0, 0), 0).area),
            (ValueError, "the radius of the circle around (3, 0) is -2",
             lambda: P().circle((3, 0), -2).area),
            (ValueError, "the radius of the slot from (0, 0) to (5, 0) is 0",
             lambda: P().slot((0, 0), (5, 0), radius=0).area),
            (hw.ProfileError, "its start (5, 0) is 2 from the centre, but its end is 4.2426",
             lambda: P().move_to(5, 0).arc_to((3, 0), (0, 3)).close().area),
            (hw.ProfileError, "wire 0 comes back to its start (5, 0) but is not closed. End it with close",
             lambda: P().move_to(5, 0).arc_through((0, 5), (-5, 0)).arc_through((0, -5), (5, 0)).area),
            (hw.ProfileError, "wire 0 is not closed: it starts at (0, 0) and ends at (3, 3)",
             lambda: P().move_to(0, 0).line_to(3, 0).line_to(3, 3).area),
            (hw.ProfileError, "wire 0 crosses itself near (1, 1): segment 0 of wire 0, the line from "
             "(0, 0) to (2, 2), runs into segment 2",
             lambda: P().polygon([(0, 0), (2, 2), (2, 0), (0, 2)]).area),
            (hw.ProfileError, "wire 0 crosses itself near (-",
             lambda: P().polygon(gear).area),
            (hw.ProfileError, "two wires meet near",
             lambda: P().circle((0, 0), 5).circle((3, 0), 4).area),
            (hw.ProfileError, "segment 1 of wire 0 has no length: it starts and ends at (1, 0)",
             lambda: P().polygon([(0, 0), (1, 0), (1, 0), (0, 1)]).area),
            (hw.ProfileError, "the line to (1, 0) has no start: begin the wire with move_to",
             lambda: P().line_to(1, 0).area),
            (hw.ProfileError, "is 6 away, so the radius must be at least 3",
             lambda: P().move_to(0, 0).arc_to((6, 0), radius=2).close().area),
            (hw.ProfileError, "the corner at (5, 0) has no room for the radius 6",
             lambda: P().polygon([(0, 0), (5, 0, 6), (5, 5)]).area),
            (hw.ProfileError, "from (0, 0) to (10, 10) is 6, but may be at most half of the shorter "
             "side, which is 5", lambda: P().rectangle((0, 0), (10, 10), radius=6).area),
            (hw.KindError, "the radius of `circle` must be a number, not 'a'",
             lambda: P().circle((0, 0), "a", "b")),
            (hw.KindError, "must be a number, not 'a'", lambda: P().circle((0, 0), "a")),
            (hw.KindError, "must be a number, not 'b'", lambda: P().move_to(0, "b")),
            (ValueError, "`corners` needs points of two numbers, or of three with a radius, not (1,)",
             lambda: P().polygon([(1,)])),
            (ValueError, "takes across_flats or across_corners, one of them",
             lambda: P().regular_polygon((0, 0), 6)),
            (hw.SweepError, "the draft of 1 radians, which is 57.2958 degrees, uses up segment 0 of "
             "wire 0, the line from (0, 0) to (5, 0) at the height 1.6052, but the height is 10",
             lambda: hw.extrude(square, 10, draft=1)),
            (hw.SweepError, "Put the centre of the arc on the axis", bottle_bottom),
            (hw.SweepError, "is on the other side of the axis through (0, 0, 0) along (0, 1, 0)",
             lambda: hw.revolve(P().circle((1, 0), 3), (0, 1, 0))),
            (hw.SweepError, "whose normal is (0, 0, 1)", lambda: hw.extrude(square, (1, 0, 0))),
            (hw.KindError, "a Profile is needed here, not 5", lambda: hw.extrude(5, 3)),
        ]:
            self.says(kind, words, call)

    def test_the_place_of_a_crossing(self):
        """The crossing is where the message says, also for arcs."""
        for wires, place in (
            (P().circle((0, 0), 5).circle((6, 0), 5), "(3, "),
            (P().rectangle((0, 0), (9, 9)).circle((9, 4), 1), "(9, "),
        ):
            with self.assertRaises(hw.ProfileError) as caught:
                wires.area
            text = str(caught.exception).split("near ")[1].split(":")[0]
            x, _ = (float(v) for v in text.strip("()").split(", "))
            self.assertAlmostEqual(x, float(place.strip("(, ")), delta=0.1)

    def test_paths(self):
        disc = P().circle((0, 0), 1)
        kink = hw.Path().line_to(0, 0, 10).arc_through((1, 0, 12), (5, 0, 14))
        for words, path in [
            ("starts at an angle of 0.252554 radians, which is 14.4703 degrees", kink),
            ("piece 1 of the path, the arc from (0, 0, 10) to (0.5, 0, 10.5), bends too tightly",
             hw.Path().line_to(0, 0, 10).tangent_arc_to(0.5, 0, 10.5)),
            ("the radius 4 at point 1 of the path, (0, 0, 3)",
             hw.Path.through([(0, 0, 0), (0, 0, 3), (5, 0, 3)], radius=4)),
            ("has no length", hw.Path().line_to(0, 0, 0)),
            ("It starts at (0, 0, 5) along (0, 0, 1)", hw.Path(0, 0, 5).line_to(0, 0, 9)),
        ]:
            self.says(hw.SweepError, words, lambda p=path: hw.pipe(disc, p))
        # The angle is right for each kind of piece before the arc.
        for angle in (0.1, 1.0, 2.5):
            c, s = math.cos(angle), math.sin(angle)
            path = hw.Path().line_to(0, 0, 10).tangent_arc_to(0, 4, 14).line_to(0, 14, 14)
            at = hw.Vec3(0, 14, 14)
            middle = at + (0, 3 * c, 3 * s) + (0, -0.5 * s, 0.5 * c)
            end = at + (0, 6 * c, 6 * s)
            with self.assertRaises(hw.SweepError) as caught:
                hw.pipe(disc, path.arc_through(middle, end))
            # The chord turns by the angle, and the arc leaves it by twice that of half of it.
            want = angle + 2 * math.atan2(0.5, 3)
            said = float(str(caught.exception).split("angle of ")[1].split(" ")[0])
            self.assertAlmostEqual(said, want if want < math.pi else 2 * math.pi - want, 4)

    def test_bodies(self):
        plate = hw.block(40, 20, 5)
        for kind, words, call in [
            (TypeError, "the height must be a number, not (0, 0, 0)",
             lambda: hw.cylinder(5, (0, 0, 0))),
            (TypeError, "x must be a number, not '10'", lambda: hw.block("10", 5, 5)),
            (TypeError, "the factor must be a number, not (1, 2, 3)", lambda: plate.scale((1, 2, 3))),
            (TypeError, "only bodies can be cut from a body, not str", lambda: plate - ["a"]),
            (TypeError, "the other body must be a Body, not 'x'", lambda: plate.distance("x")),
            (ValueError, "`by` needs three numbers, not (1, 2)", lambda: plate.translate(1, 2)),
            (ValueError, "the radius or the diameter is missing", lambda: hw.sphere()),
            (ValueError, "the height of the cylinder is missing", lambda: hw.cylinder(diameter=3)),
            (ValueError, "there is a radius and a diameter", lambda: hw.sphere(2, diameter=4)),
            (ValueError, "the outer radius is 3, but must be larger than the inner radius of 5",
             lambda: hw.tube(3, 5, 1)),
            (ValueError, "the radius is too large", lambda: hw.sphere(10**400)),
            (ValueError, "the room for the head has the diameter 2, but must be wider than the hole "
             "with 3", lambda: plate.hole((5, 5), 3, counterbore=(2, 1))),
            (ValueError, "the angle of the countersink is 90 radians, but must be between 0 and 3.14",
             lambda: plate.hole((5, 5), 3, countersink=(6, 90))),
            (ValueError, "the room for the head is 4 deep, but the hole ends at the depth 2",
             lambda: plate.hole((5, 5), 3, depth=2, counterbore=(6, 4))),
            (ValueError, "`counterbore` needs two numbers, the diameter and the depth, not 5",
             lambda: plate.hole((5, 5), 3, counterbore=5)),
            (ValueError, "the depth of the hole is 0", lambda: plate.hole((5, 5), 3, depth=0)),
            (ValueError, "the diameter of the hole is missing", lambda: plate.hole((5, 5))),
            (ValueError, "a hole has a counterbore or a countersink, and not both",
             lambda: plate.hole((5, 5), 3, counterbore=(6, 1), countersink=6)),
            (ValueError, "the kind must be one of plane, cylinder", lambda: plate.find_faces("flat")),
            (ValueError, "Every operation makes a new body, so find the part again there",
             lambda: (plate - hw.sphere(2)).find_edges(of=plate.faces[0])),
            (ValueError, "`normal` has no direction", lambda: plate.find_faces(normal=(0, 0, 0))),
            (ValueError, "`z` of a frame has no direction: it is (0, 0, 0)",
             lambda: hw.Frame(z=(0, 0, 0))),
            (hw.InvalidBodyError, ", and 4.0e-6 is allowed, near (", self.check_a_loose_file),
        ]:
            self.says(kind, words, call)

    @staticmethod
    def check_a_loose_file():
        """An edge of this solid lies 0.00001 mm from its faces."""
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", hw.HeartwoodWarning)
            hw.load(LOOSE).body.check()

    def test_files(self):
        with tempfile.TemporaryDirectory() as place:
            stl, step = Path(place, "part.stl"), Path(place, "part.step")
            hw.block(1, 2, 3).save(stl)
            hw.save(step, [hw.block(1, 2, 3), hw.sphere(1)])
            self.says(hw.StepError, "this is an STL file, which holds triangles and no solids; only "
                      "STEP files, Parasolid files (.x_t, .x_b) and files of Heartwood (.hw)", lambda: hw.load(stl))
            self.assertRaisesRegex(AttributeError, "use `load.*body.volume`", lambda: hw.load(step).volume)
            self.assertRaisesRegex(AttributeError, "an Import has no 'colour'$", lambda: hw.load(step).colour)
            self.assertRaisesRegex(IndexError, "the file has 2 bodies, and there is no number 7",
                                   lambda: hw.load(step)[7])
            self.says(ValueError, "the file holds 2 bodies, and `body` is for files with one",
                      lambda: hw.load(step).body)
            self.assertAlmostEqual(hw.load(step)[0].volume, 6)
            self.assertEqual(len(list(hw.load(step))), 2)
            self.says(ValueError, "no file format has the ending '.dwg'. Use one of .hw, .step",
                      lambda: hw.save(Path(place, "a.dwg"), hw.sphere(1)))
            self.says(TypeError, "the path must be text or a Path, not 5", lambda: hw.load(5))
            self.says(TypeError, "STEP holds bodies, not 5", lambda: hw.to_bytes(5, "step"))
            self.says(TypeError, "the data must be bytes, not 5", lambda: hw.from_bytes(5))


if __name__ == "__main__":
    unittest.main()
