"""Split bearing housing for a bearing 6204: the lower half and the cap."""

from math import pi

import exact
import heartwood as hw


def part() -> list[hw.Body]:
    outline = hw.Profile(hw.Frame.XZ.at(0, 40, 0)).move_to(-80, 0).line_to(80, 0).line_to(80, 15)
    outline.line_to(40, 15).line_to(40, 45).arc_to((-40, 45), radius=40).line_to(-40, 15)
    foot = hw.extrude(hw.Profile().slot((-4, 20), (4, 20), width=11), 15)
    seat = hw.Frame.XZ.at(0, 0, 45)
    whole = hw.extrude(outline.line_to(-80, 15).close(), 40) - foot.at_points([(-62, 0), (62, 0)])
    whole -= [hw.cylinder(23.5, 14, at=seat.at(0, 27, 45)), hw.cylinder(14, 40, at=seat.at(0, 40, 45))]
    whole = whole.hole([(-31, 20, 90), (31, 20, 90)], 9, counterbore=(15, 35))
    return list(whole.split(0, 0, 45))


VOLUME = (
    40 * (160 * 15 + 80 * 30 + pi * 40**2 / 2)
    - pi * (23.5**2 * 14 + 14**2 * 26)
    - 2 * (pi * 4.5**2 * 55 + exact.disc_under(7.5, 40, 31) - pi * 7.5**2 * 10)
    - 2 * 15 * (pi * 5.5**2 + 8 * 11)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
