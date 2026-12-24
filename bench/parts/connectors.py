"""Connectors and fasteners."""
import shapes
from shapes import *


def hexagon(a):
    """A hexagon with the distance a from its middle to its sides."""
    r = a / math.cos(PI / 6)
    return poly(*[(r * math.cos(PI / 3 * i), r * math.sin(PI / 3 * i)) for i in range(6)])


@part()
def nut(k, n):
    """A hexagon trimmed by a cone at both ends, so that the cone touches the flats."""
    a, h, b = n(12, 15), n(10, 12), n(8, 9)
    R = a / math.cos(PI / 6)
    d = (R - a) * math.tan(PI / 6)
    dish = Profile(poly((0, 0), (a, 0), (R, d), (R, h - d), (a, h), (0, h)))
    body = k.cut(k.common(k.extrude(Profile(hexagon(a)), h), k.revolve(dish)), k.cyl(b, h))
    def exact():
        full = 2 * math.sqrt(3) * a * a
        # Six corners stick out of a circle of radius s. Their area, summed over the height.
        out = lambda s: full - PI * s * s + 6 * (s * s * math.acos(a / s) - a * math.sqrt(s * s - a * a)) if s > a else full - PI * a * a
        # s = a + u u takes away the root at s = a.
        c = math.sqrt(R - a)
        cut_ = sum(w * out(a + (c * t) ** 2) * 2 * c * c * t for t, w in shapes._gauss()) * math.tan(PI / 6)
        return (full - PI * b * b) * h - 2 * cut_, None
    return body, exact


@part()
def hex_bolt(k, n):
    """Head, washer face, shank and a smaller end."""
    a, h, w, r, L, s, l = n(12, 15), n(10, 9), n(1, 0.8), n(8, 10), n(40, 50), n(6.5, 7), n(20, 25)
    p = Profile(hexagon(a))
    body = k.fuse(k.extrude(p, h), k.cyl(a, w, (0, 0, h)), k.cyl(r, L, (0, 0, h + w)), k.cyl(s, l, (0, 0, h + w + L)))
    v, A = p.prism(h)
    return body, lambda: (v + PI * (a * a * w + r * r * L + s * s * l), A + 2 * PI * (a * w + r * L + s * l))


@part()
def pin_header(k, n):
    """Square pins through a notched strip."""
    m, q, p, w, h, t = n(10, 8, 20), n(2, 1, 3), n(2.54, 2), n(0.64, 0.5), n(11, 12), n(2.5, 2)
    a, b = m * p, q * p
    pins = [k.box(w, w, h, (p * (i + 0.5) - w / 2, p * (j + 0.5) - w / 2, 0)) for i in range(m) for j in range(q)]
    body = k.fuse(k.box(a, b, t, (0, 0, 3)), *pins)
    return body, lambda: (a * b * t + m * q * w * w * (h - t),
                          2 * (a * b + (a + b) * t) + 4 * m * q * w * (h - t))


@part()
def hose_barb(k, n):
    """Cones on top of each other, a hexagon and a bore."""
    r, R, l, m, b, a, h, s = n(5, 6), n(6.5, 7.5), n(6, 5), n(4, 5), n(3, 4), n(9, 10), n(8, 7), n(10, 12)
    p, H = Profile(hexagon(a)), h + s + m * l
    body = k.fuse(k.extrude(p, h, (0, 0, s)), k.cyl(r, s), *[k.cone(R, r, l, (0, 0, s + h + i * l)) for i in range(m)])
    body = k.cut(body, k.cyl(b, H))
    (v, A), (c, e) = p.prism(h), frustum(R, r, l)
    return body, lambda: (v + PI * r * r * s + m * c - PI * b * b * H,
                          A - PI * r * r - PI * R * R + 2 * PI * r * s + PI * r * r + m * e
                          + (m - 1) * PI * (R * R - r * r) + PI * r * r + 2 * PI * b * (H - b))


@part()
def d_sub(k, n):
    """A flange, a D shaped shell and two rows of pins on the floor of the shell."""
    e, c, t, s, h, m = n(8, 11), n(2.5, 3), n(3, 2), n(1, 0.8), n(6, 7), n(5, 6)
    shape = lambda o: belt((-e, -2, c + o), (e, -2, c + o), (e + 1, 2, c + o), (-e - 1, 2, c + o))
    outer, inner = Profile(shape(s)), Profile(shape(0))
    W, H = 2 * e + 24, 16
    x = W / 2 - 4
    body = k.fuse(k.box(W, H, t, (-W / 2, -H / 2, 0)), k.cut(k.extrude(outer, h, (0, 0, t)), k.extrude(inner, h, (0, 0, t))))
    step = 2 * e / m
    pins = [k.cyl(0.5, h, (step * (i + 0.5) - e, y, t)) for i in range(m) for y in (-1.5, 1.5)]
    body = k.cut(k.fuse(body, *pins), k.cyl(1.5, t, (x, 0, 0)), k.cyl(1.5, t, (-x, 0, 0)))
    return body, lambda: (W * H * t + (outer.area - inner.area) * h + 2 * m * PI * h / 4 - 4.5 * PI * t,
                          2 * (W * H + W * t + H * t) + (outer.length + inner.length) * h + 2 * m * PI * h + 6 * PI * (t - 1.5))
