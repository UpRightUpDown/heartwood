"""The solid kernel of SolveSpace, and its solver for sketches. Usage: see pybench.py.

BENCH_BRIDGES is the folder with the libraries that bridges/solvespace.cmake builds. SolveSpace has no
exact volume, so its results are measured with a mesh of a chord of 0.01 mm.
"""
import ctypes, os, sys
import numpy as np
from pybench import Kernel, Unsupported, run

KINDS = ["at", "horizontal", "vertical", "distance", "radius", "equal", "on", "square"]      # as in bridges/sketch.cpp

class SolveSpace(Kernel):
    def __init__(self):
        folder = os.path.abspath(os.environ.get("BENCH_BRIDGES", "."))
        self.file = lambda name: os.path.join(folder, {"nt": name + ".dll", "posix": f"lib{name}.so"}[os.name])
        self.solver = ctypes.CDLL(self.file("solvespace_sketch")).solve_sketch
        lib = self.lib = ctypes.CDLL(self.file("solvespace_bridge"))
        lib.message.restype = ctypes.c_char_p
        lib.shape.restype = lib.combine.restype = ctypes.c_void_p
        lib.shape.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_int, ctypes.c_double, ctypes.c_void_p]
        lib.measure.argtypes = [ctypes.c_void_p] * 3
        lib.drop_solid.argtypes = [ctypes.c_void_p]
        class Solid:
            def __init__(self, at):
                self.at = at
                if not at: raise RuntimeError(lib.message().decode(errors="replace"))
            def __del__(self): self.at and lib.drop_solid(self.at)
        self.Solid = Solid
    def make(self, s):
        k, x, z = s["kind"], *(np.array(s.get(n, d), float) for n, d in (("x", (1, 0, 0)), ("z", (0, 0, 1))))
        if k == "block":
            a, b, h = s["size"]; kind, p = 0, [0, 0, a, 0, a, b, 0, b]
        elif k == "prism": kind, p, h = 0, np.ravel(s["outline"]), s["h"]
        elif k == "cylinder": kind, p, h = 1, [s["r"]], s["h"]
        elif k == "cone": kind, p, h = 2, [s["r0"], s["r1"]], s["h"]
        elif k == "sphere": kind, p, h = 3, [s["r"]], 0
        elif k == "torus": kind, p, h = 4, [s["major"], s["minor"]], 0
        else: raise Unsupported
        p, f = np.array(p, float), np.concatenate([np.array(s["at"], float), x, np.cross(z, x), z])
        return self.Solid(self.lib.shape(kind, p.ctypes.data, len(p) // 2, float(h), f.ctypes.data))
    def boolean(self, op, a, b): return self.Solid(self.lib.combine(op, (ctypes.c_void_p * 2)(a.at, b.at), 2))
    def union(self, a, b): return self.boolean(0, a, b)
    def common(self, a, b): return self.boolean(1, a, b)
    def cut(self, a, b): return self.boolean(2, a, b)
    def sketch(self, s):
        rows = [(KINDS.index(r[0]), r[1:]) for r in s["rules"]]
        points, middles = np.array(s["points"], float), np.array([c for c, _ in s["circles"]], np.int32)
        radii, rules, values = np.array([r for _, r in s["circles"]], float), np.zeros((len(rows), 5), np.int32), np.zeros((len(rows), 2))
        for i, (k, (a, *more)) in enumerate(rows):
            named = more[:0 if k in (0, 4) else 1 if k == 3 else 3]
            rules[i, :2 + len(named)] = k, a, *named
            values[i, :len(more) - len(named)] = more[len(named):]
        at = lambda x: x.ctypes.data_as(ctypes.c_void_p)
        said = self.solver(at(points), len(points), at(middles), at(radii), len(radii), at(rules), at(values), len(rows))
        if said not in (0, 4): raise RuntimeError(["", "the rules contradict each other", "no answer after its steps", "too many unknowns"][said])
        return points, radii
    def measure(self, a):
        v, n = ctypes.c_double(), (ctypes.c_int * 2)()
        self.lib.measure(a.at, ctypes.byref(v), n)
        return v.value, list(n)
    def volume(self, a): return self.measure(a)[0]

if __name__ == "__main__": run(SolveSpace(), sys.argv[1:])
