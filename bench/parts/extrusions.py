"""Extrusion profiles and beams, drilled and joined."""
from shapes import *


def t_slot(s):
    """The outline of a square profile with a T slot in each side. s = 1 gives 20 x 20."""
    side = [(-10, -10), (-3, -10), (-3, -8.2), (-5.5, -8.2), (-5.5, -6.5), (-3, -4), (3, -4), (5.5, -6.5), (5.5, -8.2), (3, -8.2), (3, -10)]
    out = []
    for _ in range(4):
        out += [(s * x, s * y) for x, y in side]
        side = [(-y, x) for x, y in side]
    return out


@part()
def t_slot_bar(k, n):
    """A core hole along the bar and access holes through two slots."""
    s, L, m = n(1, 2, 1.5), n(100, 150), n(2, 3)
    p = Profile(poly(*t_slot(s)), circle(0, 0, 2 * s))
    body = k.extrude(p, L)
    r = 2.5 * s
    body = k.cut(body, *[k.cyl(r, 20 * s, Frame((-10 * s, 0, L * (i + 0.5) / m), X)) for i in range(m)])
    def exact():
        # The holes pass the lips of the slots without touching them, and go through the core.
        v, small, large = crossed(r, 2 * s)
        return (p.area * L - m * (PI * r * r * 8 * s - v),
                2 * p.area + p.length * L + m * (2 * PI * r * 8 * s - 2 * PI * r * r - large - small))
    return body, exact


@part()
def i_beam(k, n):
    """Rounded inner corners, and holes in web and flanges."""
    b, h, f, w, r, L, m = n(80, 100), n(120, 140), n(10, 12), n(8, 6), n(10, 8), n(200, 250), n(4, 5)
    x, y = w / 2, h / 2 - f
    o = Wire((-b / 2, -h / 2)).line(b / 2, -h / 2).line(b / 2, -y).line(x + r, -y).arc((x + r, r - y), (x, r - y), False)
    o.line(x, y - r).arc((x + r, y - r), (x + r, y), False).line(b / 2, y).line(b / 2, h / 2).line(-b / 2, h / 2).line(-b / 2, y)
    o.line(-x - r, y).arc((-x - r, y - r), (-x, y - r), False).line(-x, r - y).arc((-x - r, r - y), (-x - r, -y), False)
    o.line(-b / 2, -y).done()
    p, zs = Profile(o), [L * (i + 0.5) / m for i in range(m)]
    q = 25
    body = k.cut(k.extrude(p, L), *[k.cyl(12, w, Frame((-x, 0, z), X)) for z in zs],
                 *[k.cyl(5, f, Frame((s * q, y, z), Y)) for z in zs for s in (1, -1)])
    v, a = p.prism(L)
    return body, lambda: (v - m * PI * (144 * w + 50 * f), a + 2 * m * PI * (12 * w - 144 + 10 * f - 50))


@part()
def channel(k, n):
    """A rail with lips and a row of slots."""
    b, h, t, l, L, m, r = n(41, 40), n(41, 21), n(2.5, 2), n(8, 7), n(200, 240), n(4, 5), n(6, 5.5)
    p = Profile(poly((0, 0), (b, 0), (b, h), (b - l, h), (b - l, h - t), (b - t, h - t), (b - t, t), (t, t), (t, h - t), (l, h - t), (l, h), (0, h)))
    slots = [Profile(slot(0, L * (i + 0.5) / m - 8, 0, L * (i + 0.5) / m + 8, r)) for i in range(m)]
    body = k.cut(k.extrude(p, L), *[k.extrude(s, t, Frame((b / 2, t, 0), (0, -1, 0), X)) for s in slots])
    v, a = p.prism(L)
    s = Profile(slot(0, 0, 0, 16, r))
    return body, lambda: (v - m * s.area * t, a + m * (s.length * t - 2 * s.area))


@part()
def welded_tubes(k, n):
    """A square tube butted against another one, flush on both sides."""
    a, t, r, L, H = n(40, 50), n(3, 4), n(6, 8), n(150, 200), n(100, 120)
    p = Profile(rect(-a / 2, -a / 2, a / 2, a / 2, r), rect(t - a / 2, t - a / 2, a / 2 - t, a / 2 - t, r - t))
    q = Profile(rect(-a / 2, -a / 2, a / 2, a / 2), rect(t - a / 2, t - a / 2, a / 2 - t, a / 2 - t))
    body = k.fuse(k.extrude(q, L, Frame((-L / 2, 0, 0), X)), k.extrude(p, H, (0, 0, a / 2)))
    return body, lambda: (q.area * L + p.area * H, 2 * q.area + q.length * L + p.length * H)
