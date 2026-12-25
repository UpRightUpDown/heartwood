"""Hexagon head bolt ISO 4014, M12 x 60, without the thread."""

import exact
import heartwood as hw

SHANK = [(0, 0), (5, 0), (6, 1), (6, 60), (8.3, 60), (8.3, 60.6), (0, 60.6)]


def part() -> hw.Body:
    head = hw.extrude(hw.Profile((0, 0, 60.6)).regular_polygon((0, 0), 6, across_flats=18), 6.9)
    head &= hw.cone(8.5 + 7.5 * 3**0.5, 8.5, 7.5, at=(0, 0, 60))
    return head + hw.revolve(hw.Profile(hw.Frame.XZ).polygon(SHANK), (0, 0, 1))


VOLUME = exact.hexagon(18) * 6.9 - exact.hexagon_chamfer(18, 17) + exact.turned(SHANK)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
