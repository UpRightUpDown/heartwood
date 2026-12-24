"""Solids whose surfaces meet in a special pencil: apex on the other surface,
common apex, common ruling. Each volume against a count of random points."""
import faulthandler; faulthandler.dump_traceback_later(110, exit=True)
import math, sys
import numpy as np
from geometry_hw import *

rng = np.random.default_rng(5)

def unit(v):
    v = np.array(v, float); return v / np.linalg.norm(v)

def cone_at(p, d, half, h):
    """Pointed cone with its apex at p that opens along d."""
    d = unit(d); x = unit(np.cross(d, (0.3, 0.5, 0.81)))
    return hw.cone(0, h * math.tan(half), h, at=Frame(tuple(p), tuple(d), tuple(x))), \
        lambda q: ((q - p) @ d >= 0) & ((q - p) @ d <= h) & (np.linalg.norm(np.cross(q - p, d), axis=1) <= (q - p) @ d * math.tan(half))

def frustum_at(p, d, half, s0, s1):
    """The part of the same cone between s0 and s1 from the apex, on the axis."""
    d = unit(d); x = unit(np.cross(d, (0.3, 0.5, 0.81))); t = math.tan(half)
    return hw.cone(s0 * t, s1 * t, s1 - s0, at=Frame(tuple(np.array(p) + d * s0), tuple(d), tuple(x))), \
        lambda q: ((q - p) @ d >= s0) & ((q - p) @ d <= s1) & (np.linalg.norm(np.cross(q - p, d), axis=1) <= (q - p) @ d * t)

def cyl_at(p, d, r, h):
    d = unit(d); x = unit(np.cross(d, (0.3, 0.5, 0.81)))
    return hw.cylinder(r, h, at=Frame(tuple(p), tuple(d), tuple(x))), \
        lambda q: ((q - p) @ d >= 0) & ((q - p) @ d <= h) & (np.linalg.norm(np.cross(q - p, d), axis=1) <= r)

def ball_at(p, r):
    return hw.sphere(r, at=tuple(p)), lambda q: np.linalg.norm(q - p, axis=1) <= r

def count(f, g, lo, hi, n=600_000):
    q = lo + (hi - lo) * rng.random((n, 3)); k = np.count_nonzero(f(q) & g(q)); v = np.prod(hi - lo)
    return v * k / n, 4 * v * math.sqrt(max(k, 1)) / n

def case(name, A, B, lo, hi):
    (a, f), (b, g) = A, B
    right, err = count(f, g, np.array(lo, float), np.array(hi, float))
    out, got = [], {}
    for op, make, want in (("and", lambda: a & b, right), ("minus", lambda: a - b, a.volume - right), ("or", lambda: a + b, a.volume + b.volume - right)):
        try:
            r = make(); v = 0.0 if r.is_empty else r.volume; got[op] = v
            m = f"{v:.4f}" if abs(v - want) <= err + 1e-6 else f"{v:.4f} WRONG (right {want:.4f}+-{err:.4f})"
            for n in ("check", "audit"):
                try: getattr(r, n)()
                except Exception as e: m += f" [{n}: {str(e)[:50]}]"
        except BaseException as e:
            m = f"{type(e).__name__}: {str(e)[:70]}"
        out.append(f"{op} {m}")
    if len(got) == 3:
        out.append(f"laws: a-b and a&b miss a by {got['minus'] + got['and'] - a.volume:+.1e}, a+b and a&b miss a and b by {got['or'] + got['and'] - a.volume - b.volume:+.1e}")
    print(f"{name:44s} right {right:.4f} | " + " | ".join(out), flush=True)

deg = math.pi / 180
def dr(t, a): return np.array((math.sin(t*deg)*math.cos(a*deg), math.sin(t*deg)*math.sin(a*deg), math.cos(t*deg)))
O, Z = np.zeros(3), np.array((0, 0, 1.0))
b3 = ((-1.5,)*3, (1.5,)*3)
want = lambda k: len(sys.argv) < 2 or str(k) in sys.argv[1]
if want(0):
    print("apex on a ball of radius 1")
    for tilt, half in ((0, 30), (10, 30), (30, 30), (60, 30), (60, 45), (80, 30)):
        case(f"cone tilted {tilt}, half angle {half}", ball_at(O, 1), cone_at(Z, -dr(tilt, 20), half*deg, 3), *b3)
if want(1):
    print("apex on the wall of a cylinder of radius 1")
    for tilt, half in ((0, 30), (10, 30), (60, 30), (70, 45)):
        d = -np.array((math.cos(tilt*deg), math.sin(tilt*deg)*math.sin(0.4), math.sin(tilt*deg)*math.cos(0.4)))
        case(f"cone tilted {tilt}, half angle {half}", cyl_at((0, 0, -3), Z, 1, 6), cone_at(np.array((1.0, 0, 0)), d, half*deg, 3), (-1, -1, -3), (1, 1, 3))
if want(2):
    print("two cones with the same apex")
    for t, h1, h2 in ((40, 30, 30), (30, 30, 20), (10, 30, 20), (50, 25, 25)):
        case(f"axes {t} apart, half angles {h1} and {h2}", cone_at(O, Z, h1*deg, 2), cone_at(O, dr(t, 10), h2*deg, 2), (-1.5, -1.5, 0), (2.4, 1.5, 2))
if want(3):
    print("cylinder of radius 1 and cone with a common ruling (whole cone)")
    for az in (90, 130, 50, 180, 0):
        case(f"half angle 25, direction {az}", cyl_at((0, 0, -3), Z, 1, 6), cone_at(np.array((1.0, 0, -2)), dr(25, az), 25*deg, 3.5), (-1, -1, -3), (1, 1, 3))
if want(4):
    print("cylinder of radius 5 and a drafted post with one side in the wall (no apex in either)")
    for az in (90, 130, 180):
        case(f"half angle 5, direction {az}", cyl_at((0, 0, -30), Z, 5, 60), frustum_at(np.array((5.0, 0, -30)), dr(5, az), 5*deg, 20, 45), (-5, -5, -20), (5, 5, 20))
if want(5):
    print("two cones with a common ruling, other apexes")
    for az in (80, 180, 130):
        case(f"directions 180 and {az}", cone_at(np.array((0, 0, -2.0)), dr(25, 180), 25*deg, 4), cone_at(np.array((0, 0, -1.0)), dr(20, az), 20*deg, 3), (-4, -3, -2), (2, 3, 3))
