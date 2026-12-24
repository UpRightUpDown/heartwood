"""OCCT baselines through the cadquery-ocp wheel. Usage: python occt.py [C1 C2 ...] (default: all but C18).

Only the kernel calls inside `op` are timed. Inputs are rebuilt for every repeat, outside the timer,
because OCCT booleans may write tolerances into their arguments.
"""
import math, os, sys, tempfile, time
from common import *
from cases_shared import menger_tools, near_cases
from OCP import collections as col
from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Builder, BRep_Tool
from OCP.BRepAlgoAPI import (BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse, BRepAlgoAPI_Section,
                             BRepAlgoAPI_Splitter)
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_Copy, BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakePolygon, BRepBuilderAPI_Transform
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepClass3d import BRepClass3d_SolidClassifier
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakeThickSolid
from OCP.BRepPrimAPI import (BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCone, BRepPrimAPI_MakeCylinder,
                             BRepPrimAPI_MakePrism, BRepPrimAPI_MakeSphere, BRepPrimAPI_MakeTorus)
from OCP.Geom import Geom_BSplineSurface
from OCP.GProp import GProp_GProps
from OCP.IntCurvesFace import IntCurvesFace_ShapeIntersector
from OCP.ShapeUpgrade import ShapeUpgrade_UnifySameDomain
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
from OCP.TopAbs import TopAbs_ShapeEnum as TA, TopAbs_State as TS
from OCP.TopExp import TopExp
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Ax2, gp_Dir, gp_Lin, gp_Pln, gp_Pnt, gp_Trsf, gp_Vec, gp_Ax1

ShapeMap = col.IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher
rec = Recorder("occt", "occt.json")
# HEARTWOOD_MODES=serial or parallel runs one mode only, for the cases that take minutes.
MODES = [m for m in (("serial", False), ("parallel", True)) if os.environ.get("HEARTWOOD_MODES", m[0]) == m[0]]

# ---- construction and measurement helpers -----------------------------------------------------
def box(x0, y0, z0, x1, y1, z1): return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape()
def cyl(x, y, z, r, h, d=(0, 0, 1)): return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp_Dir(*d)), r, h).Shape()
def sphere(x, y, z, r): return BRepPrimAPI_MakeSphere(gp_Pnt(x, y, z), r).Shape()
def lst(shapes):
    l = col.List_TopoDS_Shape()
    for s in shapes: l.Append(s)
    return l
def subs(s, kind):
    m = ShapeMap(); TopExp.MapShapes_s(s, kind, m)
    return [m.FindKey(i) for i in range(1, m.Extent() + 1)]
def edges(s): return [TopoDS.Edge(e) for e in subs(s, TA.TopAbs_EDGE)]
def faces(s): return [TopoDS.Face(f) for f in subs(s, TA.TopAbs_FACE)]
def ends(e): return [(p.X(), p.Y(), p.Z()) for p in (BRep_Tool.Pnt_s(TopoDS.Vertex(v)) for v in subs(e, TA.TopAbs_VERTEX))]
def volume(s, eps=1e-6):
    p = GProp_GProps(); BRepGProp.VolumeProperties_s(s, p, eps); return p.Mass()
def area(s, eps=1e-6):
    p = GProp_GProps(); BRepGProp.SurfaceProperties_s(s, p, eps); return p.Mass()
def valid(s): return bool(BRepCheck_Analyzer(s).IsValid())
def info(s):
    return dict(volume=volume(s), area=area(s), faces=len(subs(s, TA.TopAbs_FACE)), edges=len(subs(s, TA.TopAbs_EDGE)),
                vertices=len(subs(s, TA.TopAbs_VERTEX)), valid=valid(s), solids=len(subs(s, TA.TopAbs_SOLID)))
OPS = dict(cut=BRepAlgoAPI_Cut, fuse=BRepAlgoAPI_Fuse, common=BRepAlgoAPI_Common)
def boolean(kind, args, tools, par=False):
    b = OPS[kind](); b.SetArguments(lst(args)); b.SetTools(lst(tools)); b.SetRunParallel(par); b.Build()
    if not b.IsDone() or b.Shape().IsNull(): raise RuntimeError(f"boolean {kind} not done")
    return b.Shape()
def unify(s):
    u = ShapeUpgrade_UnifySameDomain(s, True, True, False); u.Build(); return u.Shape()
def copy(s): return BRepBuilderAPI_Copy(s).Shape()

