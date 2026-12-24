"""Manifold through the manifold3d wheel. Usage: see pybench.py.

Its solids are meshes, so a circle has BENCH_SEGMENTS sides (128 unless told otherwise) and every
volume is that of a polyhedron. Each row says how far it is off. Manifold puts work off until someone
asks for the result. Every function here asks at its end, and `chain` asks after each step, unless
BENCH_OPTIONS has `lazy`: then a chain is put together first and worked out once, as Manifold is meant
to be used when nobody looks at the steps between.
"""
import math, os, sys
import numpy as np
from manifold3d import Error, Manifold as M, Mesh64, OpType
from pybench import Kernel, Unsupported, run

SEG = int(os.environ.get("BENCH_SEGMENTS", 128))
LAZY = "lazy" in os.environ.get("BENCH_OPTIONS", "").split(",")

def frame(s):
    x, z = (np.array(s.get(k, d), float) for k, d in (("x", (1, 0, 0)), ("z", (0, 0, 1))))
    return np.column_stack([x, np.cross(z, x), z, np.array(s["at"], float)])
def torus(R, r):
    a = np.arange(SEG) * 2 * math.pi / SEG
    i, j = np.arange(SEG)[:, None], np.arange(SEG)[None, :]
    P = np.stack([(R + r * np.cos(a[j])) * np.cos(a[i]), (R + r * np.cos(a[j])) * np.sin(a[i]), r * np.sin(a[j]) + 0 * a[i]], -1).reshape(-1, 3)
    k = lambda u, v: np.broadcast_to((u % SEG) * SEG + v % SEG, (SEG, SEG)).ravel()
    q = [k(i, j), k(i + 1, j), k(i + 1, j + 1), k(i, j + 1)]
    return M(Mesh64(P, np.concatenate([np.stack(q[:3], -1), np.stack([q[0], *q[2:]], -1)]).astype(np.uint64)))
def done(s):
    s.num_tri()
    if s.status() != Error.NoError: raise RuntimeError(str(s.status()))
    return s


class Manifold(Kernel):
    def make(self, s):
        k = s["kind"]
        if k == "block": m = M.cube(tuple(map(float, s["size"])))
        elif k == "cylinder": m = M.cylinder(s["h"], s["r"], s["r"], SEG)
        elif k == "cone": m = M.cylinder(s["h"], s["r0"], s["r1"], SEG)
        elif k == "sphere": m = M.sphere(s["r"], SEG)
        elif k == "torus": m = torus(s["major"], s["minor"])
        else: raise Unsupported
        m = m.transform(frame(s)); m.bounding_box()
        return done(m)
    def union(self, a, b): return done(a + b)
    def common(self, a, b): return done(a ^ b)
    def cut(self, a, b): return done(a - b)
    def union_all(self, all_): return done(M.batch_boolean(all_, OpType.Add))
    def cut_all(self, a, tools): return done(M.batch_boolean([a, *tools], OpType.Subtract))
    def chain(self, a, steps):
        if not LAZY: return super().chain(a, steps)
        for op, b in steps: a = a + b if op == "union" else a - b if op == "cut" else a ^ b
        return done(a)
    def placement(self, to): return frame(to)
    def place(self, a, to): return a.transform(to)
    def volume(self, a): return a.volume()
    def check(self, a): return None if a.status() == Error.NoError else str(a.status())
    def counts(self, a): return [a.num_tri(), a.num_edge(), a.num_vert()]
    def distance(self, a, b): return a.min_gap(b, 1000.)
    def split(self, a, o, n):
        n = np.array(n, float) / np.linalg.norm(n)
        return [done(s) for s in a.split_by_plane(tuple(n), float(n @ np.array(o, float)))]
    def questions(self, asked): return np.array(asked)
    def inside(self, a, points): return int(np.count_nonzero(a.winding_number(points)))
    def hits(self, a, rays):
        # It wants the end of each ray. 400 mm leads out of every part.
        return sum(len(a.ray_cast(p, q)) for p, q in zip(rays[:, 0], rays[:, 0] + 400 * rays[:, 1]))


if __name__ == "__main__": run(Manifold(), sys.argv[1:])
