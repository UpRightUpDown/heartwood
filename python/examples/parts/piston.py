"""Piston, 86 across, with three grooves for rings and two bosses for the pin."""

from math import pi

import exact
import heartwood as hw

SECTION = [
    (0, 0), (0, 62), (37, 62), (37, 0), (43, 0), (43, 46), (39, 46), (39, 49), (43, 49), (43, 53),
    (39.4, 53), (39.4, 54.75), (43, 54.75), (43, 61), (39.4, 61), (39.4, 62.5), (43, 62.5),
    (43, 70), (0, 70),
][1:]


def part():
    shell = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SECTION), (0, 0, 1))
    boss = hw.cylinder(17, 24, at=hw.Frame.YZ.at((15, 0, 25)))
    body = shell.union(boss, boss.mirror((1, 0, 0)))
    return body - hw.cylinder(10.5, 90, at=hw.Frame.YZ.at((-45, 0, 25)))


VOLUME = (
    exact.turned(SECTION)
    + exact.crossing(17, 37) - pi * 17**2 * 30
    - exact.crossing(10.5, 43) + pi * 10.5**2 * 30
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
