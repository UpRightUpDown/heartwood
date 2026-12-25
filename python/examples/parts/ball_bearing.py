"""Deep groove ball bearing 6204, 20 x 47 x 14, with 8 balls and a cage."""

from math import pi

import exact
import heartwood as hw

PITCH, BALL, GROOVE = 16.75, 3.969, 4.128


def race(bore: float, rim: float, shoulder: float, side: int) -> hw.Body:
    """A ring whose groove touches the balls. `side` is 1 when it lies outside them."""
    low = side * (PITCH + side * (BALL - GROOVE))
    half = (GROOVE**2 - (side * shoulder - low) ** 2) ** 0.5
    bottom = PITCH + side * BALL
    section = hw.Profile(hw.Frame.XZ).move_to(bore, -7).line_to(rim, -7)
    if side < 0:
        section.line_to(shoulder, -half).arc_through((bottom, 0), (shoulder, half))
        section.line_to(rim, 7).line_to(bore, 7).close()
    else:
        section.line_to(rim, 7).line_to(shoulder, 7).line_to(shoulder, half)
        section.arc_through((bottom, 0), (shoulder, -half)).close()
    return hw.revolve(section, (0, 0, 1))


def part() -> list[hw.Body]:
    inner, outer = race(10, 14.5, 14.5, -1), race(19, 23.5, 19, 1)
    pockets = hw.cylinder(4.1, 20, at=hw.Frame.YZ).round_pattern(8)
    cage = hw.tube(17.75, 15.75, 10, at=(0, 0, -5))
    balls = hw.sphere(BALL, at=(PITCH, 0, 0)).round_pattern(8)
    return [inner, outer, cage - pockets, *balls]


def groove(centre: float, start: float, end: float) -> float:
    return exact.integral(
        lambda r: 4 * pi * r * exact.root(GROOVE**2 - (r - centre) ** 2), start, end
    )


VOLUME = (
    pi * 14 * (14.5**2 - 10**2 + 23.5**2 - 19**2)
    - groove(PITCH - BALL + GROOVE, PITCH - BALL, 14.5)
    - groove(PITCH + BALL - GROOVE, 19, PITCH + BALL)
    + pi * 10 * (17.75**2 - 15.75**2)
    - 4 * (exact.crossing(4.1, 17.75) - exact.crossing(4.1, 15.75))
    + 8 * 4 / 3 * pi * BALL**3
)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
