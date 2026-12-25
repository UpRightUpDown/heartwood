"""Chip resistor 0603: the ceramic, its two metal ends and the glass on top."""

import exact
import heartwood as hw


def part() -> list[hw.Body]:
    ceramic = hw.block(1.5, 0.8, 0.41, at=(-0.75, -0.4, 0.02))
    end = hw.block(0.32, 0.8, 0.45, at=(-0.8, -0.4, 0)) - ceramic
    glass = hw.block(0.96, 0.7, 0.03, at=(-0.48, -0.35, 0.43))
    return [ceramic, end, end.mirror((1, 0, 0)), glass]


VOLUME = 1.5 * 0.8 * 0.41 + 2 * 0.8 * (0.32 * 0.45 - 0.27 * 0.41) + 0.96 * 0.7 * 0.03

if __name__ == "__main__":
    exact.check(part(), VOLUME)
