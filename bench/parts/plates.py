"""Plates with slots and holes, also ones that touch each other or the edge."""
from shapes import *


def drilled(k, a, b, t, holes, r):
    return k.cut(k.box(a, b, t), *[k.cyl(r, t, (x, y, 0)) for x, y in holes])


def drilled_exact(a, b, t, m, r):
    return a * b * t - m * PI * r * r * t, 2 * (a * b + (a + b) * t) + 2 * m * PI * r * (t - r)


@part()
def slotted(k, n):
    """Rounded plate with parallel slots."""
    a, b, t, c, r, m = n(120, 150), n(80, 90), n(8, 6), n(10, 12), n(4, 5), n(5, 7)
    holes = [slot(a * (i + 0.5) / m, 20, a * (i + 0.5) / m, b - 20, r) for i in range(m)]
    body = k.cut(k.extrude(Profile(rect(0, 0, a, b, c)), t), *[k.extrude(Profile(h), t) for h in holes])
    return body, lambda: Profile(rect(0, 0, a, b, c), *holes).prism(t)


@part()
def drill_then_slot(k, n):
    """Holes at the ends of slots with the radius of the slot, so that the walls lie on each other."""
    a, b, t, r, m = n(100, 120), n(60, 70), n(10, 12), n(5, 6), n(3, 4)
    ys = [b * (i + 0.5) / m for i in range(m)]
    body = drilled(k, a, b, t, [(x, y) for y in ys for x in (20, a - 20)], r)
    body = k.cut(body, *[k.extrude(Profile(slot(20, y, a - 20, y, r)), t) for y in ys])
    return body, lambda: Profile(rect(0, 0, a, b), *[slot(20, y, a - 20, y, r) for y in ys]).prism(t)


@part(touching=True)
def touching_row(k, n):
    """Holes in a row that touch their neighbours."""
    r, m, t, b = n(5, 4, 6), n(8, 6, 10), n(10, 5), n(40, 50)
    a = 2 * r * m + 20
    return drilled(k, a, b, t, [(10 + r + 2 * r * i, b / 2) for i in range(m)], r), lambda: drilled_exact(a, b, t, m, r)


@part(touching=True)
def touching_edge(k, n):
    """Holes that touch the edge of the plate from inside."""
    a, b, r, t, m = n(100, 120), n(50, 60), n(8, 10), n(10, 6), n(3, 4)
    holes = [(a * (i + 0.5) / m, y) for i in range(m) for y in (r, b - r)]
    return drilled(k, a, b, t, holes, r), lambda: drilled_exact(a, b, t, 2 * m, r)


@part()
def countersunk(k, n):
    a, b, t, r, s, m, q = n(100, 120), n(60, 80), n(10, 12), n(3, 3.5), n(6, 7), n(4, 5), n(3, 2)
    at = [(a * (i + 0.5) / m, b * (j + 0.5) / q) for i in range(m) for j in range(q)]
    d = s - r
    tools = [k.cyl(r, t, (x, y, 0)) for x, y in at] + [k.cone(r, s, d, (x, y, t - d)) for x, y in at]
    v, w = frustum(r, s, d)
    return k.cut(k.box(a, b, t), *tools), lambda: (
        a * b * t - m * q * (PI * r * r * (t - d) + v),
        2 * (a * b + (a + b) * t) + m * q * (2 * PI * r * (t - d) + w - PI * (r * r + s * s)))


@part()
def gusset_bracket(k, n):
    """Two plates and a triangle, flush with each other, with holes."""
    L, H, W, t, g, w = n(60, 80), n(70, 60), n(40, 50), n(8, 10), n(30, 35), n(6, 8)
    body = k.fuse(k.box(L, W, t), k.box(t, W, H), k.extrude(Profile(poly((t, t), (t + g, t), (t, t + g))), w, Frame((0, W / 2 + w / 2, 0), (0, -1, 0), X)))
    body = k.cut(body, *[k.cyl(4, t, (L - 10, y, 0)) for y in (8, W - 8)],
                 *[k.cyl(4, t, Frame((0, y, H - 10), X)) for y in (8, W - 8)])
    return body, lambda: (
        W * t * (L + H - t) + g * g / 2 * w - 64 * PI * t,
        2 * t * (L + H - t) + 2 * W * (L + H) + g * g + w * g * (math.sqrt(2) - 2) + 32 * PI * (t - 4))


@part()
def honeycomb(k, n):
    """Hexagonal holes with thin webs."""
    s, w, t, m, q = n(6, 5), n(2, 1.5), n(5, 8), n(6, 7), n(5, 6)
    p = s * math.sqrt(3) + w
    u = p * math.sqrt(3) / 2
    a, b = p * (m + 1), u * (q + 1)
    hexagon = [(s * math.sin(PI / 3 * i), s * math.cos(PI / 3 * i)) for i in range(6)]
    holes = [poly(*[(x + p * (i + 0.75 + 0.5 * (j % 2)), y + u * (j + 1)) for x, y in hexagon]) for i in range(m) for j in range(q)]
    body = k.cut(k.box(a, b, t), *[k.extrude(Profile(h), t) for h in holes])
    return body, lambda: Profile(rect(0, 0, a, b), *holes).prism(t)


@part()
def cross_pockets(k, n):
    """Two pockets of the same depth that cross, and a round one in the middle."""
    a, t, w, d, r, l = n(80, 100), n(20, 25), n(12, 10), n(8, 6), n(15, 14), n(60, 70)
    c, z = a / 2, t - d
    body = k.cut(k.box(a, a, t), k.box(l, w, d, (c - l / 2, c - w / 2, z)), k.box(w, l, d, (c - w / 2, c - l / 2, z)),
                 k.cyl(r, d, (c, c, z)))
    # Outside the round pocket the arms are four rectangles that end on its wall.
    P = 2 * PI * r - 8 * r * math.asin(w / 2 / r) + 4 * (w + l - 2 * math.sqrt(r * r - w * w / 4))
    S = PI * r * r + 4 * (w * l / 2 - under(r, w))
    return body, lambda: (a * a * t - S * d, 2 * a * a + 4 * a * t + P * d)
