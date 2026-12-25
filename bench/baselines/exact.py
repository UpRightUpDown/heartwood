"""Exact answers for the cases with drawings and with random cuts. No kernel had a part in them."""
import math
import numpy as np
from common import PI


# ---- the lines of a drawing ---------------------------------------------------------------------
def gauss(f, a, b, parts=16):
    """The integral of a smooth function of an array."""
    t, w = np.polynomial.legendre.leggauss(20)
    e = np.linspace(a, b, parts + 1)
    half, mid = (e[1:] - e[:-1]) / 2, (e[1:] + e[:-1]) / 2
    return float((f((mid[:, None] + half[:, None] * t).ravel()).reshape(parts, -1) * w * half[:, None]).sum())

def ellipse_length(a, b): return 4 * gauss(lambda t: np.hypot(a * np.sin(t), b * np.cos(t)), 0, PI / 2)

def plate_lines(size, r, holes, way):
    """The length of the visible and of the hidden lines of a plate with round holes through it, seen along `way` from
    above. The holes are so far apart that each shows only its own lower edge."""
    u, h = np.array(way, float) / np.linalg.norm(way), size[2]
    seen = lambda *t: np.sqrt(np.sum(np.square(t), 0) - sum(x * y for x, y in zip(t, u)) ** 2)      # the length of a vector in the picture
    out = [0., 0.]
    for axis in range(3):
        length = size[axis] * float(seen(*np.eye(3)[axis]))
        p, q = (k for k in range(3) if k != axis)
        # An edge is hidden when both of its faces look away.
        for sides in ((1, 1), (1, -1), (-1, 1), (-1, -1)): out[int(sides[0] * u[p] > 0 and sides[1] * u[q] > 0)] += length
    arc = lambda a, b: gauss(lambda t: r * seen(-np.sin(t), np.cos(t), 0 * t), a, b)
    # Seen on the plane of the top, the lower edge is the upper one moved by s. The part inside of it is visible.
    s = h / u[2] * u[:2]
    to, half = math.atan2(-s[1], -s[0]), math.acos(math.hypot(*s) / (2 * r))
    out[0] += holes * (arc(0, 2 * PI) + arc(to - half, to + half))
    # Hidden are the rest of it and the two outlines of the wall.
    out[1] += holes * (arc(to + half, to - half + 2 * PI) + 2 * h * float(seen(0, 0, 1)))
    return tuple(out)

# ---- what random tools take away ----------------------------------------------------------------
def boxes_union(boxes, size):
    """The volume of boxes, inside of a cube at the origin, by the grid of all their corners."""
    lo, hi = (np.clip(np.array(c), 0, size) for c in zip(*boxes))
    cuts = [np.unique(np.concatenate([lo[:, k], hi[:, k]])) for k in range(3)]
    at = lambda v, k: np.searchsorted(cuts[k], v[:, k])
    (x0, y0, z0), (x1, y1, z1) = ([at(v, k) for k in range(3)] for v in (lo, hi))
    dx, dy, dz = map(np.diff, cuts)
    total = 0.
    for k in range(len(dz)):
        on = (z0 <= k) & (z1 > k)
        # Each box adds one to its cells: a mark at its corners, and two running sums.
        n = np.zeros((len(cuts[0]), len(cuts[1])), int)
        for x, y, sign in ((x0, y0, 1), (x1, y1, 1), (x0, y1, -1), (x1, y0, -1)): np.add.at(n, (x[on], y[on]), sign)
        total += dz[k] * float(dx @ (n.cumsum(0).cumsum(1)[:-1, :-1] > 0) @ dy)
    return total

def discs_union(x, y, r):
    """The area of discs, by Green's theorem along the arcs that no other disc covers."""
    area = 0.
    for i in range(len(r)):
        dx, dy = np.delete(x - x[i], i), np.delete(y - y[i], i)
        d, o = np.hypot(dx, dy), np.delete(r, i)
        if (o >= d + r[i]).any(): continue
        on = (d < r[i] + o) & (r[i] < d + o)
        half = np.arccos((d[on] ** 2 + r[i] ** 2 - o[on] ** 2) / (2 * d[on] * r[i]))
        a = np.mod(np.arctan2(dy[on], dx[on]) - half, 2 * PI)
        covered = sorted([(p, p + 2 * h) for p, h in zip(a, half)])
        # What reaches over the end of the turn covers the start as well.
        now = max([q - 2 * PI for _, q in covered], default=0.)
        now, free = max(now, 0.), []
        for p, q in covered:
            if p > now: free.append((now, p))
            now = max(now, q)
        if now < 2 * PI: free.append((now, 2 * PI))
        for p, q in free:
            area += (r[i] ** 2 * (q - p) + r[i] * (x[i] * (math.sin(q) - math.sin(p)) - y[i] * (math.cos(q) - math.cos(p)))) / 2
    return area

def drills_union(drills):
    """The volume of round holes from one plane down, each with its place, radius and depth."""
    x, y, r, depth = np.array(sorted(drills, key=lambda d: d[3])).T
    steps = np.diff(depth, prepend=0)
    return sum(float(s) * discs_union(x[k:], y[k:], r[k:]) for k, s in enumerate(steps))
