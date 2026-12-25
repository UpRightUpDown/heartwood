"""Equal pipe tee EN 10253, 60.3 x 2.9. Two pipes of one size meet, so the curve
between them has two corners where the walls touch."""

from math import pi

import exact
import heartwood as hw

ALONG, UP = hw.Frame.YZ.at((-64, 0, 0)), hw.Frame.XY


def part() -> hw.Body:
    outside = hw.cylinder(30.15, 128, at=ALONG) + hw.cylinder(30.15, 64, at=UP)
    inside = hw.cylinder(27.25, 128, at=ALONG) + hw.cylinder(27.25, 64, at=UP)
    return outside - inside


def tee(radius: float) -> float:
    return pi * radius**2 * (128 + 64) - 8 / 3 * radius**3


VOLUME = tee(30.15) - tee(27.25)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
