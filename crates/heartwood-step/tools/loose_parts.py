"""Parts from OpenCASCADE, written with few decimals, and cuts through them.

The faces of such a file are a little off their edges. Every number of a file is
rounded, as programs do that write a fixed number of decimals. Directions get
three more, since an error in them grows with the size of the part.

    python loose_parts.py data DIR        makes the files in tests/data, and
                                          `loose.txt` with cuts through them
    python loose_parts.py cuts PROGRAM N  makes N cuts on every part with both
                                          kernels, and counts wrong results

PROGRAM is the example `step_cuts` of this crate, or several builds of it with
commas in between. What a cut takes away or adds is
compared with the same cut on the part with all its digits. It counts as wrong
when it is off by more than 0.01 mm3, plus the last digit of the file times 50 mm2
and times twice the area of what the part and the tool have in common: that much
the rounded faces explain. Needs the `cadquery-ocp` package from PyPI.
"""

import math
import os
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

from OCP.BRepAdaptor import BRepAdaptor_Curve
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakePolygon
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeWire, BRepBuilderAPI_Transform
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
from OCP.BRepPrimAPI import (
    BRepPrimAPI_MakeBox,
    BRepPrimAPI_MakeCone,
    BRepPrimAPI_MakeCylinder,
    BRepPrimAPI_MakeSphere,
)
from OCP.gp import gp_Ax1, gp_Ax2, gp_Circ, gp_Dir, gp_Pnt, gp_Trsf
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_ReturnStatus
from OCP.Interface import Interface_Static
from OCP.Message import Message
from OCP.STEPControl import STEPControl_Reader, STEPControl_Writer
from OCP.STEPControl import STEPControl_StepModelType as Mode
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS

to_edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge
Z = gp_Dir(0, 0, 1)
# Nobody needs the statistics.
for printer in list(Message.DefaultMessenger_s().Printers()):
    Message.DefaultMessenger_s().RemovePrinter(printer)


def edges(shape, keep=lambda a, b: True):
    """The edges whose ends pass a test, each once."""
    out, e = [], TopExp_Explorer(shape, T.TopAbs_EDGE)
    while e.More():
        s = to_edge(e.Current())
        if not any(s.IsSame(x) for x in out):
            c = BRepAdaptor_Curve(s)
            a, b = c.Value(c.FirstParameter()), c.Value(c.LastParameter())
            if keep(a, b):
                out.append(s)
        e.Next()
    return out


def box(x, y, z, dx, dy, dz):
    return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape()


def rod(x, y, z, r, h, d=Z):
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), d), r, h).Shape()


def cut(a, *tools):
    for t in tools:
        a = BRepAlgoAPI_Cut(a, t).Shape()
    return a


def fillets():
    b = box(0, 0, 0, 40, 30, 20)
    m = BRepFilletAPI_MakeFillet(b)
    for e in edges(b):
        m.Add(3.0, e)
    return m.Shape()


def chamfers():
    b = box(0, 0, 0, 40, 30, 20)
    m = BRepFilletAPI_MakeChamfer(b)
    for e in edges(b, lambda a, c: a.Z() > 19 and c.Z() > 19):
        m.Add(2.5, e)
    b = m.Shape()
    return cut(b, rod(10, 10, -1, 3, 30), rod(28, 18, 8, 6, 30))


def bosses():
    b = box(0, 0, 0, 50, 30, 8)
    b = BRepAlgoAPI_Fuse(b, rod(15, 15, 4, 8, 14)).Shape()
    b = BRepAlgoAPI_Fuse(b, rod(37, 15, 4, 5, 10)).Shape()
    m = BRepFilletAPI_MakeFillet(b)
    # The feet of the bosses, and the upright edges of the plate.
    feet = lambda a, c: abs(a.Z() - 8) < 1e-6 and abs(c.Z() - 8) < 1e-6 and a.Distance(c) < 1e-6
    upright = lambda a, c: abs(a.X() - c.X()) + abs(a.Y() - c.Y()) < 1e-6 and a.Distance(c) > 7
    for e in edges(b, feet):
        m.Add(1.5, e)
    for e in edges(b, lambda a, c: upright(a, c) and abs(a.X() - 25) > 24):
        m.Add(4.0, e)
    return cut(m.Shape(), rod(15, 15, -1, 4, 30), rod(37, 15, -1, 2.5, 30))


