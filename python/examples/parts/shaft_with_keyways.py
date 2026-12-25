"""Stepped shaft with two keyways DIN 6885 A and centre holes DIN 332."""

from math import pi

import exact
import heartwood as hw

HOLE = [(0, 0), (4.25, 0), (2, 2.25 * 3**0.5), (2, 7), (0, 7 + 2 / 3**0.5)]
SHAFT = [
    (0, 0), (11, 0), (12, 1), (12, 50), (15, 50), (15, 70), (20, 70), (20, 80),
    (17.5, 80), (17.5, 130), (15, 130), (15, 149), (14, 150), (0, 150),
]


def part() -> hw.Body:
    shaft = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SHAFT), (0, 0, 1))
    hole = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(HOLE), (0, 0, 1))
    small = hw.Profile(hw.Frame((8, 0, 0), z=(1, 0, 0), x=(0, 0, 1))).slot((9, 0), (41, 0), 4)
    large = hw.Profile(hw.Frame((12.5, 0, 0), z=(1, 0, 0), x=(0, 0, 1))).slot((90, 0), (120, 0), 5)
    ends = [hole, hole.mirror((0, 0, 1), about=(0, 0, 75))]
    return shaft.subtract(hw.extrude(small, 10), hw.extrude(large, 10), ends)


def keyway(shaft: float, key: float, floor: float, length: float) -> float:
    """The part of a slot in the shaft. The length is that between the round ends."""
    straight = length * (exact.strip(shaft, 2 * key) - 2 * key * floor)
    return straight + exact.disc_under(key, shaft) - pi * key**2 * floor


VOLUME = (
    exact.turned(SHAFT) - 2 * exact.turned(HOLE)
    - keyway(12, 4, 8, 32) - keyway(17.5, 5, 12.5, 30)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
