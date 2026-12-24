"""A layout in rows for a torus whose steps follow the theory: the share of the
chord that a row takes for itself is 3/4 where the torus bends to one side and
all of it where it is a saddle; the gap to the next row is the widest one at
which the real triangles keep the chord. Compared with the least number and with
the numbers of Heartwood from theory_meshing_count.rs.
Run: theory_meshing_rows.py R r chord [chord ...]"""
import sys, math, numpy as np
W = np.array([[i, j, 9 - i - j] for i in range(10) for j in range(10 - i)])/9
def dist(P, R, r): return np.abs(np.hypot(np.hypot(P[..., 0], P[..., 1]) - R, P[..., 2]) - r)
def row(v, n, phase, R, r):
    u = (np.arange(n) + phase)*2*math.pi/n
    c = R + r*math.cos(v)
    return u, np.stack([c*np.cos(u), c*np.sin(u), np.full(n, r*math.sin(v))], 1)
def strip(a, b):
    """Triangles between two rows of (angles, points): the row whose next step
    has its middle first goes on."""
    (ua, pa), (ub, pb) = a, b
    n, m = len(ua), len(ub)
    k = int(np.argmin(np.abs((ub - ua[0] + math.pi) % (2*math.pi) - math.pi)))
    base = ua[0] + (ub[k] - ua[0] + math.pi) % (2*math.pi) - math.pi
    ma = ua[0] + (np.arange(n) + 0.5)*2*math.pi/n
    mb = base + (np.arange(m) + 0.5)*2*math.pi/m
    # For the step i of one row, the point of the other row that stands opposite.
    ja = np.searchsorted(mb, ma, 'left')
    ib = np.searchsorted(ma, mb, 'right')
    A = np.stack([pa, pa[(np.arange(n) + 1) % n], pb[(k + ja) % m]], 1)
    B = np.stack([pb[(k + np.arange(m)) % m], pb[(k + np.arange(m) + 1) % m], pa[ib % n]], 1)
    return np.concatenate([A, B])
def error(T, R, r): return dist(np.einsum('wk,tkc->twc', W, T), R, r).max()
def edge(v, n, R, r):
    c = R + r*math.cos(v); h = 2*math.pi/n; t = np.linspace(0, 0.5, 9)
    a, b = np.array([c, 0]), np.array([c*math.cos(h), c*math.sin(h)])
    P = a + t[:, None]*(b - a)
    return dist(np.c_[P, np.full(9, r*math.sin(v))], R, r).max()
def count(v, eps, R, r):
    c = math.cos(v)
    share = 0.75 if c > 0.02 else 1.0
    lo, hi = 2, 3
    while edge(v, hi, R, r) > share*eps: lo, hi = hi, 2*hi
    while hi - lo > 1:
        m = (lo + hi)//2
        if edge(v, m, R, r) > share*eps: lo = m
        else: hi = m
    return hi
def build(R, r, eps, hold):
    """`hold` keeps the number of points of the last row while that is at most
    this much more than needed, so that rows can stand half a step apart."""
    v, n, phase = 0.0, count(0.0, eps, R, r), 0.0
    a = row(v, n, phase, R, r)
    out, rows, worst = [], [(v, n, phase)], 0
    while v < math.pi - 1e-9:
        def attempt(g):
            w = min(v + g, math.pi)
            need = max(count(w, eps, R, r), 3)
            best = None
            for m in {need, n if need <= n <= hold*need else need}:
                for p in ({(phase + 0.5) % 1} if m == n else {0.0, 0.5}):
                    e = error(strip(a, row(w, m, p, R, r)), R, r)
                    if e <= eps and (best is None or m < best[1]): best = (w, m, p)
            return best
        lo, hi, got = 0.0, 4*math.sqrt(8*eps/r), None
        for _ in range(14):
            g = 0.5*(lo + hi)
            b = attempt(g)
            if b: lo, got = g, b
            else: hi = g
        if got is None: raise SystemExit('no gap fits')
        b = row(*got, R, r)
        out.append(strip(a, b)); rows.append(got)
        (v, n, phase), a = got, b
    T = np.concatenate(out)
    return 2*len(T), error(T, R, r), rows
R, r = float(sys.argv[1]), float(sys.argv[2])
for eps in map(float, sys.argv[3:]):
    v = (np.arange(200000) + 0.5)*math.pi/200000
    c = np.cos(v); K = c/(r*(R + r*c)); dA = 2*math.pi*(R + r*c)*r*math.pi/200000*2
    # Points on the surface: 27^0.5/2 for bowls, 2*5^0.5 for saddles.
    least = (np.sqrt(np.abs(K))*dA/np.where(K > 0, math.sqrt(27)/2, 2*math.sqrt(5))).sum()/eps
    for hold in (1.0, 1.15, 1.3):
        N, e, rows = build(R, r, eps, hold)
        print(f"torus {R} {r}, chord {eps}: least {least:.0f}, rows {N} ({N/least:.2f} times), worst {e/eps:.3f} chords, {len(rows)} rows, hold {hold}", flush=True)
