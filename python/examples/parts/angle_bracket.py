"""Angle bracket bent from sheet metal, 2 thick, inner radius 3, with holes."""

from math import pi

import exact
import heartwood as hw


def part():
    section = hw.Profile(hw.Frame.XZ).move_to(0, 60).line_to(0, 5).arc_to((5, 5), (5, 0))
    section.line_to(40, 0).line_to(40, 2).line_to(5, 2).arc_to((5, 5), (2, 5), clockwise=True)
    bent = hw.extrude(section.line_to(2, 60).close(), -50)
    holes = [hw.cylinder(2.75, 2, at=(x, y, 0)) for x in (15, 30) for y in (12, 38)]
    wall = hw.Profile(hw.Frame.YZ).slot((25, 25), (25, 45), 3.25)
    return bent.subtract(holes, hw.extrude(wall, 2))


VOLUME = (
    50 * (2 * 55 + 2 * 35 + pi / 4 * (5**2 - 3**2))
    - 4 * pi * 2.75**2 * 2 - 2 * (pi * 3.25**2 + 20 * 6.5)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