def run(case, mode, setup, op, exact=None, **kw):
    try:
        t, out = measure(setup, op, **kw)
        i = info(out)
        extra = {} if exact is None else dict(exact_volume=exact, rel_volume_error=abs(i["volume"] / exact - 1))
        rec.add(case, mode, t, **i, **extra)
        return out
    except Exception as e:
        rec.add(case, mode, error=f"{type(e).__name__}: {e}")

def bool_case(case, kind, make, exact=None, then_unify=False, **kw):
    """make() -> (arguments, tools)"""
    out = None
    for m, par in MODES:
        out = run(case, m, make, lambda x: boolean(kind, x[0], x[1], par), exact, **kw)
    if then_unify and out is not None:
        run(case + "/unify", "serial", lambda: copy(out), unify, exact, **kw)
    return out

# ---- cases ------------------------------------------------------------------------------------
def C1(): bool_case("C1", "cut", lambda: ([box(0, 0, 0, 100, 60, 20)], [cyl(50, 30, -5, 10, 30)]), 120000 - 2000 * PI)
def C2(): bool_case("C2", "fuse", lambda: ([box(0, 0, 0, 10, 10, 10)], [box(5, 5, 5, 15, 15, 15)]), 1875.)
def C3(): bool_case("C3", "fuse", lambda: ([box(0, 0, 0, 20, 20, 10)], [box(20, 5, 0, 30, 15, 10)]), 5000., True)

def plate(n): return box(0, 0, 0, 10 * n, 10 * n, 5)
def holes(n): return [cyl(10 * i + 5, 10 * j + 5, -1, 3, 7) for i in range(n) for j in range(n)]
def plate_volume(n): return 500. * n * n - 45 * PI * n * n
def seq_cut(x, par):
    s = x[0][0]
    for t in x[1]: s = boolean("cut", [s], [t], par)
    return s
def C4_multi():
    for n in (4, 10, 32):
        bool_case(f"C4/N{n}/multi", "cut", lambda: ([plate(n)], holes(n)), plate_volume(n))
def C4_seq():
    for n in (4, 10):
        for m, par in MODES:
            run(f"C4/N{n}/seq", m, lambda: ([plate(n)], holes(n)), lambda x: seq_cut(x, par), plate_volume(n))
def C4_seq32():
    for m, par in MODES:
        run("C4/N32/seq", m, lambda: ([plate(32)], holes(32)), lambda x: seq_cut(x, par), plate_volume(32))
_plates = {}
def perforated(n):
    if n not in _plates: _plates[n] = boolean("cut", [plate(n)], holes(n), True)
    return _plates[n]
def C5():
    p = perforated(32)
    bool_case("C5", "cut", lambda: ([copy(p)], [cyl(10, 10, -1, 1, 7)]), plate_volume(32) - 5 * PI)

def C6():
    mk = lambda: ([cyl(-15, 0, 0, 5, 30, (1, 0, 0))], [cyl(0, -15, 0, 5, 30, (0, 1, 0))])
    bool_case("C6/common", "common", mk, 2000 / 3)
    bool_case("C6/fuse", "fuse", mk, 1500 * PI - 2000 / 3)
def C7():
    bool_case("C7", "fuse", lambda: ([cyl(0, 0, -20, 5, 40)], [cyl(-20, 0, 0, 3, 40, (1, 0, 0))]),
              1000 * PI + 360 * PI - crossed_overlap(5, 3))
def torus(): return BRepPrimAPI_MakeTorus(10, 3).Shape()
def C8():
    bool_case("C8/sphere-box", "cut", lambda: ([sphere(0, 0, 0, 10)], [box(0, 0, 0, 20, 20, 20)]), 3500 * PI / 3)
    lens = PI * (4 * 10 + 12) * (20 - 12) ** 2 / 12
    bool_case("C8/sphere+sphere", "fuse", lambda: ([sphere(0, 0, 0, 10)], [sphere(12, 0, 0, 10)]), 8000 * PI / 3 - lens)
    bool_case("C8/cone-cylinder", "cut", lambda: ([BRepPrimAPI_MakeCone(10, 4, 20).Shape()], [cyl(-15, 0, 8, 2, 30, (1, 0, 0))]),
              1040 * PI - cone_cross_overlap())
    bool_case("C8/torus-box", "cut", lambda: ([torus()], [box(0, 0, -5, 20, 20, 5)]), 135 * PI ** 2)
    bool_case("C8/torus*cylinder", "common", lambda: ([torus()], [cyl(10, 0, -5, 2, 10)]), torus_cyl_overlap())

