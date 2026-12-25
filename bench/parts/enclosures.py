"""Enclosures with standoffs, lids, vents and glands."""
from shapes import *


def tray(k, a, b, H, t, c):
    """A rounded tray with walls of thickness t and round corners about the same axes."""
    return k.cut(k.extrude(Profile(rect(0, 0, a, b, c)), H), k.extrude(Profile(rect(t, t, a - t, b - t, c - t)), H - t, (0, 0, t)))


def tray_exact(a, b, H, t, c):
    o, i = Profile(rect(0, 0, a, b, c)), Profile(rect(t, t, a - t, b - t, c - t))
    return o.area * H - i.area * (H - t), 2 * o.area + o.length * H + i.length * (H - t)


@part()
def standoffs(k, n):
    a, b, H, t, c, R, r, h = n(100, 120), n(60, 80), n(30, 25), n(3, 2), n(8, 6), n(4, 5), n(1.5, 2), n(6, 8)
    at = [(x, y, t) for x in (15, a - 15) for y in (15, b - 15)]
    body = k.cut(k.fuse(tray(k, a, b, H, t, c), *[k.cyl(R, h, p) for p in at]), *[k.cyl(r, h, p) for p in at])
    def exact():
        v, s = tray_exact(a, b, H, t, c)
        return v + 4 * PI * (R * R - r * r) * h, s + 8 * PI * (R + r) * h
    return body, exact


@part()
def wall_posts(k, n):
    """Screw posts joined to the walls by webs, all of the height of the walls."""
    a, b, H, t, R, r, w, d = n(100, 120), n(70, 80), n(40, 30), n(3, 4), n(5, 6), n(1.5, 2), n(2, 3), n(15, 20)
    solids, h, u = [k.box(a, b, H)], H - t, 14
    posts = []
    for x, s in ((u, -1), (a - u, 1)):
        for y in (20, b - 20):
            posts += [k.cyl(R, h, (x, y, t)), k.box(u, w, h, (x if s > 0 else x - u, y - w / 2, t))]
    body = k.fuse(k.cut(solids[0], k.box(a - 2 * t, b - 2 * t, h, (t, t, t))), *posts)
    body = k.cut(body, *[k.cyl(r, d, (x, y, H - d)) for x in (u, a - u) for y in (20, b - 20)])
    S = PI * R * R + w * (u - t) - under(R, w)
    P = 2 * PI * R - 2 * R * math.asin(w / 2 / R) + 2 * (u - t - math.sqrt(R * R - w * w / 4)) - w
    i, j = a - 2 * t, b - 2 * t
    return body, lambda: (a * b * H - i * j * h + 4 * (S * h - PI * r * r * d),
                          2 * (a * b + a * H + b * H + (i + j) * h) + 4 * (P * h + 2 * PI * r * d))


@part()
def lid(k, n):
    """A lid with a lip, a grid of vents and countersunk corners."""
    a, b, c, t, h, w, g, m = n(100, 120), n(60, 80), n(8, 6), n(3, 4), n(4, 3), n(2, 1.5), n(12, 13), n(8, 10)
    o, i = Profile(rect(g, g, a - g, b - g, 3)), Profile(rect(g + w, g + w, a - g - w, b - g - w, 3 - w))
    body = k.fuse(k.extrude(Profile(rect(0, 0, a, b, c)), t), k.cut(k.extrude(o, h, (0, 0, t)), k.extrude(i, h, (0, 0, t))))
    at = [(x, y, 0) for x in (6, a - 6) for y in (6, b - 6)]
    vents = [slot(a / 2 + 5 * (i - (m - 1) / 2), 22, a / 2 + 5 * (i - (m - 1) / 2), b - 22, 1.5) for i in range(m)]
    body = k.cut(body, *[k.extrude(Profile(v), t) for v in vents], *[k.cyl(1.5, t, p) for p in at], *[k.cone(3, 1.5, 1.5, p) for p in at])
    def exact():
        (v, s), (q, e) = Profile(rect(0, 0, a, b, c), *vents).prism(t), frustum(3, 1.5, 1.5)
        return (v + (o.area - i.area) * h - 4 * (2.25 * PI * (t - 1.5) + q),
                s + (o.length + i.length) * h + 4 * (3 * PI * (t - 1.5) + e - PI * (9 + 2.25)))
    return body, exact


@part()
def glands(k, n):
    """Cable glands on all four walls of a closed box, two of them opposite each other."""
    a, b, H, t, R, r, l = n(80, 100), n(70, 80), n(50, 60), n(4, 5), n(10, 12), n(7, 8), n(12, 10)
    z = H / 2
    at = [Frame((0, b / 2, z), (-1, 0, 0)), Frame((a, b / 2, z), X), Frame((a / 2, 0, z), (0, -1, 0)), Frame((a / 2, b, z), Y)]
    body = k.fuse(k.box(a, b, H), *[k.cyl(R, l, f) for f in at])
    i, j, g = a - 2 * t, b - 2 * t, H - 2 * t
    body = k.cut(body, k.box(i, j, g, (t, t, t)), *[k.cyl(r, l + t, Frame(f.point((0, 0, -t)), f.z, f.x)) for f in at])
    return body, lambda: (a * b * H - i * j * g + 4 * PI * (R * R * l - r * r * (l + t)),
                          2 * (a * b + b * H + a * H + i * j + j * g + i * g) + 8 * PI * (R * l + r * (l + t) - r * r))


@part()
def sealed(k, n):
    """A closed box with a hollow, a partition and a window between the two rooms."""
    a, b, H, t, r = n(90, 100), n(50, 60), n(40, 50), n(3, 4), n(10, 8)
    i, j, g = (a - 3 * t) / 2, b - 2 * t, H - 2 * t
    body = k.cut(k.box(a, b, H), k.box(i, j, g, (t, t, t)), k.box(i, j, g, (2 * t + i, t, t)), k.cyl(r, t, Frame((t + i, b / 2, H / 2), X)))
    return body, lambda: (a * b * H - 2 * i * j * g - PI * r * r * t,
                          2 * (a * b + b * H + a * H) + 4 * (i * j + j * g + i * g) + 2 * PI * r * (t - r))


sealed.hollows = 1
