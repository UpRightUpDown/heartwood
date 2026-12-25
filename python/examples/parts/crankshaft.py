"""Crankshaft for four cylinders, stroke 70, with counterweights."""

from math import pi, sqrt

import exact
import heartwood as hw

# One web in the plane across the shaft: a round end over the pin, straight sides, and
# a counterweight on the other side of the shaft.
WEB: exact.Outline = [
    (-24, 0), (-52, -10), ((0, -52.95), (52, -10)), (24, 0), (24, 35), ((0, 59), (-24, 35)),
]


def web(z: float, side: int) -> hw.Body:
    profile = hw.Profile((0, 0, z)).move_to(-24 * side, 35 * side)
    for step in WEB:
        if isinstance(step[0], tuple):
            (a, b), (x, y) = step
            profile.arc_through((a * side, b * side), (x * side, y * side))
        else:
            profile.line_to(step[0] * side, step[1] * side)
    return hw.extrude(profile.close(), 12)


def part() -> hw.Body:
    pieces, z = [hw.cylinder(25, 28)], 28
    for side in (1, -1, -1, 1):
        pieces += [web(z, side), hw.cylinder(22, 26, at=(0, 35 * side, z + 12)), web(z + 38, side)]
        pieces.append(hw.cylinder(25, 28, at=(0, 0, z + 50)))
        z += 78
    return hw.union(pieces)


VOLUME = pi * (25**2 * 28 * 5 + 22**2 * 26 * 4) + 8 * 12 * exact.area(WEB)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