def C9(levels=(1, 2), seq=True, multi=True):
    for L in levels:
        T = menger_tools(L); V = 19683 * (20 / 27) ** L
        mk = lambda: ([box(0, 0, 0, 27, 27, 27)], [box(*t) for t in T])
        if seq:
            for m, par in MODES: run(f"C9/L{L}/seq", m, mk, lambda x: seq_cut(x, par), V)
        if multi:
            out = bool_case(f"C9/L{L}/multi", "cut", mk, V)
            if out is not None: run(f"C9/L{L}/multi/unify", "serial", lambda: copy(out), unify, V)
def C9L3s(): C9((3,), multi=False)
def C9L3m(): C9((3,), seq=False)

def C10():
    b = lambda: box(0, 0, 0, 20, 20, 10)
    bool_case("C10/tangent-hole", "cut", lambda: ([b()], [cyl(5, 10, -1, 5, 12)]), 4000 - 250 * PI)
    bool_case("C10/tangent-boss", "fuse", lambda: ([b()], [cyl(5, 10, 10, 5, 10)]), 4000 + 250 * PI)
    bool_case("C10/cyl+cyl-tangent", "fuse", lambda: ([cyl(0, 0, 0, 5, 10)], [cyl(10, 0, 0, 5, 10)]), 500 * PI)
    bool_case("C10/cyl-cyl-inner-tangent", "cut", lambda: ([cyl(0, 0, 0, 5, 10)], [cyl(2, 0, -1, 3, 12)]), 160 * PI)
    blind = lambda: boolean("cut", [b()], [cyl(10, 10, 5, 5, 6)])
    bool_case("C10/coincident-wall", "cut", lambda: ([blind()], [cyl(10, 10, -1, 5, 7)]), 4000 - 250 * PI, True)
    thru = lambda: boolean("cut", [b()], [cyl(10, 10, -1, 5, 12)])
    bool_case("C10/same-hole-again", "cut", lambda: ([thru()], [cyl(10, 10, -1, 5, 12)]), 4000 - 250 * PI)

def fillet(s, r, es):
    f = BRepFilletAPI_MakeFillet(s)
    for e in es: f.Add(r, e)
    f.Build()
    if not f.IsDone(): raise RuntimeError("fillet not done")
    return f.Shape()
def chamfer(s, d, es):
    f = BRepFilletAPI_MakeChamfer(s)
    for e in es: f.Add(d, e)
    f.Build()
    if not f.IsDone(): raise RuntimeError("chamfer not done")
    return f.Shape()
def block(): return box(0, 0, 0, 40, 30, 20)
def rounded_block(): s = block(); return fillet(s, 3, edges(s))
ROUNDED = 34 * 24 * 14 + 6 * (34 * 24 + 24 * 14 + 14 * 34) + 9 * PI * (34 + 24 + 14) + 36 * PI
CHAMFERED = 24000 - 4 * 4.5 * (34 + 24 + 14) - 6 * 27
def bracket():
    p = BRepBuilderAPI_MakePolygon()
    for x, z in ((0, 0), (40, 0), (40, 8), (8, 8), (8, 40), (0, 40)): p.Add(gp_Pnt(x, 0, z))
    p.Close()
    return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(p.Wire()).Face(), gp_Vec(0, 30, 0)).Shape()
def at(s, x, z): return [e for e in edges(s) if all(abs(q[0] - x) + abs(q[2] - z) < 1e-6 for q in ends(e))]
def bracket1(s=None):
    s = s or bracket(); f = BRepFilletAPI_MakeFillet(s)
    f.Add(6, at(s, 8, 8)[0]); f.Add(14, at(s, 0, 0)[0]); f.Build(); return f.Shape()
BRACKET1 = 30 * (40 * 8 + 32 * 8 + 36 * (1 - PI / 4) - 196 * (1 - PI / 4))
def front(s): return [e for e in edges(s) if ends(e) and all(abs(q[1]) < 1e-9 for q in ends(e))]
def bracket2(s=None): s = s or bracket1(); return fillet(s, 2, front(s))
def C11():
    run("C11/fillet-box12", "serial", block, lambda s: fillet(s, 3, edges(s)), ROUNDED)
    run("C11/bracket-fillet1", "serial", bracket, bracket1, BRACKET1)
    run("C11/bracket-fillet2", "serial", bracket1, bracket2)
    run("C11/chamfer-box12", "serial", block, lambda s: chamfer(s, 3, edges(s)), CHAMFERED)
