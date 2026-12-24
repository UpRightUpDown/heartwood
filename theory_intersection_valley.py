"""Prototype: a contact in which the surfaces bend differently in at least one
direction is a problem in ONE variable, also when it is a cusp or a tacnode.

F(u, v) is the other quadric's equation on the torus, a trigonometric polynomial
of degree 2 by 2. On a box with sides along the eigenvectors e, f of the second
derivatives in the middle, bounds from the Fourier coefficients prove F_ss > 0.
Then every line along s holds at most two zeros, and the set F = 0 lies over the
places where the valley r(t) = min F(., t) is at most zero. The signs of r give
the arms. The tolerance enters once, as a threshold on r, because the minimum of
a function moves by no more than the function does."""
import math, sys, time
import numpy as np
R, m = 2.0, 0.7; TOL = 1e-7; deg = math.pi / 180

class Trig:
    """Coefficients c[j, k] of exp(i (j u + k v)), |j|, |k| <= 2."""
    def __init__(s, f):
        x = 2 * math.pi * np.arange(8) / 8; U, V = np.meshgrid(x, x, indexing="ij")
        s.c = np.fft.fft2(f(U, V)) / 64; k = np.fft.fftfreq(8, 1 / 8); s.J, s.K = np.meshgrid(k, k, indexing="ij")
        s.c[np.abs(s.c) < 1e-15 * np.abs(s.c).max()] = 0
    def d(s, u, v, ways=()):
        w = s.c * np.exp(1j * (s.J * u + s.K * v))
        for e in ways: w = w * 1j * (s.J * e[0] + s.K * e[1])
        return w.sum().real
    def most(s, ways):                                            # bound over the whole torus
        w = np.abs(s.c)
        for e in ways: w = w * np.abs(s.J * e[0] + s.K * e[1])
        return w.sum()

def on_ring(quadric):
    return Trig(lambda u, v: quadric(np.stack(((R + m*np.cos(v))*np.cos(u), (R + m*np.cos(v))*np.sin(u), m*np.sin(v)), -1)))
def cylinder(o, z, r):
    o = np.asarray(o, float); z = np.asarray(z, float) / np.linalg.norm(z)
    return lambda p: (((p - o)**2).sum(-1) - ((p - o) @ z)**2 - r * r) / (2 * r)      # close to the distance near the wall

def positive(F, at, e, f, S, T, depth=0):
    """Proves F_ss > 0 on the box, by bounds only. Returns the number of boxes, or None."""
    if F.d(*at, (e, e)) - F.most((e, e, e)) * S - F.most((e, e, f)) * T > 0: return 1
    if depth == 6: return None
    n = 0; s2, t2 = (S / 2, T) if S > T else (S, T / 2); w = e * S / 2 if S > T else f * T / 2
    for k in (-1, 1):
        q = positive(F, at + k * w, e, f, s2, t2, depth + 1)
        if q is None: return None
        n += q
    return n

def arms(F, at):
    for _ in range(40):                                           # the critical point; may be degenerate
        H = np.array([[F.d(*at, (a, b)) for a in np.eye(2)] for b in np.eye(2)]); g = np.array([F.d(*at, (a,)) for a in np.eye(2)])
        step = np.linalg.lstsq(H, g, rcond=1e-6)[0]; at = at - step
        if np.abs(step).max() < 1e-13: break
    w, V = np.linalg.eigh(H); k = int(np.argmax(np.abs(w))); e, f = V[:, k], V[:, 1 - k]; sg = math.copysign(1, w[k])
    G = Trig.__new__(Trig); G.c, G.J, G.K = F.c * sg, F.J, F.K
    S = T = 0.4; n = None
    while n is None:
        S, T = S / 2, T / 2; n = positive(G, at, e, f, S, T)
        if S < 1e-4: return "corank 2: refuse", w, S, 0, None
    def valley(t):
        s = 0.0
        for _ in range(30):
            q = at + s * e + t * f; d = G.d(*q, (e,)) / G.d(*q, (e, e)); s -= d
            if abs(d) < 1e-14: break
        if abs(s) > S: return None
        return G.d(*(at + s * e + t * f))
    while valley(T) is None or valley(-T) is None: T /= 2
    ts = np.linspace(-T, T, 401); r = np.array([valley(t) if valley(t) is not None else np.nan for t in ts])
    signs = []                                                    # with the kernel's rule: a sign counts beyond tol
    for x in r:
        z = 1 if x > TOL else -1 if x < -TOL else 0
        if z and (not signs or signs[-1] != z): signs.append(z)
        elif z == 0 and np.abs(r).max() > TOL and (not signs or signs[-1] != 0): signs.append(0)
    if signs and signs[0] == 0: signs = signs[1:]
    if signs and signs[-1] == 0: signs = signs[:-1]
    left, right = (signs[0] == -1, signs[-1] == -1) if signs else (False, False)
    return 2 * (left + right), w, S, n, signs

def cusp(v, w):                                                   # the cylinder of the type table
    v, w = v * deg, w * deg
    n = np.array((math.cos(v), 0, math.sin(v))); p = np.array((R + m * math.cos(v), 0, m * math.sin(v)))
    t1 = np.array((0, 1.0, 0)); t2 = np.array((-math.sin(v), 0, math.cos(v)))
    k1, k2 = math.cos(v) / (R + m * math.cos(v)), 1 / m           # curvatures along t1 and t2
    z = t1 * math.cos(w) + t2 * math.sin(w)
    # The cylinder bends by sin^2, cos^2 over r. Its radius makes the difference of curvatures singular.
    A, B, C = k1, 0.0, k2; q = np.array((math.sin(w), -math.cos(w)))
    r = (q @ np.array(((C, -B), (-B, A))) @ q) / (A * C - B * B)
    return p, cylinder(p - n * r, z, r)

if __name__ == "__main__":
    y = (0, 1, 0); shifts = [0.0] + [s * 10.0**k for k in range(-10, -3) for s in (1, -1)]
    k = math.sqrt(1.4)
    cases = [("touch from inside", np.array((0, 0)), lambda h: cylinder((2.7 - 1.5 + h, 0, 0), (0, 0.8, 0.6), 1.5)),
             ("tacnode (table row: Unknown)", np.array((0, math.pi / 2)), lambda h: cylinder((2, 0, 0.2 + h), y, 0.5)),
             ("cusp 40/30 (table row: Unknown)", np.array((0, 40 * deg)), lambda h: None),
             ("cusp 60/50 (table row: Unknown)", np.array((0, 60 * deg)), lambda h: None)]
    for name, at, make in cases:
        t = time.perf_counter(); out = {}
        for h in shifts:
            if "cusp" in name:
                v, w = [float(x) for x in name.split()[1].split("/")]; _, q = cusp(v, w); n = np.array((math.cos(v * deg), 0, math.sin(v * deg)))
                F = on_ring(lambda p: q(p - h * n))
            else: F = on_ring(make(h))
            a, w2, S, boxes, signs = arms(F, at.astype(float)); out.setdefault((a, str(signs)), []).append(h)
            if h == 0: head = f"{name}: second derivatives {w2[0]:+.2e} {w2[1]:+.2e}, half box {S:.3f}, {boxes} boxes"
        print(head, f"({(time.perf_counter() - t):.1f} s)")
        for (a, s), hs in out.items(): print(f"   {a} arms, signs of the valley {s}: moved by", " ".join(f"{h:+.0e}" for h in hs))
