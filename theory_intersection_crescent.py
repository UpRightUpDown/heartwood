"""Follows `slide` by hand on a thin crescent: ring 1000/1, plane 1e-5 below the
top. Same steps as geom/section.rs, from a start the cubic would give."""
import numpy as np, math
R, r, dep = 1000.0, 1.0, 1e-5
n = np.array((dep / R, 0, 1.0)); n /= np.linalg.norm(n); o = np.array((0, 0, r))
def ring(p):
    rho = math.hypot(p[0], p[1]); e = np.array((p[0] / rho, p[1] / rho, 0)); w = p - e * R; l = np.linalg.norm(w); return l - r, w / l
def plane(p): return (p - o) @ n, n
u = 0.3; e = np.array((math.cos(u), math.sin(u), 0)); t = np.array((-math.sin(u), math.cos(u), 0)); half = math.sqrt(2 * r * dep * math.cos(u))
print(f"half width of the crescent here {half:.2e}")
for miss in (0.0, 0.2, 0.9, 1.1, 2, 5, 20):
    h = e * (R + half + miss * half) + np.array((0, 0, r - (half * (1 + miss)) ** 2 / (2 * r))); p = h.copy(); log = []
    (da, na), (db, nb) = ring(p), plane(p); why = "8 steps"
    for k in range(8):
        err = max(abs(da), abs(db))
        if err < 4e-16 * 1025: why = "converged"; break
        x = np.cross(na, nb); det = x @ t
        st = (np.cross(nb, t) * da + np.cross(t, na) * db + x * ((p - h) @ t)) / det if abs(det) > 1e-7 else (na * da + nb * db) * 0.5
        q = p - st; (d2, n2), (e2, m2) = ring(q), plane(q)
        if max(abs(d2), abs(e2)) >= err: why = f"stopped at step {k}: error would grow from {err:.1e} to {max(abs(d2), abs(e2)):.1e}"; break
        p, da, na, db, nb = q, d2, n2, e2, m2
    print(f"start {1 + miss:.1f} half widths out: off {max(abs(da), abs(db)):.1e}, now {(math.hypot(p[0], p[1]) - R) / half:+.3f} half widths out; {why}")
    # From the inner side of the middle
for f in (0.5, 0.1, 0.01, 0.0, -0.1):
    h = e * (R + f * half) + np.array((0, 0, r - (f * half) ** 2 / (2 * r))); p = h.copy(); (da, na), (db, nb) = ring(p), plane(p); why = "8 steps"
    for k in range(8):
        err = max(abs(da), abs(db))
        if err < 4e-16 * 1025: why = "converged"; break
        x = np.cross(na, nb); det = x @ t
        st = (np.cross(nb, t) * da + np.cross(t, na) * db + x * ((p - h) @ t)) / det if abs(det) > 1e-7 else (na * da + nb * db) * 0.5
        q = p - st; (d2, n2), (e2, m2) = ring(q), plane(q)
        if max(abs(d2), abs(e2)) >= err: why = f"stopped at step {k}: error would grow from {err:.1e} to {max(abs(d2), abs(e2)):.1e}"; break
        p, da, na, db, nb = q, d2, n2, e2, m2
    print(f"start {f:+.2f} half widths out: off {max(abs(da), abs(db)):.1e}, now {(math.hypot(p[0], p[1]) - R) / half:+.3f}; {why}")
