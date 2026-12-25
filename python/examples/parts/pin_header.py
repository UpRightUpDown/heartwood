"""Pin header 2 x 8 with a pitch of 2.54: one block and 16 square pins with pointed ends."""

from math import tan

import exact
import heartwood as hw


def part() -> hw.Body:
    corners = [(-1.27, -0.77)]
    for i in range(8):
        x = 2.54 * i
        corners += [(x - 0.77, -1.27), (x + 0.77, -1.27), (x + 1.27, -0.77)]
    corners += [(x, 2.54 - y) for x, y in reversed(corners)]
    tip = hw.extrude(hw.Profile().rectangle((-0.32, -0.32), (0.32, 0.32)), 0.5, draft=0.4)
    pin = hw.block(0.64, 0.64, 11, at=(-0.32, -0.32, -3))
    pin += [tip.translate(0, 0, 8), tip.mirror((0, 0, 1)).translate(0, 0, -3)]
    return hw.extrude(hw.Profile().polygon(corners), 2.54) + pin.grid_pattern((8, 2), (2.54, 2.54))


WIDE, NARROW = 0.64, 0.64 - 2 * 0.5 * tan(0.4)
TIP = 0.5 / 3 * (WIDE**2 + WIDE * NARROW + NARROW**2)
VOLUME = (
    2.54 * (8 * 2.54 * 5.08 - 32 * 0.5**2 / 2)
    + 16 * (0.64**2 * (11 - 2.54) + 2 * TIP)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
