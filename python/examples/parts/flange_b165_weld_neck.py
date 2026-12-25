"""Weld neck flange ASME B16.5, NPS 2, class 300, schedule 40."""

from math import pi

import exact
import heartwood as hw

SECTION = [
    (26.25, 0), (46.05, 0), (46.05, 2), (82.5, 2), (82.5, 22.4),
    (42, 22.4), (30.15, 60), (30.15, 70), (26.25, 70),
]


def part() -> hw.Body:
    ring = hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SECTION), (0, 0, 1))
    return ring.hole(hw.round_points(8, diameter=127, center=(0, 0, 22.4)), 19.1)


VOLUME = exact.turned(SECTION) - 8 * pi * 9.55**2 * 20.4

if __name__ == "__main__":
    exact.check(part(), VOLUME)
