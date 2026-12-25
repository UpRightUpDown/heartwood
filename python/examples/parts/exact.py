"""Exact volumes to check the parts against. Nothing here uses Heartwood.

Most parts are sums of simple shapes. The rest are integrals over one variable,
which `integral` works out to about 14 digits.
"""

from __future__ import annotations

from math import acos, asin, atan2, cos, cosh, hypot, isclose, pi, sin, sinh, sqrt, tan, tanh
from typing import Any, Callable, Iterator, List

#: A point for a line, or a pair of points for an arc through the first to the second.
Outline = List[Any]


def check(part: Any, volume: float, tolerance: float = 1e-9) -> None:
    """Stops with an error when a body has a fault or the volume is wrong."""
    bodies = part if isinstance(part, list) else [part]
    for body in bodies:
        body.check()
    found = sum(body.volume for body in bodies)
    assert isclose(found, volume, rel_tol=tolerance), f"{found!r} is not {volume!r}"
    print(f"{found:.6f} mm3")


def integral(f: Callable[[float], float], a: float, b: float, steps: int = 40) -> float:
    """The integral of f, which may have a root or an infinite slope at the ends."""
    total = 0.0
    for i in range(-steps, steps + 1):
        t = 3.2 * i / steps
        u = pi / 2 * sinh(t)
        x = (a + b) / 2 + (b - a) / 2 * tanh(u)
        total += f(min(max(x, min(a, b)), max(a, b))) * cosh(t) / cosh(u) ** 2
    return total * 3.2 / steps * pi / 2 * (b - a) / 2


def root(x: float) -> float:
    return sqrt(max(x, 0.0))


def hexagon(width: float) -> float:
    """The area of a hexagon with this width across flats."""
    return sqrt(3) / 2 * width**2


def hexagon_chamfer(width: float, circle: float, angle: float = pi / 6) -> float:
    """What a cone takes off the corners of a hexagon. It starts at the circle with
    this diameter on the end face and falls by the angle."""
    a, r = width / 2, circle / 2

    def ring(t: float) -> float:
        far = a / cos(t)
        return (far**3 - r**3) / 3 - r * (far**2 - r**2) / 2

    return 12 * tan(angle) * integral(ring, 0, pi / 6)


def crossing(small: float, large: float) -> float:
    """What two round bars have in common that cross at a right angle."""
    return 8 * integral(lambda x: root((small**2 - x**2) * (large**2 - x**2)), 0, small)


def strip(radius: float, width: float) -> float:
    """The area of a half disc over the middle of its diameter, as wide as a key."""
    a = width / 2
    return a * sqrt(radius**2 - a**2) + radius**2 * asin(a / radius)


def disc_under(radius: float, bar: float, offset: float = 0.0) -> float:
    """The integral of the height of a round bar over a disc, whose centre has this
    distance from the axis of the bar."""
    return integral(
        lambda u: 2 * root(radius**2 - u**2) * root(bar**2 - (offset + u) ** 2), -radius, radius
    )


def lens(a: float, b: float, distance: float) -> float:
    """The area that two discs have in common."""
    p = (distance**2 + a**2 - b**2) / (2 * distance)
    q = distance - p
    return a * a * acos(p / a) - p * root(a * a - p * p) + b * b * acos(q / b) - q * root(b * b - q * q)


def _pieces(outline: Outline) -> Iterator[Any]:
    """The points of an outline as lines and arcs. An entry is a point for a line, or
    a pair of points for an arc through the first one to the second one."""
    ends = [p if not isinstance(p[0], tuple) else p[1] for p in outline]
    for i, piece in enumerate(outline):
        start, end = ends[i - 1], ends[i]
        if not isinstance(piece[0], tuple):
            yield start, end, None
            continue
        (ax, ay), (bx, by), (cx, cy) = start, piece[0], end
        d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by))
        a, b, c = ax**2 + ay**2, bx**2 + by**2, cx**2 + cy**2
        x = (a * (by - cy) + b * (cy - ay) + c * (ay - by)) / d
        y = (a * (cx - bx) + b * (ax - cx) + c * (bx - ax)) / d
        t0, t1 = atan2(ay - y, ax - x), atan2(cy - y, cx - x)
        turn = (t1 - t0) % (2 * pi)
        if d < 0:
            turn -= 2 * pi
        yield start, end, (x, y, hypot(ax - x, ay - y), t0, turn)


def area(outline: Outline) -> float:
    """The area inside an outline of lines and arcs."""
    total = 0.0
    for (ax, ay), (bx, by), arc in _pieces(outline):
        total += (ax * by - bx * ay) / 2
        if arc:
            total += arc[2] ** 2 * (arc[4] - sin(arc[4])) / 2
    return abs(total)


def turned(outline: Outline) -> float:
    """The volume of an outline of (radius, height) after a full turn."""
    total = 0.0
    for (ax, ay), (bx, by), arc in _pieces(outline):
        if arc:
            x, _, r, t0, turn = arc
            total += integral(lambda t: (x + r * cos(t)) ** 2 * r * cos(t), t0, t0 + turn)
        else:
            total += (ax * ax + ax * bx + bx * bx) * (by - ay) / 3
    return abs(pi * total)
