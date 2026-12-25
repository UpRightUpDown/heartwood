"""Lid of the enclosure: a lip that fits inside, four countersunk holes, a window."""

from math import pi

import exact
import heartwood as hw


def part():
    lid = hw.extrude(hw.Profile().rectangle((0, 0), (120, 80), radius=6), 2.5)
    lip = hw.Profile().rectangle((2.7, 2.7), (117.3, 77.3), radius=3.3)
    lid += hw.extrude(lip.rectangle((4.2, 4.2), (115.8, 75.8), radius=1.8), -3)
    window = hw.Profile().rectangle((35, 25), (85, 55), radius=2)
    screws = [
        hw.cylinder(1.7, 1, at=(x, y, 0)) + hw.cone(1.7, 3.2, 1.5, at=(x, y, 1))
        for x in (12, 108) for y in (12, 68)
    ]
    return lid.subtract(hw.extrude(window, 2.5), screws)


def rounded(x, y, r):
    return x * y - (4 - pi) * r * r


VOLUME = (
    2.5 * (rounded(120, 80, 6) - rounded(50, 30, 2))
    + 3 * (rounded(114.6, 74.6, 3.3) - rounded(111.6, 71.6, 1.8))
    - 4 * pi * (1.7**2 + 1.5 / 3 * (1.7**2 + 1.7 * 3.2 + 3.2**2))
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
