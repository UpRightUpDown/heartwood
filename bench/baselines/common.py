"""Shared by every baseline runner: timing, result files, the PRNG, the C18 pairs, exact references."""
import gc, json, math, os, statistics, time
import psutil

HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.join(HERE, "results")
M64 = (1 << 64) - 1
PI = math.pi


class SplitMix64:
    """splitmix64, Vigna's public domain constants. next_u64 is the whole state update."""
    def __init__(self, seed): self.s = seed & M64
    def next_u64(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)
    def f64(self): return (self.next_u64() >> 11) * 2.0 ** -53          # [0, 1)
    def below(self, n): return self.next_u64() % n                       # 0 .. n-1


class Recorder:
    """Appends rows to one flat JSON list. Re-running a (case, mode) replaces its row."""
    def __init__(self, kernel, filename):
        self.kernel, self.path = kernel, os.path.join(RESULTS, filename)
        os.makedirs(RESULTS, exist_ok=True)
        self.rows = json.load(open(self.path)) if os.path.exists(self.path) else []
    def add(self, case, mode, times=(), volume=None, area=None, faces=None, edges=None,
            vertices=None, valid=None, error=None, **extra):
        row = dict(case=case, kernel=self.kernel, mode=mode,
                   ms_median=statistics.median(times) if times else None,
                   ms_min=min(times) if times else None, n=len(times), volume=volume, area=area,
                   faces=faces, edges=edges, vertices=vertices, valid=valid, error=error)
        row.update(extra)
        if times: row["other_cores"] = Load.last
        self.rows = [r for r in self.rows if (r["case"], r["mode"]) != (case, mode)] + [row]
        json.dump(self.rows, open(self.path, "w"), indent=1)
        t = f"{row['ms_median']:.3f}" if times else "-"
        print(f"{case:28s} {mode:16s} {t:>11s} ms n={len(times):<3d} V={volume} F={faces} E={edges} Vx={vertices} "
              f"valid={valid} {error or ''} {extra or ''}", flush=True)


class Load:
    """CPU used by other processes, in cores, between start and stop. Shows which rows were disturbed."""
    last = None
    def __enter__(self):
        self.a, self.p, self.t = psutil.cpu_times(), time.process_time(), time.perf_counter()
    def __exit__(self, *_):
        b, w = psutil.cpu_times(), time.perf_counter() - self.t
        busy = (b.user + b.system) - (self.a.user + self.a.system) - (time.process_time() - self.p)
        Load.last = round(max(busy, 0) / w, 1) if w > .2 else None


def measure(setup, op, **kw):
    with Load(): return _measure(setup, op, **kw)

def _measure(setup, op, budget_s=1.5, max_n=200, min_n=5):
    """Times op(setup()). setup is never timed. The first call is a discarded warmup, except when
    it alone takes over 20 s: then it is kept as the only sample (n = 1). Over 3 s, three samples are taken."""
    x = setup(); t = time.perf_counter(); out = op(x); first = time.perf_counter() - t
    if first > 20: return [first * 1e3], out
    if first > 3: min_n = min(min_n, 3)
    times, t0 = [], time.perf_counter()
    gc.disable()
    while len(times) < max_n and (len(times) < min_n or time.perf_counter() - t0 < budget_s):
        if len(times) >= 1 and time.perf_counter() - t0 > 40: break
        x = setup(); t = time.perf_counter(); out = op(x); times.append((time.perf_counter() - t) * 1e3)
    gc.enable(); gc.collect()
    return times, out


# ---- exact references -------------------------------------------------------------------------
def quad(f, a, b, n=120):
    """Gauss-Legendre in t with x = mid - half cos t, so square root ends still converge fast."""
    import numpy as np
    x, w = np.polynomial.legendre.leggauss(n)
    t = (x + 1) * PI / 2
    return float(sum(wi * f((a + b) / 2 - (b - a) / 2 * math.cos(ti)) * math.sin(ti) for ti, wi in zip(t, w)) * PI / 2 * (b - a) / 2)

def crossed_overlap(R, r):
    return quad(lambda y: 4 * math.sqrt(R * R - y * y) * math.sqrt(r * r - y * y), -r, r)

def cone_cross_overlap():
    # cone radius 10 - 0.3 z, cylinder radius 2 along x at z = 8
    rho = lambda z: 10 - .3 * z
    return quad(lambda y: quad(lambda z: 2 * math.sqrt(rho(z) ** 2 - y * y),
                               8 - math.sqrt(4 - y * y), 8 + math.sqrt(4 - y * y)), -2, 2)

def torus_cyl_overlap():
    # torus R 10 r 3, cylinder radius 2 with axis z through (10, 0)
    def col(t, s):
        d = math.hypot(10 + s * math.cos(t), s * math.sin(t)) - 10
        return 2 * math.sqrt(9 - d * d) * s
    n = 64                                         # periodic in t, so equal steps converge fast
    return sum(quad(lambda s: col(2 * PI * k / n, s), 0, 2) for k in range(n)) * 2 * PI / n


def bspline_net(seed):
    """8 x 8 control heights for C13: 10 + 6 (u - 0.5), row major, drawn from splitmix64(seed)."""
    g = SplitMix64(seed)
    return [[10 + 6 * (g.f64() - .5) for _ in range(8)] for _ in range(8)]
