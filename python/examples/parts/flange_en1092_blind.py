"""Blind flange EN 1092-1 type 05, DN 80, PN 16, with a raised face."""

from math import pi

import exact
import heartwood as hw


def part():
    disc = hw.cylinder(100, 17, at=(0, 0, 3)) + hw.cylinder(69, 3)
    return disc.subtract(hw.cylinder(9, 20, at=(80, 0, 0)).round_pattern(8))


VOLUME = pi * (100**2 * 17 + 69**2 * 3 - 8 * 9**2 * 17)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
