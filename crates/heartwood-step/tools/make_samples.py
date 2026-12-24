"""Makes many kinds of STEP files with OpenCASCADE, for the test in tests/fuzz.rs
to damage.

Needs the `cadquery-ocp` package from PyPI.

    python make_samples.py FOLDER
    HEARTWOOD_FUZZ_FILES=FOLDER HEARTWOOD_FUZZ=100000 \
        cargo test -p heartwood-step --release --test fuzz
"""

import math
import os
import sys

from OCP import collections
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
from OCP.BRepBuilderAPI import (
    BRepBuilderAPI_MakeEdge,
    BRepBuilderAPI_MakeFace,
    BRepBuilderAPI_MakeWire,
    BRepBuilderAPI_NurbsConvert,
    BRepBuilderAPI_Transform,
)
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepOffsetAPI import (
    BRepOffsetAPI_MakePipe,
    BRepOffsetAPI_MakeThickSolid,
    BRepOffsetAPI_ThruSections,
)
from OCP.BRepPrimAPI import (
    BRepPrimAPI_MakeBox,
    BRepPrimAPI_MakeCone,
    BRepPrimAPI_MakeCylinder,
    BRepPrimAPI_MakePrism,
    BRepPrimAPI_MakeRevol,
    BRepPrimAPI_MakeSphere,
    BRepPrimAPI_MakeTorus,
)
from OCP.GC import GC_MakeArcOfCircle
from OCP.GeomAPI import GeomAPI_PointsToBSpline
from OCP.gp import gp_Ax1, gp_Ax2, gp_Circ, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec
from OCP.Interface import Interface_Static
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_StepModelType as Mode
from OCP.STEPControl import STEPControl_Writer
from OCP.TCollection import TCollection_ExtendedString
from OCP.TDataStd import TDataStd_Name
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS
from OCP.XCAFDoc import XCAFDoc_DocumentTool

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
to_edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge
to_wire = getattr(TopoDS, "Wire_s", None) or TopoDS.Wire
# The settings below exist only once a writer has been made.
STEPControl_Writer()


def axis(p=(0, 0, 0), d=(0, 0, 1)):
    return gp_Ax2(gp_Pnt(*p), gp_Dir(*d))


def box(p, *size):
    return BRepPrimAPI_MakeBox(gp_Pnt(*p), *size).Shape()


def rod(p, d, r, h):
    return BRepPrimAPI_MakeCylinder(axis(p, d), r, h).Shape()


def cut(a, *tools):
    for b in tools:
        a = BRepAlgoAPI_Cut(a, b).Shape()
    return a


def parts(shape, kind):
    e = TopExp_Explorer(shape, kind)
    while e.More():
        yield e.Current()
        e.Next()


def wire(*edges):
    w = BRepBuilderAPI_MakeWire()
    for e in edges:
        w.Add(e)
    return w.Wire()


def circle(p, d, r):
    return wire(BRepBuilderAPI_MakeEdge(gp_Circ(axis(p, d), r)).Edge())


def polygon(*points):
    ends = zip(points, points[1:] + points[:1])
    return wire(*(BRepBuilderAPI_MakeEdge(gp_Pnt(*a), gp_Pnt(*b)).Edge() for a, b in ends))


def spline(*points):
    list_ = collections.Array1_gp_Pnt(1, len(points))
    for i, p in enumerate(points):
        list_.SetValue(i + 1, gp_Pnt(*p))
    return BRepBuilderAPI_MakeEdge(GeomAPI_PointsToBSpline(list_).Curve()).Edge()


def loft(ruled, *wires):
    t = BRepOffsetAPI_ThruSections(True, ruled)
    for w in wires:
        t.AddWire(to_wire(w))
    t.Build()
    return t.Shape()


def rounded(shape, r, make=BRepFilletAPI_MakeFillet, some=slice(None)):
    f = make(shape)
    # Every edge comes once for each of its two faces.
    seen = []
    for e in parts(shape, T.TopAbs_EDGE):
        if not any(e.IsSame(x) for x in seen):
            seen.append(e)
    for e in seen[some]:
        f.Add(r, to_edge(e))
    return f.Shape()


def hollow(shape, t):
    lid = collections.List_TopoDS_Shape()
    lid.Append(next(parts(shape, T.TopAbs_FACE)))
    m = BRepOffsetAPI_MakeThickSolid()
    m.MakeThickSolidByJoin(shape, lid, t, 1e-4)
    return m.Shape()


def moved(shape, t):
    return BRepBuilderAPI_Transform(shape, t, True).Shape()


def turn(d, angle, by=(0, 0, 0)):
    a, b = gp_Trsf(), gp_Trsf()
    a.SetRotation(gp_Ax1(gp_Pnt(1, 2, 3), gp_Dir(*d)), angle)
    b.SetTranslation(gp_Vec(*by))
    return b * a


def mirror():
    t = gp_Trsf()
    t.SetMirror(axis((1, 2, 3), (1, 2, 0.5)))
    return t


