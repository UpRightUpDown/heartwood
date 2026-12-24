"""Writes the C18 pairs to pairs.json with a reference volume of A n B that uses no solid kernel.

Reference: lines parallel to one axis of a solid, on a 800 x 800 midpoint grid; each line meets
each solid in an exact interval. When both solids are tori the second is sampled along each line.
"""
import json, os
import numpy as np
from common import HERE, make_pairs, primitive_volume

def bounds(s):                                  # local box
    d = s["dims"]; k = s["kind"]
    if k == "box": return [0, 0, 0], d
    if k == "cylinder": return [-d[0], -d[0], 0], [d[0], d[0], d[1]]
    if k == "cone": return [-d[0], -d[0], 0], [d[0], d[0], d[2]]
    r = d[0] if k == "sphere" else d[0] + d[1]
    z = d[0] if k == "sphere" else d[1]
    return [-r, -r, -z], [r, r, z]

def slab(o, v, lo, hi):
    if abs(v) < 1e-14:
        ok = (o >= lo) & (o <= hi); return np.where(ok, -1e9, 1e9), np.where(ok, 1e9, -1e9)
    a, b = (lo - o) / v, (hi - o) / v
    return np.minimum(a, b), np.maximum(a, b)

def roots(a, b, c):
    """Where a t^2 + 2 b t + c <= 0, for a > 0."""
    D = b * b - a * c; s = np.sqrt(np.maximum(D, 0))
    return np.where(D > 0, (-b - s) / a, 1e9), np.where(D > 0, (-b + s) / a, -1e9)

def interval(s, o, v):
    """Interval of the line o + t v (local coordinates, |v| = 1) inside a convex solid."""
    d = s["dims"]; k = s["kind"]
    if k == "sphere": return roots(1., o @ v, (o * o).sum(-1) - d[0] ** 2)
    if k == "box":
        i = [slab(o[..., j], v[j], 0, d[j]) for j in range(3)]
        return np.maximum.reduce([x[0] for x in i]), np.minimum.reduce([x[1] for x in i])
    r1, m, h = (d[0], 0., d[1]) if k == "cylinder" else (d[0], (d[1] - d[0]) / d[2], d[2])
    z0, z1 = slab(o[..., 2], v[2], 0, h)
    rho = r1 + m * o[..., 2]
    a = v[0] ** 2 + v[1] ** 2 - (m * v[2]) ** 2
    b = o[..., 0] * v[0] + o[..., 1] * v[1] - rho * m * v[2]
    c = o[..., 0] ** 2 + o[..., 1] ** 2 - rho ** 2
    if a > 1e-12: q0, q1 = roots(a, b, c)
    elif abs(a) <= 1e-12 and np.all(np.abs(b) < 1e-14):
        q0, q1 = np.where(c <= 0, -1e9, 1e9), np.where(c <= 0, 1e9, -1e9)
    elif a < -1e-12:                             # steeper than the cone wall: a half line of the nappe
        D = b * b - a * c; q = np.sqrt(np.maximum(D, 0))
        t0, t1 = (-b + q) / a, (-b - q) / a      # t0 <= t1 because a < 0
        grows = m * v[2] > 0
        q0 = np.where(D <= 0, -1e9, t1 if grows else -1e9)
        q1 = np.where(D <= 0, 1e9, 1e9 if grows else t0)
    else: return None                            # parallel to a wall ruling
    return np.maximum(z0, q0), np.minimum(z1, q1)

def inside(s, p):
    d = s["dims"]; k = s["kind"]
    if k == "torus": return (np.hypot(p[..., 0], p[..., 1]) - d[0]) ** 2 + p[..., 2] ** 2 <= d[1] ** 2
    x, y, z = p[..., 0], p[..., 1], p[..., 2]
    if k == "box": return (x >= 0) & (x <= d[0]) & (y >= 0) & (y <= d[1]) & (z >= 0) & (z <= d[2])
    if k == "sphere": return x * x + y * y + z * z <= d[0] ** 2
    if k == "cylinder": return (x * x + y * y <= d[0] ** 2) & (z >= 0) & (z <= d[1])
    return (x * x + y * y <= (d[0] + (d[1] - d[0]) / d[2] * z) ** 2) & (z >= 0) & (z <= d[2])

def overlap(A, B, n=800):
    if B["kind"] == "torus": A, B = B, A
    Ra, Rb = np.array(A["rot"], float), np.array(B["rot"], float)
    ta, tb = np.array(A["t"], float), np.array(B["t"], float)
    M, w = Rb.T @ Ra, Rb.T @ (ta - tb)           # A local -> B local
    lo, hi = bounds(A)
    # lines along an axis of A along which A is an exact interval and B is too
    axes = [2] if A["kind"] in ("torus", "cone") else [2, 0, 1]
    for ax in axes:
        u, vv = [j for j in range(3) if j != ax]
        N = n if B["kind"] != "torus" else 300
        gu = lo[u] + (np.arange(N) + .5) * (hi[u] - lo[u]) / N
        gv = lo[vv] + (np.arange(N) + .5) * (hi[vv] - lo[vv]) / N
        o = np.zeros((N, N, 3)); o[..., u] = gu[:, None]; o[..., vv] = gv[None, :]
        e = np.zeros(3); e[ax] = 1.
        if A["kind"] == "torus":
            h2 = A["dims"][1] ** 2 - (np.hypot(o[..., 0], o[..., 1]) - A["dims"][0]) ** 2
            h = np.sqrt(np.maximum(h2, 0)); a0, a1 = -h, h
        else: a0, a1 = interval(A, o, e)
        cell = (hi[u] - lo[u]) * (hi[vv] - lo[vv]) / N / N
        ob, vb = o @ M.T + w, M @ e
        if B["kind"] == "torus":
            m = 300; L = np.maximum(a1 - a0, 0); tot = 0.
            for j in range(m):
                p = ob + (a0 + (j + .5) / m * L)[..., None] * vb
                tot += (inside(B, p) * L).sum() / m
            return float(tot * cell), "sampled"
        r = interval(B, ob, vb)
        if r is None: continue
        return float(np.maximum(np.minimum(a1, r[1]) - np.maximum(a0, r[0]), 0).sum() * cell), "lines"
    # last resort: point samples
    N = 300; g = [lo[j] + (np.arange(N) + .5) * (hi[j] - lo[j]) / N for j in range(3)]
    tot = 0
    for z in g[2]:
        p = np.stack(np.broadcast_arrays(g[0][:, None], g[1][None, :], z), -1)
        tot += (inside(A, p) & inside(B, p @ M.T + w)).sum()
    return float(tot * np.prod(np.subtract(hi, lo)) / N ** 3), "points"

if __name__ == "__main__":
    from multiprocessing import Pool
    P = make_pairs()
    with Pool(4) as pool: refs = pool.starmap(overlap, [(p["a"], p["b"]) for p in P], chunksize=8)
    for p, (v, how) in zip(P, refs):
        p["vol_a"], p["vol_b"] = primitive_volume(p["a"]), primitive_volume(p["b"])
        p["ref_overlap"], p["ref_method"] = v, how
    json.dump(P, open(os.path.join(HERE, "pairs.json"), "w"), indent=0)
    from collections import Counter
    print(len(P), Counter(p["ref_method"] for p in P), "disjoint:", sum(p["ref_overlap"] == 0 for p in P))
