"""Hydraulic manifold: two long bores, ports from above that meet them, and a cross bore
of the same size as the long ones."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    block = hw.block(160, 80, 50) - hw.cylinder(8, 36, at=hw.Frame.XZ.at(130, 58, 25))
    block = block.hole([hw.Frame.YZ.at(160, y, 25) for y in (22, 58)], 16)
    block = block.hole(hw.grid_points((3, 2), (35, 36), first=(25, 22)), 12, 25, counterbore=(20, 12))
    return block.hole(hw.grid_points((2, 2), (144, 64), first=(8, 8)), 8.5)


VOLUME = (
    160 * 80 * 50 - 2 * pi * 8**2 * 160
    - (pi * 8**2 * 36 - exact.crossing(8, 8))
    - 6 * (pi * 6**2 * 25 - exact.crossing(6, 8) / 2)
    - 6 * pi * (10**2 - 6**2) * 12 - 4 * pi * 4.25**2 * 50
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
