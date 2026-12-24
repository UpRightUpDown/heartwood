"""SISL and GoTools, SINTEF's libraries for splines, on the bare surfaces of C28. Usage: see pybench.py.

BENCH_KERNEL is `sisl` or `gotools`, and BENCH_BRIDGES is the folder with the libraries that bridges/CMakeLists.txt builds.
"""
import ctypes, os, sys, tempfile
import numpy as np
from common import FLAT, GREVILLE
from pybench import Kernel, aside, run

class Splines(Kernel):
    def __init__(self, name):
        folder = os.path.abspath(os.environ.get("BENCH_BRIDGES", "."))
        lib = self.lib = ctypes.CDLL(os.path.join(folder, {"nt": f"{name}_bridge.dll", "posix": f"lib{name}_bridge.so"}[os.name]))
        lib.cross.restype = ctypes.c_void_p
        lib.cross.argtypes = [ctypes.c_void_p] * 3 + [ctypes.c_double]
        lib.sample.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_void_p]
        lib.status.argtypes = lib.count.argtypes = lib.drop.argtypes = [ctypes.c_void_p]
        self.knots = np.array(FLAT, float)
    def points(self, s):
        x, z = (np.array(s.get(n, d), float) for n, d in (("x", (1, 0, 0)), ("z", (0, 0, 1))))
        net = np.array([(GREVILLE[i], GREVILLE[j], s["heights"][i][j]) for j in range(8) for i in range(8)])
        return np.ascontiguousarray(net @ np.stack([x, np.cross(z, x), z]) + s["at"])
    def cross(self, a, b):
        a, b = aside(lambda: (self.points(a), self.points(b)))
        f = self.lib.cross(self.knots.ctypes.data, a.ctypes.data, b.ctypes.data, 1e-7)
        def read():
            out = []
            for i in range(self.lib.count(f)):
                p = np.empty((400, 3))
                if self.lib.sample(f, i, 400, p.ctypes.data): out.append(p)
            status = self.lib.status(f)
            self.lib.drop(f)
            if status < 0: raise RuntimeError(f"status {status}")
            return out
        return aside(read)

if __name__ == "__main__":
    kernel = Splines(os.environ["BENCH_KERNEL"])
    # GoTools leaves files with notes in the folder where it runs.
    with tempfile.TemporaryDirectory() as folder:
        os.chdir(folder)
        run(kernel, sys.argv[1:])
        os.chdir(os.path.dirname(folder))