def C12():
    def op(s):
        top = [f for f in faces(s) if all(abs(q[2] - 20) < 1e-9 for v in subs(f, TA.TopAbs_VERTEX) for q in [ends(v)[0]])]
        m = BRepOffsetAPI_MakeThickSolid(); m.MakeThickSolidByJoin(s, lst(top), -2, 1e-3); m.Build(); return m.Shape()
    run("C12", "serial", block, op, 7152.)

def slab_nurbs(seed, dx=0, dy=0, dz=0):
    net = bspline_net(seed)
    P = col.Array2_gp_Pnt(1, 8, 1, 8)
    for i in range(8):
        for j in range(8): P.SetValue(i + 1, j + 1, gp_Pnt(GREVILLE[i] + dx, GREVILLE[j] + dy, net[i][j] + dz))
    K, M = col.Array1_double(1, 6), col.Array1_int(1, 6)
    for i in range(6): K.SetValue(i + 1, float(KNOTS[i])); M.SetValue(i + 1, 4 if i in (0, 5) else 1)
    f = BRepBuilderAPI_MakeFace(Geom_BSplineSurface(P, K, K, M, M, 3, 3), 1e-7).Face()
    return BRepPrimAPI_MakePrism(f, gp_Vec(0, 0, -20)).Shape()
def C13():
    vb, vs = nurbs_overlaps()
    bool_case("C13/slab-box", "cut", lambda: ([slab_nurbs(1)], [box(10, 10, 5, 30, 30, 40)]), 32000 - vb)
    s2 = lambda: slab_nurbs(2, 15, 12, 22)
    bool_case("C13/slab-slab", "cut", lambda: ([slab_nurbs(1)], [s2()]), 32000 - vs)
    bool_case("C13/slab+slab", "fuse", lambda: ([slab_nurbs(1)], [s2()]), 64000 - vs)

def tilt(s):
    t = gp_Trsf(); t.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 2, 3)), math.sqrt(2))
    return BRepBuilderAPI_Transform(s, t, True).Shape()
def C14():
    for name, b, V in near_cases():
        bool_case(name, "fuse", lambda: ([tilt(box(0, 0, 0, 10, 10, 10))], [tilt(box(*b))]), V, budget_s=.4)

def C15():
    from OCP.Poly import Poly_Triangulation
    for name, mk in (("rounded-block", rounded_block), ("bracket", bracket2)):
        base = mk()
        for m, par in MODES:
            try:
                t, s = measure(lambda: copy(base), lambda s: (BRepMesh_IncrementalMesh(s, .01, False, .5, par), s)[1])
                n = sum(BRep_Tool.Triangulation_s(f, TopLoc_Location()).NbTriangles() for f in faces(s))
                p = GProp_GProps(); BRepGProp.VolumeProperties_s(s, p, False, False, True)
                rec.add(f"C15/{name}", m, t, volume=p.Mass(), faces=len(faces(s)), valid=None, triangles=n)
            except Exception as e: rec.add(f"C15/{name}", m, error=f"{type(e).__name__}: {e}")

def bbox(s):
    b = Bnd_Box(); BRepBndLib.AddOptimal_s(s, b, False, False); a, c = b.CornerMin(), b.CornerMax()
    return (a.X(), a.Y(), a.Z()), (c.X(), c.Y(), c.Z())
def C16():
    for name, s in (("plate32", perforated(32)), ("bracket2", bracket2())):
        def mass(s, *eps):
            p = GProp_GProps(); BRepGProp.VolumeProperties_s(s, p, *eps); return p
        for mode, eps in (("default", ()), ("eps1e-6", (1e-6,))):
            t, p = measure(lambda: s, lambda s: mass(s, *eps)); rec.add(f"C16/mass/{name}", mode, t, volume=p.Mass())
        def surf(s):
            p = GProp_GProps(); BRepGProp.SurfaceProperties_s(s, p); return p
        t, p = measure(lambda: s, surf); rec.add(f"C16/area/{name}", "default", t, area=p.Mass())
