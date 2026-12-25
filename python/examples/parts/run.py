"""Builds every part in this directory and checks it against its exact volume.

    python python/examples/parts/run.py            all parts
    python python/examples/parts/run.py washer     one part
    python python/examples/parts/run.py --save out all parts, as STEP files in a directory
"""

from __future__ import annotations

import importlib
import sys
from pathlib import Path

import heartwood as hw

HERE = Path(__file__).resolve().parent
NAMES = sorted(p.stem for p in HERE.glob("*.py") if p.stem not in ("exact", "involute", "run"))


def build(name: str) -> list[hw.Body]:
    """The bodies of a part and its exact volume. The part has passed its check."""
    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    module, exact = importlib.import_module(name), importlib.import_module("exact")
    part = module.part()
    exact.check(part, module.VOLUME, getattr(module, "TOLERANCE", 1e-9))
    return part if isinstance(part, list) else [part]


if __name__ == "__main__":
    names, place = sys.argv[1:], None
    if names[:1] == ["--save"]:
        place = Path(names[1])
        place.mkdir(parents=True, exist_ok=True)
        names = names[2:]
    for name in names or NAMES:
        print(f"{name:26}", end="", flush=True)
        bodies = build(name)
        if place:
            hw.save(place / f"{name}.step", bodies, name=name)
