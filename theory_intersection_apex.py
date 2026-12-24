"""Prototype of one closed form for every pair in which a cone's apex lies on
the other surface. On the ruling w(u) of the cone the other quadric reads
a v^2 + 2 b v + c with c = 0 for all u, so v = -2 b / a, and a common ruling is
a common zero of a and b. Compared with points found on a grid by bisection."""
import faulthandler; faulthandler.dump_traceback_later(100, exit=True)
import math, sys
import numpy as np
from geometry_judge import *
from theory_intersection_cones import cone, lost
deg = math.pi / 180; Z = np.array((0, 0, 1.0)); TOL = 1e-7
def dr(t, a): return np.array((math.sin(t*deg)*math.cos(a*deg), math.sin(t*deg)*math.sin(a*deg), math.cos(t*deg)))
def cyl(o, z, r): return Surf("cyl", o, z, np.cross(unit(z), (0.3, 0.5, 0.81)), r)
def ball(o, r): return Surf("sphere", o, Z, (1, 0, 0), r)
def turn(rng):
    q = rng.normal(size=4); w, x, y, z = q / np.linalg.norm(q)
    return np.array([[1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)], [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)], [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)]])
def tip(s): return s.o - s.z * s.p[0] / math.tan(s.p[1])
def right(s, q): return (q - tip(s)) @ s.z > -1e-9 if s.kind == "cone" else np.ones(len(q), bool)

def solve(k, s, h):
    """k is a cone with its apex on s. Rulings in common, and arcs of the rest."""
    P, half = tip(k), k.p[1]; o = tip(s) if s.kind == "cone" else s.o
    m, kk = (math.cos(s.p[1])**2, 1.0) if s.kind == "cone" else (1.0, 1.0) if s.kind == "cyl" else (1.0, 0.0)
    w = lambda u: (np.multiply.outer(np.cos(u), k.x) + np.multiply.outer(np.sin(u), k.y)) * math.sin(half) + k.z * math.cos(half)
    d = P - o
    a = lambda u: m - kk * (w(u) @ s.z)**2
    b = lambda u: m * (w(u) @ d) - kk * (d @ s.z) * (w(u) @ s.z)
    # As polynomials in t = tan(u / 2), times (1 + t^2) and (1 + t^2)^2. Turn
    # the start so that no zero lies near t = infinity.
    size = 2 * h * math.sqrt(3); best = None
    for from_ in np.linspace(0, TAU, 7)[:-1]:
        x = np.cos(np.pi * (np.arange(5) + 0.5) / 5); un = lambda t: from_ + 2 * np.arctan(t)
        A = np.polynomial.polynomial.polyfit(x, a(un(x)) * (1 + x*x)**2, 4); B = np.polynomial.polynomial.polyfit(x, b(un(x)) * (1 + x*x), 2)
        q = min(abs(A[4]) / max(abs(A).max(), 1e-300), abs(B[2]) / max(abs(B).max(), 1e-300) if abs(B).max() > 1e-12 else 1)
        if best is None or q > best[0]: best = (q, from_, A, B)
    _, from_, A, B = best; un = lambda t: from_ + 2 * np.arctan(t)
    def real(c):
        c = np.trim_zeros(np.where(abs(c) < 1e-13 * abs(c).max(), 0, c), "b") if abs(c).max() > 0 else c
        r = np.polynomial.polynomial.polyroots(c) if len(c) > 1 else np.zeros(0)
        return sorted(z.real for z in r if abs(z.imag) < 1e-6 * (1 + abs(z)))
    lines, arcs = [], []; V = np.linspace(0, 1.5 * size, 9)
    if abs(B).max() < 1e-12:                                  # the same apex: only rulings
        return [un(t) for t in real(A) if right(s, P + w(un(t))[None] * 1.0)[0]], [], w, P
    # Two quadrics of this kind share at most one ruling: it runs through both
    # apexes, or along the cylinder. Its angle follows from that.
    num, den, w0 = B, A, None
    if s.kind == "cone" and np.linalg.norm(d) > TOL: w0 = unit(d)
    if s.kind == "cyl": w0 = s.z
    if w0 is not None:
        w0 = w0 if w0 @ k.z > 0 else -w0
        if abs(np.linalg.norm(np.cross(w0, k.z)) - math.sin(half)) * size < TOL and np.abs(s.dist(P + V[:, None] * w0 * 0.2)).max() * 1 < TOL or (s.kind == "cone" and abs(abs(w0 @ s.z) - math.cos(s.p[1])) * size < TOL and abs(w0 @ k.z - math.cos(half)) * size < TOL):
            t0 = math.tan((math.atan2(w0 @ k.y, w0 @ k.x) - from_) / 2)
            by = lambda c: np.polynomial.polynomial.polydiv(c, [-t0, 1])[0]
            pt = P + w0 * 0.37; num, den = by(num), by(den)
            if np.linalg.norm(np.cross(s.normal_at(pt), k.normal_at(pt))) < 1e-6: num, den = by(num), by(den)   # they touch along it: no crossing
            else: lines.append(un(t0))
    p = np.polynomial.polynomial.polyval
    stops = sorted(set(round(z, 14) for z in real(num) + real(den)))
    v = lambda t: -2 * p(t, num) * (1 + t*t) / np.where(p(t, den) == 0, np.nan, p(t, den))
    edges = [-np.inf] + stops + [np.inf]
    for lo, hi in zip(edges, edges[1:]):
        ua, ub = 2 * math.atan(lo), 2 * math.atan(hi); th = np.linspace(0, math.pi, 4001)[1:-1]
        u = 0.5 * (ua + ub) - 0.5 * (ub - ua) * np.cos(th); q = v(np.tan(u / 2)); X = P + q[:, None] * w(from_ + u); ok = (q > 0) & right(s, X); X[~ok] = np.nan
        arcs.append(X)
    return lines, arcs, w, P