def queries(name, s, hi, want):
    """Up to 100000 queries after 1000 as warmup. If the warmup says that needs over 40 s, only
    as many as fit are run: the row's `queries` says how many, and us_per_query is the mean."""
    N = 100000; g = SplitMix64(16)
    P = [gp_Pnt(*[-.05 * h + g.f64() * 1.1 * h for h in hi]) for _ in range(N)]
    def classify(k):
        c = BRepClass3d_SolidClassifier(s); perf, state, IN, n = c.Perform, c.State, TS.TopAbs_IN, 0
        for p in P[:k]:
            perf(p, 1e-7); n += state() == IN
        return n
    def rays(k):
        D = []
        for _ in range(N):
            z = 2 * g.f64() - 1; a = 2 * PI * g.f64(); q = math.sqrt(1 - z * z); D.append(gp_Dir(q * math.cos(a), q * math.sin(a), z))
        L = [gp_Lin(p, d) for p, d in zip(P[:k], D)]
        x = IntCurvesFace_ShapeIntersector(); x.Load(s, 1e-7)
        t = time.perf_counter(); n = 0
        for l in L:
            x.Perform(l, 0, 1e9); n += x.NbPnt()
        return n, time.perf_counter() - t
    def timed(k):
        nonlocal g
        if want == "rays":
            g = SplitMix64(16); [g.next_u64() for _ in range(3 * N)]
            return rays(k)
        t = time.perf_counter(); n = classify(k); return n, time.perf_counter() - t
    _, t = timed(1000); k = N if t * 100 < 40 else max(1000, int(40 / t) * 1000)
    with Load(): n, t = timed(k)
    rec.add(f"C16/{want}/{name}", "serial", [t * 1e3], queries=k, us_per_query=t / k * 1e6, **{"hits" if want == "rays" else "inside": n})
def C16pp(): queries("plate10", perforated(10), (100, 100, 5), "points")
def C16pb(): queries("bracket2", bracket2(), (40, 30, 40), "points")
def C16rp(): queries("plate10", perforated(10), (100, 100, 5), "rays")
def C16rb(): queries("bracket2", bracket2(), (40, 30, 40), "rays")

def C17():
    from OCP.Message import Message
    m = Message.DefaultMessenger_s()
    for p in list(m.Printers()): m.RemovePrinter(p)
    p = perforated(32); f = os.path.join(tempfile.gettempdir(), "heartwood_plate32.step")
    def write(_):
        w = STEPControl_Writer(); w.Transfer(p, STEPControl_AsIs); w.Write(f); return p
    def read(_):
        r = STEPControl_Reader(); r.ReadFile(f); r.TransferRoots(); return r.OneShape()
    run("C17/export", "serial", lambda: None, write, plate_volume(32))
    rec.rows[-1]["bytes"] = os.path.getsize(f)
    run("C17/import", "serial", lambda: None, read, plate_volume(32))
    os.remove(f)

# ---- distances, clashes, sections ---------------------------------------------------------------
def turned(s, o, axis, angle):
    t = gp_Trsf(); t.SetRotation(gp_Ax1(gp_Pnt(*o), gp_Dir(*axis)), angle)
    return BRepBuilderAPI_Transform(s, t, True).Shape()
def moved(s, d):
    t = gp_Trsf(); t.SetTranslation(gp_Vec(*d)); return BRepBuilderAPI_Transform(s, t, True).Shape()
def dist(a, b):
    d = BRepExtrema_DistShapeShape(a, b)
    if not d.IsDone(): raise RuntimeError("distance not done")
    return d.Value()
def slab(seed, *shift): return slab_nurbs(seed, *shift)
def distance_pairs():
    ring = lambda R, r: BRepPrimAPI_MakeTorus(R, r).Shape()
    return {
        "boxes": lambda: (box(0, 0, 0, 10, 10, 10), turned(box(20, 3, 4, 30, 13, 14), (25, 8, 9), (1, 2, 3), 1.)),
        "rods": lambda: (cyl(0, 0, 0, 2, 20), turned(cyl(9, 0, 0, 3, 20), (9, 0, 10), (1, .2, 0), .8)),
        "rings": lambda: (ring(10, 3), turned(moved(ring(8, 2), (3, 2, 9)), (3, 2, 9), (1, .3, 0), .4)),
        "cone-ring": lambda: (BRepPrimAPI_MakeCone(4, 1, 9).Shape(), turned(moved(ring(8, 2), (14, 2, 9)), (14, 2, 9), (1, .3, 0), 1.1)),
        "plate10-pin": lambda: (perforated(10), cyl(45, 45, -5, 2.5, 20)),
        "plate10-plate10": lambda: (perforated(10), moved(turned(perforated(10), (50, 50, 0), (0, 0, 1), .3), (0, 0, 7))),
        "slab-ball": lambda: (slab(1), sphere(17, 21, 19, 3)),
        "slab-ring": lambda: (slab(1), turned(moved(ring(8, 2), (20, 20, 20)), (20, 20, 20), (1, .3, 0), .4)),
        "slab-slab": lambda: (slab(1), slab(2, 5, 3, 26)),
    }