block = box((0, 0, 0), 10, 8, 6)
flange = cut(
    BRepAlgoAPI_Fuse(rod((0, 0, 0), (0, 0, 1), 20, 4), rod((0, 0, 0), (0, 0, 1), 8, 15)).Shape(),
    rod((0, 0, -1), (0, 0, 1), 5, 20),
    *(rod((15 * math.cos(a), 15 * math.sin(a), -1), (0, 0, 1), 1.5, 9) for a in range(6)),
)
arc = GC_MakeArcOfCircle(gp_Pnt(3, 0, 0), gp_Pnt(5, 0, 2), gp_Pnt(3, 0, 4)).Value()
profile = wire(
    BRepBuilderAPI_MakeEdge(arc).Edge(),
    BRepBuilderAPI_MakeEdge(gp_Pnt(3, 0, 4), gp_Pnt(3, 0, 0)).Edge(),
)
bead = BRepPrimAPI_MakeRevol(
    BRepBuilderAPI_MakeFace(profile).Face(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 4.0
).Shape()
wave = wire(
    spline((0, 0, 0), (3, 1, 0), (6, -1, 0), (10, 0, 0)),
    BRepBuilderAPI_MakeEdge(gp_Pnt(10, 0, 0), gp_Pnt(5, 7, 0)).Edge(),
    BRepBuilderAPI_MakeEdge(gp_Pnt(5, 7, 0), gp_Pnt(0, 0, 0)).Edge(),
)
path = wire(spline((0, 0, 0), (0, 4, 8), (6, 6, 14), (14, 2, 18)))
SHAPES = {
    "block": block,
    "flange": flange,
    "bead": bead,
    "rounded": rounded(block, 1.0),
    "chamfered": rounded(block, 0.8, BRepFilletAPI_MakeChamfer),
    "some_rounded": rounded(flange, 0.3, some=slice(0, 3)),
    "hollow": hollow(block, -0.7),
    "loft": loft(False, circle((0, 0, 0), (0, 0, 1), 4), circle((1, 0, 5), (0, 0, 1), 2),
                 circle((0, 2, 9), (0, 0, 1), 5)),
    "square_to_round": loft(True, polygon((-3, -3, 0), (3, -3, 0), (3, 3, 0), (-3, 3, 0)),
                            circle((0, 0, 7), (0, 0, 1), 2)),
    "pipe": BRepOffsetAPI_MakePipe(
        path, BRepBuilderAPI_MakeFace(circle((0, 0, 0), (0, 1, 2), 1)).Face()
    ).Shape(),
    "wave": BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wave).Face(), gp_Vec(1, 1, 6)).Shape(),
    "cone": BRepPrimAPI_MakeCone(axis(), 5, 0, 9).Shape(),
    "ring": BRepPrimAPI_MakeTorus(axis((1, 2, 3), (1, 1, 1)), 7, 2).Shape(),
    "cavity": cut(block, BRepPrimAPI_MakeSphere(gp_Pnt(5, 4, 3), 2).Shape()),
    "lens": BRepAlgoAPI_Common(
        BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 0), 5).Shape(),
        BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 6), 5).Shape(),
    ).Shape(),
    "crossed": BRepAlgoAPI_Fuse(rod((0, 0, -9), (0, 0, 1), 3, 18), rod((-9, 0, 0), (1, 0, 0), 2, 18))
    .Shape(),
}


def put(name, shape, mode=Mode.STEPControl_AsIs, unit="MM", schema="AP214IS", pcurves=0):
    for key, value in (("unit", unit), ("schema", schema)):
        Interface_Static.SetCVal_s(f"write.step.{key}", value)
    Interface_Static.SetIVal_s("write.surfacecurve.mode", pcurves)
    w = STEPControl_Writer()
    w.Transfer(shape, mode)
    w.Write(os.path.join(out, f"{name}.step"))


for i, (name, shape) in enumerate(SHAPES.items()):
    schema = ["AP203", "AP214IS", "AP242DIS"][i % 3]
    put(name, shape, unit=["MM", "INCH", "M", "CM"][i % 4], schema=schema, pcurves=i % 2)
for name in "block", "flange", "bead", "crossed":
    put(f"{name}_nurbs", BRepBuilderAPI_NurbsConvert(SHAPES[name]).Shape(), pcurves=1)
    put(f"{name}_mirrored", moved(SHAPES[name], mirror()))
put("shells", flange, Mode.STEPControl_ShellBasedSurfaceModel)
put("wires", flange, Mode.STEPControl_GeometricCurveSet)


def assembly(name, schema, *levels):
    """Each level is a list of shapes, and has the level before it in two places."""
    Interface_Static.SetCVal_s("write.step.schema", schema)
    doc = TDocStd_Document(TCollection_ExtendedString("XmlOcaf"))
    tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
    known, last = {}, None
    for i, level in enumerate(levels):
        this = tool.NewShape()
        TDataStd_Name.Set_s(this, TCollection_ExtendedString(f"Gruppe ä{i}"))
        for k, part in enumerate(level):
            if part not in known:
                known[part] = tool.AddShape(SHAPES[part], False)
                TDataStd_Name.Set_s(known[part], TCollection_ExtendedString(part))
            place = turn((1, k, 2), 0.7 * k, (30 * k, 0, 0))
            tool.AddComponent(this, known[part], TopLoc_Location(place))
        for k in range(2 if last else 0):
            place = mirror() if k else turn((0, 0, 1), 1, (0, 40, 0))
            tool.AddComponent(this, last, TopLoc_Location(place))
        last = this
    tool.UpdateAssemblies()
    w = STEPCAFControl_Writer()
    w.Transfer(doc, Mode.STEPControl_AsIs)
    w.Write(os.path.join(out, f"{name}.step"))


assembly("kit", "AP214IS", ["block", "cone"], ["ring", "block"], ["flange"])
assembly("kit_242", "AP242DIS", ["lens", "loft"], ["cavity"], ["lens"], ["bead"])
assembly("kit_203", "AP203", ["wave", "wave", "wave"], ["pipe"])
