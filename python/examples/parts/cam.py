"""Plate cam: a base circle of 40, a nose of 16, and tangents between them, with a hub."""

from math import acos, cos, pi, sin

import exact
import heartwood as hw

BASE, NOSE, LIFT = 20, 8, 30
A = acos((BASE - NOSE) / LIFT)  # where the tangents touch, seen from the line of centres
OUTLINE: exact.Outline = [
    (LIFT + NOSE * cos(A), -NOSE * sin(A)),
    ((LIFT + NOSE, 0), (LIFT + NOSE * cos(A), NOSE * sin(A))),
    (BASE * cos(A), BASE * sin(A)),
    ((-BASE, 0), (BASE * cos(A), -BASE * sin(A))),
]


def part() -> hw.Body:
    s = hw.Profile().move_to(BASE * cos(A), -BASE * sin(A)).line_to(*OUTLINE[0])
    s.arc_through(*OUTLINE[1]).line_to(*OUTLINE[2]).arc_through(*OUTLINE[3]).close()
    plate = hw.extrude(s, 12) + hw.cylinder(14, 25)
    return plate - hw.cylinder(8, 25) - hw.block(5, 10.3, 25, at=(-2.5, 0, 0))


VOLUME = (
    12 * exact.area(OUTLINE) + pi * 14**2 * 13
    - 25 * (pi * 8**2 + 5 * 10.3 - exact.strip(8, 5))
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
