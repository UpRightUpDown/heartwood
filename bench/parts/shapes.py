"""Frames and flat drawings that every kernel gets alike, and the registry of parts."""
import math, random

PI = math.pi
X, Y, Z = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    n = math.sqrt(sum(c * c for c in a))
    return tuple(c / n for c in a)


class Frame:
    """An origin and three axes. `x` is made square to `z`."""
    __slots__ = ("o", "x", "y", "z")

    def __init__(self, o=(0, 0, 0), z=Z, x=None):
        z = unit(z)
        if x is None:
            x = X if abs(z[0]) < 0.9 else Y
        d = sum(a * b for a, b in zip(x, z))
        self.o, self.z = tuple(map(float, o)), z
        self.x = unit(tuple(a - d * b for a, b in zip(x, z)))
        self.y = cross(self.z, self.x)

    def turn(self, v):
        return tuple(self.x[i] * v[0] + self.y[i] * v[1] + self.z[i] * v[2] for i in range(3))

    def point(self, p):
        return tuple(a + b for a, b in zip(self.o, self.turn(p)))

    def __mul__(self, f):
        """The frame f, given in this one, seen from outside."""
        return Frame(self.point(f.o), self.turn(f.z), self.turn(f.x))


WORLD = Frame()


def frame(at):
    return WORLD if at is None else at if isinstance(at, Frame) else Frame(at)


def ring(n, r, start=0.0, z=0.0):
    """n points evenly on a circle about the z axis."""
    return [(r * math.cos(a), r * math.sin(a), z) for a in (start + 2 * PI * i / n for i in range(n))]


class Wire:
    """A closed outline. `segments` holds (x, y) for a line to that point, or
    (cx, cy, x, y, ccw) for an arc about (cx, cy). A circle has no segments."""

    def __init__(self, start=None, circle=None):
        self.start, self.circle, self.segments = start, circle, []

    def line(self, x, y):
        self.segments.append((x, y))
        return self

    def arc(self, center, end, ccw=True):
        self.segments.append((*center, *end, ccw))
        return self

    def done(self):
        """Closes the outline with a line unless it is closed already."""
        x, y = self.segments[-1][-3:-1] if len(self.segments[-1]) == 5 else self.segments[-1]
        if math.hypot(x - self.start[0], y - self.start[1]) > 1e-9:
            self.line(*self.start)
        else:
            last = self.segments[-1]
            self.segments[-1] = self.start if len(last) == 2 else (*last[:2], *self.start, last[4])
        return self

    def pieces(self):
        """(from, to, centre or None, ccw) for every segment."""
        p = self.start
        for s in self.segments:
            q = s if len(s) == 2 else s[2:4]
            yield p, q, None if len(s) == 2 else s[:2], len(s) == 5 and s[4]
            p = q

    def measure(self):
        """Signed area and length."""
        if self.circle:
            r = self.circle[2]
            return PI * r * r, 2 * PI * r
        area = length = 0.0
        for p, q, c, ccw in self.pieces():
            area += (p[0] * q[1] - q[0] * p[1]) / 2
            if c is None:
                length += math.hypot(q[0] - p[0], q[1] - p[1])
            else:
                r = math.hypot(p[0] - c[0], p[1] - c[1])
                t = sweep(p, q, c, ccw)
                length += r * abs(t)
                area += r * r * (t - math.sin(t)) / 2
        return area, length

    def reversed(self):
        w = Wire(self.start)
        for p, q, c, ccw in reversed(list(self.pieces())):
            w.line(*p) if c is None else w.arc(c, p, not ccw)
        return w

    def points(self, n):
        """The outline as a polygon, with n sides to a full circle. The corners on arcs lie on
        the same angles for every circle, so that arcs of one circle fit each other."""
        if self.circle:
            x, y, r = self.circle
            return [(x + r * math.cos(2 * PI * i / n), y + r * math.sin(2 * PI * i / n)) for i in range(n)]
        out = []
        for p, q, c, ccw in self.pieces():
            out.append(p)
            if c is None:
                continue
            r, a, t, d = math.hypot(p[0] - c[0], p[1] - c[1]), math.atan2(p[1] - c[1], p[0] - c[0]), sweep(p, q, c, ccw), 2 * PI / n
            lo, hi = sorted((a, a + t))
            on = [i * d for i in range(math.ceil(lo / d - 1e-6), math.floor(hi / d + 1e-6) + 1) if lo + 1e-6 * d < i * d < hi - 1e-6 * d]
            out += [(c[0] + r * math.cos(u), c[1] + r * math.sin(u)) for u in (on if ccw else reversed(on))]
        return out


