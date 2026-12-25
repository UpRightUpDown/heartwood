"""Links of a roller chain 08B-1, pitch 12.7: one inner and one outer link."""

from math import pi

import exact
import heartwood as hw

PITCH = 12.7


def plate(x, z, thick, hole):
    """A plate whose waist is cut with two arcs."""
    half, waist = 5.6, 4.2
    s = hw.Profile((x, 0, z)).move_to(0, -half).arc_through((PITCH / 2, -waist), (PITCH, -half))
    s.arc_to((PITCH, 0), (PITCH, half)).arc_through((PITCH / 2, waist), (0, half))
    s.arc_to((0, 0), (0, -half)).close().circle((0, 0), hole).circle((PITCH, 0), hole)
    return hw.extrude(s, thick)


def part():
    outer = hw.union(
        plate(0, 5.8, 1.5, 2.225), plate(0, -7.3, 1.5, 2.225),
        [hw.cylinder(2.225, 17, at=(x, 0, -8.5)) for x in (0, PITCH)],
    )
    bushes = [
        hw.cylinder(3, 11.4, at=(x, 0, -5.7)) - hw.cylinder(2.25, 11.4, at=(x, 0, -5.7))
        for x in (PITCH, 2 * PITCH)
    ]
    inner = hw.union(plate(PITCH, 4.1, 1.6, 3), plate(PITCH, -5.7, 1.6, 3), bushes)
    rollers = [
        hw.cylinder(4.25, 7.7, at=(x, 0, -3.85)) - hw.cylinder(3.05, 7.7, at=(x, 0, -3.85))
        for x in (PITCH, 2 * PITCH)
    ]
    return [outer, inner, *rollers]


OUTLINE = exact.area([
    ((PITCH / 2, -4.2), (PITCH, -5.6)), ((PITCH + 5.6, 0), (PITCH, 5.6)),
    ((PITCH / 2, 4.2), (0, 5.6)), ((-5.6, 0), (0, -5.6)),
])
VOLUME = (
    2 * 1.5 * (OUTLINE - 2 * pi * 2.225**2) + 2 * pi * 2.225**2 * 17
    + 2 * 1.6 * (OUTLINE - 2 * pi * 3**2) + 2 * pi * (3**2 - 2.25**2) * 11.4
    + 2 * pi * (4.25**2 - 3.05**2) * 7.7
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
