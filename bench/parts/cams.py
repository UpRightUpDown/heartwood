"""Cams: outlines of arcs with tangent lines, eccentric discs and a Geneva wheel."""
from shapes import *


@part()
def disc_cam(k, n):
    """A base circle and a nose joined by tangents, a hub and a keyway."""
    R, r, e, t, b, w, u = n(30, 35), n(10, 12), n(35, 40), n(15, 12), n(10, 12), n(6, 5), n(13, 14.5)
    p, h, H = Profile(belt((0, 0, R), (e, 0, r))), n(18, 20), n(10, 15)
    body = k.fuse(k.extrude(p, t), k.cyl(h, H, (0, 0, t)))
    body = k.cut(body, k.cyl(b, t + H), k.box(w, u, t + H, (-w / 2, 0, 0)))
    v, a = p.prism(t)
    S = PI * b * b + w * u - under(b, w)
    P = 2 * PI * b - 2 * b * math.asin(w / 2 / b) + w + 2 * (u - math.sqrt(b * b - w * w / 4))
    return body, lambda: (v + PI * h * h * H - S * (t + H), a + 2 * PI * h * H + P * (t + H) - 2 * S)


@part(touching=True)
def eccentric(k, n):
    """An eccentric disc whose rim touches the rim of its hub, and a bore."""
    R, e, t, H, b = n(30, 35), n(10, 12), n(15, 12), n(20, 25), n(10, 12)
    h = R - e
    body = k.cut(k.fuse(k.cyl(R, t, (e, 0, 0)), k.cyl(h, H, (0, 0, t))), k.cyl(b, t + H))
    return body, lambda: (PI * (R * R * t + h * h * H - b * b * (t + H)),
                          2 * PI * (R * R + R * t + h * H + b * (t + H) - b * b))


@part()
def geneva(k, n):
    """A Geneva wheel with four to six slots."""
    R, m, r, t, b = n(40, 50), n(4, 5, 6), n(3, 4), n(8, 10), n(6, 5)
    C = R / math.cos(PI / m)
    crank = C * math.sin(PI / m)
    q, deep = crank - 3 * r, C - crank
    tools = [k.extrude(Profile(slot(deep * x, deep * y, 2 * R * x, 2 * R * y, r)), t) for x, y, _ in ring(m, 1)]
    tools += [k.cyl(q, t, p) for p in ring(m, C, PI / m)]
    body = k.cut(k.cyl(R, t), k.cyl(b, t), *tools)
    s, big, small = lens(R, q, C)
    S = PI * (R * R - b * b) - m * (s + PI * r * r / 2 + under(R, 2 * r) - 2 * r * deep)
    P = 2 * PI * (R + b) + m * (small - big + PI * r + 2 * (math.sqrt(R * R - r * r) - deep) - 2 * R * math.asin(r / R))
    return body, lambda: (S * t, 2 * S + P * t)


@part()
def face_groove(k, n):
    """A three lobed track of constant width in the face of a disc."""
    R, t, d, w, r, e, b = n(60, 65), n(20, 18), n(8, 6), n(5, 4), n(15, 18), n(25, 22), n(10, 8)
    lobes = lambda s: Profile(belt(*[(x, y, s) for x, y, _ in ring(3, e)]))
    outer, inner = lobes(r + w), lobes(r - w)
    z = (0, 0, t - d)
    body = k.cut(k.cyl(R, t), k.cyl(b, t), k.cut(k.extrude(outer, d, z), k.extrude(inner, d, z)))
    return body, lambda: (PI * (R * R - b * b) * t - (outer.area - inner.area) * d,
                          2 * PI * (R * R - b * b + (R + b) * t) + (outer.length + inner.length) * d)
