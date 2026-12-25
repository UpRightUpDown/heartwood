"""Slip-on flange ASME B16.5, NPS 4, class 150, with a raised face."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    disc = hw.cylinder(diameter=229, height=22.3)
    disc += [hw.cylinder(diameter=135, height=33), hw.cylinder(diameter=157.2, height=2, at=(0, 0, -2))]
    return disc.hole((0, 0), 116.1).hole(hw.round_points(8, diameter=190.5, center=(0, 0, 22.3)), 19.1)


VOLUME = pi * (
    114.5**2 * 22.3 + 67.5**2 * 10.7 + 78.6**2 * 2 - 58.05**2 * 35 - 8 * 9.55**2 * 22.3
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
