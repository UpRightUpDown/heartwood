"""OpenCASCADE through the cadquery-ocp wheel. Usage: see pybench.py.

BENCH_OPTIONS chooses from the ways to make booleans faster that its manual names: `parallel`,
`nohistory`, `noinvert` (does not check for solids that are inside out), `boxes` (tight boxes that
follow the axes of the shapes) and `glue` (for shapes that only touch). `triangles` draws with
HLRBRep_PolyAlgo, which works on a mesh, instead of the exact HLRBRep_Algo. BENCH_THREADS limits its threads.
"""
import math, os, sys
from pybench import Kernel, Unsupported, aside, run
from common import FLAT, GREVILLE, KNOTS
from OCP import collections as col
from OCP.BOPAlgo import BOPAlgo_GlueEnum, BOPAlgo_Tools
from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Tool
from OCP.BRepAdaptor import BRepAdaptor_Curve
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse, BRepAlgoAPI_Section, BRepAlgoAPI_Splitter
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeVertex,
                                BRepBuilderAPI_MakeWire)
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepClass3d import BRepClass3d_SolidClassifier
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepLib import BRepLib
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepOffset import BRepOffset_Mode
from OCP.BRepOffsetAPI import (BRepOffsetAPI_DraftAngle, BRepOffsetAPI_MakeOffsetShape, BRepOffsetAPI_MakePipeShell, BRepOffsetAPI_MakeThickSolid,
                               BRepOffsetAPI_ThruSections)
from OCP.BRepPrimAPI import (BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCone, BRepPrimAPI_MakeCylinder,
                             BRepPrimAPI_MakePrism, BRepPrimAPI_MakeSphere, BRepPrimAPI_MakeTorus)
from OCP.GCPnts import GCPnts_AbscissaPoint
from OCP.Geom import Geom_BSplineSurface, Geom_CylindricalSurface
from OCP.Geom2d import Geom2d_Line
from OCP.GeomAPI import GeomAPI_IntSS
from OCP.GeomAbs import GeomAbs_JoinType
from OCP.GProp import GProp_GProps
from OCP.HLRAlgo import HLRAlgo_Projector
from OCP.HLRBRep import HLRBRep_Algo, HLRBRep_HLRToShape, HLRBRep_PolyAlgo, HLRBRep_PolyHLRToShape
from OCP.IntCurvesFace import IntCurvesFace_ShapeIntersector
from OCP.OSD import OSD_ThreadPool
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
from OCP.TopAbs import TopAbs_ShapeEnum as TA, TopAbs_State as TS
from OCP.TopExp import TopExp
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS, TopoDS_Compound
from OCP.gp import gp_Ax2, gp_Ax3, gp_Dir, gp_Dir2d, gp_Lin, gp_Pln, gp_Pnt, gp_Pnt2d, gp_Trsf, gp_Vec

OPTIONS = set(filter(None, os.environ.get("BENCH_OPTIONS", "").split(",")))
PARALLEL = "parallel" in OPTIONS
GLUE = dict(faces=BOPAlgo_GlueEnum.BOPAlgo_GlueFull, parts=BOPAlgo_GlueEnum.BOPAlgo_GlueShift)
ShapeMap = col.IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher
if "BENCH_THREADS" in os.environ: OSD_ThreadPool.DefaultPool_s(int(os.environ["BENCH_THREADS"]))


def listed(shapes):
    l = col.List_TopoDS_Shape()
    for s in shapes: l.Append(s)
    return l
def subs(s, kind):
    m = ShapeMap(); TopExp.MapShapes_s(s, kind, m)
    return [m.FindKey(i) for i in range(1, m.Extent() + 1)]
def named(s, kind, points):
    """The edges or faces that the points lie on."""
    def find():
        parts, out = subs(s, kind), []
        for p in points:
            v = BRepBuilderAPI_MakeVertex(gp_Pnt(*map(float, p))).Vertex()
            out.append(min(parts, key=lambda e: BRepExtrema_DistShapeShape(v, e).Value()))
        return out
    return aside(find)
def axes(s, two=gp_Ax2):
    return two(gp_Pnt(*map(float, s["at"])), gp_Dir(*map(float, s.get("z", (0, 0, 1)))), gp_Dir(*map(float, s.get("x", (1, 0, 0)))))
def at(s):
    """The move from the world frame to that of the shape."""
    t = gp_Trsf(); t.SetTransformation(axes(s, gp_Ax3), gp_Ax3()); return t
