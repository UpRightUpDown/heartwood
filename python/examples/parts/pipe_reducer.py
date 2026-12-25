"""Concentric pipe reducer, 88.9 x 3.2 to 60.3 x 2.9, 90 long, with round shoulders."""

from math import cos, pi, sin, tan

import exact
import heartwood as hw


def outline(large: float, small: float) -> exact.Outline:
    """From the large end to the small end, with two arcs of radius 40 and a cone of
    30 degrees between them."""
    a, up = pi / 6, (large - small - 80 * (1 - cos(pi / 6))) * 3**0.5
    x1, z1 = large - 40 * (1 - cos(a)), 15 + 40 * sin(a)
    x2, z2 = small + 40 * (1 - cos(a)), z1 + up
    middle = 40 * (1 - cos(a / 2)), 40 * sin(a / 2)
    return [
        (large, 0), (large, 15), ((large - middle[0], 15 + middle[1]), (x1, z1)), (x2, z2),
        ((small + middle[0], z2 + 40 * sin(a) - middle[1]), (small, z2 + 40 * sin(a))), (small, 90),
    ]


OUTSIDE, INSIDE = outline(44.45, 30.15), outline(41.25, 27.25)


def solid(large: float, small: float) -> hw.Body:
    low = 15 + 40 * tan(pi / 12)
    high = low + (large - small) * 3**0.5
    corners = [(0, 0), (large, 0), (large, low, 40), (small, high, 40), (small, 90), (0, 90)]
    return hw.revolve(hw.Profile(hw.Frame.XZ).polygon(corners), (0, 0, 1))


def part() -> hw.Body:
    return solid(44.45, 30.15) - solid(41.25, 27.25)


VOLUME = exact.turned([(0, 0), *OUTSIDE, (0, 90)]) - exact.turned([(0, 0), *INSIDE, (0, 90)])

if __name__ == "__main__":
    exact.check(part(), VOLUME)
