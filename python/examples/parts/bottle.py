"""Bottle of 0.5 litres with a wall of 0.4, an arched bottom and a collar at the neck."""

from math import asin, cos, sin

import exact
import heartwood as hw

R = 0.5**0.5
ARCH, HALF = 86.5, asin(26 / 86.5) / 2  # the arch of the bottom, a part of a ball
TOP = 4 - ARCH * (1 - cos(HALF))
OUTSIDE: exact.Outline = [
    (0, 4), ((ARCH * sin(HALF), TOP), (26, 0)), (28, 0), ((28 + 5 * R, 5 - 5 * R), (33, 5)), (33, 140),
    ((8 + 25 * R, 140 + 25 * R), (8 + 25 * 0.6, 140 + 25 * 0.8)), (13.5, 175), (13.5, 180),
    (16.5, 180), (16.5, 182), (13.5, 182), (13.5, 200),
]
W = 0.4
INSIDE: exact.Outline = [
    (0, 4 + W), ((ARCH * sin(HALF), TOP + W), (26, W)), (28, W),
    ((28 + (5 - W) * R, 5 - (5 - W) * R), (33 - W, 5)), (33 - W, 140),
    ((8 + (25 - W) * R, 140 + (25 - W) * R), (8 + (25 - W) * 0.6, 140 + (25 - W) * 0.8)),
    (13.5 - W, 175), (13.5 - W, 200),
]


def solid(wall: float) -> hw.Body:
    """The bottle filled up, or the room in it behind a wall of this thickness."""
    s = hw.Profile(hw.Frame.XZ).move_to(0, 200).line_to(0, 4 + wall)
    s.arc_to((26, wall), radius=ARCH, clockwise=True)
    s.line_to(33 - wall, wall, radius=5 - wall).line_to(33 - wall, 140)
    round_, neck = 25 - wall, 13.5 - wall
    s.arc_to((8 + round_ * 0.6, 140 + round_ * 0.8), radius=round_).line_to(neck, 175)
    return hw.revolve(s.line_to(neck, 200).close(), (0, 0, 1))


def part() -> hw.Body:
    collar = hw.cylinder(diameter=33, height=2, at=(0, 0, 180))
    return solid(0) + collar - solid(W)


VOLUME = exact.turned([(0, 200), *OUTSIDE]) - exact.turned([(0, 200), *INSIDE])

if __name__ == "__main__":
    exact.check(part(), VOLUME)
