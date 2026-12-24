"""Saddle clamp of sheet metal for a pipe of 22 mm, 1.5 thick, bent four times."""

from math import cos, pi, sin

import exact
import heartwood as hw

# Half of the section: the foot, a bend of radius 2 inside, and a quarter of the saddle.
R, T = 11, 1.5


def part():
    s = hw.Profile(hw.Frame.XZ).move_to(-32, 0).line_to(-R - T - 2, 0)
    s.arc_to((-R - T - 2, 2 + T), (-R, 2 + T)).line_to(-R, 8)
    s.arc_through((0, 8 + R), (R, 8)).line_to(R, 2 + T).arc_to((R + T + 2, 2 + T), (R + T + 2, 0))
    s.line_to(32, 0).line_to(32, T).line_to(R + T + 2, T)
    s.arc_to((R + T + 2, 2 + T), (R + T, 2 + T), clockwise=True).line_to(R + T, 8)
    s.arc_through((0, 8 + R + T), (-R - T, 8)).line_to(-R - T, 2 + T)
    s.arc_to((-R - T - 2, 2 + T), (-R - T - 2, T), clockwise=True).line_to(-32, T).close()
    holes = [hw.cylinder(2.6, T, at=(x, -10, 0)) for x in (-24, 24)]
    return hw.extrude(s, 20).subtract(holes)


VOLUME = 20 * (
    2 * T * (32 - R - T - 2) + 2 * pi / 4 * ((2 + T) ** 2 - 2**2)
    + 2 * T * (8 - 2 - T) + pi / 2 * ((R + T) ** 2 - R**2)
) - 2 * pi * 2.6**2 * T

if __name__ == "__main__":
    exact.check(part(), VOLUME)
