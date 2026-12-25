"""Makes the files in tests/data with OpenCASCADE.

Needs the `cadquery-ocp` package from PyPI. Next to the files it writes
`expected.txt`: for each file the number of solids and faces, the volume and the
box, as OpenCASCADE measures them.

    python make_data.py ../tests/data
"""

import os
import re
import sys

from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Builder
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_NurbsConvert
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepPrimAPI import (
    BRepPrimAPI_MakeBox,
    BRepPrimAPI_MakeCone,
    BRepPrimAPI_MakeCylinder,
    BRepPrimAPI_MakeSphere,
    BRepPrimAPI_MakeTorus,
)
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec
from OCP.GProp import GProp_GProps
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_StepModelType as Mode
from OCP.STEPControl import STEPControl_Writer
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS, TopoDS_Compound

out = sys.argv[1]
expected = []
to_edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge
# The settings below exist only once a writer has been made.
STEPControl_Writer()


def parts(shape, kind):
    e = TopExp_Explorer(shape, kind)
    while e.More():
        yield e.Current()
        e.Next()


def compound(*shapes):
    c = TopoDS_Compound()
    b = BRep_Builder()
    b.MakeCompound(c)
    for s in shapes:
        b.Add(c, s)
    return c


def save(name, shape, mode=Mode.STEPControl_AsIs, unit="MM", assembly=0, pcurves=0):
    Interface_Static.SetCVal_s("write.step.unit", unit)
    Interface_Static.SetIVal_s("write.step.assembly", assembly)
    Interface_Static.SetIVal_s("write.surfacecurve.mode", pcurves)
    w = STEPControl_Writer()
    w.Transfer(shape, mode)
    path = os.path.join(out, name + ".step")
    w.Write(path)
    # The time and the name of the machine do not belong in a repository.
    text = open(path, encoding="ascii").read()
    text = re.sub(r"FILE_NAME\(.*?\);", "FILE_NAME('%s','',(''),(''),'','','');" % name, text, flags=re.S)
    with open(path, "w", encoding="ascii", newline="\n") as f:
        f.write(text)
    p = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, p, 1e-9)
    b = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, b, False, False)
    b.SetGap(0.0)
    lo, hi = b.CornerMin(), b.CornerMax()
    solids = len(list(parts(shape, T.TopAbs_SOLID)))
    faces = len(list(parts(shape, T.TopAbs_FACE)))
    nums = [p.Mass(), lo.X(), lo.Y(), lo.Z(), hi.X(), hi.Y(), hi.Z()]
    expected.append(" ".join([name, str(solids), str(faces)] + ["%.9g" % x for x in nums]))


def box(x, y, z, a, b, c):
    return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), a, b, c).Shape()


def cylinder(p, d, r, h):
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(*p), gp_Dir(*d)), r, h).Shape()


ax = gp_Ax2(gp_Pnt(1, 2, 3), gp_Dir(0.2, -0.3, 1))
solids = [
    BRepPrimAPI_MakeCylinder(ax, 2, 5).Shape(),
    BRepPrimAPI_MakeCone(ax, 3, 1, 4).Shape(),
    BRepPrimAPI_MakeCone(ax, 3, 0, 4).Shape(),
    BRepPrimAPI_MakeCone(ax, 0, 2, 4).Shape(),
    BRepPrimAPI_MakeSphere(ax, 2).Shape(),
    BRepPrimAPI_MakeTorus(ax, 4, 1).Shape(),
]
save("primitives", compound(*solids))
save("primitives_pcurves", compound(*solids), pcurves=1)

block = box(0, 0, 0, 30, 20, 10)
fillet = BRepFilletAPI_MakeFillet(block)
for e in parts(block, T.TopAbs_EDGE):
    fillet.Add(2.0, to_edge(e))
rounded = BRepAlgoAPI_Cut(fillet.Shape(), cylinder((15, 10, -1), (0, 0, 1), 4, 20)).Shape()
save("rounded_block", rounded, unit="INCH")

