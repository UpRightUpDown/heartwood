"""Eye bolt DIN 580, M12, with a collar. The shank has no thread."""

from math import pi, sqrt

import exact
import heartwood as hw

RING, TUBE, NECK, UP = 21, 6, 5.5, 34


def part() -> hw.Body:
    ring = hw.torus(RING, TUBE, at=hw.Frame.XZ.at((0, 0, UP)))
    neck = hw.cylinder(NECK, UP - RING, at=(0, 0, 0))
    collar = hw.cone(15, 11, 5)
    return ring.union(neck, collar, hw.cylinder(6, 20.5, at=(0, 0, -20.5)))


def above(y: float) -> float:
    """The section of the neck at y between the collar and the ring."""
    half, out = exact.root(NECK**2 - y * y), RING + sqrt(TUBE**2 - y * y)
    return 2 * half * (UP - 5) - exact.strip(out, 2 * half) if half else 0.0


VOLUME = (
    2 * pi**2 * RING * TUBE**2 + pi * 5 / 3 * (15**2 + 15 * 11 + 11**2)
    + pi * 6**2 * 20.5 + exact.integral(above, -NECK, NECK)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
