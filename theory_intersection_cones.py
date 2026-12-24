"""Two cones of the same half angle whose axes are almost parallel: how much of
the common curve does the solver return? The reference points come from a grid
over the first cone and bisection, not from the solver."""
import faulthandler; faulthandler.dump_traceback_later(100, exit=True)
import math, sys
import numpy as np
from geometry_judge import *
TMP = S + "/theory_intersection/cones"

def cone(apex, z, half):
    z = unit(z); x = unit(np.cross(z, (0.3, 0.5, 0.81)))
    c = Surf("cone", np.array(apex, float) + z, z, x, math.tan(half), half); c.apex = np.array(apex, float); return c

def truth(a, b, h, n=300):
    al = a.p[1]; u = TAU * (np.arange(n) + 0.377) / n; t = 3 * h * (np.arange(n) + 0.377) / n
    w = (np.outer(np.cos(u), a.x) + np.outer(np.sin(u), a.y)) * math.sin(al) + a.z * math.cos(al)
    F = b.dist(a.apex + w[:, None, :] * t[None, :, None]); i, j = np.nonzero(F[:, :-1] * F[:, 1:] < 0)
    lo, hi, s = t[j].copy(), t[j + 1].copy(), F[i, j]
    for _ in range(50):
        m = 0.5 * (lo + hi); up = b.dist(a.apex + w[i] * m[:, None]) * s > 0
        lo[up] = m[up]; hi[~up] = m[~up]
    Q = a.apex + w[i] * lo[:, None]
    return Q[(np.max(np.abs(Q), axis=1) < h) & ((Q - b.apex) @ b.z > 0)]

def lost(curves, Q, eps):
    if len(Q) == 0: return 0.0
    d = np.full(len(Q), np.inf)
    for _, _, p in curves:
        a, b = p[:-1], p[1:]
        m = np.all((np.minimum(a, b) <= Q.max(0) + eps) & (np.maximum(a, b) >= Q.min(0) - eps), axis=1); a, b = a[m], b[m]
        if not len(a): continue
        e = b - a; l = np.maximum((e * e).sum(1), 1e-300)
        for k in range(0, len(Q), 50):
            q = Q[k:k + 50, None, :] - a; s = np.clip((q * e).sum(2) / l, 0, 1)
            d[k:k + 50] = np.minimum(d[k:k + 50], np.linalg.norm(q - s[..., None] * e, axis=2).min(1))
    return float(np.mean(d > eps))

if __name__ == "__main__":
    h = 4.0; box = (np.full(3, -h), np.full(3, h)); rng = np.random.default_rng(1)
    print("cones of half angle 0.5, second apex 1 to the side; axes tilted by e in 8 directions; region +-4")
    print("     e | runs with a loss, share lost, curves returned")
    for e in (1e-7, 1e-6, 1e-5, 1e-4):
        cs = []
        for k in range(8):
            a = TAU * (k + 0.3) / 8
            cs.append((cone((0, 0, 0), (0, 0, 1), 0.5), cone((1, 0, 0), (math.sin(e) * math.cos(a), math.sin(e) * math.sin(a), math.cos(e)), 0.5), *box, 1e-7))
        got = run(cs, TMP, 6000); ls = [lost(g[2], truth(c[0], c[1], h), 0.05) for c, g in zip(cs, got)]
        print(f"{e:6g} | {sum(l > 0 for l in ls)} of 8, " + " ".join(f"{l:.0%}/{len(g[2])}" for l, g in zip(ls, got)), flush=True)
