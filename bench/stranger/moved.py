"""Builds the parts again with every boolean carried out elsewhere: turned by odd angles,
far from the origin, and with the tools in reverse order.

    python bench/stranger/moved.py
"""

import sys
from pathlib import Path

import heartwood as hw

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python/examples/parts"))
import run

Body = hw.Body
PLAIN = {n: getattr(Body, n) for n in ("subtract", "union", "intersect")}


def flat(bodies):
    return [b for x in bodies for b in (flat(x) if isinstance(x, (list, tuple)) else [x])]


def use(angle, shift, backwards):
    """Lets the booleans of the package work on moved copies of their inputs."""
    axis = (1, 2, 3)

    def there(body):
        return body.rotate(angle, axis).translate(*shift) if angle or any(shift) else body

    def back(body):
        if not angle and not any(shift):
            return body
        return body.translate(*(-s for s in shift)).rotate(-angle, axis)

    def order(tools):
        tools = [there(t) for t in flat(tools)]
        return tools[::-1] if backwards else tools

    def subtract(self, *tools):
        return back(PLAIN["subtract"](there(self), order(tools)))

    def union(self, *others):
        first, *rest = order([self, *others])
        return back(PLAIN["union"](first, rest))

    def intersect(self, other):
        first, second = order([self, other])
        return back(PLAIN["intersect"](first, second))

    Body.subtract = subtract
    Body.union = union
    Body.intersect = intersect
    Body.__sub__ = lambda a, b: subtract(a, b)
    Body.__add__ = lambda a, b: union(a, b)
    Body.__and__ = lambda a, b: intersect(a, b)
    hw.union = lambda *bodies: union(*flat(bodies))


CASES = {
    "backwards": (0, (0, 0, 0), True),
    "turned": (0.7, (0, 0, 0), False),
    "turned, 10 m away": (2.1, (1e4, -3e3, 5e3), False),
    "turned, 1 km away, backwards": (-1.3, (1e6, 2e5, -4e5), True),
}

for case, setting in CASES.items():
    use(*setting)
    failed, worst = [], 0.0
    for name in run.NAMES:
        module = __import__(name)
        try:
            part = module.part()
            parts = part if isinstance(part, list) else [part]
            for body in parts:
                body.check()
                body.audit()
            off = abs(sum(b.volume for b in parts) / module.VOLUME - 1)
            if name != "compression_spring":
                worst = max(worst, off)
            if off > max(1e-9, getattr(module, "TOLERANCE", 0)) and setting[1][0] < 1e5 or off > 1e-6:
                failed.append(f"{name}: the volume is off by {off:.1e}")
        except hw.HeartwoodError as error:
            failed.append(f"{name}: {type(error).__name__}: {error}")
    print(f"{case}: {len(run.NAMES) - len(failed)} right, volumes within {worst:.1e}")
    for line in failed:
        print("   ", line)