def ring(z, r, x=0.0):
    e = BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(x, 0, z), Z), r)).Edge()
    return BRepBuilderAPI_MakeWire(e).Wire()


def polygon(z, n, r, turn=0.0):
    m = BRepBuilderAPI_MakePolygon()
    for i in range(n):
        a = turn + 2 * math.pi * i / n
        m.Add(gp_Pnt(r * math.cos(a), r * math.sin(a), z))
    m.Close()
    return m.Wire()


def lofts():
    m = BRepOffsetAPI_ThruSections(True, False)
    for z, r, turn in [(0, 16, 0.0), (10, 11, 0.2), (20, 14, 0.5), (30, 9, 0.7)]:
        m.AddWire(polygon(z, 4, r, turn))
    return cut(m.Shape(), rod(0, 0, -1, 4, 40))


def spindles():
    m = BRepOffsetAPI_ThruSections(True, False)
    for z, r, x in [(0, 12, 0.0), (12, 7, 2.0), (24, 10, 1.0), (36, 6, 0.0)]:
        m.AddWire(ring(z, r, x))
    return BRepAlgoAPI_Fuse(m.Shape(), box(-20, -3, 0, 40, 6, 8)).Shape()


PARTS = {f.__name__: f for f in [fillets, chamfers, bosses, lofts, spindles]}


def turned(shape):
    """Off the axes, so that every number has digits to lose."""
    t = gp_Trsf()
    t.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0.3, 0.5, 0.8)), 0.7)
    return BRepBuilderAPI_Transform(shape, t, True).Shape()


def text_of(shape):
    path = tempfile.mktemp(".step")
    w = STEPControl_Writer()
    # Without the curves in the parameters of the faces, which few readers use.
    Interface_Static.SetIVal_s("write.surfacecurve.mode", 0)
    w.Transfer(shape, Mode.STEPControl_ManifoldSolidBrep)
    assert w.Write(path) == IFSelect_ReturnStatus.IFSelect_RetDone
    with open(path) as f:
        text = f.read()
    os.remove(path)
    return text


def rounded(text, decimals):
    """The file with every number of its shape rounded, and without the lines
    that say where and when it was made."""
    head, data = text.split("DATA;", 1)
    name = re.compile(r"FILE_NAME\(.*?\);", re.S)
    head = name.sub("FILE_NAME('','',(''),(''),'','','');", head)
    number = re.compile(r"(?<![\w'#.])-?\d+\.\d*(?:E[+-]?\d+)?")

    def short(m, places):
        if m.group().upper().startswith(("1.E-", "2.E-", "5.E-")):
            return m.group()  # the uncertainty of the file
        s = f"{float(m.group()):.{places}f}".rstrip("0")
        return "0." if s in ("-0.", "0.") else s

    def line(l):
        places = decimals + 3 * ("DIRECTION" in l)
        return number.sub(lambda m: short(m, places), l)

    return head + "DATA;" + "".join(line(l) + ";" for l in data.split(";"))[:-1]


def load(path):
    r = STEPControl_Reader()
    assert r.ReadFile(path) == IFSelect_ReturnStatus.IFSelect_RetDone
    r.TransferRoots()
    return r.OneShape()


def volume(shape):
    p = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, p, 1e-6, True, False)
    return p.Mass()


def a_tool(rng, size):
    """Kind, corner or centre, axis, and three measures."""
    at = [rng.uniform(lo, hi) for lo, hi in size]
    z = [rng.uniform(-1, 1) for _ in range(3)]
    n = math.sqrt(sum(x * x for x in z)) or 1.0
    z = [x / n for x in z]
    kind = rng.choice(["rod", "rod", "rod", "box", "ball", "cone"])
    if kind == "rod":
        r, h = rng.uniform(0.3, 6), rng.uniform(5, 120)
        back = rng.uniform(5, 60)
        at = [p - back * d for p, d in zip(at, z)]
        m = [r, h, 0.0]
    elif kind == "box":
        m = [rng.uniform(1, 20), rng.uniform(1, 20), rng.uniform(1, 40)]
    elif kind == "ball":
        m = [rng.uniform(0.5, 9), 0.0, 0.0]
    else:
        m = [rng.uniform(1, 6), rng.uniform(0.5, 6), rng.uniform(2, 40)]
    return kind, rng.choice(["cut", "cut", "fuse", "common"]), at + z + m


