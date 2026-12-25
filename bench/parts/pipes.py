"""Pipe fittings. Equal bores meet in the middle, so their walls touch at two points there."""
from shapes import *

UP = Z


def runs(r, length, both):
    """Volume and wall of round rods: their length together, less what they share: a volume of `both`
    times r cubed and a wall."""
    return PI * r * r * length - both[0] * r ** 3, 2 * PI * r * length - both[1] * r * r


def hollow(R, r, length, both, ends):
    """A fitting between an outer and an inner shape of the same kind, with open ends."""
    (V, A), (v, a) = runs(R, length, both), runs(r, length, both)
    return V - v, A + a + ends * PI * (R * R - r * r)


TEE, CROSS = (8 / 3, 8), (16 / 3, 16)
ELBOW = (4 / 3 - PI / 3, 4 - PI)


def x_axis(L):
    return Frame((-L / 2, 0, 0), X)


@part()
def equal_tee(k, n):
    R, w, L, H = n(20, 25, 30), n(4, 5, 7), n(100, 120), n(60, 50)
    r = R - w
    outer = k.fuse(k.cyl(R, L, x_axis(L)), k.cyl(R, H))
    return k.cut(outer, k.cyl(r, L, x_axis(L)), k.cyl(r, H)), lambda: hollow(R, r, L + H, TEE, 3)


@part()
def equal_cross(k, n):
    R, r, L = n(20, 25), n(15, 18), n(100, 120)
    y = Frame((0, -L / 2, 0), Y)
    outer = k.fuse(k.cyl(R, L, x_axis(L)), k.cyl(R, L, y))
    return k.cut(outer, k.cyl(r, L, x_axis(L)), k.cyl(r, L, y)), lambda: hollow(R, r, 2 * L, CROSS, 4)


@part()
def six_way(k, n):
    """Three equal pipes along the axes."""
    R, r, L = n(20, 24), n(16, 18), n(100, 120)
    axes = [Frame(tuple(-L / 2 * c for c in d), d) for d in (X, Y, Z)]
    body = k.cut(k.fuse(*[k.cyl(R, L, f) for f in axes]), *[k.cyl(r, L, f) for f in axes])
    q = 8 * (2 - math.sqrt(2))
    return body, lambda: hollow(R, r, 3 * L, (16 - q, 48 - 3 * q), 6)


@part()
def ball_elbow(k, n):
    """Two pipes that end in a sphere of the same radius."""
    R, r, L, H = n(15, 20), n(12, 14), n(60, 80), n(50, 80)
    make = lambda s: (k.cyl(s, L, Frame((0, 0, 0), X)), k.cyl(s, H), k.sphere(s))
    return k.cut(k.fuse(*make(R)), *make(r)), lambda: hollow(R, r, L + H, ELBOW, 2)


@part()
def reducing_tee(k, n):
    R, r, S, s, L, H = n(30, 32), n(26, 27), n(20, 18), n(16, 15), n(120, 140), n(60, 70)
    body = k.cut(k.fuse(k.cyl(R, L, x_axis(L)), k.cyl(S, H)), k.cyl(r, L, x_axis(L)), k.cyl(s, H))
    def exact():
        V, A = 0, PI * (2 * R * R - 2 * r * r + S * S - s * s)
        for sign, a, b in ((1, R, S), (-1, r, s)):
            v, small, large = crossed(a, b)
            V += sign * (PI * (a * a * L + b * b * H) - v / 2)
            A += 2 * PI * (a * L + b * H) - (small + large) / 2
        return V, A
    return body, exact


@part()
def lateral(k, n):
    """A branch at a slant, with the bore of the run."""
    R, w, L, H, a = n(20, 25), n(4, 5), n(140, 160), n(90, 100), math.radians(n(45, 60, 50))
    r = R - w
    f = Frame((0, 0, 0), (math.cos(a), 0, math.sin(a)))
    body = k.cut(k.fuse(k.cyl(R, L, x_axis(L)), k.cyl(R, H, f)), k.cyl(r, L, x_axis(L)), k.cyl(r, H, f))
    both = (8 / 3 / math.sin(a), 8 / math.sin(a))
    return body, lambda: hollow(R, r, L + H, both, 3)


@part()
def flanged_bend(k, n):
    """A bent pipe with a flange at each end."""
    R, r, F, t, B = n(12, 15), n(10, 11), n(25, 28), n(8, 6), n(25, 30)
    path = [(0, 0, 0), (0, 0, 80), (70, 0, 80), (70, 75, 80)]
    body = k.fuse(k.tube(R, path, B), k.cyl(F, t), k.cyl(F, t, Frame((70, 75 - t, 80), Y)))
    body = k.cut(body, k.tube(r, path, B))
    L = 225 - 4 * B + PI * B
    return body, lambda: (PI * ((R * R - r * r) * L + 2 * (F * F - R * R) * t),
                          2 * PI * (R * (L - 2 * t) + r * L + 2 * F * t + 2 * F * F - R * R - r * r))


@part()
def flanged_tee(k, n):
    R, r, L, H, F, t, m, b = n(20, 22), n(16, 18), n(120, 130), n(60, 65), n(38, 40), n(10, 8), n(4, 6), n(4, 3.5)
    ends = [Frame((-L / 2, 0, 0), X, Y), Frame((L / 2, 0, 0), (-1, 0, 0), Y), Frame((0, 0, H), (0, 0, -1), X)]
    body = k.fuse(k.cyl(R, L, x_axis(L)), k.cyl(R, H), *[k.cyl(F, t, f) for f in ends])
    bolts = [k.cyl(b, t, Frame(f.point(p), f.z, f.x)) for f in ends for p in ring(m, (R + F) / 2, PI / m)]
    def exact():
        V, A = hollow(R, r, L + H, TEE, 3)
        return (V + 3 * PI * t * (F * F - R * R - m * b * b),
                A + 6 * PI * (F * t - R * t + F * F - R * R - m * b * b + m * b * t))
    return k.cut(body, k.cyl(r, L, x_axis(L)), k.cyl(r, H), *bolts), exact