def sweep(p, q, c, ccw):
    """The signed angle of an arc from p to q about c."""
    t = math.atan2(q[1] - c[1], q[0] - c[0]) - math.atan2(p[1] - c[1], p[0] - c[0])
    return t % (2 * PI) if ccw else -(-t % (2 * PI))


def circle(x, y, r):
    return Wire(circle=(x, y, r))


def poly(*corners):
    w = Wire(corners[0])
    for c in corners[1:]:
        w.line(*c)
    return w.done()


def rect(x0, y0, x1, y1, r=0.0):
    if not r:
        return poly((x0, y0), (x1, y0), (x1, y1), (x0, y1))
    w = Wire((x0 + r, y0)).line(x1 - r, y0).arc((x1 - r, y0 + r), (x1, y0 + r)).line(x1, y1 - r)
    w.arc((x1 - r, y1 - r), (x1 - r, y1)).line(x0 + r, y1).arc((x0 + r, y1 - r), (x0, y1 - r))
    return w.line(x0, y0 + r).arc((x0 + r, y0 + r), (x0 + r, y0)).done()


def slot(x0, y0, x1, y1, r):
    """The outline of a disc that moves from one point to another."""
    n = math.hypot(x1 - x0, y1 - y0)
    u, v = r * (y1 - y0) / n, -r * (x1 - x0) / n
    w = Wire((x0 + u, y0 + v)).line(x1 + u, y1 + v).arc((x1, y1), (x1 - u, y1 - v))
    return w.line(x0 - u, y0 - v).arc((x0, y0), (x0 + u, y0 + v)).done()


class Profile:
    """An outline with holes. Outlines run left and holes run right, however they were drawn."""

    def __init__(self, outer, *holes):
        self.outer = outer if outer.measure()[0] > 0 else outer.reversed()
        self.holes = [h.reversed() if not h.circle and h.measure()[0] > 0 else h for h in holes]
        self.area = self.outer.measure()[0] - sum(abs(h.measure()[0]) for h in holes)
        self.length = sum(w.measure()[1] for w in (outer, *holes))

    def prism(self, h):
        """Volume and area of the straight extrusion."""
        return self.area * h, 2 * self.area + self.length * h


class Numbers:
    """Picks the sizes of a part. Seed 0 takes the first choice everywhere."""

    def __init__(self, name, seed):
        self.random = random.Random(f"{name}/{seed}") if seed else None

    def __call__(self, *choices):
        return self.random.choice(choices) if self.random else choices[0]


def pose(name, seed):
    """Seed 0 stands at the origin. Then come quarter turns with a shift, any turn, and any turn far away."""
    if seed == 0:
        return WORLD
    g = random.Random(f"pose/{name}/{seed}")
    if seed % 3 == 1:
        z, x = g.choice([(Z, X), (X, Y), (Y, Z), (Z, Y), ((-1, 0, 0), Z), ((0, -1, 0), X)])
        return Frame([g.randrange(-20, 21) * 5 for _ in range(3)], z, x)
    z = unit([g.gauss(0, 1) for _ in range(3)])
    far = 100 if seed % 3 == 2 else 5000
    return Frame([round(g.uniform(-far, far), 3) for _ in range(3)], z, unit([g.gauss(0, 1) for _ in range(3)]))


PARTS = {}


def part(lumps=1, hollows=0, touching=False):
    """Registers a function (k, n) -> (body, exact). `k` is a kernel and `n` picks numbers. `exact`
    is called later, outside the timer, and gives volume and area, or volume and None. `touching`
    marks a part whose faces meet along a line or at a point without passing through each other.
    Kernels may count lumps differently there."""
    def add(f):
        name = f"{f.__module__.split('.')[-1]}/{f.__name__}"
        PARTS[name] = f
        f.lumps, f.hollows, f.touching, f.title = lumps, hollows, touching, name
        return f
    return add


