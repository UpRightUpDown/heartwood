"""Housings: hollow boxes and bells with bosses and ribs."""
from shapes import *


@part()
def gearbox(k, n):
    """An open box with two bearing bores through both walls. Ribs run from the foot to the bosses,
    flush with them, and seed 0 has ribs as wide as the bosses."""
    L, W, H, t, e = n(160, 180), n(80, 90), n(100, 110), n(8, 10), n(10, 6)
    b, R, z = n(20, 18), n(30, 28), n(55, 60)
    w = n(2 * R, 12, 20)
    solids, tools = [k.box(L, W, H)], [k.box(L - 2 * t, W - 2 * t, H - t, (t, t, t))]
    for x in (45, L - 45):
        for y in (-e, W):
            solids += [k.cyl(R, e, Frame((x, y, z), Y)), k.box(w, e, z, (x - w / 2, y, 0))]
        tools += [k.cyl(b, W + 2 * e, Frame((x, -e, z), Y))]
    def exact():
        i, j, g = L - 2 * t, W - 2 * t, H - t
        c = math.sqrt(R * R - w * w / 4)
        S = PI * R * R + w * z - under(R, w)
        P = w + 2 * (z - c) + 2 * R * (PI - math.asin(min(1, w / 2 / R)))
        return (L * W * H - i * j * g + 4 * e * S - 4 * PI * b * b * (t + e),
                2 * (L * W + L * H + W * H + (i + j) * g) + 4 * (e * P + 2 * PI * b * (t + e - b)))
    return k.cut(k.fuse(*solids), *tools), exact


@part(touching=True)
def corner_posts(k, n):
    """Screw posts in the corners that just touch the walls."""
    L, W, H, t, R, r, d = n(100, 120), n(70, 80), n(40, 50), n(4, 5), n(6, 8), n(2, 2.5), n(20, 15)
    i, j, g = L - 2 * t, W - 2 * t, H - t
    at = [(x, y, t) for x in (t + R, L - t - R) for y in (t + R, W - t - R)]
    body = k.fuse(k.cut(k.box(L, W, H), k.box(i, j, g, (t, t, t))), *[k.cyl(R, g, p) for p in at])
    body = k.cut(body, *[k.cyl(r, d, (x, y, H - d)) for x, y, _ in at])
    return body, lambda: (L * W * H - i * j * g + 4 * PI * (R * R * g - r * r * d),
                          2 * (L * W + L * H + W * H + (i + j) * g) + 8 * PI * (R * g + r * d))


@part()
def motor(k, n):
    """A round housing with cooling ribs that end flush with it, on a flange."""
    R, r, H, t, F, m, w, s = n(40, 45), n(34, 36), n(90, 100), n(10, 12), n(60, 65), n(12, 16, 8), n(4, 5), n(50, 52)
    ribs = [k.box(s, w, H, Frame((w / 2 * y, -w / 2 * x, 0), Z, (x, y, 0))) for x, y, _ in ring(m, 1)]
    body = k.cut(k.fuse(k.cyl(R, H), k.cyl(F, t), *ribs), k.cyl(r, H))
    S = m * (w * s - under(R, w))
    P = 2 * PI * R + m * (2 * (s - math.sqrt(R * R - w * w / 4)) + w - 2 * R * math.asin(w / 2 / R))
    return body, lambda: (PI * (F * F * t + R * R * (H - t) - r * r * H) + S * (H - t),
                          2 * PI * (F * F - r * r + F * t + r * H) + P * (H - t))


@part()
def split_half(k, n):
    """The lower half of a split housing: bores whose axis lies in the top face."""
    L, W, H, b, s, d = n(120, 140), n(80, 90), n(50, 60), n(20, 22), n(30, 32), n(15, 18)
    y = lambda x, at: Frame((x, at, H), Y)
    tools = [k.cyl(b, W, y(L / 2, 0)), k.cyl(s, d, y(L / 2, 0)), k.cyl(s, d, y(L / 2, W - d))]
    tools += [k.cyl(4, H, (x, q, 0)) for x in (12, L - 12) for q in (12, W - 12)]
    area = 2 * (L * W + L * H + W * H) - PI * s * s - 2 * b * (W - 2 * d) - 4 * s * d
    area += PI * (b * (W - 2 * d) + 2 * s * d) + PI * (s * s - b * b) + 32 * PI * H - 128 * PI
    return k.cut(k.box(L, W, H), *tools), lambda: (
        L * W * H - PI / 2 * (b * b * (W - 2 * d) + 2 * s * s * d) - 64 * PI * H, area)


@part()
def bell(k, n):
    """A conical bell with a flange around its wide end."""
    R0, R1, h, F, t, w, m = n(70, 80), n(40, 50), n(90, 100), n(90, 95), n(10, 12), n(6, 5), n(8, 12)
    body = k.fuse(k.cone(R0, R1, h), k.cyl(F, t))
    body = k.cut(body, k.cone(R0 - w, R1 - w, h), *[k.cyl(3, t, p) for p in ring(m, F - 5)])
    Rt = R0 + (R1 - R0) * t / h
    (V, A), (v, a) = frustum(Rt, R1, h - t), frustum(R0 - w, R1 - w, h)
    return body, lambda: (PI * F * F * t + V - v - 9 * PI * m * t,
                          A + a + PI * (2 * F * t + 2 * F * F - Rt ** 2 - (R0 - w) ** 2 + R1 ** 2 - (R1 - w) ** 2 + m * (6 * t - 18)))
