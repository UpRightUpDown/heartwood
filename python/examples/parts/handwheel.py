"""Handwheel, 200 across, with a round rim and three round spokes."""

from math import pi, sqrt

import exact
import heartwood as hw

RIM, TUBE, HUB, SPOKE = 90, 10, 20, 6


def part() -> hw.Body:
    spoke = hw.cylinder(SPOKE, RIM, at=hw.Frame.YZ)
    hub = hw.cylinder(HUB, 40, at=(0, 0, -20))
    return (hub + [*spoke.round_pattern(3), hw.torus(RIM, TUBE)]).hole((0, 0), 16)


def length(z: float) -> float:
    """What a spoke adds between the hub and the rim, at a height."""
    half, near = exact.root(SPOKE**2 - z * z), RIM - sqrt(TUBE**2 - z * z)
    return exact.strip(near, 2 * half) - exact.strip(HUB, 2 * half) if half else 0.0


VOLUME = (
    2 * pi**2 * RIM * TUBE**2 + pi * (HUB**2 - 8**2) * 40
    + 3 * exact.integral(length, -SPOKE, SPOKE)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
