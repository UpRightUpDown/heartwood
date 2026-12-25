"""Spur gear, module 2, 24 teeth, 20 wide, with a hub, a bore and a keyway."""

from math import pi

import exact
import heartwood as hw
import involute

TEETH = involute.outline(module=2, teeth=24, tip=26, root=21.5)


def part() -> hw.Body:
    wheel = hw.extrude(involute.draw(hw.Profile(), TEETH), 20)
    hub = hw.cylinder(15, 12, at=(0, 0, 20))
    return wheel + hub - hw.cylinder(8, 32) - hw.block(5, 10.3, 32, at=(-2.5, 0, 0))


VOLUME = (
    exact.area(TEETH) * 20 + pi * 15**2 * 12
    - 32 * (pi * 8**2 + 5 * 10.3 - exact.strip(8, 5))
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
