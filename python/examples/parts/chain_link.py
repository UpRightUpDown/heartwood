"""Link of a round steel chain DIN 766, 8 x 24 x 27.2."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    path = hw.Path((0, 9.6, 0)).line_to(24 - 11.2, 9.6, 0)
    path.arc_through((24 - 11.2 + 9.6, 0, 0), (24 - 11.2, -9.6, 0)).line_to(0, -9.6, 0)
    path.arc_through((-9.6, 0, 0), (0, 9.6, 0)).close()
    return hw.pipe(hw.Profile(path.start_frame).circle((0, 0), 4), path)


VOLUME = pi * 4**2 * (2 * 12.8 + 2 * pi * 9.6)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
