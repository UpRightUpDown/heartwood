"""Flanges: discs with a bore and a circle of bolt holes."""
from shapes import *


@part()
def plain(k, n):
    """A disc with a bore and bolt holes. All tools end flush with the disc."""
    R, b, t, m, r = n(60, 65, 80), n(20, 25, 30), n(12, 16, 20), n(8, 4, 6, 12), n(4.5, 5.5, 6.5)
    body = k.cut(k.cyl(R, t), k.cyl(b, t), *[k.cyl(r, t, p) for p in ring(m, R - 12)])
    S = PI * (R * R - b * b - m * r * r)
    return body, lambda: (S * t, 2 * S + 2 * PI * t * (R + b + m * r))


@part()
def weld_neck(k, n):
    """Disc, conical hub and pipe end, stacked with equal radii."""
    R, t, r1, h1, r2, h2, b = n(75, 80), n(16, 20), n(40, 45), n(25, 30), n(30, 32), n(15, 10), n(25, 27)
    m, r, H = n(8, 6, 12), n(7, 6), t + h1 + h2
    body = k.fuse(k.cyl(R, t), k.cone(r1, r2, h1, (0, 0, t)), k.cyl(r2, h2, (0, 0, t + h1)))
    body = k.cut(body, k.cyl(b, H), *[k.cyl(r, t, p) for p in ring(m, R - 14)])
    v, a = frustum(r1, r2, h1)
    return body, lambda: (
        PI * (R * R * t + r2 * r2 * h2 - b * b * H - m * r * r * t) + v,
        PI * (2 * R * t + 2 * R * R - r1 * r1 - 2 * m * r * r + 2 * r2 * h2 + r2 * r2 - 2 * b * b + 2 * b * H + 2 * m * r * t) + a)


@part()
def raised_face(k, n):
    """A raised sealing face with a groove for a ring."""
    R, t, Rf, f, b = n(70, 75), n(18, 20), n(45, 48), n(2, 3), n(20, 24)
    g0, g1, d, m, r = n(30, 32), n(35, 36), n(3, 2), n(6, 8), n(6, 5.5)
    H = t + f
    body = k.fuse(k.cyl(R, t), k.cyl(Rf, f, (0, 0, t)))
    groove = k.cut(k.cyl(g1, d, (0, 0, H - d)), k.cyl(g0, d, (0, 0, H - d)))
    body = k.cut(body, k.cyl(b, H), groove, *[k.cyl(r, t + 2, (x, y, -1)) for x, y, _ in ring(m, 60, PI / m)])
    return body, lambda: (
        PI * (R * R * t + Rf * Rf * f - b * b * H - (g1 * g1 - g0 * g0) * d - m * r * r * t),
        2 * PI * (R * R - b * b - m * r * r + R * t + Rf * f + b * H + (g0 + g1) * d + m * r * t))


@part(touching=True)
def tangent_spotface(k, n):
    """Spot faces whose wall just touches the hub."""
    R, t, h, H, m, r, d = n(80, 85), n(20, 25), n(35, 32), n(30, 40), n(6, 4, 8), n(7, 5), n(5, 4)
    p = n(48, 50)
    s = p - h
    body = k.fuse(k.cyl(R, t), k.cyl(h, H, (0, 0, t)))
    tools = [k.cyl(r, t, q) for q in ring(m, p)] + [k.cyl(s, d + 10, (x, y, t - d)) for x, y, _ in ring(m, p)]
    return k.cut(body, *tools), lambda: (
        PI * (R * R * t + h * h * H - m * (r * r * (t - d) + s * s * d)),
        2 * PI * (R * R + R * t + h * H - m * r * r + m * (r * (t - d) + s * d)))


@part()
def square(k, n):
    """Rounded corners about the axes of the bolt holes, and a boss."""
    a, c, r, t, R, h, b = n(80, 90), n(12, 14), n(5.5, 6.5), n(12, 15), n(25, 28), n(15, 20), n(18, 15)
    p = Profile(rect(0, 0, a, a, c), *[circle(x, y, r) for x in (c, a - c) for y in (c, a - c)])
    body = k.cut(k.fuse(k.extrude(p, t), k.cyl(R, h, (a / 2, a / 2, t))), k.cyl(b, t + h, (a / 2, a / 2, 0)))
    v, s = p.prism(t)
    return body, lambda: (v + PI * (R * R * h - b * b * (t + h)), s + 2 * PI * (R * h + b * (t + h) - b * b))


@part()
def two_bolt(k, n):
    """An oval flange: tangent lines between a large and two small arcs."""
    R, r, e, t, b, h, s = n(30, 32), n(10, 12), n(45, 50), n(10, 12), n(16, 18), n(25, 20), n(22, 24)
    p = Profile(belt((0, 0, R), (e, 0, r), (0, 0, R), (-e, 0, r)))
    body = k.fuse(k.extrude(p, t), k.cyl(s, h, (0, 0, t)))
    body = k.cut(body, k.cyl(b, t + h), k.cyl(r / 2, t, (e, 0, 0)), k.cyl(r / 2, t, (-e, 0, 0)))
    v, a = p.prism(t)
    return body, lambda: (v + PI * (s * s * h - b * b * (t + h) - r * r / 2 * t),
                          a + 2 * PI * (s * h + b * (t + h) - b * b - r * r / 2 + r * t))


@part()
def open_slots(k, n):
    """Bolt slots that are open to the rim."""
    R, t, b, m, r, p = n(60, 70), n(10, 14), n(20, 25), n(6, 4, 8), n(5, 6), n(48, 50)
    tools = [k.extrude(Profile(slot(p * c, p * s, 1.5 * R * c, 1.5 * R * s, r)), t)
             for c, s, _ in ring(m, 1)]
    body = k.cut(k.cyl(R, t), k.cyl(b, t), *tools)
    S = PI * (R * R - b * b) - m * (PI * r * r / 2 + under(R, 2 * r) - 2 * r * p)
    P = 2 * PI * (R + b) + m * (PI * r + 2 * (math.sqrt(R * R - r * r) - p) - 2 * R * math.asin(r / R))
    return body, lambda: (S * t, 2 * S + P * t)