def surface(s):
    P, t = col.Array2_gp_Pnt(1, 8, 1, 8), at(s)
    for i in range(8):
        for j in range(8): P.SetValue(i + 1, j + 1, gp_Pnt(GREVILLE[i], GREVILLE[j], s["heights"][i][j]).Transformed(t))
    K, M = col.Array1_double(1, 6), col.Array1_int(1, 6)
    for i in range(6): K.SetValue(i + 1, float(KNOTS[i])); M.SetValue(i + 1, 4 if i in (0, 5) else 1)
    return Geom_BSplineSurface(P, K, K, M, M, 3, 3)
def freeform(s): return BRepBuilderAPI_MakeFace(surface(s), 1e-7).Face()


def polygon(points, t):
    """A closed wire through points, moved by `t`."""
    p = BRepBuilderAPI_MakePolygon()
    for x in points: p.Add(gp_Pnt(*x).Transformed(t))
    p.Close()
    return p.Wire()

def plane(o, n): return gp_Pln(gp_Pnt(*map(float, o)), gp_Dir(*map(float, n)))

class Occt(Kernel):
    def make(self, s):
        k, a, f = s["kind"], axes(s), lambda *names: [float(s[n]) for n in names]
        if k == "block": return BRepPrimAPI_MakeBox(a, *map(float, s["size"])).Shape()
        if k == "cylinder": return BRepPrimAPI_MakeCylinder(a, *f("r", "h")).Shape()
        if k == "cone": return BRepPrimAPI_MakeCone(a, *f("r0", "r1", "h")).Shape()
        if k == "sphere": return BRepPrimAPI_MakeSphere(a, *f("r")).Shape()
        if k == "torus": return BRepPrimAPI_MakeTorus(a, *f("major", "minor")).Shape()
        up = gp_Vec(a.Direction())
        if k == "prism":
            wire = polygon([(x, y, 0) for x, y in s["outline"]], at(s))
            return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire).Face(), up * float(s["h"])).Shape()
        if k == "loft":
            b = BRepOffsetAPI_ThruSections(True, not s["smooth"], 1e-7)
            for f, z in zip(s["scales"], s["heights"]): b.AddWire(polygon([(f * x, f * y, z) for x, y in s["outline"]], at(s)))
            b.CheckCompatibility(False); b.Build()
            return b.Shape()
        if k == "screw":
            # The way is a helix, a straight line on a cylinder. The frame of Frenet turns the profile with it.
            r, z = s["outline"][0]
            rise, turns = s["rise"], s["turns"]
            step = math.hypot(2 * math.pi, rise)
            line = Geom2d_Line(gp_Pnt2d(0, z), gp_Dir2d(2 * math.pi, rise))
            e = BRepBuilderAPI_MakeEdge(line, Geom_CylindricalSurface(axes(s, gp_Ax3), r), 0., step * turns).Edge()
            BRepLib.BuildCurves3d_s(e, 1e-7)
            b = BRepOffsetAPI_MakePipeShell(BRepBuilderAPI_MakeWire(e).Wire())
            b.SetMode(True); b.SetTolerance(1e-7, 1e-7, 1e-5)
            b.Add(polygon([(x, 0, z) for x, z in s["outline"]], at(s))); b.Build()
            if not b.IsDone() or not b.MakeSolid(): raise RuntimeError("the sweep did not finish")
            return b.Shape()
        if k == "slab": return BRepPrimAPI_MakePrism(freeform(s), up * -float(s["depth"])).Shape()
        top = max(map(max, s["heights"]))
        deep = BRepPrimAPI_MakePrism(freeform(s), up * (-2 * top)).Shape()
        return self.boolean(BRepAlgoAPI_Common, [deep], [BRepPrimAPI_MakeBox(a, 40., 40., 2 * top).Shape()])

    def boolean(self, kind, args, tools):
        b = kind(); b.SetArguments(listed(args)); b.SetTools(listed(tools))
        return self.finish(b)
    def finish(self, b):
        b.SetRunParallel(PARALLEL)
        if "nohistory" in OPTIONS: b.SetToFillHistory(False)
        if "noinvert" in OPTIONS: b.SetCheckInverted(False)
        if "boxes" in OPTIONS: b.SetUseOBB(True)
        if "glue" in OPTIONS and self.touching: b.SetGlue(GLUE[self.touching])
        b.Build()
        if not b.IsDone() or b.Shape().IsNull(): raise RuntimeError("the boolean did not finish")
        return b.Shape()
    def union(self, a, b): return self.boolean(BRepAlgoAPI_Fuse, [a], [b])
    def common(self, a, b): return self.boolean(BRepAlgoAPI_Common, [a], [b])
    def cut(self, a, b): return self.boolean(BRepAlgoAPI_Cut, [a], [b])
    def union_all(self, all_): return self.boolean(BRepAlgoAPI_Fuse, all_[:1], all_[1:])
    def cut_all(self, a, tools): return self.boolean(BRepAlgoAPI_Cut, [a], tools)

    def blend(self, f, edges, size):
        for e in edges: f.Add(size, TopoDS.Edge(e))
        f.Build()
        if not f.IsDone(): raise RuntimeError("the blend did not finish")
        return f.Shape()
    def fillet(self, a, edges, r): return self.blend(BRepFilletAPI_MakeFillet(a), named(a, TA.TopAbs_EDGE, edges), float(r))
    def chamfer(self, a, edges, d): return self.blend(BRepFilletAPI_MakeChamfer(a), named(a, TA.TopAbs_EDGE, edges), float(d))
    def shell(self, a, open_, t):
        m = BRepOffsetAPI_MakeThickSolid()
        m.MakeThickSolidByJoin(a, listed(named(a, TA.TopAbs_FACE, open_)), -float(t), 1e-3); m.Build()
        return m.Shape()
    def grown(self, a, d, join):
        m = BRepOffsetAPI_MakeOffsetShape()
        m.PerformByJoin(a, float(d), 1e-5, BRepOffset_Mode.BRepOffset_Skin, False, False, join)
        if not m.IsDone(): raise RuntimeError("the offset did not finish")
        return m.Shape()
    def offset(self, a, d): return self.grown(a, d, GeomAbs_JoinType.GeomAbs_Arc)
    def offset_faces(self, a, faces, d):
        # It moves all faces. The cases ask for nothing else.
        if len(faces) != len(aside(lambda: subs(a, TA.TopAbs_FACE))): raise Unsupported
        return self.grown(a, d, GeomAbs_JoinType.GeomAbs_Intersection)
    def draft(self, a, faces, o, pull, angle):
        m, way, level = BRepOffsetAPI_DraftAngle(a), gp_Dir(*map(float, pull)), plane(o, pull)
        for f in named(a, TA.TopAbs_FACE, faces):
            m.Add(TopoDS.Face(f), way, angle, level)
            if not m.AddDone(): raise RuntimeError("the draft of a face did not finish")
        m.Build()
        if not m.IsDone(): raise RuntimeError("the draft did not finish")
        return m.Shape()
    def placement(self, to): return TopLoc_Location(at(to))
    def place(self, a, to): return a.Moved(to)

    def volume(self, a, *eps):
        p = GProp_GProps(); BRepGProp.VolumeProperties_s(a, p, *eps); return p.Mass()
    def volume_all(self, all):
        # Copies share one shape, and a move does not change its volume. So one measure does for a row of them.
        total, last = 0.0, None
        for a in all:
            if last is None or not a.IsPartner(last): last, v = a, self.volume(a)
            total += v
        return total
    def exact_volume(self, a): return self.volume(a, 1e-10)
    def check(self, a): return None if BRepCheck_Analyzer(a).IsValid() else "BRepCheck_Analyzer finds it invalid"
    def counts(self, a): return [len(subs(a, k)) for k in (TA.TopAbs_FACE, TA.TopAbs_EDGE, TA.TopAbs_VERTEX)]

    def mesh(self, a, chord, angle):
        BRepMesh_IncrementalMesh(a, chord, False, angle, PARALLEL)
        return a
    def mesh_facts(self, a):
        n = sum(BRep_Tool.Triangulation_s(TopoDS.Face(f), TopLoc_Location()).NbTriangles() for f in subs(a, TA.TopAbs_FACE))
        p = GProp_GProps(); BRepGProp.VolumeProperties_s(a, p, False, False, True)
        return n, p.Mass()
    def questions(self, asked):
        if len(asked[0]) == 3: return [gp_Pnt(*p) for p in asked]
        return [gp_Lin(gp_Pnt(*p), gp_Dir(*d)) for p, d in asked]
    def inside(self, a, points):
        c = BRepClass3d_SolidClassifier(a); perform, state, IN, n = c.Perform, c.State, TS.TopAbs_IN, 0
        for p in points:
            perform(p, 1e-7); n += state() == IN
        return n
    def hits(self, a, rays):
        x = IntCurvesFace_ShapeIntersector(); x.Load(a, 1e-7); n = 0
        for r in rays:
            x.Perform(r, 0, 1e9); n += x.NbPnt()
        return n
    def distance(self, a, b):
        d = BRepExtrema_DistShapeShape(a, b)
        if not d.IsDone(): raise RuntimeError("the distance did not finish")
        return d.Value()
    def clashes(self, all_, d):
        """It has no call for this. Boxes find the pairs that can be close, which does not count."""
        def near():
            boxes = []
            for s in all_:
                b = Bnd_Box(); BRepBndLib.Add_s(s, b); lo, hi = b.CornerMin(), b.CornerMax()
                boxes.append(((lo.X(), lo.Y(), lo.Z()), (hi.X(), hi.Y(), hi.Z())))
            close = lambda p, q: all(p[0][k] <= q[1][k] + d and q[0][k] <= p[1][k] + d for k in range(3))
            return [(i, j) for i in range(len(all_)) for j in range(i + 1, len(all_)) if close(boxes[i], boxes[j])]
        return sum(self.distance(all_[i], all_[j]) < d for i, j in aside(near))
    def section(self, a, o, n):
        b = BRepAlgoAPI_Section(a, plane(o, n), False)
        return self.finish(b)
    def section_area(self, out):
        # It returns curves only. They divide the plane into faces, and each curve has the solid on one side.
        wires, plane_ = TopoDS_Compound(), TopoDS_Compound()
        if BOPAlgo_Tools.EdgesToWires_s(out, wires) or not BOPAlgo_Tools.WiresToFaces_s(wires, plane_): raise RuntimeError("the curves bound no face")
        faces = subs(plane_, TA.TopAbs_FACE)
        edges, beside = ShapeMap(), {}
        TopExp.MapShapes_s(plane_, TA.TopAbs_EDGE, edges)
        for i, f in enumerate(faces):
            for e in subs(f, TA.TopAbs_EDGE): beside.setdefault(edges.FindIndex(e), []).append(i)
        found, now, solid, area = set(), {i for fs in beside.values() if len(fs) == 1 for i in fs}, True, 0.0
        while now:
            for i in now if solid else ():
                p = GProp_GProps(); BRepGProp.SurfaceProperties_s(faces[i], p, 1e-10); area += p.Mass()
            found |= now
            now, solid = {j for fs in beside.values() if now.intersection(fs) for j in fs} - found, not solid
        return area
    def split(self, a, o, n):
        f = BRepBuilderAPI_MakeFace(plane(o, n), -1000., 1000., -1000., 1000.).Face()
        both = self.boolean(BRepAlgoAPI_Splitter, [a], [f])
        return subs(both, TA.TopAbs_SOLID)
    def cross(self, a, b):
        i = GeomAPI_IntSS(surface(a), surface(b), 1e-7)
        if not i.IsDone(): raise RuntimeError("the intersection did not finish")
        out = []
        for n in range(1, i.NbLines() + 1):
            c = i.Line(n); u, v = c.FirstParameter(), c.LastParameter()
            # A few hundred points, to know the length. That is not part of the work.
            out.append(aside(lambda: [c.Value(u + (v - u) * k / 400).Coord() for k in range(401)]))
        return out
    def drawing(self, a, way, chord):
        eye = HLRAlgo_Projector(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(*(-float(x) for x in way))))
        if "triangles" in OPTIONS:
            # The angle is that of the cases with a mesh.
            BRepMesh_IncrementalMesh(a, chord, False, 0.5, PARALLEL)
            h, s = HLRBRep_PolyAlgo(), HLRBRep_PolyHLRToShape()
            h.Load(a); h.Projector(eye); h.Update(); s.Update(h)
        else:
            h = HLRBRep_Algo()
            h.Add(a, 0); h.Projector(eye); h.Update(); h.Hide()
            s = HLRBRep_HLRToShape(h)
        return [[getattr(s, f"{kind}{seen}Compound")() for kind in ("", "Rg1Line", "OutLine")] for seen in "VH"]
    def lines(self, out):
        def length(c):
            if c is None or c.IsNull(): return 0.0
            BRepLib.BuildCurves3d_s(c)
            # Edges of other shapes can share a curve, so ask for each of them and not for those that differ.
            return sum(GCPnts_AbscissaPoint.Length_s(BRepAdaptor_Curve(TopoDS.Edge(e))) for e in subs(c, TA.TopAbs_EDGE))
        return [sum(map(length, kinds)) for kinds in out]
    def save(self, a, path):
        w = STEPControl_Writer(); w.Transfer(a, STEPControl_AsIs); w.Write(path)
        return path
    def load(self, path):
        r = STEPControl_Reader(); r.ReadFile(path); r.TransferRoots()
        return r.OneShape()


def quiet():
    """OpenCASCADE tells the screen about every file."""
    from OCP.Message import Message
    m = Message.DefaultMessenger_s()
    for p in list(m.Printers()): m.RemovePrinter(p)

if __name__ == "__main__":
    quiet(); run(Occt(), sys.argv[1:])
