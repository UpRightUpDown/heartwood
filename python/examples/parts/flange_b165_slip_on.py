"""Slip-on flange ASME B16.5, NPS 4, class 150, with a raised face."""

from math import pi

import exact
import heartwood as hw


def part():
    disc = hw.cylinder(114.5, 22.3) + hw.cylinder(67.5, 33) + hw.cylinder(78.6, 2, at=(0, 0, -2))
    bolts = hw.cylinder(9.55, 30, at=(95.25, 0, -4)).round_pattern(8)
    return disc.subtract(hw.cylinder(58.05, 35, at=(0, 0, -2)), bolts)


VOLUME = pi * (
    114.5**2 * 22.3 + 67.5**2 * 10.7 + 78.6**2 * 2 - 58.05**2 * 35 - 8 * 9.55**2 * 22.3
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
