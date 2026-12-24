"""Connecting rod, 140 between the centres, with a shank like an I."""

from math import pi

import exact
import heartwood as hw


def part():
    rod = hw.union(
        hw.cylinder(32, 22, at=(0, 0, -11)),
        hw.cylinder(16, 18, at=(140, 0, -9)),
        hw.block(140, 20, 14, at=(0, -10, -7)),
    )
    pocket = hw.extrude(hw.Profile((0, 0, 3)).slot((45, 0), (112, 0), 6), 4)
    screws = hw.cylinder(4, 80, at=hw.Frame.YZ.at((-40, 27, 0)))
    return rod.subtract(
        hw.cylinder(22.5, 22, at=(0, 0, -11)), hw.cylinder(10, 18, at=(140, 0, -9)),
        pocket, pocket.mirror((0, 0, 1)),
        screws, screws.mirror((0, 1, 0)),
    )


# The holes for the screws run past the bore: their part in a bar of radius 32.
SCREW = 2 * exact.disc_under(4, 32, 27)
VOLUME = (
    pi * (32**2 * 22 + 16**2 * 18)
    + 14 * (140 * 20 - exact.strip(32, 20) - exact.strip(16, 20))
    - pi * (22.5**2 * 22 + 10**2 * 18)
    - 2 * 4 * (pi * 6**2 + 67 * 12)
    - 2 * SCREW
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
