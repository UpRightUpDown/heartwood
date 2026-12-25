"""Weld neck flange EN 1092-1 type 11, DN 50, PN 16, with a raised face."""

from math import pi

import exact
import heartwood as hw

# Radius and height, from the gasket face to the end of the neck.
SECTION = [
    (27.25, 0), (51, 0), (51, 3), (82.5, 3), (82.5, 18),
    (37, 18), (30.15, 37), (30.15, 45), (27.25, 45),
]


def part() -> hw.Body:
    ring = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SECTION), (0, 0, 1))
    return ring.hole(hw.round_points(4, diameter=125, center=(0, 0, 18)), 18)


VOLUME = exact.turned(SECTION) - 4 * pi * 9**2 * 15

if __name__ == "__main__":
    exact.check(part(), VOLUME)
