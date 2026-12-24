"""SOIC-8 package, JEDEC MS-012 AA, with bent leads and a mark for pin 1."""

from math import pi

import exact
import heartwood as hw


def lead(y):
    """The section of a lead, 0.2 thick, from the body down to the foot."""
    s = hw.Profile(hw.Frame.XZ.at((0, y + 0.205, 0))).move_to(1.95, 0.975).line_to(2.15, 0.975)
    s.arc_to((2.15, 0.725), (2.4, 0.725), clockwise=True).line_to(2.4, 0.4)
    s.arc_to((2.6, 0.4), (2.6, 0.2)).line_to(3, 0.2).line_to(3, 0).line_to(2.6, 0)
    s.arc_to((2.6, 0.4), (2.2, 0.4), clockwise=True).line_to(2.2, 0.725)
    s.arc_to((2.15, 0.725), (2.15, 0.775)).line_to(1.95, 0.775).close()
    return hw.extrude(s, 0.41)


def part():
    body = hw.block(3.9, 4.9, 1.5, at=(-1.95, -2.45, 0.15)) - hw.cylinder(0.3, 0.1, at=(-1.3, -1.8, 1.55))
    leads = lead(-1.905).linear_pattern(4, (0, 1.27, 0))
    return body.union(leads, [one.mirror((1, 0, 0)) for one in leads])


LEAD = 0.2 * 0.2 + pi / 4 * (0.25**2 - 0.05**2) + 0.2 * 0.325 + pi / 4 * (0.4**2 - 0.2**2) + 0.4 * 0.2
VOLUME = 3.9 * 4.9 * 1.5 - pi * 0.3**2 * 0.1 + 8 * 0.41 * LEAD

if __name__ == "__main__":
    exact.check(part(), VOLUME)
