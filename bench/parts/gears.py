"""Gears whose teeth have flanks of one arc each."""
from shapes import *


def centre(p, q, s):
    """The centre of the circle through three points."""
    ax, ay, bx, by = q[0] - p[0], q[1] - p[1], s[0] - p[0], s[1] - p[1]
    d, A, B = 2 * (ax * by - ay * bx), ax * ax + ay * ay, bx * bx + by * by
    return p[0] + (by * A - ay * B) / d, p[1] + (ax * B - bx * A) / d


def teeth(z, m, inner=False):
    """The outline of z teeth of module m. The tip and the root are arcs about the axis."""
    rp, ra, rf = z * m / 2, z * m / 2 + (0.9 if inner else 1) * m, z * m / 2 - (1 if inner else 1.2) * m
    half = PI / 2 / z
    angles = (half + 0.6 * m / rp * 0.7, half, half - 0.75 * m / rp * 0.5)      # at the root, pitch and tip
    at = lambda r, a: (r * math.cos(a), r * math.sin(a))
    w = None
    for i in range(z):
        c = 2 * PI * i / z
        up = [at(r, c - a) for r, a in zip((rf, rp, ra), angles)]
        down = [at(r, c + a) for r, a in zip((ra, rp, rf), angles[::-1])]
        if w is None:
            w, first = Wire(up[0]), up[0]
        else:
            w.arc((0, 0), up[0])
        w.arc(centre(*up), up[2]).arc((0, 0), down[0]).arc(centre(*down), down[2])
    return w.arc((0, 0), first).done()


@part()
def spur(k, n):
    """A thin web with holes between rim and hub, and a keyway."""
    z, m, t, b, w = n(24, 32, 28), n(3, 2.5), n(20, 16), n(8, 9), n(5, 4)
    p = Profile(teeth(z, m))
    R, h, d = z * m / 2 - 3 * m, b + 5, 5                 # inside of the rim, hub, depth of the recess
    H = b + 2
    ring_ = lambda at: k.extrude(Profile(circle(0, 0, R), circle(0, 0, h)), d, (0, 0, at))
    q, r = (R + h) / 2, (R - h) / 2 - 1.5
    m_ = n(4, 6) if r * 2.2 < q else 4
    body = k.cut(k.extrude(p, t), ring_(0), ring_(t - d), k.cyl(b, t), k.box(w, H, t, (-w / 2, 0, 0)),
                 *[k.cyl(r, t - 2 * d, (x, y, d)) for x, y, _ in ring(m_, q)])
    v, a = p.prism(t)
    S = PI * b * b + w * H - under(b, w)
    P = 2 * PI * b - 2 * b * math.asin(w / 2 / b) + w + 2 * (H - math.sqrt(b * b - w * w / 4))
    return body, lambda: (v - S * t - 2 * PI * (R * R - h * h) * d - m_ * PI * r * r * (t - 2 * d),
                          a - 2 * S + P * t + 4 * PI * (R + h) * d + 2 * m_ * PI * r * (t - 2 * d - r))


@part()
def internal(k, n):
    """A ring with teeth inside and screw holes."""
    z, m, t, q = n(36, 30, 48), n(2, 2.5), n(12, 10), n(6, 8)
    R = z * m / 2 + 14
    p = Profile(circle(0, 0, R), teeth(z, m, True))
    body = k.cut(k.extrude(p, t), *[k.cyl(2.5, t, c) for c in ring(q, R - 6)])
    v, a = p.prism(t)
    return body, lambda: (v - q * PI * 6.25 * t, a + q * 5 * PI * (t - 2.5))


@part()
def rack(k, n):
    m, z, t, h = n(3, 2), n(20, 25), n(20, 15), n(12, 15)
    p, a = PI * m, math.tan(math.radians(20))
    pts = [(0, 0), (z * p, 0)]
    for i in reversed(range(z)):
        c = p * (i + 0.5)
        pts += [(c + p / 4 + 1.2 * m * a, h), (c + p / 4 - m * a, h + 2.2 * m), (c - p / 4 + m * a, h + 2.2 * m), (c - p / 4 - 1.2 * m * a, h)]
    pts = pts[:2] + [(z * p, h)] + pts[2:] + [(0, h)]
    q = Profile(poly(*pts))
    xs = [z * p * (i + 0.5) / 3 for i in range(3)]
    body = k.cut(k.extrude(q, t), *[k.cyl(3, t, (x, h / 2, 0)) for x in xs])
    v, s = q.prism(t)
    return body, lambda: (v - 27 * PI * t, s + 18 * PI * (t - 3))


@part()
def sprocket(k, n):
    """Seats for rollers cut from a disc, and a hub on each side."""
    z, p, r, t, h, l, b = n(18, 15, 24), n(12.7, 9.525), n(4, 3), n(7, 5), n(16, 15), n(12, 10), n(8, 10)
    R = p / 2 / math.sin(PI / z)
    T = R + 0.3 * r
    body = k.cut(k.fuse(k.cyl(T, t, (0, 0, l)), k.cyl(h, t + 2 * l)), k.cyl(b, t + 2 * l), *[k.cyl(r, t, (x, y, l)) for x, y, _ in ring(z, R)])
    s, big, small = lens(T, r, R)
    S = PI * (T * T - b * b) - z * s
    return body, lambda: (S * t + 2 * PI * (h * h - b * b) * l,
                          2 * S + (2 * PI * T + z * (small - big)) * t + 4 * PI * h * l + 2 * PI * b * (t + 2 * l))


@part()
def gear_with_hub(k, n):
    """A gear and a hub with a screw hole down to the bore."""
    z, m, t, h, H, b, r = n(20, 25), n(2, 2.5), n(12, 15), n(12, 14), n(12, 14), n(6, 5), n(2.5, 2)
    p = Profile(teeth(z, m))
    f = Frame((0, 0, t + H / 2), X)
    body = k.cut(k.fuse(k.extrude(p, t), k.cyl(h, H, (0, 0, t))), k.cyl(b, t + H), k.cyl(r, h, f))
    def exact():
        v, a = p.prism(t)
        (V, s, l), (V1, s1, l1) = crossed(h, r), crossed(b, r)
        return (v + PI * (h * h * H - b * b * (t + H)) - (V - V1) / 2,
                a + 2 * PI * (h * H + b * (t + H) - b * b) + (s - s1 - l - l1) / 2)
    return body, exact
