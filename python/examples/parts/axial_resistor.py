"""Resistor for a quarter of a watt, DIN 0207, with leads bent down for a pitch of 10."""

from math import pi

import exact
import heartwood as hw

R = 0.5**0.5 * 0.6
BODY: exact.Outline = [
    (0, -3.25), (0.65, -3.25), ((0.65 + R, -2.65 - R), (1.25, -2.65)), (1.25, -1.9), (1.05, -1.6),
    (1.05, 1.6), (1.25, 1.9), (1.25, 2.65), ((0.65 + R, 2.65 + R), (0.65, 3.25)), (0, 3.25),
]


def part() -> hw.Body:
    half = [(-3.25, 1.25, 0.6), (-1.9, 1.25), (-1.6, 1.05), (1.6, 1.05), (1.9, 1.25), (3.25, 1.25, 0.6)]
    outline = hw.Profile(hw.Frame.XZ).polygon([(-3.25, 0), *half, (3.25, 0)])
    bend = hw.Path.through([(3.25, 0, 0), (5, 0, 0), (5, 0, -6)], radius=1)
    wire = hw.pipe(hw.Profile(bend.start_frame).circle((0, 0), diameter=0.6), bend)
    return hw.revolve(outline, (1, 0, 0)) + [wire, wire.mirror((1, 0, 0))]


VOLUME = exact.turned(BODY) + 2 * pi * 0.3**2 * (0.75 + pi / 2 + 5)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
