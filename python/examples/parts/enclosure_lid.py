"""Lid of the enclosure: a lip that fits inside, four countersunk holes, a window."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    lid = hw.extrude(hw.Profile().rectangle((0, 0), (120, 80), radius=6), 2.5)
    lip = hw.Profile().rectangle((2.7, 2.7), (117.3, 77.3), radius=3.3)
    lid += hw.extrude(lip.rectangle((4.2, 4.2), (115.8, 75.8), radius=1.8), -3)
    lid -= hw.extrude(hw.Profile().rectangle((35, 25), (85, 55), radius=2), 2.5)
    return lid.hole(hw.grid_points((2, 2), (96, 56), first=(12, 12)), 3.4, countersink=6.4)


def rounded(x: float, y: float, r: float) -> float:
    return x * y - (4 - pi) * r * r


VOLUME = (
    2.5 * (rounded(120, 80, 6) - rounded(50, 30, 2))
    + 3 * (rounded(114.6, 74.6, 3.3) - rounded(111.6, 71.6, 1.8))
    - 4 * pi * (1.7**2 + 1.5 / 3 * (1.7**2 + 1.7 * 3.2 + 3.2**2))
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
