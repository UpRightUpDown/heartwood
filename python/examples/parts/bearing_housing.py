"""Split bearing housing for a bearing 6204: the lower half and the cap."""

from math import pi

import exact
import heartwood as hw


def part():
    across = hw.Frame.XZ.at((0, 40, 0))
    outline = hw.Profile(across).move_to(-80, 0).line_to(80, 0).line_to(80, 15).line_to(40, 15)
    outline.line_to(40, 45).arc_to((0, 45), (-40, 45)).line_to(-40, 15).line_to(-80, 15).close()
    housing = hw.extrude(outline, 40)
    screws = [hw.cylinder(4.5, 90, at=(x, 20, 0)) for x in (-31, 31)]
    heads = [hw.cylinder(7.5, 35, at=(x, 20, 55)) for x in (-31, 31)]
    feet = [
        hw.extrude(hw.Profile().slot((x - 4, 20), (x + 4, 20), 5.5), 15) for x in (-62, 62)
    ]
    seat = hw.cylinder(23.5, 14, at=hw.Frame.XZ.at((0, 27, 45)))
    bore = hw.cylinder(14, 40, at=hw.Frame.XZ.at((0, 40, 45)))
    whole = housing.subtract(screws, heads, feet, seat, bore)
    return list(whole.split((0, 0, 45)))


VOLUME = (
    40 * (160 * 15 + 80 * 30 + pi * 40**2 / 2)
    - pi * (23.5**2 * 14 + 14**2 * 26)
    - 2 * (pi * 4.5**2 * 55 + exact.disc_under(7.5, 40, 31) - pi * 7.5**2 * 10)
    - 2 * 15 * (pi * 5.5**2 + 8 * 11)
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
