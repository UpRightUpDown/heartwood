"""V-belt pulley ISO 4183 with three SPA grooves, 125 pitch diameter, bore 28 with a
keyway DIN 6885."""

from math import pi, radians, tan

import exact
import heartwood as hw

LEAN = tan(radians(19))
TOP, BOTTOM = 5.5 + 2.75 * LEAN, 5.5 - 8.75 * LEAN

SECTION: list[tuple[float, float]] = [(0, 0), (65.25, 0)]
for middle in (10, 25, 40):
    SECTION += [
        (65.25, middle - TOP), (53.75, middle - BOTTOM), (53.75, middle + BOTTOM), (65.25, middle + TOP),
    ]
SECTION += [(65.25, 50), (46, 50), (46, 32), (25, 32), (25, 50), (0, 50)]


def part() -> hw.Body:
    wheel = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SECTION), (0, 0, 1))
    return wheel - (hw.cylinder(14, 50) + hw.block(8, 17.3, 50, at=(-4, 0, 0)))


VOLUME = exact.turned(SECTION) - 50 * (pi * 14**2 + 8 * 17.3 - exact.strip(14, 8))

if __name__ == "__main__":
    exact.check(part(), VOLUME)
