"""Saddle clamp of sheet metal for a pipe of 22 mm, 1.5 thick, bent four times."""

from math import pi

import exact
import heartwood as hw

# The radius of the pipe and the thickness of the sheet. The bends have a radius of 2.
R, T = 11, 1.5


def part() -> hw.Body:
    s = hw.Profile(hw.Frame.XZ).move_to(-32, 0).line_to(-R, 0, radius=2 + T).line_to(-R, 8)
    s.arc_to((R, 8), radius=R, clockwise=True).line_to(R, 0, radius=2 + T).line_to(32, 0)
    s.line_to(32, T).line_to(R + T, T, radius=2).line_to(R + T, 8).arc_to((-R - T, 8), radius=R + T)
    s.line_to(-R - T, T, radius=2).line_to(-32, T).close()
    return hw.extrude(s, 20).hole([(-24, -10, T), (24, -10, T)], 5.2)


VOLUME = 20 * (
    2 * T * (32 - R - T - 2) + 2 * pi / 4 * ((2 + T) ** 2 - 2**2)
    + 2 * T * (8 - 2 - T) + pi / 2 * ((R + T) ** 2 - R**2)
) - 2 * pi * 2.6**2 * T

if __name__ == "__main__":
    exact.check(part(), VOLUME)