# ---- measures of crossing cylinders -----------------------------------------------------------
def crossed(R, r, n=400):
    """Two cylinders whose axes cross at right angles, R >= r. The volume that they share, the wall
    of the small one inside the large one, and the wall of the large one inside the small one."""
    if R == r:
        return 16 * r ** 3 / 3, 8 * r * r, 8 * r * r
    # y = r sin t. Equal steps converge very fast for a smooth periodic function.
    ts = [2 * PI * (i + 0.5) / n for i in range(n)]
    root = [math.sqrt(R * R - (r * math.sin(t)) ** 2) for t in ts]
    dt = 2 * PI / n
    volume = sum(2 * q * (r * math.cos(t)) ** 2 for q, t in zip(root, ts)) * dt
    small = sum(2 * r * q for q in root) * dt
    large = sum(2 * R * (r * math.cos(t)) ** 2 / q for q, t in zip(root, ts)) * dt
    return volume, small, large


def cap(R, a):
    """The segment of a disc of radius R on the far side of a chord of half length a: its area, and
    the length of its arc."""
    t = 2 * math.asin(a / R)
    return R * R * (t - math.sin(t)) / 2, R * t


def lens(R, r, d):
    """The overlap of two discs with radii R and r at distance d: area, arc of R and arc of r in it."""
    if d >= R + r:
        return 0.0, 0.0, 0.0
    if d <= R - r:
        return PI * r * r, 0.0, 2 * PI * r
    a = math.acos((d * d + R * R - r * r) / (2 * d * R))
    b = math.acos((d * d + r * r - R * R) / (2 * d * r))
    return R * R * (a - math.sin(2 * a) / 2) + r * r * (b - math.sin(2 * b) / 2), 2 * R * a, 2 * r * b


def under(R, w):
    """The area between a diameter of a disc and its rim, over a width w about the middle."""
    a = w / 2
    return a * math.sqrt(R * R - a * a) + R * R * math.asin(a / R)


def strip(R, a, b):
    """The part of a disc between the lines y = a and y = b."""
    f = lambda y: y * math.sqrt(max(R * R - y * y, 0)) + R * R * math.asin(max(-1, min(1, y / R)))
    return f(min(b, R)) - f(max(a, -R)) if b > -R and a < R else 0.0


def frustum(r0, r1, h):
    """Volume and wall of a cone between two heights."""
    return PI * h / 3 * (r0 * r0 + r0 * r1 + r1 * r1), PI * (r0 + r1) * math.hypot(h, r0 - r1)


def belt(*circles):
    """The outline of a belt around discs (x, y, r), given in order and turning left."""
    ends = []
    for (x0, y0, r0), (x1, y1, r1) in zip(circles, circles[1:] + circles[:1]):
        d = math.hypot(x1 - x0, y1 - y0)
        ex, ey, c = (x1 - x0) / d, (y1 - y0) / d, (r0 - r1) / d
        s = math.sqrt(1 - c * c)
        u, v = ex * c + ey * s, ey * c - ex * s
        ends.append(((x0 + r0 * u, y0 + r0 * v), (x1 + r1 * u, y1 + r1 * v)))
    w = Wire(ends[0][0])
    for i, (_, q) in enumerate(ends):
        j = (i + 1) % len(ends)
        w.line(*q).arc(circles[j][:2], ends[j][0])
    return w.done()


def round_wire(w, f):
    """The integral of f(x, y) along an outline, by the length of the outline (first result) and
    by dx (second result). With G' = g, minus the second one of G(y) is the integral of g(y) over
    the inside."""
    nodes = _gauss()
    ds = dx = 0.0
    for p, q, c, ccw in w.pieces():
        if c is None:
            n = math.hypot(q[0] - p[0], q[1] - p[1])
            for t, k in nodes:
                v = k * f(p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1]))
                ds += v * n
                dx += v * (q[0] - p[0])
        else:
            r, a, s = math.hypot(p[0] - c[0], p[1] - c[1]), math.atan2(p[1] - c[1], p[0] - c[0]), sweep(p, q, c, ccw)
            for t, k in nodes:
                b = a + t * s
                v = k * f(c[0] + r * math.cos(b), c[1] + r * math.sin(b))
                ds += v * r * abs(s)
                dx -= v * r * math.sin(b) * s
    return ds, dx


def _gauss(n=48, kept=[]):
    if not kept:
        for i in range(n):                              # Newton on the Legendre polynomial
            x = math.cos(PI * (i + 0.75) / (n + 0.5))
            for _ in range(8):
                a, b = 1.0, x
                for j in range(2, n + 1):
                    a, b = b, ((2 * j - 1) * x * b - (j - 1) * a) / j
                d = n * (a - x * b) / (1 - x * x)
                x -= b / d
            kept.append(((1 - x) / 2, 1 / ((1 - x * x) * d * d)))
    return kept