def C19():
    for name, make in distance_pairs().items():
        a, b = make()                                 # BRepExtrema does not write to its arguments
        try:
            t, d = measure(lambda: None, lambda _: dist(a, b)); rec.add(f"C19/{name}", "serial", t, distance=d)
        except Exception as e: rec.add(f"C19/{name}", "serial", error=f"{type(e).__name__}: {e}")
def C19r():
    """The 250 generic pairs of C18 with the second solid moved 12 along x. One time for all of them."""
    pairs = [p for p in json.load(open(os.path.join(HERE, "pairs.json"))) if not p["lattice"]]
    pairs = [(p["id"], fuzz_solid(p["a"]), moved(fuzz_solid(p["b"]), (12, 0, 0))) for p in pairs]
    out = {}; t0 = time.perf_counter()
    with Load():
        for i, a, b in pairs:
            try: out[i] = dist(a, b)
            except Exception as e: out[i] = f"{type(e).__name__}: {e}"
    rec.add("C19/random", "serial", [(time.perf_counter() - t0) * 1e3], distances=out)
def assembly(n):
    """n x n x n parts 10 apart: plates with a hole, pins that fill it, and pins with play."""
    out = []
    for i in range(n):
        for j in range(n):
            for k in range(n):
                x, y, z = 10. * i, 10. * j, 4. * k
                kind = (i + 2 * j + 3 * k) % 3
                if kind == 0: out.append(boolean("cut", [box(x, y, z, x + 10, y + 10, z + 3)], [cyl(x + 5, y + 5, z - 1, 2, 5)]))
                elif kind == 1: out.append(cyl(x + 5, y + 5, z - 1, 2, 5))
                else: out.append(cyl(x + 5, y + 5, z - 2, 1.9, 6))
    return out
def C20():
    """All pairs of an assembly closer than 0.2, with a box test before each distance."""
    parts = assembly(10); boxes = []
    for p in parts:
        b = Bnd_Box(); BRepBndLib.Add_s(p, b); a, c = b.CornerMin(), b.CornerMax()
        boxes.append((a.X(), a.Y(), a.Z(), c.X(), c.Y(), c.Z()))
    def near(p, q): return all(p[i] <= q[i + 3] + .2 and q[i] <= p[i + 3] + .2 for i in range(3))
    pairs = [(i, j) for i in range(len(parts)) for j in range(i + 1, len(parts)) if near(boxes[i], boxes[j])]
    t0 = time.perf_counter()
    with Load(): n = sum(dist(parts[i], parts[j]) < .2 for i, j in pairs)
    rec.add("C20/assembly1000", "serial", [(time.perf_counter() - t0) * 1e3], parts=len(parts), tested=len(pairs), close=n)
def sections():
    menger2 = lambda: boolean("cut", [box(0, 0, 0, 27, 27, 27)], [box(*t) for t in menger_tools(2)], True)
    return {
        "block-hole": (lambda: boolean("cut", [box(0, 0, 0, 100, 60, 20)], [cyl(50, 30, -5, 10, 30)]), (50, 30, 10), (0, .1, 1)),
        "torus": (torus, (0, 0, 1), (.3, .2, 1)),
        "plate32": (lambda: perforated(32), (0, 0, 2.5), (0, 0, 1)),
        "plate32-across": (lambda: perforated(32), (160, 160, 2.5), (1, .3, .2)),
        "menger2": (menger2, (13.5, 13.5, 13.5), (1, 1, 1)),
        "slab": (lambda: slab(1), (20, 20, 0), (1, .3, .1)),
    }
def C21():
    for name, (make, o, n) in sections().items():
        s = make(); pln = gp_Pln(gp_Pnt(*o), gp_Dir(*n))
        def cut(_):
            x = BRepAlgoAPI_Section(s, pln, False); x.Build()
            if not x.IsDone(): raise RuntimeError("section not done")
            return x.Shape()
        try:
            t, out = measure(lambda: None, cut); rec.add(f"C21/{name}", "serial", t, edges=len(edges(out)))
        except Exception as e: rec.add(f"C21/{name}", "serial", error=f"{type(e).__name__}: {e}")
