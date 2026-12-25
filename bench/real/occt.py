"""The steps of `heartwood-bench real` with OpenCASCADE, from the package cadquery-ocp.

    python -I occt.py

Reads a request in JSON on each line: {"file": PATH, "solids": [..], "most": N, "skip": [..]}. `solids`
is what Heartwood said about each solid: its box, volume and centre of mass. They tell which solid of
OpenCASCADE is the same one, and the box gives both kernels the same cuts. Without it, the boxes of
OpenCASCADE are used.

It answers with the same lines as Heartwood, and says {"start": ..} before each step, so that the caller
knows where it was when it had to be stopped.
"""
import json, math, os, sys, tempfile, time

from OCP import collections as col
from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Tool
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace, BRepBuilderAPI_Transform
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.BRepGProp import BRepGProp
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
from OCP.BRepTools import BRepTools
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_ReturnStatus
from OCP.Message import Message
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
from OCP.TopAbs import TopAbs_ShapeEnum as TA
from OCP.TopExp import TopExp, TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_Pln, gp_Pnt, gp_Trsf, gp_Vec

ShapeMap = col.IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher


def say(x):
    # json has no word for a number that is not finite, so it is refused here and becomes an error.
    OUT.write(json.dumps(x, allow_nan=False) + "\n"); OUT.flush()


def listed(shapes):
    l = col.List_TopoDS_Shape()
    for s in shapes: l.Append(s)
    return l


def subs(s, kind):
    m = ShapeMap(); TopExp.MapShapes_s(s, kind, m)
    return [m.FindKey(i) for i in range(1, m.Extent() + 1)]


def solids_of(shape):
    """Each solid in its first place, however often it is placed."""
    out, e = ShapeMap(), TopExp_Explorer(shape, TA.TopAbs_SOLID)
    first = []
    while e.More():
        s = e.Current(); bare = s.Located(TopLoc_Location())
        if not out.Contains(bare): out.Add(bare); first.append(s)
        e.Next()
    return first


def volume(s, *eps):
    p = GProp_GProps(); BRepGProp.VolumeProperties_s(s, p, *eps)
    return p
def area(s):
    p = GProp_GProps(); BRepGProp.SurfaceProperties_s(s, p)
    return p.Mass()


def facts(s):
    out = dict(volume=volume(s).Mass(), area=area(s), faces=len(subs(s, TA.TopAbs_FACE)))
    if not BRepCheck_Analyzer(s).IsValid(): out["check"] = "BRepCheck_Analyzer finds it invalid"
    return out


def boolean(kind, a, b):
    o = kind(); o.SetArguments(listed([a])); o.SetTools(listed([b])); o.Build()
    if not o.IsDone() or o.Shape().IsNull(): raise RuntimeError("the boolean did not finish")
    return o.Shape()


def moved(s, t): return BRepBuilderAPI_Transform(s, t, True).Shape()
def shift(v): t = gp_Trsf(); t.SetTranslation(gp_Vec(*v)); return t


def meshed(s, chord, angle=0.5):
    BRepTools.Clean_s(s)
    BRepMesh_IncrementalMesh(s, chord, False, angle, False)
    return s


def mesh_facts(s, out, chord):
    faces = [BRep_Tool.Triangulation_s(TopoDS.Face(f), TopLoc_Location()) for f in subs(s, TA.TopAbs_FACE)]
    out.update(chord=chord, bad=sum(f is None for f in faces), triangles=sum(f.NbTriangles() for f in faces if f))
    p = GProp_GProps(); BRepGProp.VolumeProperties_s(s, p, False, False, True); out["volume"] = p.Mass()


