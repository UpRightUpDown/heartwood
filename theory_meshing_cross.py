"""Meshes of valid bodies that cross themselves though nothing is reported.

Counts edges of the mesh that pass through the inside of a triangle that shares
no point with them. Run: theory_meshing_cross.py [chord]
"""
import sys, math
import numpy as np
import heartwood as hw

CHORD = float(sys.argv[1]) if len(sys.argv) > 1 else 0.01

def crossings(p, t):
    c = p[t]
    n = np.cross(c[:, 1] - c[:, 0], c[:, 2] - c[:, 0])
    l = np.linalg.norm(n, axis=1)
    ok = l > 1e-12
    t, c, n, l = t[ok], c[ok], n[ok], l[ok]
    n = n/l[:, None]
    lo, hi = c.min(axis=1), c.max(axis=1)
    e = np.unique(np.sort(np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]]), axis=1), axis=0)
    out = 0
    for at in range(0, len(e), 400):
        f = e[at:at + 400]
        a, b = p[f[:, 0]], p[f[:, 1]]
        near = np.all((np.minimum(a, b)[:, None] <= hi[None]) & (np.maximum(a, b)[:, None] >= lo[None]), axis=2)
        i, k = np.nonzero(near)
        apart = ~np.any(t[k][:, :, None] == f[i][:, None, :], axis=(1, 2))
        i, k = i[apart], k[apart]
        x, y = np.einsum('ij,ij->i', a[i] - c[k, 0], n[k]), np.einsum('ij,ij->i', b[i] - c[k, 0], n[k])
        s = (np.minimum(x, y) < -1e-9) & (np.maximum(x, y) > 1e-9)
        i, k, x, y = i[s], k[s], x[s], y[s]
        q = a[i] + (b[i] - a[i])*(x/(x - y))[:, None]
        inside = np.ones(len(i), bool)
        for j in range(3):
            u, v = c[k, j], c[k, (j + 1) % 3]
            inside &= np.einsum('ij,ij->i', np.cross(v - u, q - u), n[k]) > 1e-9*np.linalg.norm(v - u, axis=1)
        out += int(inside.sum())
    return out

def look(name, body):
    m = body.mesh(chord=CHORD)
    bad = getattr(m, 'bad_faces', None)
    p, t = np.asarray(m.positions), np.asarray(m.triangles)
    c = p[t]
    v = np.einsum('ij,ij->', c[:, 0], np.cross(c[:, 1], c[:, 2]))/6
    print(f"{name:<34}{len(t):>7} triangles, closed {m.is_closed}, bad {bad if bad is None else len(bad)}, valid body {body.is_valid}, crossings {crossings(p, t):>5}, volume off by {v - body.volume:+.5f}", flush=True)

for wall in (0.03, 0.009, 0.003, 0.0005):
    up = lambda x, y, z, a=0.0: hw.Frame((x, y, z), (0, 0, 1), (math.cos(a), math.sin(a), 0))
    look(f"rod, round hollow, wall {wall}", hw.cylinder(5, 14) - hw.sphere(5 - wall, at=up(0, 0, 7)))
    look(f"ball in a ball, wall {wall}", hw.sphere(5) - hw.sphere(5 - wall))
    plate = hw.block(18, 18, 2, at=up(-9, -9, 0)) if True else None
    for big, a in ((5, 0.13), (6, 0.0), (5.5, 0.4)):
        moon = hw.cylinder(5, 4, at=up(0, 0, -1, a)) - hw.cylinder(big, 6, at=up(big - 5 + wall, 0, -2, a))
        look(f"slot, radii 5 and {big}, width {wall}", plate - moon)
    look(f"pipe, wall {wall}", hw.cylinder(5, 10) - hw.cylinder(5 - wall, 12, at=up(0, 0, -1, 0.13)))
