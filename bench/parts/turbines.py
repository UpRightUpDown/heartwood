"""Wheels with blades. The blades start on a hub and end on a cylinder or in a ring."""
from shapes import *


def blade_exact(p, R0, R1, h):
    """A blade with the section p, pushed outwards from the axis, between two cylinders. The cylinders'
    axis is the y direction of the section. Gives the volume, the walls, and the area at each end."""
    G = lambda R: lambda x, y: (x * math.sqrt(R * R - x * x) + R * R * math.asin(x / R)) / 2
    F = lambda R: lambda x, y: math.sqrt(R * R - x * x)
    E = lambda R: lambda x, y: R * math.asin(x / R)
    # The outline turned by a quarter, so that dx of the turned one is -dy of this one.
    def dy(f):
        return round_wire(turned(p.outer), lambda a, b: f(b, -a))[1]
    over = lambda f: -dy(f)
    return (over(G(R1)) - over(G(R0)), round_wire(p.outer, F(R1))[0] - round_wire(p.outer, F(R0))[0], over(E(R0)), over(E(R1)))


def turned(w):
    """The outline turned by -90 degrees: (x, y) goes to (-y, x)."""
    t = lambda p: (-p[1], p[0])
    out = Wire(t(w.start))
    for _, q, c, ccw in w.pieces():
        out.line(*t(q)) if c is None else out.arc(t(c), t(q), ccw)
    return out


def lens_blade(c, s, a):
    """Two arcs with chord 2 c and thickness 2 s, turned by the angle a."""
    r = (c * c + s * s) / (2 * s)
    t = lambda x, y: (x * math.cos(a) - y * math.sin(a), x * math.sin(a) + y * math.cos(a))
    return Profile(Wire(t(-c, 0)).arc(t(0, r - s), t(c, 0)).arc(t(0, s - r), t(-c, 0)).done())


def blades(k, p, m, H, R):
    """The section's x goes about the axis and its y along it."""
    return [k.extrude(p, R, Frame((0, 0, H / 2), d, (d[1], -d[0], 0))) for d in ring(m, 1)]


@part()
def blisk(k, n):
    """Blades cut off by a cylinder at their tips."""
    R0, R1, H, m, b = n(30, 35), n(60, 70), n(20, 24), n(12, 9, 16), n(10, 12)
    p = lens_blade(n(8, 9), n(1.5, 2), math.radians(n(90, 60, 45)))
    body = k.fuse(k.cyl(R0, H), k.common(k.fuse(*blades(k, p, m, H, R1 + 5)), k.cyl(R1, H)))
    body = k.cut(body, k.cyl(b, H))
    def exact():
        v, w, e0, e1 = blade_exact(p, R0, R1, H)
        return (PI * (R0 * R0 - b * b) * H + m * v, 2 * PI * (R0 * R0 - b * b + (R0 + b) * H) + m * (w - e0 + e1))
    return body, exact


@part()
def shrouded_fan(k, n):
    """Blades between a hub and a ring."""
    R0, R1, w, H, m, b = n(20, 25), n(50, 55), n(4, 6), n(16, 20), n(7, 5, 9), n(6, 8)
    R2 = R1 + w
    p = lens_blade(n(6, 7), n(1, 1.5), math.radians(n(45, 30, 60)))
    ring_ = k.extrude(Profile(circle(0, 0, R2), circle(0, 0, R1)), H)
    body = k.fuse(k.cyl(R0, H), ring_, *blades(k, p, m, H, (R1 + R2) / 2))
    body = k.cut(body, k.cyl(b, H))
    def exact():
        v, w, e0, e1 = blade_exact(p, R0, R1, H)
        S = PI * (R0 * R0 - b * b + R2 * R2 - R1 * R1)
        return S * H + m * v, 2 * S + 2 * PI * H * (R0 + b + R1 + R2) + m * (w - e0 - e1)
    return body, exact


@part()
def impeller(k, n):
    """Bent vanes with round ends on a disc with a cone in its middle."""
    R, t, h, m, b, w = n(60, 70), n(6, 8), n(15, 18), n(6, 7, 8), n(6, 8), n(1.5, 2)
    s, lo, hi = 40, math.radians(100), math.radians(160)
    vanes = []
    for x, y, _ in ring(m, 1):
        c = (R * 0.8 * x, R * 0.8 * y)
        a = math.atan2(y, x)
        q = lambda r, u: (c[0] + r * math.cos(a + u), c[1] + r * math.sin(a + u))
        wire = Wire(q(s + w, lo)).arc(c, q(s + w, hi)).arc(q(s, hi), q(s - w, hi)).arc(c, q(s - w, lo), False).arc(q(s, lo), q(s + w, lo))
        vanes.append(Profile(wire.done()))
    r0, r1 = n(14, 15), 10
    body = k.cut(k.fuse(k.cyl(R, t), k.cone(r0, r1, h, (0, 0, t)), *[k.extrude(v, h, (0, 0, t)) for v in vanes]), k.cyl(b, t + h))
    v, a = frustum(r0, r1, h)
    return body, lambda: (PI * R * R * t + v + sum(u.area for u in vanes) * h - PI * b * b * (t + h),
                          2 * PI * R * (R + t) + PI * (r1 * r1 - r0 * r0) + a + sum(u.length for u in vanes) * h + 2 * PI * b * (t + h - b))


@part()
def paddle_wheel(k, n):
    """Flat paddles whose outer face touches the hub."""
    R, t, m, L, H, b = n(20, 25), n(4, 3), n(6, 5, 8), n(50, 60), n(30, 25), n(8, 10)
    paddles = [k.box(L, t, H, Frame((d[0] * (R - t), d[1] * (R - t), 0), Z, (d[1], -d[0], 0))) for d in ring(m, 1)]
    body = k.cut(k.fuse(k.cyl(R, H), *paddles), k.cyl(b, H))
    # A paddle's y runs outwards from R - t to R.
    c, a = math.sqrt(R * R - (R - t) ** 2), math.acos((R - t) / R)
    S = PI * (R * R - b * b) + m * (L * t - (R * R * a - (R - t) * c) / 2)
    P = 2 * PI * (R + b) + m * (2 * L + t - c - R * a)
    return body, lambda: (S * H, 2 * S + P * H)
