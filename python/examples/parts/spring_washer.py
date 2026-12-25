"""Spring lock washer DIN 127 B for M12, flat, with its slanted gap."""

from math import asin, cos, pi, radians, sqrt, tan

import exact
import heartwood as hw

INNER, OUTER, THICK, GAP, SLANT = 6.1, 10.55, 2.5, 1.5, radians(20)


def part():
    ring = hw.cylinder(OUTER, THICK) - hw.cylinder(INNER, THICK)
    saw = hw.block(12, GAP, 10, at=(0, -GAP / 2, -5)).rotate(SLANT, (1, 0, 0))
    return ring - saw.translate(0, 0, THICK / 2)


def removed(z):
    """The area that the gap takes out of the ring at a height."""
    middle, half = (THICK / 2 - z) * tan(SLANT), GAP / 2 / cos(SLANT)

    def upto(y, r):
        return (y * sqrt(r * r - y * y) + r * r * asin(y / r)) / 2

    a, b = middle - half, middle + half
    return upto(b, OUTER) - upto(a, OUTER) - upto(b, INNER) + upto(a, INNER)


VOLUME = pi * (OUTER**2 - INNER**2) * THICK - exact.integral(removed, 0, THICK)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
