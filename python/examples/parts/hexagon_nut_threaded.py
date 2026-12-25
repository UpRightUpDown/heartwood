"""Hexagon nut ISO 4032, M10. The thread is a row of rings, for lack of a helix."""

from math import cos, pi, sin, tan

import exact
import heartwood as hw

CORNERS = [(16 / 3**0.5 * cos(i * pi / 3), 16 / 3**0.5 * sin(i * pi / 3)) for i in range(6)]
PITCH, DEPTH = 1.5, 0.812
FLANK = DEPTH * tan(pi / 6)

HOLE = [(0, 0), (5.4, 0), (4.188, 1.212)]
for i in range(4):
    z = 1.3 + i * PITCH
    HOLE += [(4.188, z), (5, z + FLANK), (5, z + FLANK + PITCH / 8), (4.188, z + 2 * FLANK + PITCH / 8)]
HOLE += [(4.188, 7.188), (5.4, 8.4), (0, 8.4)]


def part():
    wide = 7.6 + 8.4 * 3**0.5
    nut = hw.prism(CORNERS, 8.4) & hw.cone(wide, 7.6, 8.4) & hw.cone(7.6, wide, 8.4)
    return nut - hw.revolve(hw.Profile(hw.Frame.XZ).polygon(HOLE), (0, 0, 1))


VOLUME = exact.hexagon(16) * 8.4 - 2 * exact.hexagon_chamfer(16, 15.2) - exact.turned(HOLE)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
