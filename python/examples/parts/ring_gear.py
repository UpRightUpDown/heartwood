"""Ring gear with 48 teeth inside, module 1.5, as in a planetary gearbox."""

from math import pi

import exact
import heartwood as hw
import involute

GAPS = involute.outline(module=1.5, teeth=48, tip=37.8, root=34.5)


def part():
    ring = hw.extrude(involute.draw(hw.Profile().circle((0, 0), 48), GAPS), 15)
    return ring.subtract(hw.cylinder(2.75, 15, at=(43, 0, 0)).round_pattern(6))


VOLUME = 15 * (pi * 48**2 - exact.area(GAPS) - 6 * pi * 2.75**2)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
