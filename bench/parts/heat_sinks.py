"""Heat sinks: many flush faces, and many faces in one body."""
from shapes import *


@part()
def plate_fins(k, n):
    """Fins that end flush with the base on all sides."""
    m, w, g, L, h, t = n(12, 16, 20), n(2, 1.5), n(4, 3), n(60, 80), n(25, 30), n(5, 6)
    W = m * w + (m - 1) * g
    body = k.fuse(k.box(W, L, t), *[k.box(w, L, h, (i * (w + g), 0, t)) for i in range(m)])
    return body, lambda: (L * (W * t + m * w * h), 2 * (W * L + W * t + L * t) + 2 * m * h * (L + w))


@part()
def round_pins(k, n):
    m, q, p, r, h, t = n(8, 6, 10), n(6, 8), n(8, 10), n(2, 2.5), n(20, 25), n(4, 5)
    pins = [k.cyl(r, h, (p * (i + 0.5), p * (j + 0.5), t)) for i in range(m) for j in range(q)]
    a, b = p * m, p * q
    return k.fuse(k.box(a, b, t), *pins), lambda: (
        a * b * t + m * q * PI * r * r * h, 2 * (a * b + (a + b) * t) + m * q * 2 * PI * r * h)


@part()
def square_pins(k, n):
    """A block sawn both ways into square pins."""
    m, q, w, g, h, t = n(7, 8), n(5, 6), n(4, 5), n(4, 3), n(20, 25), n(5, 4)
    a, b = m * w + (m - 1) * g, q * w + (q - 1) * g
    saws = [k.box(g, b, h, (i * (w + g) - g, 0, t)) for i in range(1, m)]
    saws += [k.box(a, g, h, (0, j * (w + g) - g, t)) for j in range(1, q)]
    return k.cut(k.box(a, b, t + h), *saws), lambda: (
        a * b * t + m * q * w * w * h, 2 * (a * b + (a + b) * t) + 4 * m * q * w * h)


@part()
def ring_fins(k, n):
    """Discs on a tube, the first and last one flush with its ends."""
    R, r, b, m, w, g = n(30, 35), n(15, 18), n(10, 12), n(10, 14), n(2, 3), n(4, 5)
    H = m * w + (m - 1) * g
    body = k.cut(k.fuse(k.cyl(r, H), *[k.cyl(R, w, (0, 0, i * (w + g))) for i in range(m)]), k.cyl(b, H))
    return body, lambda: (PI * (r * r * (H - m * w) + R * R * m * w - b * b * H),
                          2 * PI * (m * R * w + r * (H - m * w) + b * H + m * (R * R - r * r) + r * r - b * b))


@part(touching=True)
def fins_with_screws(k, n):
    """Clearance for screw heads cut through the fins. In seed 0 it just reaches the far side of a fin."""
    m, w, g, L, h, t, R, r = n(11, 13), n(2, 1.5), n(4, 3.5), n(80, 90), n(20, 25), n(6, 5), n(7, 6), n(3, 2.5)
    W, q = m * w + (m - 1) * g, w + g
    at = [(i * q + w / 2, y) for i in (2, m - 3) for y in (15, L - 15)]
    body = k.fuse(k.box(W, L, t), *[k.box(w, L, h, (i * q, 0, t)) for i in range(m)])
    body = k.cut(body, *[k.cyl(r, t, (x, y, 0)) for x, y in at], *[k.cyl(R, h, (x, y, t)) for x, y in at])
    S = P = 0
    for i in range(-3, 4):
        lo, hi = max(-R, i * q - w / 2), min(R, i * q + w / 2)
        if lo < hi:
            S += strip(R, lo, hi)
            P += 2 * R * (math.asin(hi / R) - math.asin(lo / R)) - 2 * sum(math.sqrt(max(R * R - y * y, 0)) for y in (lo, hi))
    return body, lambda: (
        L * (W * t + m * w * h) - 4 * (PI * r * r * t + S * h),
        2 * (W * L + W * t + L * t) + 2 * m * h * (L + w) + 4 * (P * h + 2 * PI * r * (t - r)))
