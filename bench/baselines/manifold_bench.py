"""Manifold baselines through the manifold3d wheel. Meshes, not B-rep: circles have SEG segments, so
volumes are those of the polyhedra. Results are lazy, so every op ends with num_tri() to force it."""
import sys, time
import numpy as np
from manifold3d import Error, Manifold as M, Mesh64, OpType
from common import *

SEG = 128
rec = Recorder("manifold", "manifold.json")
MODE = f"mesh-seg{SEG}"

def box(x0, y0, z0, x1, y1, z1): return M.cube((x1 - x0, y1 - y0, z1 - z0)).translate((x0, y0, z0))
def frame(R, t): return np.hstack([np.array(R, float), np.array(t, float)[:, None]])
AX = {(0, 0, 1): np.eye(3), (1, 0, 0): np.array([[0, 0, 1], [1, 0, 0], [0, 1, 0.]]), (0, 1, 0): np.array([[0, 1, 0], [0, 0, 1], [1, 0, 0.]])}
def cyl(x, y, z, r, h, d=(0, 0, 1)): return M.cylinder(h, r, r, SEG).transform(frame(AX[d], (x, y, z)))
def sphere(x, y, z, r): return M.sphere(r, SEG).translate((x, y, z))
def torus(R, r):
    a = np.arange(SEG) * 2 * PI / SEG
    i = np.arange(SEG)[:, None]; j = np.arange(SEG)[None, :]
    P = np.stack([(R + r * np.cos(a[j])) * np.cos(a[i]), (R + r * np.cos(a[j])) * np.sin(a[i]), r * np.sin(a[j]) + 0 * a[i]], -1).reshape(-1, 3)
    k = lambda u, v: ((u % SEG) * SEG + v % SEG)
    q = [k(i, j), k(i + 1, j), k(i + 1, j + 1), k(i, j + 1)]
    q = [np.broadcast_to(x, (SEG, SEG)).ravel() for x in q]
    T = np.concatenate([np.stack([q[0], q[1], q[2]], -1), np.stack([q[0], q[2], q[3]], -1)])
    return M(Mesh64(P, T.astype(np.uint64)))
def info(s): return dict(volume=s.volume(), area=s.surface_area(), faces=s.num_tri(), edges=s.num_edge(), vertices=s.num_vert(), valid=s.status() == Error.NoError)
def force(s): s.num_tri(); return s
def many(kind, a, b):
    if kind == "cut": return force(M.batch_boolean([*a, *b], OpType.Subtract))
    if kind == "fuse": return force(M.batch_boolean([*a, *b], OpType.Add))
    return force(M.batch_boolean([*a, *b], OpType.Intersect))
ONLY = []          # case prefixes from the command line; empty means every case but C4/N32/seq
def case(name, kind, make, exact=None, op=None, **kw):
    if not any(name.startswith(o) for o in ONLY) if ONLY else name == "C4/N32/seq": return
    def setup():
        a, b = make()
        for s in (*a, *b): force(s)
        return a, b
    try:
        t, s = measure(setup, op or (lambda x: many(kind, *x)), budget_s=.8, **kw)
        e = {} if exact is None else dict(exact_volume=exact, rel_volume_error=abs(s.volume() / exact - 1))
        rec.add(name, MODE, t, **info(s), **e)
        return s
    except Exception as ex: rec.add(name, MODE, error=f"{type(ex).__name__}: {ex}")

def seq(x):
    s = x[0][0]
    for t in x[1]: s = force(s - t)
    return s
