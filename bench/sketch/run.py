"""Regions of sketches and offsets with OpenCASCADE and Clipper2, on the inputs that the example
`bench_sketch` writes.

    cargo run --release -p heartwood --example bench_sketch -- DIR > heartwood.txt
    python bench/sketch/run.py DIR [NAME...]

Needs `cadquery-ocp` and `pyclipr`. Only the calls into the kernels are timed, without making the
curves. The time is the least of some runs, on one thread.
"""
import math, os, sys, time
from OCP import collections as col
from OCP.BOPAlgo import BOPAlgo_Tools
from OCP.BRep import BRep_Builder
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakeWire
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakeOffset
from OCP.GC import GC_MakeArcOfCircle
from OCP.Geom import Geom_BezierCurve
from OCP.GeomAbs import GeomAbs_Arc, GeomAbs_Intersection
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_ShapeEnum as TA
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS, TopoDS_Compound
from OCP.gp import gp_Ax2, gp_Circ, gp_Dir, gp_Pln, gp_Pnt
import numpy as np
import pyclipr

DISTANCES = {"ring-1000": [1, 5, -1, -5], "ring-10000": [1, -1, -5], "plate-400-holes": [0.5, -0.5, -1.45],
             "gear-120": [0.3, 2, -0.3, -2], "40-splines": [1, -1]}


def read(path):
    wires = [[]]
    for line in open(path):
        kind, *rest = line.split()
        if kind == "W":
            wires.append([])
        else:
            wires[-1].append((kind, [float(x) for x in rest]))
    return [w for w in wires if w]


def edge(kind, v):
    p = lambda k: gp_Pnt(v[2 * k], v[2 * k + 1], 0)
    if kind == "L": return BRepBuilderAPI_MakeEdge(p(0), p(1)).Edge()
    if kind == "C": return BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(p(0), gp_Dir(0, 0, 1)), v[2])).Edge()
    if kind == "A": return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(p(0), p(1), p(2)).Value()).Edge()
    n = len(v) // 2
    a = col.Array1_gp_Pnt(1, n)
    for k in range(n): a.SetValue(k + 1, p(k))
    return BRepBuilderAPI_MakeEdge(Geom_BezierCurve(a)).Edge()


def best(make, run, least=0.5):
    """The shortest time in milliseconds, with fresh inputs for every run."""
    start, low = time.perf_counter(), math.inf
    while True:
        given = make()
        t = time.perf_counter()
        out = run(given)
        low = min(low, time.perf_counter() - t)
        if time.perf_counter() - start > least: return low * 1e3, out


def count_area(shape, kind):
    n, e = 0, TopExp_Explorer(shape, kind)
    while e.More():
        n += 1
        e.Next()
    g = GProp_GProps()
    BRepGProp.SurfaceProperties_s(shape, g)
    return n, g.Mass()


def compound(edges):
    b, c = BRep_Builder(), TopoDS_Compound()
    b.MakeCompound(c)
    for e in edges: b.Add(c, e)
    return c


def occ_regions(curves):
    def run(c):
        wires, faces = TopoDS_Compound(), TopoDS_Compound()
        BRep_Builder().MakeCompound(wires)
        BRep_Builder().MakeCompound(faces)
        a = BOPAlgo_Tools.EdgesToWires_s(c, wires, False, 1e-8)
        b = BOPAlgo_Tools.WiresToFaces_s(wires, faces, 1e-8)
        return a, b, faces
    ms, (a, b, faces) = best(lambda: compound([edge(*c) for c in curves]), run)
    n, area = count_area(faces, TA.TopAbs_FACE)
    return ms, n, abs(area)


def occ_face(wires):
    made = []
    for w in wires:
        m = BRepBuilderAPI_MakeWire()
        for c in w: m.Add(edge(*c))
        made.append(m.Wire())
    f = BRepBuilderAPI_MakeFace(gp_Pln(), made[0], True)
    for w in made[1:]: f.Add(TopoDS.Wire(w.Reversed()))
    return f.Face()