class Steps:
    def __init__(self, skip): self.skip = set(skip)
    def step(self, key, work, look=lambda x, line: None):
        if key in self.skip: return None
        say(dict(start=key))
        line, t = dict(step=key), time.perf_counter()
        try: made = work()
        # These mean that this program calls something that is not there, and say nothing about the kernel.
        except (AttributeError, TypeError, NameError) as e: made, line["tool"] = None, f"{type(e).__name__}: {e}"[:300]
        except Exception as e:
            made, line["refused"] = None, f"{type(e).__name__}: {e}".strip()[:300]
        line["s"] = time.perf_counter() - t
        if made is not None:
            say(dict(start=key + ":look", s=line["s"]))
            try: look(made, line)
            except (AttributeError, TypeError, NameError) as e: line["tool"] = f"{type(e).__name__}: {e}"[:300]
            except Exception as e: line["look_panic"] = f"{type(e).__name__}: {e}"[:300]
        try: say(line)
        except ValueError: say(dict(step=key, s=line["s"], refused="a result is not a finite number"))
        return made


def load(path):
    r = STEPControl_Reader()
    if r.ReadFile(path) != IFSelect_ReturnStatus.IFSelect_RetDone: raise RuntimeError("the file was not read")
    r.TransferRoots()
    s = r.OneShape()
    if s is None or s.IsNull(): raise RuntimeError("nothing came out of the file")
    return s


def box(s):
    b = Bnd_Box(); BRepBndLib.AddOptimal_s(s, b, False, False)
    c = b.CornerMin(), b.CornerMax()
    return [[p.X(), p.Y(), p.Z()] for p in c]


def match(ours, theirs):
    """For each solid of Heartwood the one of OpenCASCADE with the nearest centre and volume."""
    left, out = set(range(len(theirs))), {}
    for i, o in enumerate(ours):
        if o.get("centroid") is None or o.get("volume") is None: continue
        size = math.dist(*o["box"]) or 1.0
        def far(j):
            t = theirs[j]
            return math.dist(t["centroid"], o["centroid"]) / size + abs(t["volume"] - o["volume"]) / max(abs(o["volume"]), 1e-300)
        best = min(left, key=far, default=None)
        if best is not None and far(best) < 0.5: out[i] = best; left.discard(best)
    return out


def handle(q):
    steps = Steps(q.get("skip", ()))
    def looked(s, line):
        line["solids"] = len(solids_of(s)); line["placed"] = sum(1 for _ in placed(s))
        line["shells"] = len(subs(s, TA.TopAbs_SHELL)); line["faces"] = len(subs(s, TA.TopAbs_FACE))
    def placed(s):
        e = TopExp_Explorer(s, TA.TopAbs_SOLID)
        while e.More(): yield 1; e.Next()
    shape = steps.step("read", lambda: load(q["file"]), looked)
    if shape is None: return
    all_ = solids_of(shape)
    found = []
    for j, s in enumerate(all_):
        def look(p, line, s=s):
            c = p[0].CentreOfMass()
            line.update(volume=p[0].Mass(), area=p[1], centroid=[c.X(), c.Y(), c.Z()], faces=len(subs(s, TA.TopAbs_FACE)))
            found.append(dict(line, at=j))
        steps.step(f"{j}/mass", lambda: (volume(s), area(s)), look)
        steps.step(f"{j}/check", lambda: BRepCheck_Analyzer(s).IsValid(), lambda ok, line: line.update(valid=bool(ok)))
    ours = q.get("solids") or []
    pairs = {i: found[j]["at"] for i, j in match(ours, found).items()}
    say(dict(match=[[i, j] for i, j in pairs.items()]))
    for i in q.get("tie", ()):
        if i in pairs: finer(steps, i, all_[pairs[i]], math.dist(*ours[i]["box"]))
    if q.get("tie"): return
    for i in q.get("work", range(min(len(all_), q.get("most", 2))) if not ours else ()):
        j = pairs.get(i, i if not ours else None)
        if j is None or j >= len(all_): continue
        s = all_[j]
        work(steps, i, s, ours[i]["box"] if ours else box(s))


def finer(steps, i, s, diagonal):
    """The volume of one solid as well as this kernel can tell it: by an adaptive integral, and by small triangles."""
    steps.step(f"{i}/exact", lambda: volume(s, 1e-9), lambda p, line: line.update(volume=p.Mass()))
    steps.step(f"{i}/tie", lambda: meshed(s, 1e-5 * diagonal, 0.1), lambda m, line: mesh_facts(m, line, 1e-5 * diagonal))


