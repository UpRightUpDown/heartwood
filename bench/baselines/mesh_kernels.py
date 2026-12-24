"""The booleans of CGAL, libigl, geogram and Cherchi et al. on triangle meshes. Usage: see pybench.py.

BENCH_KERNEL chooses one: nef, corefine, geogram, cherchi or libigl. The first four are libraries that
bridges/CMakeLists.txt builds into the folder BENCH_BRIDGES. All start from the same meshes, in which a
circle has BENCH_SEGMENTS sides (128 unless told otherwise), so every volume is that of a polyhedron.
"""
import ctypes, math, os, sys
import numpy as np
from pybench import Kernel, Unsupported, run

SEG = int(os.environ.get("BENCH_SEGMENTS", 128))
OPS = dict(union=0, common=1, cut=2)


# ---- closed triangle meshes of the solids ---------------------------------------------------------
def lathe(profile, closed=False):
    """Turns points (radius, height) about z. Points on the axis become one corner."""
    a = np.arange(SEG) * 2 * math.pi / SEG
    P, rows = [], []
    for r, z in profile:
        rows.append(np.full(SEG, len(P)) if r == 0 else np.arange(SEG) + len(P))
        P.extend([(0, 0, z)] if r == 0 else np.column_stack([r * np.cos(a), r * np.sin(a), np.full(SEG, z)]))
    T = []
    for u, v in zip(rows, rows[1:] + rows[:1] if closed else rows[1:]):
        u1, v1 = np.roll(u, -1), np.roll(v, -1)
        if u[0] != u[1]: T.append(np.column_stack([u, u1, v]))
        if v[0] != v[1]: T.append(np.column_stack([u1, v1, v]))
    return np.array(P, float), np.concatenate(T)

def triangles(s):
    k = s["kind"]
    if k == "block":
        P = np.array([(x, y, z) for z in (0, 1) for y in (0, 1) for x in (0, 1)], float) * s["size"]
        T = np.array([(0, 2, 1), (1, 2, 3), (4, 5, 6), (5, 7, 6), (0, 1, 4), (1, 5, 4), (2, 6, 3), (3, 6, 7), (0, 4, 2), (2, 4, 6), (1, 3, 5), (3, 7, 5)])
    elif k == "cylinder": P, T = lathe([(0, 0), (s["r"], 0), (s["r"], s["h"]), (0, s["h"])])
    elif k == "cone": P, T = lathe([(0, 0), (s["r0"], 0), (s["r1"], s["h"]), (0, s["h"])])
    elif k == "sphere":
        a = np.arange(1, SEG // 2) * 2 * math.pi / SEG
        P, T = lathe([(0, -s["r"]), *zip(s["r"] * np.sin(a), -s["r"] * np.cos(a)), (0, s["r"])])
    elif k == "torus":
        a = np.arange(SEG) * 2 * math.pi / SEG
        P, T = lathe(list(zip(s["major"] + s["minor"] * np.cos(a), s["minor"] * np.sin(a))), closed=True)
    else: raise Unsupported
    x, z = (np.array(s.get(n, d), float) for n, d in (("x", (1, 0, 0)), ("z", (0, 0, 1))))
    return P @ np.stack([x, np.cross(z, x), z]) + s["at"], T.astype(np.uint32)

def volume(P, T):
    a, b, c = (P[T[:, i]] - P[0] if len(P) else P for i in range(3))
    return float(np.einsum("ij,ij->", a, np.cross(b, c)) / 6)


class Bridge(Kernel):
    """A kernel behind the functions of bridges/bridge.h."""
    def __init__(self, name):
        folder = os.path.abspath(os.environ.get("BENCH_BRIDGES", "."))
        file = {"nt": f"{name}.dll", "posix": f"lib{name}.so"}[os.name]
        if os.name == "nt": os.add_dll_directory(folder)
        lib = self.lib = ctypes.CDLL(os.path.join(folder, file))
        lib.message.restype = ctypes.c_char_p
        for f in (lib.solid, lib.combine, lib.triangles_of): f.restype = ctypes.c_void_p
        for f in (lib.triangles_of, lib.drop_solid, lib.drop_triangles): f.argtypes = [ctypes.c_void_p]
        lib.points.argtypes = lib.corners.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
        lib.solid.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_int]
        kernel = self
        class Solid:
            def __init__(self, at):
                self.at = at
                if at: return
                said = kernel.lib.message().decode(errors="replace")
                # The bridge says so when the kernel cannot take that many solids in one operation.
                raise Unsupported if said.startswith(("only two", "more than 32")) else RuntimeError(said)
            def __del__(self): self.at and kernel.lib.drop_solid(self.at)
        self.Solid = Solid
    def make(self, s):
        P, T = triangles(s)
        P, T = np.ascontiguousarray(P), np.ascontiguousarray(T)
        return self.Solid(self.lib.solid(P.ctypes.data, len(P), T.ctypes.data, len(T)))
    def boolean(self, op, all_):
        return self.Solid(self.lib.combine(OPS[op], (ctypes.c_void_p * len(all_))(*[s.at for s in all_]), len(all_)))
    def union(self, a, b): return self.boolean("union", [a, b])
    def common(self, a, b): return self.boolean("common", [a, b])
    def cut(self, a, b): return self.boolean("cut", [a, b])
    def union_all(self, all_): return self.boolean("union", all_)
    def cut_all(self, a, tools): return self.boolean("cut", [a, *tools])
    def arrays(self, a):
        t = self.lib.triangles_of(a.at)
        if not t: raise RuntimeError(self.lib.message().decode(errors="replace"))
        P, T = np.empty((self.lib.points(t, None), 3)), np.empty((self.lib.corners(t, None), 3), np.uint32)
        self.lib.points(t, P.ctypes.data); self.lib.corners(t, T.ctypes.data); self.lib.drop_triangles(t)
        return P, T
    def exact_volume(self, a): return volume(*self.arrays(a))
    def counts(self, a):
        P, T = self.arrays(a)
        return [len(T), len(T) * 3 // 2, len(P)]


class Libigl(Kernel):
    """The exact mesh booleans of Zhou et al., which libigl builds on CGAL."""
    def __init__(self):
        import igl.copyleft.cgal as cgal
        self.go = cgal.mesh_boolean
    def make(self, s):
        P, T = triangles(s)
        return np.asfortranarray(P), np.asfortranarray(T.astype(np.int64))
    def boolean(self, op, a, b): return self.go(*a, *b, op)[:2]
    def union(self, a, b): return self.boolean("union", a, b)
    def common(self, a, b): return self.boolean("intersect", a, b)
    def cut(self, a, b): return self.boolean("minus", a, b)
    def exact_volume(self, a): return volume(*a)
    def counts(self, a): return [len(a[1]), len(a[1]) * 3 // 2, len(a[0])]


if __name__ == "__main__":
    name = os.environ["BENCH_KERNEL"]
    run(Libigl() if name == "libigl" else Bridge(dict(geogram="geogram_bridge").get(name, name)), sys.argv[1:])
