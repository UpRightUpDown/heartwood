"""Hose barb for a hose of 10 mm with a hexagon and a stub for a G 1/4 thread."""

from math import cos, pi, sin

import exact
import heartwood as hw

CORNERS = [(17 / 3**0.5 * cos(i * pi / 3), 17 / 3**0.5 * sin(i * pi / 3)) for i in range(6)]
BARB = [(3.5, 20), (4.6, 20)]
for i in range(4):
    BARB += [(4.6, 22 + 5 * i), (5.6, 22 + 5 * i), (4.6, 27 + 5 * i)]
BARB += [(4.6, 43), (3.5, 43)]
BARB = [p for i, p in enumerate(BARB) if p != BARB[i - 1]]
STUB = [(3.5, 0), (5.6, 0), (6.6, 1), (6.6, 11), (5.6, 11), (5.6, 13), (3.5, 13)]


def part():
    turned = [hw.revolve(hw.Profile(hw.Frame.XZ).polygon(p), (0, 0, 1)) for p in (BARB, STUB)]
    return hw.prism(CORNERS, 7, at=(0, 0, 13)).union(turned) - hw.cylinder(3.5, 7, at=(0, 0, 13))


VOLUME = exact.hexagon(17) * 7 - pi * 3.5**2 * 7 + exact.turned(BARB) + exact.turned(STUB)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