def work(steps, i, s, bb):
    lo, hi = bb
    size = [b - a for a, b in zip(lo, hi)]
    mid, diagonal = [(a + b) / 2 for a, b in zip(lo, hi)], math.hypot(*size)
    unit = [[float(a == b) for b in range(3)] for a in range(3)]
    order = sorted(range(3), key=lambda a: -size[a])        # stable, like the sort in Rust
    long, middle, short = order
    key = lambda name: f"{i}/{name}"
    # The adaptive integral takes far longer, and it is the judge when the kernels differ.
    steps.step(key("exact"), lambda: volume(s, 1e-9), lambda p, line: line.update(volume=p.Mass()))
    for name, part in (("mesh", 1e-3), ("fine", 1e-4)):
        steps.step(key(name), lambda: meshed(s, part * diagonal), lambda m, line: mesh_facts(m, line, part * diagonal))
    BRepTools.Clean_s(s)

    def through_step():
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "a.step")
            w = STEPControl_Writer(); w.Transfer(s, STEPControl_AsIs); w.Write(path)
            return load(path)
    steps.step(key("step"), through_step, lambda b, line: line.update(of=facts(b), solids=len(subs(b, TA.TopAbs_SOLID))))

    turn = gp_Trsf(); turn.SetRotation(gp_Ax1(gp_Pnt(10, -20, 30), gp_Dir(1, 2, 3)), 1.0)
    steps.step(key("turn"), lambda: moved(s, turn), lambda b, line: line.update(of=facts(b)))

    def section():
        e = 0.6 * diagonal
        sheet = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(*mid), gp_Dir(*unit[long])), -e, e, -e, e).Face()
        return boolean(BRepAlgoAPI_Common, s, sheet)
    steps.step(key("section"), section, lambda b, line: line.update(area=area(b)))

    beside = moved(s, shift([size[0] + 0.05 * diagonal, 0, 0]))
    def distance():
        d = BRepExtrema_DistShapeShape(s, beside)
        if not d.IsDone(): raise RuntimeError("the distance did not finish")
        return d.Value()
    steps.step(key("distance"), distance, lambda d, line: line.update(dist=d))

    a = [x - 0.1 * diagonal for x in lo]
    b = [x + 0.1 * diagonal for x in hi]
    b[middle] -= 0.5 * size[middle] + 0.1 * diagonal
    tool = BRepPrimAPI_MakeBox(gp_Pnt(*a), gp_Pnt(*b)).Shape()
    both = lambda t: [boolean(BRepAlgoAPI_Common, s, t), boolean(BRepAlgoAPI_Cut, s, t)]
    two = lambda h, line: line.update(of=[facts(x) for x in h])
    halves = steps.step(key("halves"), lambda: both(tool), two)
    if halves: steps.step(key("join"), lambda: boolean(BRepAlgoAPI_Fuse, *halves), lambda u, line: line.update(of=facts(u)))

    deep = 0.6 * size[short] + 0.01 * diagonal
    at = [m - deep * u for m, u in zip(mid, unit[short])]
    rod = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(*at), gp_Dir(*unit[short])), 0.15 * size[middle], 2 * deep).Shape()
    slid = shift([0.1 * size[long] * u for u in unit[long]])
    away = shift([f * diagonal for f in (0.031, 0.017, 0.043)])
    for name, t in (("drill", lambda: rod), ("slide", lambda: moved(s, slid)), ("shift", lambda: moved(s, away))):
        t = t()
        steps.step(key(name), lambda: both(t)[::-1], two)


if __name__ == "__main__":
    # OpenCASCADE writes messages to standard output, which belongs to the answers.
    OUT = os.fdopen(os.dup(1), "w", encoding="utf-8")
    os.dup2(os.open(os.devnull, os.O_WRONLY), 1)
    Message.DefaultMessenger_s().ChangePrinters().Clear()
    say(dict(ready=True))
    for line in sys.stdin:
        handle(json.loads(line))
        say(dict(end=True))
