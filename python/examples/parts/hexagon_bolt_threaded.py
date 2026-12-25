"""Hexagon head screw ISO 4017, M10 x 40. The package has no helix, so the thread is
a row of rings with the section of the ISO thread."""

from math import pi, tan

import exact
import heartwood as hw

PITCH, DEPTH = 1.5, 0.92
FLANK = DEPTH * tan(pi / 6)

SHANK: list[tuple[float, float]] = [(0, 0), (4.08, 0), (5, 0.92)]
for i in range(24):
    z = 1.6 + i * PITCH
    root = PITCH * 7 / 8 - 2 * FLANK
    SHANK += [(5, z), (4.08, z + FLANK), (4.08, z + FLANK + root), (5, z + PITCH * 7 / 8)]
SHANK += [(5, 40), (0, 40)]


def part() -> hw.Body:
    head = hw.extrude(hw.Profile((0, 0, 40)).regular_polygon((0, 0), 6, across_flats=16), 6.4)
    head &= hw.cone(7.6 + 6.4 * 3**0.5, 7.6, 6.4, at=(0, 0, 40))
    return head + hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SHANK), (0, 0, 1))


VOLUME = exact.hexagon(16) * 6.4 - exact.hexagon_chamfer(16, 15.2) + exact.turned(SHANK)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