def frame(v):
    """The frame that Heartwood makes from an axis, with the same x."""
    z = v[3:6]
    a = [abs(x) for x in z]
    e = [0.0, 0.0, 0.0]
    e[a.index(min(a))] = 1.0
    return gp_Ax2(gp_Pnt(*v[:3]), gp_Dir(*z), gp_Dir(*e))


def shape_of(kind, v):
    f, m = frame(v), v[6:]
    if kind == "rod":
        return BRepPrimAPI_MakeCylinder(f, m[0], m[1]).Shape()
    if kind == "box":
        return BRepPrimAPI_MakeBox(f, *m).Shape()
    if kind == "ball":
        return BRepPrimAPI_MakeSphere(gp_Pnt(*v[:3]), m[0]).Shape()
    return BRepPrimAPI_MakeCone(f, *m).Shape()


OPS = {"cut": BRepAlgoAPI_Cut, "fuse": BRepAlgoAPI_Fuse, "common": BRepAlgoAPI_Common}


def theirs(job):
    """The volume of a file and of all its cuts, by OpenCASCADE."""
    path, tools = job
    part = load(path)
    whole, out = volume(part), []
    for kind, op, v in tools:
        try:
            m = OPS[op](part, shape_of(kind, v))
            s = m.Shape()
            out.append(volume(s) if m.IsDone() and BRepCheck_Analyzer(s).IsValid() else None)
        except Exception:
            out.append(None)
    return whole, out


def ours(program, path, tools):
    lines = "".join(f"{k} {o} {' '.join(repr(x) for x in v)}\n" for k, o, v in tools)
    r = subprocess.run([program, path], input=lines, capture_output=True, text=True)
    if r.returncode != 0:
        print(r.stderr.splitlines()[0])
        return None
    first, *rest = r.stdout.splitlines()
    rows = [x.split(" ", 2) for x in rest]
    # The volume of the part, the volume of each result, and the common area.
    return float(first), [None if v == "refused" else float(v) for _, v, *_ in rows], [float(a) for a, *_ in rows]


# The files for the tests, with their decimals.
SAMPLES = {"fillets": (4, 6), "chamfers": (5,), "bosses": (4, 7), "lofts": (5,)}


def around(shape):
    """A box for the tools, as large as the parts are."""
    p = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, p)
    c = p.CentreOfMass()
    return [(x - 22, x + 22) for x in (c.X(), c.Y(), c.Z())]


