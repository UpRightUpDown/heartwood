"""Gear rack, module 2, with 20 teeth and three holes for screws with a socket head."""

from math import pi, radians, tan

import exact
import heartwood as hw

PITCH, LEAN = 2 * pi, tan(radians(20))

OUTLINE = [(20 * PITCH, 15.5), (20 * PITCH, 0), (0, 0), (0, 15.5)]
for i in range(20):
    middle = (i + 0.5) * PITCH
    foot, top = PITCH / 4 + 2.5 * LEAN, PITCH / 4 - 2 * LEAN
    OUTLINE += [(middle - foot, 15.5), (middle - top, 20), (middle + top, 20), (middle + foot, 15.5)]


def part():
    bar = hw.extrude(hw.Profile(hw.Frame.XZ).polygon(OUTLINE), -20)
    screw = hw.cylinder(3.3, 20, at=hw.Frame.XZ.at((20, 20, 7.5)))
    head = hw.cylinder(5.5, 6.5, at=hw.Frame.XZ.at((20, 6.5, 7.5)))
    return bar.subtract((screw + head).linear_pattern(3, (42, 0, 0)))


VOLUME = 20 * (20 * PITCH * 15.5 + 20 * 4.5 * (PITCH / 2 + 0.5 * LEAN)) - 3 * pi * (
    3.3**2 * 13.5 + 5.5**2 * 6.5
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
