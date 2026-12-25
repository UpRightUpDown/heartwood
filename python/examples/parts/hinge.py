"""Butt hinge, 60 x 50, two leaves and a pin."""

from math import pi

import exact
import heartwood as hw


def leaf(knuckles, others):
    body = hw.block(25, 60, 2, at=(0, 0, 1))
    body -= hw.union([hw.block(3.5, 12.4, 2, at=(0, y - 0.2, 1)) for y in others])
    body = body.union([hw.cylinder(3, 12, at=hw.Frame.XZ.at((0, y + 12, 0))) for y in knuckles])
    screws = [
        hw.cone(1.75, 3.75, 2, at=(x, y, 1)) for x, y in ((17, 10), (11, 30), (17, 50))
    ]
    return body.subtract(hw.cylinder(1.5, 60, at=hw.Frame.XZ.at((0, 60, 0))), screws)


def part():
    left = leaf([0, 24, 48], [12, 36])
    right = leaf([12, 36], [0, 24, 48]).mirror((1, 0, 0))
    pin = hw.cylinder(1.5, 60, at=hw.Frame.XZ.at((0, 60, 0)))
    head = hw.cylinder(2.5, 1.5, at=hw.Frame.XZ.at((0, 0, 0)))
    return [left, right, pin + head]


# Each knuckle covers a part of its leaf, whose top touches the round. The gaps for the
# knuckles of the other leaf reach 0.2 into it at eight places.
COVERED = exact.integral(lambda z: exact.root(9 - z * z), 1, 3)
CONE = pi * 2 / 3 * (1.75**2 + 1.75 * 3.75 + 3.75**2)
VOLUME = (
    2 * (25 * 60 * 2 - 3 * CONE) + 60 * pi * (9 - 1.5**2) - (60 - 8 * 0.2) * COVERED
    - 3.5 * 2 * (2 * 12.4 + 3 * 12.4 - 0.4)
    + pi * (1.5**2 * 60 + 2.5**2 * 1.5)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
