"""The outline of a gear with involute teeth, drawn with arcs. The package had no
splines when this was written. Three arcs for each flank stay within 0.2 micrometres of
the involute for the gears here."""

from math import acos, cos, pi, radians, sin, tan

import exact
import heartwood as hw


def outline(
    module: float, teeth: int, tip: float, root: float, pressure: float = radians(20), arcs: int = 3
) -> exact.Outline:
    """Points and pairs of points as in `exact`, once around. `tip` and `root` are
    radii. Below the base circle the flank is a straight line to the root."""
    base = module * teeth / 2 * cos(pressure)
    half = pi / 2 / teeth + tan(pressure) - pressure  # half the angle of a tooth at its base

    def flank(radius: float) -> float:
        a = acos(min(base / radius, 1))
        return half - (tan(a) - a)

    def at(radius: float, angle: float) -> tuple[float, float]:
        return radius * cos(angle), radius * sin(angle)

    low = max(base, root)
    # Even steps of the rolling angle.
    a, b = tan(acos(min(base / low, 1))), tan(acos(base / tip))
    radii = [base * (1 + (a + (b - a) * i / (2 * arcs)) ** 2) ** 0.5 for i in range(2 * arcs + 1)]
    steps: exact.Outline = []
    for i in range(teeth):
        middle = 2 * pi * i / teeth
        up = [at(r, middle - flank(r)) for r in radii]
        down = [at(r, middle + flank(r)) for r in reversed(radii)]
        between = middle - pi / teeth
        foot = at(root, middle - flank(low))
        steps.append((at(root, between), foot))
        if root < low:
            steps.append(up[0])
        steps += [(up[k], up[k + 1]) for k in range(1, 2 * arcs, 2)]
        steps.append((at(tip, middle), down[0]))
        steps += [(down[k], down[k + 1]) for k in range(1, 2 * arcs, 2)]
        if root < low:
            steps.append(at(root, middle + flank(low)))
    return steps


def draw(profile: hw.Profile, steps: exact.Outline) -> hw.Profile:
    last = steps[-1]
    profile.move_to(*(last[1] if isinstance(last[0], tuple) else last))
    for step in steps:
        if isinstance(step[0], tuple):
            profile.arc_through(*step)
        else:
            profile.line_to(*step)
    return profile.close()
