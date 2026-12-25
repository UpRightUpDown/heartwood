"""Printed circuit board, 160 x 100 x 1.6, with 500 plated holes and four for screws."""

from math import pi

import exact
import heartwood as hw


def part():
    board = hw.extrude(hw.Profile().rectangle((0, 0), (160, 100), radius=3), 1.6)
    row = hw.cylinder(0.45, 1.6, at=(18, 18, 0)).linear_pattern(25, (5.08, 0, 0))
    vias = [one for hole in row for one in hole.linear_pattern(20, (0, 3.3, 0))]
    screws = [hw.cylinder(1.6, 1.6, at=(x, y, 0)) for x in (5, 155) for y in (5, 95)]
    return board.subtract(vias, screws)


VOLUME = 1.6 * (160 * 100 - (4 - pi) * 3**2 - 500 * pi * 0.45**2 - 4 * pi * 1.6**2)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
