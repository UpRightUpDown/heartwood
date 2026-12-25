"""Ring gear with 48 teeth inside, module 1.5, as in a planetary gearbox."""

from math import pi

import exact
import heartwood as hw
import involute

GAPS = involute.outline(module=1.5, teeth=48, tip=37.8, root=34.5)


def part() -> hw.Body:
    ring = hw.extrude(involute.draw(hw.Profile().circle((0, 0), diameter=96), GAPS), 15)
    return ring.hole(hw.round_points(6, diameter=86), 5.5)


VOLUME = 15 * (pi * 48**2 - exact.area(GAPS) - 6 * pi * 2.75**2)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
