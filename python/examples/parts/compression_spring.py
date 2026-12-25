"""Compression spring, wire 2, mean diameter 20, 8 turns with a pitch of 5. For lack of a
helix the wire follows arcs that meet without a kink, 24 for each turn. They stay so close
to the helix that the volume differs by 5e-7 of itself."""

from math import cos, hypot, pi, sin, sqrt

import exact
import heartwood as hw

R, PITCH, WIRE, TURNS, STEPS = 10, 5, 1, 8, 12


def at(t: float) -> hw.Vec3:
    return hw.Vec3(R * cos(t), R * sin(t), PITCH * t / (2 * pi))


def direction(t: float) -> hw.Vec3:
    return hw.Vec3(-R * sin(t), R * cos(t), PITCH / (2 * pi)).unit()


def joint(s: float, t: float) -> hw.Vec3:
    """Where two arcs meet that leave the helix at s and come back to it at t."""
    u, v, w = direction(s), direction(t), at(t) - at(s)
    a, b = 2 * (1 - u.dot(v)), w.dot(u + v)
    g = (sqrt(b * b + a * w.dot(w)) - b) / a
    return (at(s) + at(t) + g * (u - v)) / 2


def part() -> hw.Body:
    step = 2 * pi / STEPS
    first, chord = joint(0, step), joint(0, step) - at(0)
    # The first arc needs a point in its middle, the others follow from their tangent.
    up = (chord - direction(0) * chord.dot(direction(0))).unit()
    centre = at(0) + up * (chord.dot(chord) / (2 * chord.dot(up)))
    middle = ((at(0) - centre).unit() + (first - centre).unit()).unit()
    path = hw.Path(at(0)).arc_through(centre + middle * (at(0) - centre).length, first)
    path.tangent_arc_to(*at(step))
    for i in range(1, TURNS * STEPS):
        path.tangent_arc_to(*joint(i * step, (i + 1) * step)).tangent_arc_to(*at((i + 1) * step))
    return hw.pipe(hw.Profile(path.start_frame).circle((0, 0), WIRE), path)


TOLERANCE = 1e-6
VOLUME = pi * WIRE**2 * TURNS * hypot(2 * pi * R, PITCH)

if __name__ == "__main__":
    exact.check(part(), VOLUME, TOLERANCE)
