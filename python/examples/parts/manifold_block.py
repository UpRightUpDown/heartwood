"""Hydraulic manifold: two long bores, ports from above that meet them, and a cross bore
of the same size as the long ones."""

from math import pi

import exact
import heartwood as hw


def part():
    block = hw.block(160, 80, 50)
    along = [hw.cylinder(8, 160, at=hw.Frame.YZ.at((0, y, 25))) for y in (22, 58)]
    across = hw.cylinder(8, 36, at=hw.Frame.XZ.at((130, 58, 25)))
    ports = [hw.cylinder(6, 25, at=(x, y, 25)) for x in (25, 60, 95) for y in (22, 58)]
    seats = [hw.cylinder(10, 12, at=(x, y, 38)) for x in (25, 60, 95) for y in (22, 58)]
    screws = [hw.cylinder(4.25, 50, at=(x, y, 0)) for x in (8, 152) for y in (8, 72)]
    return block.subtract(along, across, ports, seats, screws)


VOLUME = (
    160 * 80 * 50 - 2 * pi * 8**2 * 160
    - (pi * 8**2 * 36 - exact.crossing(8, 8))
    - 6 * (pi * 6**2 * 25 - exact.crossing(6, 8) / 2)
    - 6 * pi * (10**2 - 6**2) * 12 - 4 * pi * 4.25**2 * 50
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
