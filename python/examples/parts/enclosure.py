"""Enclosure for electronics, 120 x 80 x 35, with bosses, ribs, vents and a cable hole."""

from math import pi

import exact
import heartwood as hw


def part():
    box = hw.extrude(hw.Profile().rectangle((0, 0), (120, 80), radius=6), 35)
    box -= hw.extrude(hw.Profile((0, 0, 2.5)).rectangle((2.5, 2.5), (117.5, 77.5), radius=3.5), 40)
    places = [(x, y) for x in (12, 108) for y in (12, 68)]
    box = box.union(
        [hw.cylinder(4, 25, at=(x, y, 2.5)) for x, y in places],
        [hw.block(1.5, 75, 8, at=(x, 2.5, 2.5)) for x in (40, 80)],
        hw.block(115, 1.5, 6, at=(2.5, 40, 2.5)),
    )
    vent = hw.Profile(hw.Frame.XZ.at((0, 2.5, 0))).slot((25, 16), (25, 28), 1.25)
    return box.subtract(
        [hw.cylinder(1.6, 20, at=(x, y, 7.5)) for x, y in places],
        hw.extrude(vent, 2.5).linear_pattern(15, (5, 0, 0)),
        hw.cylinder(6, 2.5, at=hw.Frame.YZ.at((117.5, 40, 20))),
    )


def rounded(x, y, r):
    return x * y - (4 - pi) * r * r


VOLUME = (
    rounded(120, 80, 6) * 35 - rounded(115, 75, 3.5) * 32.5
    + 4 * pi * (4**2 * 25 - 1.6**2 * 20)
    + 2 * 1.5 * 75 * 8 + 115 * 1.5 * 6 - 2 * 1.5 * 1.5 * 6
    - 15 * 2.5 * (pi * 1.25**2 + 12 * 2.5) - pi * 6**2 * 2.5
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
