"""Cylindrical roller bearing NU 204, 20 x 47 x 14, with 11 rollers and a cage."""

from math import acos, pi

import exact
import heartwood as hw


def ring(outer, inner, height):
    at = (0, 0, -height / 2)
    return hw.cylinder(outer, height, at) - hw.cylinder(inner, height, at)


def part():
    outer = ring(23.5, 19, 14) - ring(20.75, 18, 9)
    inner = ring(13.25, 10, 14)
    pockets = hw.cylinder(3.85, 9.2, at=(17, 0, -4.6)).round_pattern(11)
    rollers = hw.cylinder(3.75, 9, at=(17, 0, -4.5)).round_pattern(11)
    return [outer, inner, ring(18, 16, 12).subtract(pockets), *rollers]


POCKET = exact.integral(
    lambda r: 2 * r * acos((r * r + 17**2 - 3.85**2) / (2 * 17 * r)), 16, 18
)
VOLUME = (
    pi * 14 * (23.5**2 - 19**2 + 13.25**2 - 10**2)
    - pi * 9 * (20.75**2 - 19**2)
    + pi * 12 * (18**2 - 16**2) - 11 * 9.2 * POCKET
    + 11 * pi * 3.75**2 * 9
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
