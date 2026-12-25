"""Hose barb for a hose of 10 mm with a hexagon and a stub for a G 1/4 thread."""

from math import pi

import exact
import heartwood as hw

BARB = [(3.5, 20), (4.6, 20)]
for i in range(4):
    BARB += [(4.6, 22 + 5 * i), (5.6, 22 + 5 * i), (4.6, 27 + 5 * i)]
BARB += [(4.6, 43), (3.5, 43)]
BARB = [p for i, p in enumerate(BARB) if p != BARB[i - 1]]
STUB = [(3.5, 0), (5.6, 0), (6.6, 1), (6.6, 11), (5.6, 11), (5.6, 13), (3.5, 13)]


def part() -> hw.Body:
    nut = hw.Profile((0, 0, 13)).regular_polygon((0, 0), 6, across_flats=17).circle((0, 0), 3.5)
    turned = [hw.revolve(hw.Profile(hw.Frame.XZ).polygon(p), (0, 0, 1)) for p in (BARB, STUB)]
    return hw.extrude(nut, 7) + turned


VOLUME = exact.hexagon(17) * 7 - pi * 3.5**2 * 7 + exact.turned(BARB) + exact.turned(STUB)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
