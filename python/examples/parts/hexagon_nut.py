"""Hexagon nut ISO 4032, M12, with the hole for the thread."""

import exact
import heartwood as hw

HOLE = [(0, 0), (6.5, 0), (5.1, 1.4), (5.1, 9.4), (6.5, 10.8), (0, 10.8)]


def part() -> hw.Body:
    wide = 8.5 + 10.8 * 3**0.5
    nut = hw.extrude(hw.Profile().regular_polygon((0, 0), 6, across_flats=18), 10.8)
    nut &= [hw.cone(wide, 8.5, 10.8), hw.cone(8.5, wide, 10.8)]
    return nut - hw.revolve(hw.Profile(hw.Frame.XZ).polygon(HOLE), (0, 0, 1))


VOLUME = exact.hexagon(18) * 10.8 - 2 * exact.hexagon_chamfer(18, 17) - exact.turned(HOLE)

if __name__ == "__main__":
    exact.check(part(), VOLUME)