cross = BRepAlgoAPI_Fuse(cylinder((0, 0, -5), (0, 0, 1), 2, 10), cylinder((-6, 0.3, 0), (1, 0, 0), 1, 12))
save("crossed_cylinders", cross.Shape())

hollow = BRepAlgoAPI_Cut(box(-5, -5, -5, 10, 10, 10), BRepPrimAPI_MakeSphere(2).Shape()).Shape()
save("hollow_block", hollow)

ball = BRepAlgoAPI_Common(BRepPrimAPI_MakeSphere(5).Shape(), box(-4, -4, -4, 8, 8, 8)).Shape()
save("ball_in_a_box", ball)

shell = next(parts(block, T.TopAbs_SHELL))
save("surface_model", shell, mode=Mode.STEPControl_ShellBasedSurfaceModel)

# The same bolt twice, turned and moved, on a plate, two levels deep.
bolt = BRepAlgoAPI_Fuse(cylinder((0, 0, 0), (0, 0, 1), 2, 8), cylinder((0, 0, 8), (0, 0, 1), 4, 3)).Shape()
turn, shift = gp_Trsf(), gp_Trsf()
turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 0.5)
shift.SetTranslation(gp_Vec(20, 0, 0))
pair = compound(bolt, bolt.Moved(TopLoc_Location(shift.Multiplied(turn))))
up = gp_Trsf()
up.SetTranslation(gp_Vec(3, 4, 10))
save("assembly", compound(block, pair.Moved(TopLoc_Location(up))), assembly=1)

with open(os.path.join(out, "expected.txt"), "w", newline="\n") as f:
    f.write("\n".join(expected) + "\n")

# Parts in a mirrored place. The normals in the file are right, and the loops
# run the wrong way round.
plain = BRepPrimAPI_MakeBox(4.0, 3.0, 2.0).Shape()
drill = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1, 1, -1), gp_Dir(0, 0, 1)), 0.5, 5.0).Shape()
drilled = BRepAlgoAPI_Cut(plain, drill).Shape()
rounding = BRepFilletAPI_MakeFillet(plain)
rounding.Add(0.4, to_edge(next(parts(plain, T.TopAbs_EDGE))))
mirror = gp_Trsf()
mirror.SetMirror(gp_Ax2(gp_Pnt(10, 0, 0), gp_Dir(1, 0, 0)))
images = []
for i, s in enumerate([
    drilled,
    rounding.Shape(),
    BRepBuilderAPI_NurbsConvert(drilled).Shape(),
    BRepPrimAPI_MakeSphere(2.0).Shape(),
    BRepPrimAPI_MakeCone(2.0, 1.0, 3.0).Shape(),
    hollow,
]):
    move = gp_Trsf()
    move.SetTranslation(gp_Vec(0, 20.0 * i, 0))
    images.append(s.Located(TopLoc_Location(move.Multiplied(mirror)), False))
save("mirrored", compound(*images))


# A rounded rim. For the lower one of a rod, OpenCASCADE writes the loop of the
# rounding the wrong way round, and all other loops the right way.
def rim(shape, *numbers):
    seen = []
    for edge in parts(shape, T.TopAbs_EDGE):
        if not any(edge.IsSame(s) for s in seen):
            seen.append(edge)
    f = BRepFilletAPI_MakeFillet(shape)
    for n in numbers:
        f.Add(0.7, to_edge(seen[n]))
    return f.Shape()


up, along = (0, 0, 1), (1, 0, 0)
cross = BRepAlgoAPI_Fuse(cylinder((0, 0, -9), up, 3, 18), cylinder((-9, 0, 0), along, 2, 18))
save("rims", compound(
    rim(cylinder((40, 0, 0), up, 8, 4), 0, 2),
    rim(BRepAlgoAPI_Cut(box(20, 0, 0, 9, 9, 8), cylinder((25, 5, -1), up, 2, 11)).Shape(), 13),
    rim(cross.Shape(), 3),
))
