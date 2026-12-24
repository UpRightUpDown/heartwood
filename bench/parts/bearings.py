"""Bearing blocks and ball bearings."""
from shapes import *


@part()
def pillow_block(k, n):
    """A foot, and a body whose round top runs into its walls."""
    R, b, z, w, L, t, r = n(30, 35), n(20, 22), n(45, 50), n(30, 40), n(120, 140), n(12, 15), n(6, 7)
    body = k.fuse(k.box(L, w, t, (-L / 2, 0, 0)), k.box(2 * R, w, z, (-R, 0, 0)), k.cyl(R, w, Frame((0, 0, z), Y)))
    x = (L / 2 + R) / 2
    body = k.cut(body, k.cyl(b, w, Frame((0, 0, z), Y)), *[k.cyl(r, t, (s * x, w / 2, 0)) for s in (1, -1)])
    S = L * t + 2 * R * (z - t) + PI * R * R / 2 - PI * b * b
    P = 2 * L + 2 * t + 2 * (z - t) + PI * R - 2 * R + 2 * PI * b
    return body, lambda: (S * w - 2 * PI * r * r * t, 2 * S + P * w + 4 * PI * r * (t - r))


@part(touching=True)
def cap_with_bolts(k, n):
    """A bearing cap whose bolt holes touch the bore."""
    b, r, W, w, H = n(20, 25), n(5, 6), n(80, 90), n(30, 35), n(40, 45)
    x = b + r
    body = k.cut(k.box(W, w, H, (-W / 2, 0, 0)), k.cyl(b, w, Frame((0, 0, 0), Y)),
                 *[k.cyl(r, H, (s * x, w / 2, 0)) for s in (1, -1)])
    S = W * H - PI * b * b / 2
    return body, lambda: (S * w - 2 * PI * r * r * H, 2 * S + w * (2 * W + 2 * H - 2 * b + PI * b) + 4 * PI * r * (H - r))


def groove(R, r, c):
    """A round groove about an axis: its section is the part of a disc of radius r, centred at R from
    the axis, beyond a line at distance c. Volume and wall for the part outside, then inside, of R."""
    h = math.sqrt(r * r - c * c)
    S, M, s = r * r * math.acos(c / r) - c * h, 2 / 3 * h ** 3, 2 * r * math.acos(c / r)
    return [(2 * PI * (R * S + g * M), 2 * PI * (R * s + g * 2 * r * h), 2 * h) for g in (1, -1)]


@part(lumps=2)
def races(k, n):
    """Both rings of a ball bearing, without the balls."""
    R, B, g = n(25, 30), n(14, 16), n(5, 5.5)
    r0, r1, r2, r3 = R - 10, R - 4, R + 4, R + 10
    tool = k.torus(R, g, (0, 0, B / 2))
    ring_ = lambda a, b: k.extrude(Profile(circle(0, 0, b), circle(0, 0, a)), B)
    body = k.fuse(k.cut(ring_(r0, r1), tool), k.cut(ring_(r2, r3), tool))
    def exact():
        out, in_ = groove(R, g, R - r1)
        S = PI * (r1 * r1 - r0 * r0 + r3 * r3 - r2 * r2)
        return (S * B - out[0] - in_[0],
                2 * S + 2 * PI * B * (r0 + r1 + r2 + r3) - 2 * PI * (r1 * in_[2] + r2 * out[2]) + out[1] + in_[1])
    return body, exact


@part(lumps=11)
def ball_bearing(k, n):
    """Rings and nine balls, with play between them."""
    B, R, g, q = n(14, 16), n(25, 30), n(5, 5.5), n(4.75, 4.5)
    r0, r1, r2, r3 = R - 10, R - 4, R + 4, R + 10
    section = lambda a, b: Profile(rect(a, 0, b, B))
    tool = k.torus(R, g, (0, 0, B / 2))
    body = k.fuse(k.cut(k.revolve(section(r0, r1)), tool), k.cut(k.revolve(section(r2, r3)), tool),
                  *[k.sphere(q, p) for p in ring(9, R, 0, B / 2)])
    def exact():
        out, in_ = groove(R, g, 4)
        S = PI * (r1 * r1 - r0 * r0 + r3 * r3 - r2 * r2)
        return (S * B - out[0] - in_[0] + 12 * PI * q ** 3,
                2 * S + 2 * PI * B * (r0 + r1 + r2 + r3) - 2 * PI * (r1 * in_[2] + r2 * out[2]) + out[1] + in_[1] + 36 * PI * q * q)
    return body, exact


@part()
def open_linear(k, n):
    """A block for a linear bearing with a gap at the bottom, and blind holes in its top."""
    W, H, L, z, b, g, r, d = n(60, 70), n(45, 50), n(60, 80), n(22, 24), n(14, 16), n(12, 10), n(2.5, 3), n(7, 6)
    y = Frame((0, 0, z), Y)
    body = k.cut(k.box(W, L, H, (-W / 2, 0, 0)), k.cyl(b, L, y), k.box(g, L, z, (-g / 2, 0, 0)),
                 *[k.cyl(r, d, (s * W * 0.35, t, H - d)) for s in (1, -1) for t in (12, L - 12)])
    S = W * H - PI * b * b - (g * z - under(b, g) / 1)
    c = math.sqrt(b * b - g * g / 4)
    P = 2 * W + 2 * H - g + 2 * (z - c) + 2 * b * (PI - math.asin(g / 2 / b))
    return body, lambda: (S * L - 4 * PI * r * r * d, 2 * S + P * L + 8 * PI * r * d)