def C22():
    for name, (make, o, n) in sections().items():
        base = make(); f = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(*o), gp_Dir(*n)), -1000., 1000., -1000., 1000.).Face()
        def cut(x):
            p = BRepAlgoAPI_Splitter(); p.SetArguments(lst([x[0]])); p.SetTools(lst([x[1]])); p.Build()
            if not p.IsDone(): raise RuntimeError("split not done")
            return p.Shape()
        run(f"C22/{name}", "serial", lambda: (copy(base), copy(f)), cut, volume(base))

# ---- sweeps: see cases.md for the shapes --------------------------------------------------------
def wire(es):
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeWire
    w = BRepBuilderAPI_MakeWire()
    for e in es: w.Add(e)
    return w.Wire()
def polygon(points):
    w = BRepBuilderAPI_MakePolygon()
    for q in points: w.Add(gp_Pnt(*q))
    w.Close(); return w.Wire()
def ring(center, normal, r):
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge
    from OCP.gp import gp_Circ
    return wire([BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(*center), gp_Dir(*normal)), r)).Edge()])
def through(sections, ruled):
    from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
    t = BRepOffsetAPI_ThruSections(True, ruled, 1e-6)
    for w in sections: t.AddWire(w)
    t.Build()
    if not t.IsDone(): raise RuntimeError("loft not done")
    return t.Shape()
def shell(spine, profile, mode):
    from OCP.BRepOffsetAPI import BRepOffsetAPI_MakePipeShell
    b = BRepOffsetAPI_MakePipeShell(spine); mode(b); b.SetTolerance(1e-7, 1e-7, 1e-3); b.Add(profile)
    b.Build()
    if not b.IsDone(): raise RuntimeError("sweep not done")
    b.MakeSolid(); return b.Shape()

def C23():
    def hexagons():
        ring = lambda z, r, a: [(r * math.cos(a + k * PI / 3), r * math.sin(a + k * PI / 3), z) for k in range(6)]
        return ring(0, 10, 0), ring(15, 6, 0.35)
    p, q = hexagons()
    def slab(t):
        c = [((1 - t) * a[0] + t * b[0], (1 - t) * a[1] + t * b[1]) for a, b in zip(p, q)]
        return 0.5 * sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(c, c[1:] + c[:1]))
    exact = 15 / 6 * (slab(0) + 4 * slab(0.5) + slab(1))
    run("C23/ruled", "serial", lambda: [polygon(p), polygon(q)], lambda x: through(x, True), exact)
    circles = lambda: [ring((0, 0, 10 * i), (0, 0, 1), r) for i, r in enumerate((10, 14, 8, 12, 10))]
    run("C23/smooth", "serial", circles, lambda x: through(x, False))

POLES = [(-12, 1, 0), (-8, 3, -1), (-3, -4, 1), (1, 2, 4), (5, 5, 1), (9, 0, -2), (12, 3, 0)]
def spline_spine():
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge
    from OCP.Geom import Geom_BSplineCurve
    from OCP.GCPnts import GCPnts_AbscissaPoint
    from OCP.GeomAdaptor import GeomAdaptor_Curve
    poles = col.Array1_gp_Pnt(1, 7)
    for i, q in enumerate(POLES): poles.SetValue(i + 1, gp_Pnt(*q))
    knots, mults = col.Array1_double(1, 5), col.Array1_int(1, 5)
    for i, m in enumerate((4, 1, 1, 1, 4)): knots.SetValue(i + 1, float(i)); mults.SetValue(i + 1, m)
    c = Geom_BSplineCurve(poles, knots, mults, 3)
    return wire([BRepBuilderAPI_MakeEdge(c).Edge()]), GCPnts_AbscissaPoint.Length_s(GeomAdaptor_Curve(c), 1e-10)
