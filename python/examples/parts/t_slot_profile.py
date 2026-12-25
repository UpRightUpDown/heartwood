"""Aluminium profile 20 x 20 with a T-slot of 6 on each side, 250 long."""

from math import pi

import exact
import heartwood as hw

# One of the four slots, open to the right, from below to above.
SLOT: list[tuple[float, float]] = [(10, -3.1), (8.2, -3.1), (8.2, -5.5), (6.2, -5.5), (3.9, -3.2), (3.9, 3.2), (6.2, 5.5), (8.2, 5.5), (8.2, 3.1), (10, 3.1)]


def turn(points: list[tuple[float, float]]) -> list[tuple[float, float]]:
    return [(-y, x) for x, y in points]


OUTLINE: list[tuple[float, float]] = []
side = SLOT + [(10, 10)]
for _ in range(4):
    OUTLINE += side
    side = turn(side)


def part() -> hw.Body:
    return hw.extrude(hw.Profile().polygon(OUTLINE).circle((0, 0), 2.1), 250)


VOLUME = 250 * (exact.area(OUTLINE) - pi * 2.1**2)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
