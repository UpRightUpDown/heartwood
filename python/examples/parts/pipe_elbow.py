"""Pipe elbow EN 10253, 90 degrees, 60.3 x 2.9, long radius."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    path = hw.Path((0, 0, 0)).arc_through(
        (76 - 76 / 2**0.5, 0, 76 / 2**0.5), (76, 0, 76)
    )
    ring = hw.Profile(path.start_frame).circle((0, 0), 30.15).circle((0, 0), 27.25)
    return hw.pipe(ring, path)


VOLUME = pi * (30.15**2 - 27.25**2) * 76 * pi / 2

if __name__ == "__main__":
    exact.check(part(), VOLUME)
