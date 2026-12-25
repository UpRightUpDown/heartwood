"""Printed circuit board, 160 x 100 x 1.6, with 500 plated holes and four for screws."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    board = hw.extrude(hw.Profile().rectangle((0, 0), (160, 100), radius=3), 1.6)
    vias = hw.grid_points((25, 20), (5.08, 3.3), first=(18, 18))
    return board.hole(vias, 0.9).hole(hw.grid_points((2, 2), (150, 90), first=(5, 5)), 3.2)


VOLUME = 1.6 * (160 * 100 - (4 - pi) * 3**2 - 500 * pi * 0.45**2 - 4 * pi * 1.6**2)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
