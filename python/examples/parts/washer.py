"""Plain washer ISO 7089 for M12."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    return hw.tube(outer_diameter=24, inner_diameter=13, height=2.5)


VOLUME = pi * (12**2 - 6.5**2) * 2.5

if __name__ == "__main__":
    exact.check(part(), VOLUME)
