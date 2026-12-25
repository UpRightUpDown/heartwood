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

def bspline_heights(net, x, y):
    """The heights over the points (x[k], y[k])."""
    import numpy as np
    def basis(t):
        t = np.clip(np.asarray(t, float), 0, 40 - 1e-12)
        N = [((t >= FLAT[i]) & (t < FLAT[i + 1])).astype(float) for i in range(11)]
        for p in range(1, 4):
            N = [(0 if FLAT[i + p] == FLAT[i] else (t - FLAT[i]) / (FLAT[i + p] - FLAT[i]) * N[i]) +
                 (0 if FLAT[i + p + 1] == FLAT[i + 1] else (FLAT[i + p + 1] - t) / (FLAT[i + p + 1] - FLAT[i + 1]) * N[i + 1])
                 for i in range(len(N) - 1)]
        return np.array(N)
    return np.einsum("ik,ij,jk->k", basis(x), np.array(net), basis(y))

def crossing(upside_down=False, step=.04):
    """How many curves the two surfaces of C28 have in common, and how long these are together."""
    import numpy as np
    n1, n2 = bspline_net(1), bspline_net(2)
    lo, hi = np.array([15., 12.]), np.array([40., 40.])
    def gap(p):
        x, y = p.T
        other = bspline_heights(n2, x - 15, 52 - y if upside_down else y - 12)
        return bspline_heights(n1, x, y) - (21 - other if upside_down else other + 2)
    e = 1e-5
    star = np.array([[0, 0], [e, 0], [-e, 0], [0, e], [0, -e]])
    def look(p):
        """The gap at a point and its slope."""
        g = gap(np.clip(p + star, lo, hi))
        w = np.clip(p + star, lo, hi)
        return g[0], np.array([(g[1] - g[2]) / (w[1] - w[2])[0], (g[3] - g[4]) / (w[3] - w[4])[1]])
    def onto(p):
        for _ in range(3):
            g, s = look(p); p = p - s * g / (s @ s)
        return p
    # Every place where the sign changes along a line of a fine grid starts a curve, unless one of the
    # curves so far has been there.
    xs, ys = (np.linspace(l, h, 141) for l, h in zip(lo, hi))
    X, Y = np.meshgrid(xs, ys, indexing="ij")
    G = gap(np.stack([X.ravel(), Y.ravel()], 1)).reshape(X.shape)
    seeds = [((X[i, j] + X[i + 1, j]) / 2, Y[i, j]) for i, j in zip(*np.nonzero(G[1:] * G[:-1] < 0))]
    seeds += [(X[i, j], (Y[i, j] + Y[i, j + 1]) / 2) for i, j in zip(*np.nonzero(G[:, 1:] * G[:, :-1] < 0))]
    curves = []
    def walk(p, way):
        out = [p]
        while True:
            _, s = look(p)
            t = way * np.array([-s[1], s[0]]) / np.linalg.norm(s)
            _, s = look(np.clip(p + t * step / 2, lo, hi))
            t = way * np.array([-s[1], s[0]]) / np.linalg.norm(s)
            q = p + t * step
            if (q < lo).any() or (q > hi).any():
                # The last bit up to the border, along the curve's direction.
                room = [((h if d > 0 else l) - c) / d for c, d, l, h in zip(p, t, lo, hi) if d]
                return np.array(out + [np.clip(p + t * min(r for r in room if r >= 0), lo, hi)]), False
            p = onto(q); out.append(p)
            if len(out) > 3 and np.linalg.norm(p - out[0]) < step: return np.array(out + [out[0]]), True
    for s in seeds:
        s = np.array(s)
        if any(np.linalg.norm(c - s, axis=1).min() < .4 for c in curves): continue
        c, closed = walk(onto(s), 1)
        if not closed: c = np.concatenate([walk(c[0], -1)[0][::-1], c[1:]])
        curves.append(c)
    length = 0.
    for c in curves:
        p = np.column_stack([c, bspline_heights(n1, *np.clip(c, lo, hi).T)])
        length += np.linalg.norm(np.diff(p, axis=0), axis=1).sum()
    return len(curves), float(length)

