"""Compares the visible lines of Heartwood with those of OpenCASCADE, place by place.

    pip install cadquery-ocp numpy
    cargo build --release -p heartwood-cli
    python compare.py a.step b.step        prints a line for each view that differs

Each kernel draws from above and from the direction (-1, 1, -1). Then every visible line of one is
followed, and what lies more than 1 to 2 hundredths of the picture from all visible lines of the
other is added up. The three numbers are lengths over the size of the picture: visible lines that
only Heartwood has, visible ones that only OpenCASCADE has, and those of them that Heartwood does
not even have as hidden lines.
"""
import os, subprocess, sys, tempfile
from multiprocessing import Pool

import numpy as np

from occt import KINDS, VIEWS, load

PROGRAM = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../target/release/heartwood")


def occt(name, view):
    from OCP.BRepAdaptor import BRepAdaptor_Curve
    from OCP.BRepLib import BRepLib
    from OCP.HLRAlgo import HLRAlgo_Projector
    from OCP.HLRBRep import HLRBRep_Algo, HLRBRep_HLRToShape
    from OCP.TopAbs import TopAbs_ShapeEnum
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS
    from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
    edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge
    z, x = VIEWS[view]
    a = HLRBRep_Algo()
    a.Add(load(name), 0)
    a.Projector(HLRAlgo_Projector(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(*z), gp_Dir(*x))))
    a.Update()
    a.Hide()
    lines, out = HLRBRep_HLRToShape(a), []
    for kind in KINDS[:3]:
        c = getattr(lines, kind)()
        if c is None or c.IsNull():
            continue
        BRepLib.BuildCurves3d_s(c)
        e = TopExp_Explorer(c, TopAbs_ShapeEnum.TopAbs_EDGE)
        while e.More():
            q = BRepAdaptor_Curve(edge(e.Current()))
            f, l = q.FirstParameter(), q.LastParameter()
            points = [q.Value(f + (l - f) * i / 200) for i in range(201)]
            out.append(np.array([(p.X(), p.Y()) for p in points]))
            e.Next()
    return out


def heartwood(name, view):
    """The visible lines and the hidden ones, as chains of points."""
    with tempfile.TemporaryDirectory() as folder:
        file = os.path.join(folder, "a.dxf")
        subprocess.run([PROGRAM, "draw", name, file, "--view", view], check=True, capture_output=True)
        lines = [x.strip() for x in open(file)]
    things = []
    for code, value in zip(map(int, lines[::2]), lines[1::2]):
        if code == 0:
            things.append((value, {}))
        elif things:
            things[-1][1].setdefault(code, value)
    out, chain = ([], []), []
    for kind, d in things:
        g = lambda k: float(d[k])
        hidden = d.get(8, "").startswith("HIDDEN")
        if kind == "LINE":
            points = np.linspace([g(10), g(20)], [g(11), g(21)], 201)
        elif kind in ("ARC", "CIRCLE"):
            a, b = (g(50), g(51)) if kind == "ARC" else (0, 360)
            t = np.radians(np.linspace(a, b if b > a else b + 360, 401))
            points = np.c_[g(10) + g(40) * np.cos(t), g(20) + g(40) * np.sin(t)]
        elif kind == "POLYLINE":
            chain, layer = [], hidden
            continue
        elif kind == "VERTEX":
            chain.append((g(10), g(20)))
            continue
        elif kind == "SEQEND":
            p, hidden = np.array(chain), layer
            steps = [max(9, int(np.linalg.norm(b - a) / 0.1)) for a, b in zip(p, p[1:])]
            points = np.concatenate([np.linspace(a, b, n) for a, b, n in zip(p, p[1:], steps)])
        else:
            continue
        out[hidden].append(points)
    return out


def alone(lines, others, size):
    """How long the parts of lines are that have none of the others beside them."""
    cell = 0.008 * size
    number = lambda q: (q[:, 0] + (1 << 20)) * (1 << 22) + q[:, 1] + (1 << 20)
    place = lambda p: np.floor(p / cell).astype(np.int64)
    known = np.unique(place(np.concatenate(others)), axis=0)
    near = [number(known + np.array([i, j])) for i in (-1, 0, 1) for j in (-1, 0, 1)]
    near = np.unique(np.concatenate(near))
    far = [(~np.isin(number(place(p)), near)).mean() for p in lines]
    long = [np.linalg.norm(np.diff(p, axis=0), axis=1).sum() for p in lines]
    return float(np.dot(far, long)) / size


def one(job):
    name, view = job
    (seen, hidden), theirs = heartwood(name, view), occt(name, view)
    size = np.ptp(np.concatenate(seen), axis=0).max()
    return name, view, alone(seen, theirs, size), alone(theirs, seen, size), alone(theirs, seen + hidden, size)


if __name__ == "__main__":
    jobs = [(f, v) for f in sys.argv[1:] for v in VIEWS]
    with Pool(maxtasksperchild=4) as pool:
        for name, view, *off in pool.imap(one, jobs):
            if max(off) > 0.002:
                print(os.path.basename(name), view, *(f"{x:.4f}" for x in off), flush=True)
    print("compared", len(jobs), "views")
