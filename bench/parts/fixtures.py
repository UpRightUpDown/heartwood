"""Fixtures for holding work."""
from shapes import *


@part()
def v_block(k, n):
    """A V with a relief slot, and clamp slots along both sides."""
    W, H, L, v, w, d, s, u = n(60, 80), n(50, 60), n(80, 100), n(20, 25), n(4, 5), n(5, 6), n(8, 10), n(10, 8)
    f = Frame((0, 0, 0), (0, -1, 0), X)
    vee = k.extrude(Profile(poly((W / 2, H - v), (W / 2 + v, H), (W / 2 - v, H))), L, Frame((0, L, 0), (0, -1, 0), X))
    body = k.cut(k.box(W, L, H), vee, k.box(w, L, v + d, (W / 2 - w / 2, 0, H - v - d)),
                 k.box(u, L, s, (0, 0, 10)), k.box(u, L, s, (W - u, 0, 10)))
    S = W * H - v * v - (w * d + w * w / 4) - 2 * u * s
    P = 2 * W + 2 * H - 2 * v + 2 * math.sqrt(2) * (v - w / 2) + 2 * (d + w / 2) + w + 4 * u
    return body, lambda: (S * L, 2 * S + P * L)


@part()
def t_slot_table(k, n):
    """T slots along the table that cross one across it."""
    L, W, H, m, a, b, h, g = n(160, 200), n(120, 140), n(40, 50), n(3, 4), n(10, 12), n(18, 20), n(10, 12), n(8, 9)
    top, low = (0, 0, H - h), (0, 0, H - h - g)
    tools = []
    for i in range(m):
        y = W * (i + 0.5) / m
        tools += [k.box(L, a, h, (0, y - a / 2, H - h)), k.box(L, b, g, (0, y - b / 2, H - h - g))]
    tools += [k.box(a, W, h, (L / 2 - a / 2, 0, H - h)), k.box(b, W, g, (L / 2 - b / 2, 0, H - h - g))]
    flat = lambda w: m * w * L + w * W - m * w * w
    wall = lambda w: 2 * m * L + 2 * W - 4 * m * w
    return k.cut(k.box(L, W, H), *tools), lambda: (
        L * W * H - flat(a) * h - flat(b) * g,
        2 * (L * W + L * H + W * H) + 2 * (flat(b) - flat(a)) + wall(a) * h + wall(b) * g - 2 * (m + 1) * (a * h + b * g))


@part()
def angle_plate(k, n):
    """Two plates with ribs that end flush with their edges, and slots."""
    L, W, t, w, m, r = n(100, 120), n(90, 100), n(12, 15), n(10, 8), n(2, 3), n(5, 6)
    f = lambda y: Frame((0, y + w, 0), (0, -1, 0), X)
    tri = Profile(poly((0, 0), (L, 0), (0, L)))
    ys = [(W - w) * i / (m - 1) for i in range(m)]
    # A rib is the triangle between the far edges of both plates.
    body = k.fuse(k.box(L, W, t), k.box(t, W, L), *[k.extrude(tri, w, f(y)) for y in ys])
    mids = [(ys[i] + ys[i + 1] + w) / 2 for i in range(m - 1)]
    body = k.cut(body, *[k.extrude(Profile(slot(L / 2, y, L - 20, y, r)), t) for y in mids],
                 *[k.extrude(Profile(slot(0, y, 20, y, r)), t, Frame((0, 0, L / 2), X, Z)) for y in [-y for y in mids]])
    # The hypotenuse leaves both plates at their inner corners: (L, 0) to (0, L) cuts the plates' ends.
    S = 2 * L * t - t * t                               # the plates' own section
    q = (L - 2 * t) ** 2 / 2                            # the rib between them
    s1, s2 = Profile(slot(L / 2, 0, L - 20, 0, r)), Profile(slot(0, 0, 20, 0, r))
    c = L - 2 * t                                       # where the rib leaves the plates
    return body, lambda: (
        S * W + m * q * w - (m - 1) * t * (s1.area + s2.area),
        2 * S + 4 * L * W + m * (2 * q + w * c * (math.sqrt(2) - 2))
        + (m - 1) * (t * (s1.length + s2.length) - 2 * (s1.area + s2.area)))


@part()
def dowel_plate(k, n):
    """A grid of holes, every second one with a counterbore."""
    m, q, p, t, r, R, d = n(8, 7, 9), n(6, 5, 7), n(15, 20), n(15, 12), n(3, 4), n(5, 6), n(6, 5)
    a, b = m * p, q * p
    at = [(p * (i + 0.5), p * (j + 0.5)) for i in range(m) for j in range(q)]
    big = [(p * (i + 0.5), p * (j + 0.5)) for i in range(m) for j in range(q) if (i + j) % 2 == 0]
    body = k.cut(k.box(a, b, t), *[k.cyl(r, t, (*c, 0)) for c in at], *[k.cyl(R, d, (*c, t - d)) for c in big])
    return body, lambda: (a * b * t - PI * (len(at) * r * r * t + len(big) * (R * R - r * r) * d),
                          2 * (a * b + (a + b) * t) + 2 * PI * (len(at) * r * (t - r) + len(big) * (R - r) * d))


@part()
def soft_jaw(k, n):
    """Round steps cut into the edge of a jaw, all about one axis in its front."""
    L, W, H, m, r, s, d = n(120, 150), n(50, 60), n(40, 45), n(4, 5), n(15, 12), n(7, 6), n(6, 5)
    body = k.cut(k.box(L, W, H), *[k.cyl(r + i * s, d, (L / 2, 0, H - (m - i) * d)) for i in range(m)],
                 *[k.cyl(4, W, Frame((x, 0, 10), Y)) for x in (15, L - 15)])
    rs = [r + i * s for i in range(m)]
    return body, lambda: (
        L * W * H - PI / 2 * d * sum(x * x for x in rs) - 32 * PI * W,
        2 * (L * W + L * H + W * H) + d * sum(PI * x - 2 * x for x in rs) + 16 * PI * (W - 4))
