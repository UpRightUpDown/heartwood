"""Honeycomb core, 146 x 98 x 10, cells of 8 across flats and walls of 1."""

from math import cos, pi, sin

import exact
import heartwood as hw

CELLS = [
    (10 + 9 * i + 4.5 * (j % 2), 10 + 9 * 3**0.5 / 2 * j)
    for j in range(11) for i in range(15 - j % 2)
]


def part():
    plate = hw.Profile().rectangle((0, 0), (146, 98))
    r = 8 / 3**0.5
    for x, y in CELLS:
        plate.polygon([(x + r * sin(i * pi / 3), y + r * cos(i * pi / 3)) for i in range(6)])
    return hw.extrude(plate, 10)


VOLUME = 10 * (146 * 98 - len(CELLS) * exact.hexagon(8))

if __name__ == "__main__":
    exact.check(part(), VOLUME)