KNOTS = [0, 8, 16, 24, 32, 40]                 # clamped cubic, multiplicities 4 1 1 1 1 4
FLAT = [0.] * 4 + [8., 16., 24., 32.] + [40.] * 4
GREVILLE = [sum(FLAT[i + 1:i + 4]) / 3 for i in range(8)]   # control x, so that x(u) = u exactly

def bspline_height(net, X, Y):
    import numpy as np
    def basis(t):
        t = np.clip(np.asarray(t, float), 0, 40 - 1e-12)
        N = [((t >= FLAT[i]) & (t < FLAT[i + 1])).astype(float) for i in range(11)]
        for p in range(1, 4):
            N = [(0 if FLAT[i + p] == FLAT[i] else (t - FLAT[i]) / (FLAT[i + p] - FLAT[i]) * N[i]) +
                 (0 if FLAT[i + p + 1] == FLAT[i + 1] else (FLAT[i + p + 1] - t) / (FLAT[i + p + 1] - FLAT[i + 1]) * N[i + 1])
                 for i in range(len(N) - 1)]
        return np.array(N)
    return np.einsum("ix,ij,jy->xy", basis(X), np.array(net), basis(Y))

def nurbs_overlaps(n=2000):
    """(volume of slab1 inside the C13 box, volume of slab1 inside slab2), midpoint rule."""
    import numpy as np
    n1, n2 = bspline_net(1), bspline_net(2)
    m = lambda a, b: a + (np.arange(n) + .5) * (b - a) / n
    X = m(10, 30); box = (bspline_height(n1, X, X) - 5).mean() * 400
    X, Y = m(15, 40), m(12, 40)
    d = bspline_height(n1, X, Y) - (bspline_height(n2, X - 15, Y - 12) + 2)
    return float(box), float(np.maximum(d, 0).mean() * 25 * 28)


# ---- C18 pairs --------------------------------------------------------------------------------
SEED0 = 0x4845415254574F44            # "HEARTWOD"
def rotations24():
    """All signed permutation matrices of determinant +1, in the order documented in cases.md."""
    out = []
    for p in ((0, 1, 2), (0, 2, 1), (1, 0, 2), (1, 2, 0), (2, 0, 1), (2, 1, 0)):
        par = 1 if p in ((0, 1, 2), (1, 2, 0), (2, 0, 1)) else -1
        for b in range(8):
            s = [-1 if b >> k & 1 else 1 for k in range(3)]
            if par * s[0] * s[1] * s[2] == 1:
                out.append([[s[r] if c == p[r] else 0 for c in range(3)] for r in range(3)])
    return out
ROT24 = rotations24()
KINDS = ("box", "cylinder", "sphere", "cone", "torus")

def solid(g, lattice):
    k = KINDS[g.below(5)]
    if lattice:
        if k == "box": d = [1 + g.below(6) for _ in range(3)]
        elif k == "cylinder": d = [1 + g.below(3), 1 + g.below(6)]
        elif k == "sphere": d = [1 + g.below(4)]
        elif k == "cone": r = 2 + g.below(3); d = [r, 1 + g.below(r - 1), 1 + g.below(6)]
        else: d = [3 + g.below(3), 1 + g.below(2)]
        R = ROT24[g.below(24)]
        t = [g.below(7) - 3 for _ in range(3)]
    else:
        if k == "box": d = [2 + 8 * g.f64() for _ in range(3)]
        elif k == "cylinder": d = [1 + 3 * g.f64(), 2 + 8 * g.f64()]
        elif k == "sphere": d = [1 + 4 * g.f64()]
        elif k == "cone": r = 1 + 3 * g.f64(); d = [r, r * (.2 + .6 * g.f64()), 2 + 8 * g.f64()]
        else: r = 2 + 3 * g.f64(); d = [r, r * (.2 + .5 * g.f64())]
        a, b, c = g.f64(), 2 * PI * g.f64(), 2 * PI * g.f64()
        x, y = math.sqrt(1 - a) * math.sin(b), math.sqrt(1 - a) * math.cos(b)
        z, w = math.sqrt(a) * math.sin(c), math.sqrt(a) * math.cos(c)
        R = [[1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
             [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
             [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)]]
        t = [6 * g.f64() - 3 for _ in range(3)]
    # Bring the middle of the solid near the origin first, by whole units, so most pairs overlap.
    c = {"box": lambda: d, "cylinder": lambda: [0, 0, d[1]], "cone": lambda: [0, 0, d[2]]}.get(k, lambda: [0, 0, 0])()
    c = [math.floor(v / 2) for v in c]
    t = [t[r] - sum(R[r][j] * c[j] for j in range(3)) for r in range(3)]
    return dict(kind=k, dims=d, rot=R, t=t)

def make_pairs(n=500):
    out = []
    for i in range(n):
        g = SplitMix64(SEED0 + i)
        out.append(dict(id=i, seed=SEED0 + i, lattice=i % 2 == 1, a=solid(g, i % 2 == 1), b=solid(g, i % 2 == 1)))
    return out

def primitive_volume(s):
    d = s["dims"]
    return {"box": lambda: d[0] * d[1] * d[2], "cylinder": lambda: PI * d[0] ** 2 * d[1],
            "sphere": lambda: 4 / 3 * PI * d[0] ** 3,
            "cone": lambda: PI * d[2] / 3 * (d[0] ** 2 + d[0] * d[1] + d[1] ** 2),
            "torus": lambda: 2 * PI ** 2 * d[0] * d[1] ** 2}[s["kind"]]()