def data(folder):
    lines = ["# part, tool, operation, place, axis, sizes, change of the volume, common area"]
    for i, (name, places) in enumerate(SAMPLES.items()):
        shape = turned(PARTS[name]())
        text = text_of(shape)
        for k in places:
            with open(os.path.join(folder, f"loose_{name}_{k}.step"), "w", newline="\n") as f:
                f.write(rounded(text, k))
        rng, whole = random.Random(100 + i), volume(shape)
        while sum(l.startswith(name) for l in lines) < 24:
            kind, op, v = a_tool(rng, around(shape))
            v = [round(x, 6) for x in v]
            tool = shape_of(kind, v)
            common = BRepAlgoAPI_Common(shape, tool).Shape()
            p = GProp_GProps()
            BRepGProp.SurfaceProperties_s(common, p)
            both, size = volume(common), volume(tool)
            if both < 1e-3:
                continue
            # What the volumes say must agree with each other.
            got = volume(OPS[op](shape, tool).Shape())
            want = {"cut": -both, "fuse": size - both, "common": both}[op]
            assert abs(got - (op != "common") * whole - want) < 1e-3, (name, kind, op, v)
            numbers = " ".join(repr(x) for x in v)
            lines.append(f"{name} {kind} {op} {numbers} {want:.6f} {p.Mass():.2f}")
    with open(os.path.join(folder, "loose.txt"), "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


def cuts(programs, count):
    programs = [os.path.abspath(p) for p in programs.split(",")]
    folder = tempfile.mkdtemp()
    jobs = []
    for i, (name, make) in enumerate(PARTS.items()):
        shape = turned(make())
        text = text_of(shape)
        size = around(shape)
        rng = random.Random(i)
        tools = [a_tool(rng, size) for _ in range(count)]
        for k in (None, 7, 6, 5, 4):
            path = os.path.join(folder, f"{name}_{k}.step")
            with open(path, "w", newline="\n") as f:
                f.write(text if k is None else rounded(text, k))
            jobs.append((name, k, path, tools))
    # Each kernel gives, for each file, its volume and that of every result.
    chunk = 40
    parts = [(j[2], j[3][i : i + chunk]) for j in jobs for i in range(0, count, chunk)]
    with ProcessPoolExecutor(6) as pool:
        got = list(pool.map(theirs, parts))
    per = -(-count // chunk)
    occ = {}
    for i, j in enumerate(jobs):
        rows = got[i * per : (i + 1) * per]
        occ[j[2]] = rows[0][0], sum((r[1] for r in rows), [])
    kernels = [{j[2]: ours(p, j[2], j[3]) for j in jobs} for p in programs] + [occ]
    first = kernels[0]
    heads = [os.path.basename(p) for p in programs] + ["OpenCASCADE"]
    print(f"{'':<25}" + "".join(f"| {h[:22]:<24}" for h in heads))
    print(f"{'part':<10}{'decimals':>9}{'cuts':>6}" + "|  wrong refused     worst " * len(kernels))
    total = {}
    for name in PARTS:
        full = f"{name}_None.step"
        full = os.path.join(folder, full)
        for _, k, path, tools in [j for j in jobs if j[0] == name]:
            digit = 10.0 ** -(k or 9)
            known, rows = 0, [[0, 0, 0.0] for _ in kernels]
            for i, tool in enumerate(tools):
                # What the cut takes away or adds, on the part with all digits.
                keep = 0.0 if tool[1] == "common" else 1.0

                def change(of, p):
                    if of[p] is None or of[p][1][i] is None:
                        return None
                    return of[p][1][i] - keep * of[p][0]

                want, other = change(first, full), change(occ, full)
                if want is None or other is None or abs(want - other) > 1e-3 + 1e-6 * abs(other):
                    # Without agreement on that there is nothing to compare with.
                    if k is None:
                        print(f"   {name} {i} {tool[0]} {tool[1]}: {want}, OpenCASCADE {other}")
                    continue
                known += 1
                room = 0.01 + digit * (50 + 2 * first[full][2][i])
                got = [change(of, path) for of in kernels]
                for row, x in zip(rows, got):
                    if x is None:
                        row[1] += 1
                    else:
                        row[0] += abs(x - want) > room
                        row[2] = max(row[2], abs(x - want))
                if os.environ.get("SHOW") and (got[0] is None or abs(got[0] - want) > room):
                    print(f"   {name}_{k} {i} {tool[0]} {tool[1]}: {got} for {want}")
            show = lambda n, rows: f"{n:>6}" + "".join(f"|{r[0]:>7}{r[1]:>8}{r[2]:>10.1e} " for r in rows)
            print(f"{name:<10}{k or 'all':>9}" + show(known, rows))
            n, old = total.get(k, (0, [[0, 0, 0.0] for _ in kernels]))
            add = lambda a, b: [a[0] + b[0], a[1] + b[1], max(a[2], b[2])]
            total[k] = n + known, [add(a, b) for a, b in zip(old, rows)]
    for k, (n, rows) in total.items():
        print(f"{'total':<10}{k or 'all':>9}" + show(n, rows))
    print(folder)


if __name__ == "__main__":
    if sys.argv[1] == "data":
        data(sys.argv[2])
    else:
        cuts(sys.argv[2], int(sys.argv[3]))
