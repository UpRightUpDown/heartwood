"""Blind flange EN 1092-1 type 05, DN 80, PN 16, with a raised face."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    disc = hw.cylinder(diameter=200, height=17, at=(0, 0, 3)) + hw.cylinder(diameter=138, height=3)
    return disc.hole(hw.round_points(8, diameter=160), 18)


VOLUME = pi * (100**2 * 17 + 69**2 * 3 - 8 * 9**2 * 17)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
