"""Links of a roller chain 08B-1, pitch 12.7: one inner and one outer link."""

from math import pi

import exact
import heartwood as hw

PITCH = 12.7


def plate(x: float, z: float, thick: float, hole: float) -> hw.Body:
    """A plate whose waist is cut with two arcs."""
    half, waist = 5.6, 4.2
    s = hw.Profile((x, 0, z)).move_to(0, -half).arc_through((PITCH / 2, -waist), (PITCH, -half))
    s.arc_to((PITCH, half), radius=half).arc_through((PITCH / 2, waist), (0, half))
    s.arc_to((0, -half), radius=half).close().circle((0, 0), hole).circle((PITCH, 0), hole)
    return hw.extrude(s, thick)


def part() -> list[hw.Body]:
    step = PITCH, 0, 0
    outer = hw.union(
        plate(0, 5.8, 1.5, 2.225), plate(0, -7.3, 1.5, 2.225),
        hw.cylinder(2.225, 17, at=(0, 0, -8.5)).linear_pattern(2, step),
    )
    bushes = hw.tube(3, 2.25, 11.4, at=(PITCH, 0, -5.7)).linear_pattern(2, step)
    inner = hw.union(plate(PITCH, 4.1, 1.6, 3), plate(PITCH, -5.7, 1.6, 3), bushes)
    return [outer, inner, *hw.tube(4.25, 3.05, 7.7, at=(PITCH, 0, -3.85)).linear_pattern(2, step)]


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
