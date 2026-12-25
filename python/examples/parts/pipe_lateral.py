"""Pipe branch at 45 degrees with one size of pipe, 60.3 x 2.9."""

from math import pi

import exact
import heartwood as hw

RUN, BRANCH = hw.Frame.YZ.at((-80, 0, 0)), hw.Frame(z=(1, 0, 1))


def part() -> hw.Body:
    outside = hw.cylinder(30.15, 230, at=RUN) + hw.cylinder(30.15, 150, at=BRANCH)
    inside = hw.cylinder(27.25, 230, at=RUN) + hw.cylinder(27.25, 150, at=BRANCH)
    return outside - inside


def lateral(radius: float) -> float:
    return pi * radius**2 * (230 + 150) - 8 / 3 * radius**3 * 2**0.5


VOLUME = lateral(30.15) - lateral(27.25)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
