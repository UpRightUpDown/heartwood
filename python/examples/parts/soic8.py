"""SOIC-8 package, JEDEC MS-012 AA, with bent leads and a mark for pin 1."""

from math import pi

import exact
import heartwood as hw


def part() -> hw.Body:
    # The section of a lead, 0.2 thick, from the body down to the foot. The third number is
    # the radius of a bend.
    section = [
        (1.95, 0.975), (2.4, 0.975, 0.25), (2.4, 0.2, 0.2), (3, 0.2),
        (3, 0), (2.2, 0, 0.4), (2.2, 0.775, 0.05), (1.95, 0.775),
    ]
    lead = hw.extrude(hw.Profile(hw.Frame.XZ.at(0, -1.7, 0)).polygon(section), 0.41)
    leads = lead.linear_pattern(4, (0, 1.27, 0))
    body = hw.block(3.9, 4.9, 1.5, at=(-1.95, -2.45, 0.15)).hole((-1.3, -1.8), 0.6, depth=0.1)
    return body + [leads, [one.mirror((1, 0, 0)) for one in leads]]


LEAD = 0.2 * 0.2 + pi / 4 * (0.25**2 - 0.05**2) + 0.2 * 0.325 + pi / 4 * (0.4**2 - 0.2**2) + 0.4 * 0.2
VOLUME = 3.9 * 4.9 * 1.5 - pi * 0.3**2 * 0.1 + 8 * 0.41 * LEAD

if __name__ == "__main__":
    exact.check(part(), VOLUME)