def slab_overlaps(upside_down=False, parts=400):
    """The volume of slab 1 of C13 in the box, and of slab 1 in slab 2. For C25, slab 2 hangs upside
    down over slab 1. The heights are cubic along x between the knots, so each line of the grid is
    cut where the slabs cross and integrated exactly. The sum over y leaves an error of about 1e-7 mm³."""
    import numpy as np
    n1, n2 = bspline_net(1), bspline_net(2)
    t, w = np.polynomial.legendre.leggauss(8)
    def grid(marks, n=1):
        a = np.concatenate([np.linspace(p, q, n + 1)[:-1] for p, q in zip(marks, marks[1:])] + [marks[-1:]])
        mid, half = (a[1:] + a[:-1]) / 2, (a[1:] - a[:-1]) / 2
        return (mid[:, None] + half[:, None] * t).ravel(), (half[:, None] * w).ravel()
    x, wx = grid([10, 16, 24, 30])
    box = sum(wi * (wx * (bspline_heights(n1, np.full_like(x, xi), x) - 5)).sum() for xi, wi in zip(x, wx))
    def above(x, y):
        """Top of slab 1 over the underside of slab 2."""
        other = bspline_heights(n2, x - 15, 52 - y if upside_down else y - 12)
        return bspline_heights(n1, x, y) - (21 - other if upside_down else other + 2)
    knots = lambda shift, lo: sorted({k for k in (*KNOTS, *(k + shift for k in KNOTS)) if lo <= k <= 40} | {lo})
    y, wy = grid(knots(12, 12), parts)
    at = np.array([-1, -1 / 3, 1 / 3, 1]) * (1 - 1e-12)
    fit, total, xs = np.linalg.inv(np.vander(at)), 0., knots(15, 15)
    for a, b in zip(xs, xs[1:]):
        # One cubic for each y, highest power first, and its roots between -1 and 1.
        line = fit @ np.stack([above(np.full_like(y, (a + b) / 2 + (b - a) / 2 * s), y) for s in at])
        low = np.zeros((len(y), 3, 3)); low[:, 1, 0] = low[:, 2, 1] = 1; low[:, 0] = -(line[1:] / line[0]).T
        roots = np.linalg.eigvals(low)
        ends = np.where((abs(roots.imag) < 1e-9) & (abs(roots.real) < 1), roots.real, 1).T
        ends = np.sort(np.concatenate([[np.full_like(y, -1)], ends, [np.ones_like(y)]]), 0)
        whole = lambda s: (((line[0] * s / 4 + line[1] / 3) * s + line[2] / 2) * s + line[3]) * s
        for p, q in zip(ends, ends[1:]):
            total += (wy * (b - a) / 2 * np.where(np.polyval(line, (p + q) / 2) > 0, whole(q) - whole(p), 0)).sum()
    return float(box), float(total)


# ---- C21 sections -----------------------------------------------------------------------------
def torus_section(R=10, r=3, lift=1, slope=(.3, .2)):
    """The area in which the plane through (0,0,lift) with the normal (*slope, 1) cuts a torus, seen from
    above in rings: the plane is in the tube over a part of each ring that arc cosines give."""
    import numpy as np
    t, w = np.polynomial.legendre.leggauss(40)
    s, h = math.hypot(*slope), lambda p: np.sqrt(np.clip(r * r - (p - R) ** 2, 0, None))
    edge = lambda p, q: np.arccos(np.clip(q / (s * p), -1, 1))
    ring = lambda p: 2 * p * (edge(p, lift - h(p)) - edge(p, lift + h(p)))
    # Beyond these rings the plane leaves the tube at the top, or not at all.
    cuts = [x for x in np.roots([1 + s * s, -2 * (R + lift * s), R * R + lift * lift - r * r]).real if R - r < x < R + r and s * x > lift]
    ends, total = [R - r, *sorted(cuts), R + r], 0.
    for a, b in zip(ends, ends[1:]):
        marks = np.linspace(a, b, 7)
        for p, q in zip(marks, marks[1:]):
            u = (t + 1) * PI / 2             # takes the square roots at the ends out
            total += (w * PI / 2 * ring((p + q) / 2 - (q - p) / 2 * np.cos(u)) * (q - p) / 2 * np.sin(u)).sum()
    return float(total * math.sqrt(1 + s * s))

def plate_section(n, at, normal, r=3, h=5):
    """The area in which a steep plane cuts the plate of C4 with n x n holes. In each hole the plane is a
    strip, and the part of a circle over a strip has a closed form."""
    (a, b, c), flat = normal, math.hypot(*normal[:2])
    under = lambda d: (d * math.sqrt(max(r * r - d * d, 0)) + r * r * math.asin(max(-1, min(1, d / r)))) / 2
    total = 10 * n * h                       # over y and z
    for i in range(n):
        for j in range(n):
            far = [(a * (10 * i + 5 - at[0]) + b * (10 * j + 5 - at[1]) + c * (z - at[2])) / flat for z in (0, h)]
            lo, hi = max(min(far), -r), min(max(far), r)
            if lo < hi: total -= 2 * (under(hi) - under(lo)) * a / abs(c)
    return total * math.hypot(*normal) / a

def sponge_section():
    """The area in which the plane through the middle of the sponge of C9/L2 across its diagonal cuts it:
    the sum over its cubes, where each has a triangle or a hexagon."""
    gone = lambda *at: any(sum(a // s % 3 == 1 for a in at) >= 2 for s in (1, 3))
    total = 0.
    for i in range(9):
        for j in range(9):
            for k in range(9):
                t = 13.5 - (i + j + k)
                if 0 < t < 3 and not gone(i, j, k): total += t * t - 3 * max(t - 1, 0) ** 2 + 3 * max(t - 2, 0) ** 2
    return total * 9 * math.sqrt(3) / 2

def slab_section(at=(20, 20, 0), slope=(.3, .1), depth=20):
    """The area in which the plane through `at` with the normal (1, *slope) cuts slab 1 of C13, as the sum
    over y of the height between top and floor."""
    import numpy as np
    net, (t, w) = bspline_net(1), np.polynomial.legendre.leggauss(6)
    ends = np.linspace(0, 40, 4001)
    y = ((ends[1:] + ends[:-1])[:, None] / 2 + .005 * t).ravel()
    def height(lift):
        z = np.full_like(y, -lift)
        for _ in range(60): z = bspline_heights(net, at[0] - slope[0] * (y - at[1]) - slope[1] * (z - at[2]), y) - lift
        return z
    return float(((height(0) - height(depth)) * np.tile(.005 * w, 4000)).sum() * math.hypot(1, *slope))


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
