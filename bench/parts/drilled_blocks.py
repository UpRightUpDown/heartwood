"""Manifold blocks: drilled channels that meet, just touch, or end on each other's wall."""
from shapes import *


def faces(a, b, c):
    return 2 * (a * b + b * c + c * a)


@part()
def two_bores(k, n):
    """Equal bores that cross in the middle."""
    a, b, c, r = n(80, 100), n(60, 70), n(40, 50), n(10, 12, 15)
    body = k.cut(k.box(a, b, c), k.cyl(r, a, Frame((0, b / 2, c / 2), X)), k.cyl(r, b, Frame((a / 2, 0, c / 2), Y)))
    return body, lambda: (a * b * c - PI * r * r * (a + b) + 16 * r ** 3 / 3,
                          faces(a, b, c) - 4 * PI * r * r + 2 * PI * r * (a + b) - 16 * r * r)


@part()
def three_bores(k, n):
    a, b, c, r = n(60, 80), n(60, 70), n(60, 50), n(12, 10, 15)
    body = k.cut(k.box(a, b, c), k.cyl(r, a, Frame((0, b / 2, c / 2), X)), k.cyl(r, b, Frame((a / 2, 0, c / 2), Y)),
                 k.cyl(r, c, (a / 2, b / 2, 0)))
    q, s = 8 * (2 - math.sqrt(2)), a + b + c
    return body, lambda: (a * b * c - PI * r * r * s + (16 - q) * r ** 3,
                          faces(a, b, c) - 6 * PI * r * r + 2 * PI * r * s - (48 - 3 * q) * r * r)


@part()
def drill_points(k, n):
    """Blind drills with a 118 degree point that end in a bore of the same size."""
    a, b, c, r, m = n(120, 150), n(40, 50), n(50, 60), n(6, 5, 8), n(3, 4, 2)
    z, tip = c / 2, r / math.tan(math.radians(59))
    tools = [k.cyl(r, a, Frame((0, b / 2, z), X))]
    for i in range(m):
        x = a * (i + 0.5) / m
        tools.append(k.fuse(k.cyl(r, c - z, (x, b / 2, z)), k.cone(0, r, tip, (x, b / 2, z - tip))))
    h = a + m * (c - z)
    return k.cut(k.box(a, b, c), *tools), lambda: (
        a * b * c - PI * r * r * h + 8 * m * r ** 3 / 3,
        faces(a, b, c) - (2 + m) * PI * r * r + 2 * PI * r * h - 8 * m * r * r)


@part()
def ports(k, n):
    """A gallery with counterbored ports down to it."""
    a, b, c, R, r, s, d, m = n(160, 200), n(50, 60), n(60, 70), n(12, 14), n(8, 6), n(13, 12), n(10, 8), n(4, 5)
    z = 25
    tools = [k.cyl(R, a, Frame((0, b / 2, z), X))]
    for i in range(m):
        x = a * (i + 0.5) / m
        tools += [k.cyl(r, c - z, (x, b / 2, z)), k.cyl(s, d, (x, b / 2, c - d))]
    def exact():
        v, small, large = crossed(R, r)
        return (a * b * c - PI * R * R * a - m * (PI * r * r * (c - z) - v / 2 + PI * (s * s - r * r) * d),
                faces(a, b, c) - 2 * PI * R * R + 2 * PI * R * a
                + m * (2 * PI * r * (c - z - d) - (small + large) / 2 + 2 * PI * s * d - PI * r * r))
    return k.cut(k.box(a, b, c), *tools), exact


@part(touching=True)
def skew_touching(k, n):
    """Channels at two heights that touch at one point each."""
    a, b, r, s, m = n(100, 120), n(80, 90), n(8, 10), n(6, 8), n(3, 2)
    c = 4 * (r + s)
    z = r + s
    tools = [k.cyl(r, a, Frame((0, b * (i + 0.5) / m, z), X)) for i in range(m)]
    tools += [k.cyl(s, b, Frame((a * (i + 0.5) / m, 0, z + r + s), Y)) for i in range(m)]
    return k.cut(k.box(a, b, c), *tools), lambda: (
        a * b * c - m * PI * (r * r * a + s * s * b),
        faces(a, b, c) + 2 * m * PI * (r * a + s * b - r * r - s * s))


@part()
def flat_end_on_wall(k, n):
    """Flat drills that go through a gallery and end exactly where its wall ends."""
    a, b, c, R, r, m = n(120, 150), n(50, 60), n(60, 70), n(12, 14), n(8, 6), n(2, 3)
    z = c / 2
    tools = [k.cyl(R, a, Frame((0, b / 2, z), X))]
    h = c - (z - R)
    tools += [k.cyl(r, h, (a * (i + 0.5) / m, b / 2, z - R)) for i in range(m)]
    def exact():
        v, small, large = crossed(R, r)
        return (a * b * c - PI * R * R * a - m * (PI * r * r * h - v),
                faces(a, b, c) - 2 * PI * R * R + 2 * PI * R * a + m * (2 * PI * r * h - small - large))
    return k.cut(k.box(a, b, c), *tools), exact