def main():
    X, Y = (1, 0, 0), (0, 1, 0)
    case("C1", "cut", lambda: ([box(0, 0, 0, 100, 60, 20)], [cyl(50, 30, -5, 10, 30)]), 120000 - 2000 * PI)
    case("C2", "fuse", lambda: ([box(0, 0, 0, 10, 10, 10)], [box(5, 5, 5, 15, 15, 15)]), 1875.)
    case("C3", "fuse", lambda: ([box(0, 0, 0, 20, 20, 10)], [box(20, 5, 0, 30, 15, 10)]), 5000.)
    for n in (4, 10, 32):
        mk = lambda: ([box(0, 0, 0, 10 * n, 10 * n, 5)], [cyl(10 * i + 5, 10 * j + 5, -1, 3, 7) for i in range(n) for j in range(n)])
        V = 500. * n * n - 45 * PI * n * n
        case(f"C4/N{n}/seq", "cut", mk, V, seq); case(f"C4/N{n}/multi", "cut", mk, V)
    p = []
    def with_plate():
        if not p: p.append(many("cut", *mk()))
        return p, [cyl(10, 10, -1, 1, 7)]
    case("C5", "cut", with_plate, 512000 - 46080 * PI - 5 * PI)
    mk = lambda: ([cyl(-15, 0, 0, 5, 30, X)], [cyl(0, -15, 0, 5, 30, Y)])
    case("C6/common", "common", mk, 2000 / 3); case("C6/fuse", "fuse", mk, 1500 * PI - 2000 / 3)
    case("C7", "fuse", lambda: ([cyl(0, 0, -20, 5, 40)], [cyl(-20, 0, 0, 3, 40, X)]), 1360 * PI - crossed_overlap(5, 3))
    case("C8/sphere-box", "cut", lambda: ([sphere(0, 0, 0, 10)], [box(0, 0, 0, 20, 20, 20)]), 3500 * PI / 3)
    case("C8/sphere+sphere", "fuse", lambda: ([sphere(0, 0, 0, 10)], [sphere(12, 0, 0, 10)]), 8000 * PI / 3 - PI * 52 * 64 / 12)
    case("C8/cone-cylinder", "cut", lambda: ([M.cylinder(20, 10, 4, SEG)], [cyl(-15, 0, 8, 2, 30, X)]), 1040 * PI - cone_cross_overlap())
    case("C8/torus-box", "cut", lambda: ([torus(10, 3)], [box(0, 0, -5, 20, 20, 5)]), 135 * PI ** 2)
    case("C8/torus*cylinder", "common", lambda: ([torus(10, 3)], [cyl(10, 0, -5, 2, 10)]), torus_cyl_overlap())
    from cases_shared import menger_tools, near_cases
    for L in (1, 2, 3):
        T = menger_tools(L); mk = lambda: ([box(0, 0, 0, 27, 27, 27)], [box(*t) for t in T]); V = 19683 * (20 / 27) ** L
        case(f"C9/L{L}/seq", "cut", mk, V, seq); case(f"C9/L{L}/multi", "cut", mk, V)
    b = lambda: box(0, 0, 0, 20, 20, 10)
    case("C10/tangent-hole", "cut", lambda: ([b()], [cyl(5, 10, -1, 5, 12)]), 4000 - 250 * PI)
    case("C10/tangent-boss", "fuse", lambda: ([b()], [cyl(5, 10, 10, 5, 10)]), 4000 + 250 * PI)
    case("C10/cyl+cyl-tangent", "fuse", lambda: ([cyl(0, 0, 0, 5, 10)], [cyl(10, 0, 0, 5, 10)]), 500 * PI)
    case("C10/cyl-cyl-inner-tangent", "cut", lambda: ([cyl(0, 0, 0, 5, 10)], [cyl(2, 0, -1, 3, 12)]), 160 * PI)
    case("C10/coincident-wall", "cut", lambda: ([force(b() - cyl(10, 10, 5, 5, 6))], [cyl(10, 10, -1, 5, 7)]), 4000 - 250 * PI)
    case("C10/same-hole-again", "cut", lambda: ([force(b() - cyl(10, 10, -1, 5, 12))], [cyl(10, 10, -1, 5, 12)]), 4000 - 250 * PI)
    a = math.sqrt(2); k = np.array([1, 2, 3]) / math.sqrt(14)
    K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    tilt = frame(np.eye(3) + math.sin(a) * K + (1 - math.cos(a)) * K @ K, (0, 0, 0))
    for name, q, V in near_cases():
        case(name, "fuse", lambda: ([box(0, 0, 0, 10, 10, 10).transform(tilt)], [box(*q).transform(tilt)]), V)
    if ONLY and "C16" not in ONLY: return
    # C16 on the 10 x 10 plate
    n = 10; pl = force(M.batch_boolean([box(0, 0, 0, 100, 100, 5)] + [cyl(10 * i + 5, 10 * j + 5, -1, 3, 7) for i in range(n) for j in range(n)], OpType.Subtract))
    g = SplitMix64(16); lo, hi = [-5, -5, -.25], [105, 105, 5.25]
    P = np.array([[g.f64() * (h - l) + l for l, h in zip(lo, hi)] for _ in range(100000)])
    t, w = measure(lambda: pl, lambda s: s.winding_number(P)); rec.add("C16/points/plate10", MODE, t, inside=int(np.count_nonzero(w)), queries=len(P))

def fuzz_solid(s):
    d = s["dims"]
    m = {"box": lambda: M.cube(tuple(map(float, d))), "cylinder": lambda: M.cylinder(d[1], d[0], d[0], SEG), "sphere": lambda: M.sphere(d[0], SEG),
         "cone": lambda: M.cylinder(d[2], d[0], d[1], SEG), "torus": lambda: torus(*d)}[s["kind"]]()
    return force(m.transform(frame(s["rot"], s["t"])))
def fuzz(start):
    for p in json.load(open(os.path.join(HERE, "pairs.json")))[start:]:
        r = dict(id=p["id"])
        try:
            A, B = fuzz_solid(p["a"]), fuzz_solid(p["b"]); r.update(va=A.volume(), vb=B.volume())
            for k in ("fuse", "common", "cut"):
                t = time.perf_counter(); s = many(k, [A], [B]); r[k + "_ms"] = (time.perf_counter() - t) * 1e3
                r[k] = s.volume(); r[k + "_valid"] = s.status() == Error.NoError
        except Exception as e: r["error"] = f"{type(e).__name__}: {e}"
        print(json.dumps(r), flush=True)
if __name__ == "__main__":
    fuzz(int(sys.argv[2])) if sys.argv[1:2] == ["fuzz"] else (ONLY.extend(sys.argv[1:]), main())