def normal_at(s, q):
    d = q - s.o; h = d @ s.z; e = unit(d - h * s.z) if s.kind != "sphere" else unit(d)
    return e * math.cos(s.p[1]) - s.z * math.sin(s.p[1]) if s.kind == "cone" else e
Surf.normal_at = normal_at
U = cyl((0, 0, 0), Z, 1.0)
CASES = [("node at apex, ball", cone(Z, -dr(60, 20), 45*deg), ball((0, 0, 0), 1), 3), ("node at apex, cylinder", cone((1, 0, 0), -dr(90, 20) + 1.2 * Z, 45*deg), U, 4),
    ("point at apex, ball", cone(Z, -dr(10, 20), 30*deg), ball((0, 0, 0), 1), 3), ("cusp at apex, ball", cone(Z, -dr(60, 20), 30*deg), ball((0, 0, 0), 1), 3),
    ("tilted 80, half 30, ball", cone(Z, -dr(80, 20), 30*deg), ball((0, 0, 0), 1), 3)] + \
    [(f"common ruling, cylinder, {z}", cone((1, 0, -2), dr(25, z), 25*deg), U, 4) for z in (90, 130, 50)] + \
    [("common ruling, cone up", cone((0, 0, -1), dr(20, 80), 20*deg), cone((0, 0, -2), dr(25, 180), 25*deg), 4), ("common ruling, cone facing", cone((0, 0, 2), dr(160, 80), 20*deg), cone((0, 0, -2), dr(25, 180), 25*deg), 4),
    ("tangent along ruling, cylinder", cone((1, 0, -1), dr(25, 180), 25*deg), U, 4), ("the same from outside", cone((1, 0, -1), dr(25, 0), 25*deg), U, 4), ("tangent along ruling, cone", cone((0, 0, 1), dr(35, 180), 35*deg), cone((0, 0, 0), dr(25, 180), 25*deg), 5),
    ("same apex, equal angles", cone((0, 0, 0), Z, 0.5), cone((0, 0, 0), dr(40, 10), 0.5), 3), ("same apex, other angles", cone((0, 0, 0), Z, 0.5), cone((0, 0, 0), dr(30, 10), 0.3), 3),
    ("cylinder 5 + drafted post, side in wall", cone((5, 0, -8), dr(5, 130), 5*deg), cyl((0, 0, 0), Z, 5), 6)]
if __name__ == "__main__":
    rng = np.random.default_rng(3)
    for name, k, s, h in CASES:
        good, L, W, shape = 0, [], [], set()
        for i in range(8):
            R, t = turn(rng), rng.random(3); a, b = k.moved(R, t), s.moved(R, t); lines, arcs, w, P = solve(a, b, h)
            ray = [P + np.linspace(0, 6 * h, 3000)[:, None] * w(u) for u in lines]; cs = [(0, 0, X[right(b, X)]) for X in ray] + [(0, 0, X[np.all(np.isfinite(X), axis=1)]) for X in arcs]; cs = [c for c in cs if len(c[2]) > 1]
            q = zeros(a, b, t - h, t + h, 121); q = q[(right(a, q) & right(b, q) & (np.linalg.norm(q - P, axis=1) > 0.02)).astype(bool)]; q = q[rng.permutation(len(q))[:250]]
            # Rounding makes signs change along a line of contact too. That is a touch and no crossing.
            q = np.array([x for x in q if np.linalg.norm(np.cross(a.normal_at(x), b.normal_at(x))) > 1e-4]).reshape(-1, 3)
            l = lost(cs, q, 0.01 * h) if len(q) and cs else float(len(q) > 0); off = 0.0
            for _, _, X in cs:
                X = X[np.all(np.abs(X - t) < h, axis=1)]
                if len(X): off = max(off, np.abs(a.dist(X)).max(), np.abs(b.dist(X)).max())
            L.append(l); W.append(off); shape.add((len(lines), len(cs) - len(lines))); good += l == 0 and off < TOL
        print(f"{name:42s} right {good} of 8; lost at most {max(L):.0%}; farthest off {max(W):.1e}; (rulings, arcs) {shape}", flush=True)
