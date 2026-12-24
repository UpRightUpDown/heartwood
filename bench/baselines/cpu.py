"""Processor time of OCCT per call, on one thread, for the cases C19, C21 and C22.

Usage: python cpu.py distances | sections

Each case runs until it has used two seconds of processor time. The clock of Windows for this counts in
steps of 16 ms, so only the sum over many calls means something.
"""
import json, os, sys, time
from occt import *


def cpu(name, setup, op):
    op(setup())
    n = used = 0
    while used < 2 and n < 2000:
        inputs = [setup() for _ in range(max(1, n // 4))]
        t = time.process_time()
        for x in inputs: op(x)
        used += time.process_time() - t
        n += len(inputs)
    print(f"{name:26s} {used / n * 1e3:10.3f} ms  n={n}", flush=True)


def distances():
    for name, make in distance_pairs().items():
        a, b = make()
        cpu("C19/" + name, lambda: None, lambda _: dist(a, b))
    pairs = [p for p in json.load(open(os.path.join(HERE, "pairs.json"))) if not p["lattice"]]
    pairs = [(fuzz_solid(p["a"]), moved(fuzz_solid(p["b"]), (12, 0, 0))) for p in pairs]
    cpu("C19/random", lambda: None, lambda _: [dist(a, b) for a, b in pairs])


def planes():
    for name, (make, o, n) in sections().items():
        s, plane = make(), gp_Pln(gp_Pnt(*o), gp_Dir(*n))
        face = BRepBuilderAPI_MakeFace(plane, -1000., 1000., -1000., 1000.).Face()
        def section(_): BRepAlgoAPI_Section(s, plane, False).Build()
        def split(x):
            p = BRepAlgoAPI_Splitter(); p.SetArguments(lst([x[0]])); p.SetTools(lst([x[1]])); p.Build()
        cpu("C21/" + name, lambda: None, section)
        cpu("C22/" + name, lambda: (copy(s), copy(face)), split)


if __name__ == "__main__":
    dict(distances=distances, sections=planes)[sys.argv[1]]()
