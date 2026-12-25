"""Sprocket for roller chain 08B-1, 17 teeth. The seats of the rollers are exact, the
flanks above them are simplified to the same circle."""

from math import pi, sin

import exact
import heartwood as hw

PITCH = 12.7 / 2 / sin(pi / 17)


def part():
    wheel = hw.cylinder(37, 7.2) + hw.cylinder(22.5, 28)
    seats = hw.cylinder(4.3, 7.2, at=(PITCH, 0, 0)).round_pattern(17)
    return wheel.subtract(seats, hw.cylinder(10, 28))


VOLUME = pi * (37**2 * 7.2 + 22.5**2 * 20.8 - 10**2 * 28) - 17 * 7.2 * exact.lens(37, 4.3, PITCH)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
