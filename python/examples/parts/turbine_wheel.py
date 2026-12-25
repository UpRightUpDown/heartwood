"""Turbine wheel with 36 straight blades, cut from one piece."""

from math import asin, pi, sqrt

import exact
import heartwood as hw

RIM, TIP = 60, 85
DISC = [(12, -12), (22, -12), (22, -5), (50, -4), (50, -9), (RIM, -9), (RIM, 9), (50, 9), (50, 4), (22, 5), (22, 12), (12, 12)]
# The section of a blade between two arcs, along the axis and around the wheel.
FRONT, BACK = 3.2, 1.2


def part() -> hw.Body:
    disc = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(DISC), (0, 0, 1))
    root = hw.Frame((RIM - 1, 0, 0), z=(1, 0, 0), x=(0, 0, 1))
    section = hw.Profile(root).move_to(-8, 0).arc_through((0, FRONT), (8, 0))
    blade = hw.extrude(section.arc_through((0, BACK), (-8, 0)).close(), TIP - RIM + 1)
    return disc.union(blade.round_pattern(36))


def width(x: float, height: float) -> float:
    """How high an arc over the chord of 16 is at x."""
    r = (64 + height**2) / (2 * height)
    return sqrt(r * r - x * x) - r + height


def under(y: float) -> float:
    """The integral of the rim's height over the width of a blade."""
    return (y * sqrt(RIM**2 - y * y) + RIM**2 * asin(y / RIM)) / 2


OVERLAP = exact.integral(lambda x: under(width(x, FRONT)) - under(width(x, BACK)), -8, 8)
AREA = exact.integral(lambda x: width(x, FRONT) - width(x, BACK), -8, 8)
VOLUME = exact.turned(DISC) + 36 * (AREA * TIP - OVERLAP)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
