"""Offsets, shells, drafts, and faces that move or go."""

import math
import unittest

import heartwood as hw


class Edits(unittest.TestCase):
    def setUp(self):
        self.cube = hw.block(10, 10, 10)
        self.top = self.cube.find_face(facing=(0, 0, 1))
        self.walls = [f for f in self.cube.faces if abs(f.normal.z) < 0.5]

    def volume(self, body, want):
        body.check()
        body.audit()
        self.assertAlmostEqual(body.volume, want, places=6)

    def test_offsets(self):
        self.volume(self.cube.offset(1), 12**3)
        self.volume(self.cube.offset(-1), 8**3)
        self.volume(self.cube.offset(3, self.top), 1300)
        self.volume(self.cube.offset(3, []), 1000)
        self.volume(hw.sphere(5).offset(1), 4 / 3 * math.pi * 6**3)
        self.volume(hw.cylinder(5, 10).offset(-1), math.pi * 16 * 8)

    def test_shells(self):
        self.volume(self.cube.shell(1), 1000 - 8**3)
        self.volume(self.cube.shell(1, open=self.top), 1000 - 8 * 8 * 9)
        self.volume(self.cube.shell(-1), 12**3 - 1000)
        sides = [self.top, self.cube.find_face(facing=(0, 0, -1))]
        self.volume(self.cube.shell(1, open=sides), 1000 - 8 * 8 * 10)

    def test_drafts(self):
        angle = math.atan(0.1)
        self.volume(self.cube.draft(self.walls, angle), 10 / 3 * (100 + 64 + 80))
        # The walls stay where they are at the top.
        self.volume(
            self.cube.draft(self.walls, angle, about=(0, 0, 10)), 10 / 3 * (100 + 144 + 120)
        )

    def test_faces_that_move_or_go(self):
        self.volume(self.cube.move_faces(self.top, (0, 0, 2)), 1200)
        part = self.cube.hole((5, 5), 4)
        hole = part.find_faces("cylinder")
        self.volume(part.move_faces(hole, (2, 0, 0)), part.volume)
        self.volume(part.delete_faces(hole), 1000)

    def test_faces_keep_their_numbers(self):
        moved = self.cube.offset(2, self.top)
        self.assertEqual([f.id for f in moved.faces], [f.id for f in self.cube.faces])
        self.assertEqual(moved.face(self.top.id).point.z, 12)

    def test_what_cannot_be_done(self):
        for words, call in [
            ("nothing would be left", lambda: self.cube.offset(-5)),
            ("the distance is not a finite number", lambda: self.cube.offset(math.nan)),
            ("the thickness is 0", lambda: self.cube.shell(0)),
            ("not in degrees", lambda: self.cube.draft(self.walls, 5)),
            ("has no face", lambda: self.cube.offset(1, 77)),
        ]:
            with self.subTest(words), self.assertRaisesRegex(hw.HeartwoodError, words):
                call()
        with self.assertRaises(hw.DirectError):
            self.cube.shell(6)
        # The walls are parallel and do not meet above the cube.
        with self.assertRaises(hw.DirectError):
            self.cube.delete_faces(self.top)

    def test_blends(self):
        # A face stands for the four edges around it.
        around = [e for e in self.cube.edges if e.point().z > 9.999]
        self.assertEqual(len(around), 4)
        for blend in (self.cube.fillet, self.cube.chamfer):
            self.volume(blend(self.top, 1), blend(around, 1).volume)
        # Four prisms with a triangle as their base meet in mitres.
        self.volume(self.cube.chamfer(self.top, 1), 1000 - 4 * 5 + 4 / 3)

    def test_blends_that_cannot_be_made(self):
        edge = self.cube.edges[0]
        for blend in (self.cube.fillet, self.cube.chamfer):
            with self.subTest(blend.__name__):
                with self.assertRaisesRegex(hw.BlendError, f"edge {edge.id} "):
                    blend(edge, 50)
                for size in (0, -1, math.nan):
                    with self.assertRaises(hw.ArgumentError):
                        blend(edge, size)
                with self.assertRaisesRegex(hw.HeartwoodError, "no edge"):
                    blend(999, 1)


if __name__ == "__main__":
    unittest.main()
