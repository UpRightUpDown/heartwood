"""Enclosure for electronics, 120 x 80 x 35, with bosses, ribs, vents and a cable hole."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    box = hw.extrude(hw.Profile().rectangle((0, 0), (120, 80), radius=6), 35)
    box -= hw.extrude(hw.Profile((0, 0, 2.5)).rectangle((2.5, 2.5), (117.5, 77.5), radius=3.5), 40)
    bosses = hw.cylinder(4, 25, at=(12, 12, 2.5)).grid_pattern((2, 2), (96, 56))
    ribs = hw.block(1.5, 75, 8, at=(40, 2.5, 2.5)).linear_pattern(2, (40, 0, 0))
    box += [*bosses, *ribs, hw.block(115, 1.5, 6, at=(2.5, 40, 2.5))]
    vent = hw.Profile(hw.Frame.XZ.at(0, 2.5, 0)).slot((25, 16), (25, 28), width=2.5)
    box -= hw.extrude(vent, 2.5).linear_pattern(15, (5, 0, 0))
    box = box.hole(hw.grid_points((2, 2), (96, 56), first=(12, 12, 27.5)), 3.2, depth=20)
    return box.hole(hw.Frame.YZ.at(120, 40, 20), 12, depth=2.5)


def rounded(x: float, y: float, r: float) -> float:
    return x * y - (4 - pi) * r * r


VOLUME = (
    rounded(120, 80, 6) * 35 - rounded(115, 75, 3.5) * 32.5
    + 4 * pi * (4**2 * 25 - 1.6**2 * 20)
    + 2 * 1.5 * 75 * 8 + 115 * 1.5 * 6 - 2 * 1.5 * 1.5 * 6
    - 15 * 2.5 * (pi * 1.25**2 + 12 * 2.5) - pi * 6**2 * 2.5
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
