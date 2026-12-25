"""Angle bracket bent from sheet metal, 2 thick, inner radius 3, with holes."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    # A third number is the radius of a corner.
    section = [(0, 60), (0, 0, 5), (40, 0), (40, 2), (2, 2, 3), (2, 60)]
    bent = hw.extrude(hw.Profile(hw.Frame.XZ).polygon(section), -50)
    wall = hw.Profile(hw.Frame.YZ).slot((25, 25), (25, 45), width=6.5)
    return bent.hole(hw.grid_points((2, 2), (15, 26), first=(15, 12, 2)), 5.5) - hw.extrude(wall, 2)


VOLUME = (
    50 * (2 * 55 + 2 * 35 + pi / 4 * (5**2 - 3**2))
    - 4 * pi * 2.75**2 * 2 - 2 * (pi * 3.25**2 + 20 * 6.5)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
