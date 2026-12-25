"""Hexagon head screw ISO 4017, M10 x 40. The package has no helix, so the thread is
a row of rings with the section of the ISO thread."""

from math import cos, pi, sin, tan

import exact
import heartwood as hw

CORNERS = [(16 / 3**0.5 * cos(i * pi / 3), 16 / 3**0.5 * sin(i * pi / 3)) for i in range(6)]
PITCH, DEPTH = 1.5, 0.92
FLANK = DEPTH * tan(pi / 6)

SHANK = [(0, 0), (4.08, 0), (5, 0.92)]
for i in range(24):
    z = 1.6 + i * PITCH
    root = PITCH * 7 / 8 - 2 * FLANK
    SHANK += [(5, z), (4.08, z + FLANK), (4.08, z + FLANK + root), (5, z + PITCH * 7 / 8)]
SHANK += [(5, 40), (0, 40)]


def part():
    head = hw.prism(CORNERS, 6.4, at=(0, 0, 40))
    head &= hw.cone(7.6 + 6.4 * 3**0.5, 7.6, 6.4, at=(0, 0, 40))
    return head + hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SHANK), (0, 0, 1))


VOLUME = exact.hexagon(16) * 6.4 - exact.hexagon_chamfer(16, 15.2) + exact.turned(SHANK)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
