"""Spline shaft ISO 14, 8 x 42 x 46, with a round journal at each end."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    teeth = hw.block(23, 8, 80, at=(0, -4, 0)).round_pattern(8)
    splined = hw.cylinder(21, 80).union(teeth) & hw.cylinder(23, 80)
    return splined.union(hw.cylinder(18, 25, at=(0, 0, 80)), hw.cylinder(18, 15, at=(0, 0, -15)))


VOLUME = 80 * (pi * 21**2 + 8 * (exact.strip(23, 8) - exact.strip(21, 8))) + pi * 18**2 * 40

if __name__ == "__main__":
    exact.check(part(), VOLUME)