def C24():
    # The path leaves along the first two poles. The bar has a side along z x t.
    o, t = POLES[0], [b - a for a, b in zip(*POLES[:2])]
    n = math.sqrt(sum(x * x for x in t)); t = [x / n for x in t]
    m = math.hypot(t[0], t[1]); x = (-t[1] / m, t[0] / m, 0)
    y = (t[1] * x[2] - t[2] * x[1], t[2] * x[0] - t[0] * x[2], t[0] * x[1] - t[1] * x[0])
    at = lambda u, v: tuple(o[i] + u * x[i] + v * y[i] for i in range(3))
    bar = lambda: polygon([at(-1, -0.7), at(1, -0.7), at(1, 0.7), at(-1, 0.7)])
    long = spline_spine()[1]
    # The corrected Frenet frame is the one that turns least.
    least = lambda b: b.SetMode(False)
    run("C24/round", "serial", lambda: (spline_spine()[0], ring(o, t, 1)), lambda x: shell(*x, least), PI * long)
    run("C24/bar", "serial", lambda: (spline_spine()[0], bar()), lambda x: shell(*x, least), 2.8 * long)

def helix(r, pitch, turns):
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge
    from OCP.BRepLib import BRepLib
    from OCP.Geom import Geom_CylindricalSurface
    from OCP.Geom2d import Geom2d_Line
    from OCP.gp import gp_Ax3, gp_Dir2d, gp_Pnt2d
    s = Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), r)
    l = Geom2d_Line(gp_Pnt2d(0, 0), gp_Dir2d(2 * PI, pitch))
    e = BRepBuilderAPI_MakeEdge(l, s, 0., turns * math.hypot(2 * PI, pitch)).Edge()
    w = wire([e]); BRepLib.BuildCurves3d_s(w); return w
def C25():
    long = math.hypot(2 * PI * 10, 4)
    frenet = lambda b: b.SetMode(True)
    upright = lambda b: b.SetMode(gp_Dir(0, 0, 1))
    spring = lambda: (helix(10, 4, 5), ring((10, 0, 0), (0, 2 * PI * 10, 4), 1))
    run("C25/spring", "serial", spring, lambda x: shell(*x, frenet), PI * 5 * long)
    ridge = lambda: polygon([(9, 0, -0.8), (10, 0, -0.3), (10, 0, 0.3), (9, 0, 0.8)])
    # Area times the way of the centroid.
    exact = 2 * PI * 10 * (0.6 * 9.5 + 0.5 * (9 + 1 / 3))
    run("C25/thread", "serial", lambda: (helix(10, 2, 10), ridge()), lambda x: shell(*x, upright), exact)

ALL = dict(C1=C1, C2=C2, C3=C3, C4a=C4_multi, C4b=C4_seq, C5=C5, C6=C6, C7=C7, C8=C8, C9=C9,  C10=C10, C11=C11, C12=C12,
           C13=C13, C14=C14, C15=C15, C16=C16, C16pp=C16pp, C16pb=C16pb, C16rp=C16rp, C16rb=C16rb, C17=C17, C19=C19, C19r=C19r, C20=C20, C21=C21, C22=C22, C23=C23, C24=C24, C25=C25, C9L3m=C9L3m, C9L3s=C9L3s, C4c=C4_seq32)
def fuzz_solid(s):
    d = s["dims"]
    m = {"box": lambda: BRepPrimAPI_MakeBox(*map(float, d)), "cylinder": lambda: BRepPrimAPI_MakeCylinder(*map(float, d)),
         "sphere": lambda: BRepPrimAPI_MakeSphere(float(d[0])), "cone": lambda: BRepPrimAPI_MakeCone(*map(float, d)),
         "torus": lambda: BRepPrimAPI_MakeTorus(*map(float, d))}[s["kind"]]().Shape()
    t = gp_Trsf(); R, T = s["rot"], s["t"]
    t.SetValues(*[float(v) for r in range(3) for v in (*R[r], T[r])])
    return BRepBuilderAPI_Transform(m, t, True).Shape()
def fuzz(start):
    for p in json.load(open(os.path.join(HERE, "pairs.json")))[start:]:
        r = dict(id=p["id"])
        try:
            A, B = fuzz_solid(p["a"]), fuzz_solid(p["b"]); r.update(va=volume(A), vb=volume(B))
            for k in ("fuse", "common", "cut"):
                a, b = copy(A), copy(B)
                t = time.perf_counter(); s = boolean(k, [a], [b]); r[k + "_ms"] = (time.perf_counter() - t) * 1e3
                r[k] = volume(s); r[k + "_valid"] = valid(s)
        except Exception as e: r["error"] = f"{type(e).__name__}: {e}"
        print(json.dumps(r), flush=True)

if __name__ == "__main__":
    if sys.argv[1:2] == ["fuzz"]: fuzz(int(sys.argv[2])); sys.exit()
    for c in sys.argv[1:] or ALL: ALL[c]()