def occ_offset(wires, d, corners):
    def run(face):
        o = BRepOffsetAPI_MakeOffset(face, corners)
        o.Perform(d)
        return o.Shape()
    ms, s = best(lambda: occ_face(wires), run)
    # Wires. Faces on them give the area.
    ws, e = [], TopExp_Explorer(s, TA.TopAbs_WIRE)
    while e.More():
        ws.append(TopoDS.Wire(e.Current()))
        e.Next()
    areas = []
    for w in ws:
        g = GProp_GProps()
        BRepGProp.SurfaceProperties_s(BRepBuilderAPI_MakeFace(gp_Pln(), w, True).Face(), g)
        areas.append(abs(g.Mass()))
    # Outer boundaries of these cases are larger than all of their holes together.
    return ms, len(ws), 2 * max(areas, default=0) - sum(areas) if len(wires) > 1 else sum(areas)


def points(w):
    return np.array([c[1][:2] for c in w])


def clip_offset(wires, d, join):
    pts = [points(w) for w in wires]
    def make():
        o = pyclipr.ClipperOffset()
        o.scaleFactor = 1_000_000
        o.arcTolerance = 1e-6 * o.scaleFactor
        o.miterLimit = 10.0
        for p in pts: o.addPath(p, join, pyclipr.EndType.Polygon)
        return o
    ms, out = best(make, lambda o: o.execute(d))
    area = lambda p: 0.5 * np.sum(p[:, 0] * np.roll(p[:, 1], -1) - p[:, 1] * np.roll(p[:, 0], -1))
    return ms, len(out), sum(area(np.asarray(p)) for p in out)


def clip_boolean(wires, kind):
    a = [points(w) for w in wires]
    b = [p + np.array([3.1, 2.3]) for p in a]
    def make():
        c = pyclipr.Clipper()
        c.scaleFactor = 1_000_000
        c.addPaths(a, pyclipr.Subject)
        c.addPaths(b, pyclipr.Clip)
        return c
    ms, out = best(make, lambda c: c.execute(kind, pyclipr.FillRule.NonZero))
    area = lambda p: 0.5 * np.sum(p[:, 0] * np.roll(p[:, 1], -1) - p[:, 1] * np.roll(p[:, 0], -1))
    return ms, len(out), sum(area(np.asarray(p)) for p in out)


def apart(name, run):
    """Runs one case in a process of its own, because some of them end in a crash."""
    sys.stdout.flush()
    child = os.fork()
    if child == 0:
        try:
            ms, n, area = run()
            print(f"{name}\t{ms:.3f}\t{n}\t{area:.9f}", flush=True)
        except Exception as e:
            print(f"{name}\tfailed: {type(e).__name__} {str(e)[:80]}", flush=True)
        os._exit(0)
    status = os.waitpid(child, 0)[1]
    if os.WIFSIGNALED(status): print(f"{name}\tcrashed with signal {os.WTERMSIG(status)}", flush=True)


def main():
    folder, names = sys.argv[1], sys.argv[2:]
    wanted = lambda n: not names or any(x in n for x in names)
    for f in sorted(os.listdir(folder)):
        name, kind = os.path.splitext(f)
        if not wanted(name): continue
        wires = read(os.path.join(folder, f))
        if kind == ".sketch":
            apart(f"{name}\tocct", lambda: occ_regions(wires[0]))
        elif kind == ".pair" and all(c[0] == "L" for w in wires for c in w):
            for how, k in (("union", pyclipr.ClipType.Union), ("intersection", pyclipr.ClipType.Intersection)):
                apart(f"{name}\t{how}\tclipper2", lambda: clip_boolean(wires, k))
        elif kind == ".profile":
            for d in DISTANCES[name]:
                for corner, how, join in (("round", GeomAbs_Arc, pyclipr.JoinType.Round),
                                          ("sharp", GeomAbs_Intersection, pyclipr.JoinType.Miter)):
                    apart(f"{name}\t{d}\t{corner}\tocct", lambda: occ_offset(wires, d, how))
                    if all(c[0] == "L" for w in wires for c in w):
                        apart(f"{name}\t{d}\t{corner}\tclipper2", lambda: clip_offset(wires, d, join))


main()
