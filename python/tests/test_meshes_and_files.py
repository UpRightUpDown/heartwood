import datetime
import gc
import math
import struct
import tempfile
import unittest
import warnings
from pathlib import Path

import heartwood as hw
from heartwood._library import library


class Meshes(unittest.TestCase):
    def setUp(self):
        self.body = hw.block(10, 10, 10) - hw.cylinder(3, 10, at=(5, 5, 0))
        self.mesh = self.body.mesh(chord=0.001)

    def test_measures(self):
        self.assertTrue(self.mesh.is_closed)
        self.assertAlmostEqual(self.mesh.volume, self.body.volume, delta=0.2)
        self.assertAlmostEqual(self.mesh.area, self.body.area, delta=0.1)
        self.assertEqual(self.mesh.bad_faces, [])
        self.assertGreater(self.mesh.deviation, 0.0005)
        self.assertLessEqual(self.mesh.deviation, 0.001 * (1 + 1e-9))
        self.assertLess(len(self.body.mesh(chord=0.1)), len(self.mesh))

    def test_buffers(self):
        m, n = self.mesh, len(self.mesh)
        self.assertEqual(m.positions.shape[1], 3)
        self.assertEqual(m.positions.format, "d")
        self.assertEqual(m.normals.format, "f")
        self.assertEqual((m.triangles.shape, m.triangle_normals.shape), ((n, 3), (n, 3)))
        self.assertEqual(m.triangle_faces.shape, (n,))
        self.assertTrue(m.positions.readonly)
        points, normals = m.positions.tolist(), m.normals.tolist()
        volume = 0
        for corners, directions in zip(m.triangles.tolist(), m.triangle_normals.tolist()):
            a, b, c = (hw.Vec3(*points[i]) for i in corners)
            volume += a.dot(b.cross(c)) / 6
            flat = (b - a).cross(c - a)
            for i in directions:
                self.assertAlmostEqual(hw.Vec3(*normals[i]).length, 1, delta=1e-6)
                self.assertGreater(flat.dot(normals[i]), 0)
        self.assertAlmostEqual(volume, m.volume)

    def test_faces_of_triangles(self):
        faces = self.mesh.triangle_faces.tolist()
        total = 0
        for face in self.body.faces:
            triangles = self.mesh.triangles_of(face.id)
            self.assertEqual({faces[i] for i in triangles}, {face.id})
            total += len(triangles)
        self.assertEqual(total, len(self.mesh))

    def test_drawing(self):
        d = self.mesh.drawing
        self.assertEqual(d.indices.shape, (3 * len(self.mesh),))
        self.assertEqual(d.positions.shape, d.normals.shape)
        self.assertEqual(d.positions.shape[0], d.faces.shape[0])
        faces, all_faces = d.faces.tolist(), self.mesh.triangle_faces.tolist()
        for i, vertex in enumerate(d.indices.tolist()):
            self.assertEqual(faces[vertex], all_faces[i // 3])

    def test_one_face(self):
        hole = next(f for f in self.body.faces if f.kind == "cylinder")
        mesh = hole.mesh(chord=0.001)
        self.assertEqual(set(mesh.triangle_faces.tolist()), {hole.id})
        self.assertAlmostEqual(mesh.area, hole.area, delta=0.1)
        self.assertFalse(mesh.is_closed)

    def test_buffers_outlive_their_mesh(self):
        positions = hw.sphere(2).mesh().positions
        drawing = hw.sphere(2).mesh().drawing
        gc.collect()
        others = [hw.sphere(3).mesh() for _ in range(20)]
        for x, y, z in positions.tolist() + drawing.positions.tolist():
            self.assertAlmostEqual(math.hypot(x, y, z), 2, delta=1e-6)
        del others

    def test_an_empty_mesh(self):
        m = hw.empty().mesh()
        self.assertEqual((len(m), m.volume, m.bad_faces), (0, 0, []))
        self.assertEqual((m.positions.shape, m.triangle_faces.shape), ((0, 3), (0,)))
        self.assertEqual(m.drawing.indices.shape, (0,))

    def test_numpy(self):
        try:
            import numpy as np
        except ImportError:
            self.skipTest("numpy is not installed")
        corners = np.asarray(self.mesh.positions)[np.asarray(self.mesh.triangles)]
        a, b, c = corners.transpose(1, 0, 2)
        self.assertAlmostEqual((a * np.cross(b, c)).sum() / 6, self.mesh.volume)
        self.assertFalse(np.asarray(self.mesh.positions).flags.owndata)
        self.assertEqual(np.asarray(hw.empty().mesh().positions).shape, (0, 3))


class Files(unittest.TestCase):
    def setUp(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        self.place = Path(place.name)
        self.body = hw.block(10, 10, 10) - hw.sphere(4)

    def test_step(self):
        file = self.place / "Größe 1.step"
        time = datetime.datetime(2026, 1, 31, 12)
        self.body.save(file, name="Käse", time=time)
        text = file.read_text("ascii")
        self.assertIn("2026-01-31T12:00:00", text)
        back = hw.load(file)
        self.assertEqual(back.names, ["Käse"])
        self.assertEqual(back.warnings, [])
        self.assertAlmostEqual(back.bodies[0].volume, self.body.volume)
        self.assertEqual(self.body.to_bytes("step", name="Käse", time=time), file.read_bytes())
        self.assertIn(b"AP242", self.body.to_bytes("step", schema="AP242"))

    def test_several_bodies(self):
        pair = [self.body, hw.cylinder(1, 2)]
        volumes = [b.volume for b in hw.from_bytes(hw.to_bytes(pair, "step")).bodies]
        for got, body in zip(volumes, pair, strict=True):
            self.assertAlmostEqual(got, body.volume)
        self.assertEqual(hw.from_bytes(hw.to_bytes([], "step")).bodies, [])

    def test_what_is_left_out_gives_a_warning(self):
        text = self.body.to_bytes("step").replace(b"SPHERICAL_SURFACE", b"STRANGE_SURFACE")
        with warnings.catch_warnings(record=True) as found:
            warnings.simplefilter("always")
            back = hw.from_bytes(text)
        self.assertTrue(back.warnings)
        self.assertEqual([str(w.message) for w in found], back.warnings)
        self.assertTrue(all(w.category is hw.HeartwoodWarning for w in found))
        self.assertEqual(found[0].filename, __file__)

    def test_mesh_files(self):
        triangles = len(self.body.mesh())
        self.body.save(self.place / "a.stl")
        data = (self.place / "a.stl").read_bytes()
        self.assertEqual(struct.unpack_from("<I", data, 80)[0], triangles)
        self.assertEqual(len(data), 84 + 50 * triangles)
        self.assertEqual(self.body.mesh().to_bytes("stl"), data)
        self.body.save(self.place / "b.stl", format="stl-text")
        self.assertTrue((self.place / "b.stl").read_bytes().startswith(b"solid"))
        for ending, start in {"obj": b"", "ply": b"ply", "glb": b"glTF"}.items():
            hw.save(self.place / f"c.{ending}", [self.body, self.body.mesh(chord=1)])
            self.assertTrue((self.place / f"c.{ending}").read_bytes().startswith(start))
        self.body.mesh().save(str(self.place / "d.obj"))
        fine, coarse = (len(self.body.to_bytes("ply", chord=c)) for c in (0.001, 0.1))
        self.assertGreater(fine, coarse)

    def test_wrong_files(self):
        with self.assertRaises(hw.FileError) as caught:
            hw.load(self.place / "missing.step")
        self.assertIsInstance(caught.exception, OSError)
        with self.assertRaises(hw.FileError):
            self.body.save(self.place / "missing" / "a.step")
        with self.assertRaises(hw.StepError):
            hw.from_bytes(b"solid")
        for wrong in ("a.dwg", "a", ".stl"):
            with self.assertRaises(hw.ArgumentError):
                self.body.save(self.place / wrong)
        with self.assertRaises(hw.ArgumentError):
            self.body.to_bytes("step", schema="AP203")
        with self.assertRaises(TypeError):
            self.body.to_bytes("stl", names="x")
        with self.assertRaises(hw.HeartwoodError):
            self.body.mesh().to_bytes("step")
        self.assertEqual(list(self.place.iterdir()), [])


class Lifetimes(unittest.TestCase):
    def count(self):
        gc.collect()
        return library.hw_live_objects()

    def test_everything_is_released(self):
        before = self.count()

        def work():
            a = hw.block(4, 4, 4)
            for i in range(20):
                a = a - hw.sphere(0.1, at=(i / 5, 1, 4))
            mesh = a.mesh()
            keep = [mesh.positions, mesh.drawing, a.faces, a.edges[0].faces]
            path = hw.Path.through([(0, 0, 0), (0, 0, 5)])
            hw.pipe(hw.Profile().circle((0, 0), 1), path)
            hw.from_bytes(a.to_bytes("step"))
            for wrong in (lambda: hw.sphere(-1), lambda: hw.load("missing"), lambda: a.face(999)):
                with self.assertRaises(hw.HeartwoodError):
                    wrong()
            return len(keep)

        work()
        self.assertEqual(self.count(), before)

    def test_threads(self):
        import threading

        body, results = hw.block(9, 9, 9), []

        def work(i):
            part = body
            for k in range(30):
                part = part - hw.cylinder(0.1, 9, at=(k / 4 + 0.5, i + 0.5, 0))
                try:
                    hw.sphere(-i - 1)
                except hw.ArgumentError as error:
                    results.append(str(-i - 1) in str(error))
            results.append(abs(part.volume - 729 + 30 * 0.09 * math.pi) < 1e-9)

        threads = [threading.Thread(target=work, args=(i,)) for i in range(4)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(results, [True] * 4 * 31)
