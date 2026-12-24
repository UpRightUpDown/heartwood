"""Shafts with keyways, flats, splines, grooves and cross holes."""
from shapes import *


@part()
def stepped_keyway(k, n):
    """Three steps and a keyway cut with an end mill."""
    r0, r1, r2, l0, l1, l2 = n(15, 18), n(20, 24), n(12, 14), n(40, 50), n(60, 70), n(30, 35)
    w, h, y = n(6, 8), n(30, 35), n(16, 15)
    body = k.fuse(k.cyl(r0, l0), k.cyl(r1, l1, (0, 0, l0)), k.cyl(r2, l2, (0, 0, l0 + l1)))
    z0, r = l0 + (l1 - h) / 2, w / 2
    # The drawing's x runs along the shaft, and the slot is pushed outwards.
    body = k.cut(body, k.extrude(Profile(slot(z0, 0, z0 + h, 0, r)), 20, Frame((y, 0, 0), X, Z)))
    def exact():
        v, small, large = crossed(r1, r)
        A = 2 * PI * (r0 * l0 + r1 * l1 + r2 * l2) + 2 * PI * r1 * r1
        A += -h * 2 * r1 * math.asin(r / r1) - large / 2 + h * w + PI * r * r
        A += 2 * h * (math.sqrt(r1 * r1 - r * r) - y) + small / 2 - w * PI * y
        return (PI * (r0 * r0 * l0 + r1 * r1 * l1 + r2 * r2 * l2) - h * (under(r1, w) - w * y) - v / 2 + PI * r * r * y, A)
    return body, exact


@part()
def flat_and_pin(k, n):
    """A flat along part of the shaft, with a pin hole square to it."""
    R, L, f, l, r = n(10, 12, 15), n(80, 100), n(7, 8), n(30, 40), n(3, 2.5)
    body = k.cut(k.cyl(R, L), k.box(R, 2 * R, l, (f, -R, L - l)), k.cyl(r, f + R, Frame((-R, 0, L - l / 2), X)))
    c = math.sqrt(R * R - f * f)
    S, arc = cap(R, c)
    def exact():
        v, small, large = crossed(R, r)
        return (PI * R * R * L - S * l - v / 2 - PI * r * r * f,
                2 * PI * R * (R + L) - arc * l + S - S + 2 * c * l - PI * r * r - large / 2 + small / 2 + 2 * PI * r * f)
    return body, exact


@part()
def spline(k, n):
    """A core with straight teeth, trimmed to a cylinder."""
    r, R, m, w, L, b = n(20, 22), n(25, 26), n(8, 6, 10), n(6, 7), n(60, 80), n(10, 12)
    teeth = [k.box(R + 5, w, L, Frame((w / 2 * y, -w / 2 * x, 0), Z, (x, y, 0))) for x, y, _ in ring(m, 1)]
    body = k.cut(k.common(k.fuse(k.cyl(r, L), *teeth), k.cyl(R, L)), k.cyl(b, L))
    S = PI * (r * r - b * b) + m * (under(R, w) - under(r, w))
    P = 2 * PI * (r + b) + 2 * m * (R * math.asin(w / 2 / R) - r * math.asin(w / 2 / r)
                                    + math.sqrt(R * R - w * w / 4) - math.sqrt(r * r - w * w / 4))
    return body, lambda: (S * L, 2 * S + P * L)


@part()
def round_grooves(k, n):
    """Half round grooves about the shaft."""
    R, L, r, m = n(20, 25), n(100, 120), n(3, 4), n(5, 7)
    body = k.cut(k.cyl(R, L), *[k.torus(R, r, (0, 0, L * (i + 0.5) / m)) for i in range(m)])
    return body, lambda: (
        PI * R * R * L - m * PI * PI * r * r * (R - 4 * r / 3 / PI),
        2 * PI * R * (R + L - 2 * m * r) + 2 * m * PI * PI * r * (R - 2 * r / PI))


@part()
def equal_cross_hole(k, n):
    """A tube with a cross hole of the size of its bore."""
    R, r, L = n(20, 25), n(10, 12, 15), n(80, 100)
    body = k.cut(k.cyl(R, L), k.cyl(r, L), k.cyl(r, 2 * R, Frame((-R, 0, L / 2), X)))
    def exact():
        v, small, large = crossed(R, r)
        return (PI * (R * R - r * r) * L - v + 16 * r ** 3 / 3,
                2 * PI * (R * R - r * r + R * L + r * L) - large + small - 16 * r * r)
    return body, exact


@part()
def crank(k, n):
    """Journals and pins of a crankshaft with one throw. The webs end round about them."""
    r, e, t, l, p, R = n(12, 15), n(25, 30), n(10, 12), n(30, 25), n(20, 24), n(18, 20)
    web = Profile(belt((0, 0, R), (e, 0, R)))
    z, solids = 0, []
    for thing in ("main", "web", "pin", "web", "main"):
        h = dict(main=l, web=t, pin=p)[thing]
        solids.append(k.extrude(web, h, (0, 0, z)) if thing == "web" else k.cyl(r, h, (e if thing == "pin" else 0, 0, z)))
        z += h
    v, a = web.prism(t)
    return k.fuse(*solids), lambda: (2 * v + PI * r * r * (2 * l + p), 2 * a + 2 * PI * r * (2 * l + p) - 2 * PI * r * r)
