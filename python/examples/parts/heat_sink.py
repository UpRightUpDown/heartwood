"""Extruded heat sink, 100 x 75 x 40, with 16 fins and four holes."""

from math import pi

import exact
import heartwood as hw


def part():
    outline = [(100, 0), (0, 0)]
    for i in range(16):
        x = i * 6.55
        outline += [(x, 8), (x, 40), (x + 1.75, 40), (x + 1.75, 8)]
    # The first and the last fin stand at the sides.
    outline = [p for p in outline if p not in ((0, 8), (100, 8))]
    bar = hw.extrude(hw.Profile(hw.Frame.XZ).polygon(outline), -75)
    holes = [hw.cylinder(1.7, 8, at=(x, y, 0)) for x in (17.3, 82.8) for y in (10, 65)]
    return bar.subtract(holes)


VOLUME = 75 * (100 * 8 + 16 * 1.75 * 32) - 4 * pi * 1.7**2 * 8

if __name__ == "__main__":
    exact.check(part(), VOLUME)
