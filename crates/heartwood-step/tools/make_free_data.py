"""Makes the files with free-form faces in tests/data with OpenCASCADE.

Needs the `cadquery-ocp` package from PyPI. Next to the files it writes
`expected_free.txt`: for each solid of each file its number, a name, the number
of faces that Heartwood should find and the volume. A face with creases counts
once for each of its smooth parts.

The volumes are OpenCASCADE's where it can work them out. For solids on splines
that close or have corners it is wrong in the second digit, so there the volume
comes from a formula, or from an integral along the profile.

    python make_free_data.py ../tests/data
"""

import math
import os
import re
import sys

from OCP.BRep import BRep_Builder
from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
from OCP.BRepBuilderAPI import (
    BRepBuilderAPI_MakeEdge,
    BRepBuilderAPI_MakeFace,
    BRepBuilderAPI_MakePolygon,
    BRepBuilderAPI_MakeWire,
    BRepBuilderAPI_NurbsConvert,
)
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakePipe, BRepOffsetAPI_ThruSections
from OCP.BRepPrimAPI import (
    BRepPrimAPI_MakeBox,
    BRepPrimAPI_MakeCone,
    BRepPrimAPI_MakeCylinder,
    BRepPrimAPI_MakePrism,
    BRepPrimAPI_MakeRevol,
    BRepPrimAPI_MakeTorus,
)
from OCP.Geom import Geom_BSplineCurve, Geom_BSplineSurface, Geom_Ellipse, Geom_TrimmedCurve
from OCP.GeomAPI import GeomAPI_Interpolate
from OCP.gp import gp_Ax1, gp_Ax2, gp_Circ, gp_Dir, gp_Pnt, gp_Vec
from OCP.GProp import GProp_GProps
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_StepModelType as Mode
from OCP.STEPControl import STEPControl_Writer
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS, TopoDS_Compound


def kind(*names):
    """A class that has moved between versions of the package."""
    for module, name in names:
        try:
            return getattr(__import__("OCP." + module, fromlist=[name]), name)
        except (ImportError, AttributeError):
            pass
    raise ImportError(names)


Points = kind(("TColgp", "TColgp_Array1OfPnt"), ("collections", "Array1_gp_Pnt"))
PointList = kind(("TColgp", "TColgp_HArray1OfPnt"), ("collections", "HArray1_gp_Pnt"))
Grid = kind(("TColgp", "TColgp_Array2OfPnt"), ("collections", "Array2_gp_Pnt"))
Reals = kind(("TColStd", "TColStd_Array1OfReal"), ("collections", "Array1_double"), ("collections", "Array1_float"))
Ints = kind(("TColStd", "TColStd_Array1OfInteger"), ("collections", "Array1_int"))
to_edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge
STEPControl_Writer()

out = sys.argv[1]
expected = []
AXIS = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1))


def fill(array, values):
    for i, x in enumerate(values):
        array.SetValue(i + 1, x)
    return array


def pnt(p):
    return gp_Pnt(*map(float, p))


def spline(knots, mults, points, degree=3):
    return Geom_BSplineCurve(
        fill(Points(1, len(points)), map(pnt, points)),
        fill(Reals(1, len(knots)), map(float, knots)),
        fill(Ints(1, len(mults)), mults),
        degree,
    )


def through(points, closed=False):
    i = GeomAPI_Interpolate(fill(PointList(1, len(points)), map(pnt, points)), closed, 1e-9)
    i.Perform()
    return i.Curve()


def patch(net, u, v, degrees=(3, 3)):
    grid = Grid(1, len(net), 1, len(net[0]))
    for i, row in enumerate(net):
        for j, p in enumerate(row):
            grid.SetValue(i + 1, j + 1, pnt(p))
    knots = [fill(Reals(1, len(k)), map(float, k)) for k, _ in (u, v)]
    mults = [fill(Ints(1, len(m)), m) for _, m in (u, v)]
    return Geom_BSplineSurface(grid, *knots, *mults, *degrees, False, False)


def edge(*what):
    return BRepBuilderAPI_MakeEdge(*what).Edge()


def line(a, b):
    return edge(pnt(a), pnt(b))


def wire(*edges):
    w = BRepBuilderAPI_MakeWire()
    for e in edges:
        w.Add(e)
    return w.Wire()


def polygon(points):
    p = BRepBuilderAPI_MakePolygon()
    for q in points:
        p.Add(pnt(q))
    p.Close()
    return p.Wire()


def face(*what):
    return BRepBuilderAPI_MakeFace(*what).Face()


def prism(profile, way):
    return BRepPrimAPI_MakePrism(profile, gp_Vec(*map(float, way))).Shape()


def turned(profile, *angle):
    return BRepPrimAPI_MakeRevol(profile, AXIS, *angle).Shape()


def loft(*wires):
    t = BRepOffsetAPI_ThruSections(True, False, 1e-6)
    for w in wires:
        t.AddWire(w)
    t.Build()
    return t.Shape()


def cylinder(p, d, r, h):
    return BRepPrimAPI_MakeCylinder(gp_Ax2(pnt(p), gp_Dir(*d)), float(r), float(h)).Shape()


def cut(a, b):
    return BRepAlgoAPI_Cut(a, b).Shape()


def parts(shape, what):
    e = TopExp_Explorer(shape, what)
    while e.More():
        yield e.Current()
        e.Next()


def ring(z, r):
    return wire(edge(gp_Circ(gp_Ax2(pnt((0, 0, z)), gp_Dir(0, 0, 1)), float(r))))


def star(z, r):
    at = [(math.pi * k / 3, r if k % 2 else 0.6 * r) for k in range(6)]
    return polygon([(q * math.cos(a), q * math.sin(a), z) for a, q in at])


def flower(z, r):
    at = [(2 * math.pi * i / 20, r * (1 + 0.2 * math.cos(math.pi * i / 2))) for i in range(20)]
    return through([(q * math.cos(a), q * math.sin(a), z) for a, q in at], True)


GAUSS = [
    (0.06943184420297371, 0.17392742256872692),
    (0.33000947820757187, 0.32607257743127307),
    (0.6699905217924281, 0.32607257743127307),
    (0.9305681557970263, 0.17392742256872692),
]


def integral(curve, f):
    """Of `f(point, derivative)` along a spline."""
    total, p, d = 0.0, gp_Pnt(), gp_Vec()
    knots = [curve.Knot(i + 1) for i in range(curve.NbKnots())]
    for a, b in zip(knots, knots[1:]):
        h = (b - a) / 16
        for i, (x, w) in ((i, g) for i in range(16) for g in GAUSS):
            curve.D1(a + h * (i + x), p, d)
            total += w * h * f(p, d)
    return abs(total)


def area(curve):
    """Inside a closed curve at constant z."""
    return integral(curve, lambda p, d: 0.5 * (p.X() * d.Y() - p.Y() * d.X()))


def turned_volume(curve):
    """Between the z axis and a curve in the plane y = 0, turned about the axis."""
    return integral(curve, lambda p, d: math.pi * p.X() ** 2 * d.Z())


def volume(shape):
    p = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, p, 1e-9)
    return p.Mass()


def save(file, *solids):
    """Each solid with a name, the number of faces and the volume if known."""
    c, b = TopoDS_Compound(), BRep_Builder()
    b.MakeCompound(c)
    for i, (name, shape, faces, known) in enumerate(solids):
        # Next to each other, so that a viewer shows them all.
        b.Add(c, shape)
        v = known if known else volume(shape)
        expected.append("%s %d %s %d %.12g" % (file, i, name, faces, v))
    Interface_Static.SetIVal_s("write.step.assembly", 0)
    w = STEPControl_Writer()
    w.Transfer(c, Mode.STEPControl_AsIs)
    path = os.path.join(out, file + ".step")
    w.Write(path)
    # The time and the name of the machine do not belong in a repository.
    text = open(path, encoding="ascii").read()
    text = re.sub(r"FILE_NAME\(.*?\);", "FILE_NAME('%s','',(''),(''),'','','');" % file, text, flags=re.S)
    with open(path, "w", encoding="ascii", newline="\n") as f:
        f.write(text)


# Lofts and sweeps.
path = through([(0, 0, 0), (0, 3, 5), (3, 5, 9), (8, 5, 10)])
start, way = gp_Pnt(), gp_Vec()
path.D1(path.FirstParameter(), start, way)
end = face(wire(edge(gp_Circ(gp_Ax2(start, gp_Dir(way)), 1.0))))
bloom = flower(0, 3)
save(
    "lofts",
    ("rings", loft(ring(0, 3), ring(4, 1.5), ring(8, 2.5)), 3, None),
    ("stars", loft(star(0, 3), star(4, 2), star(8, 3)), 8, None),
    ("pipe", BRepOffsetAPI_MakePipe(wire(edge(path)), end).Shape(), 3, None),
    ("flower", prism(face(wire(edge(bloom))), (0.5, 0, 4)), 3, 4 * area(bloom)),
)

# Turned profiles. The egg and the ellipsoid touch the axis at both ends, so
# their faces have poles and no edges.
egg = through([(0, 0, 0), (2, 0, 2), (1.5, 0, 5), (0, 0, 7)])
vase = through([(1, 0, 0), (3, 0, 2), (1.5, 0, 5), (2, 0, 8)])
half = Geom_TrimmedCurve(
    Geom_Ellipse(gp_Ax2(pnt((0, 0, 0)), gp_Dir(0, -1, 0), gp_Dir(0, 0, 1)), 3.0, 2.0), 0.0, math.pi, True
)
O, TOP = (0, 0, 0), (0, 0, 8)
save(
    "turned",
    ("egg", turned(face(wire(edge(egg), line((0, 0, 7), O)))), 1, turned_volume(egg)),
    ("vase", turned(face(wire(line(O, (1, 0, 0)), edge(vase), line((2, 0, 8), TOP), line(TOP, O)))), 3, turned_volume(vase)),
    ("ellipsoid", turned(face(wire(edge(half), edge(half.EndPoint(), half.StartPoint())))), 1, 16 * math.pi),
)

# Everything as rational splines, closed in both directions, in one, and with
# the tip of a cone.
splines = lambda s: BRepBuilderAPI_NurbsConvert(s, True).Shape()
save(
    "rational",
    ("torus", splines(BRepPrimAPI_MakeTorus(4.0, 1.0).Shape()), 1, 8 * math.pi**2),
    ("cone", splines(BRepPrimAPI_MakeCone(2.0, 0.0, 4.0).Shape()), 2, 16 * math.pi / 3),
)

# A fillet that grows along its edge.
block = BRepPrimAPI_MakeBox(10.0, 8.0, 6.0).Shape()
fillet = BRepFilletAPI_MakeFillet(block)
fillet.Add(0.5, 2.0, to_edge(next(parts(block, T.TopAbs_EDGE))))
save("spline_fillet", ("block", fillet.Shape(), 7, None))

# Creases: a knot as often as the degree says, with control points on both sides
# that are not in line.
BENT, SMOOTH = ([0, 1, 2], [4, 3, 4]), ([0, 1, 2], [4, 1, 4])


def hills(fold_u, fold_v):
    n, m = 7 if fold_u else 5, 7 if fold_v else 5
    z = lambda i, j: 6 + 0.5 * math.sin(1.3 * i) + 0.4 * math.cos(1.1 * j + i) + fold_u * abs(i - 3) + fold_v * abs(j - 3)
    net = [[(10 * i / (n - 1), 10 * j / (m - 1), z(i, j)) for j in range(m)] for i in range(n)]
    return patch(net, BENT if fold_u else SMOOTH, BENT if fold_v else SMOOTH)


roof = prism(face(hills(0.6, 0), 1e-6), (0, 0, -4))
drop = through([(0, 0, 0), (3, 2, 0), (6, 0, 0), (3, -2.5, 0), (0, 0, 0)])
eye = spline(*BENT, [(0, 0, 0), (1, 3, 0), (4, 3, 0), (6, 0, 0), (5, -2, 0), (2, -3, 0), (0, 0, 0)])
corners = [(0, 0, 0), (4, 0, 0), (5, 3, 0), (2, 5, 0), (-1, 2, 0), (0, 0, 0)]
outline = spline(range(6), [2, 1, 1, 1, 1, 2], corners, 1)
save(
    "creases",
    ("ridge", roof, 8, 400.0),
    ("cross", prism(face(hills(0.6, 0.5), 1e-6), (0, 0, -4)), 12, 400.0),
    ("drop", prism(face(wire(edge(drop))), (0.5, 0, 4)), 4, 4 * area(drop)),
    ("eye", prism(face(wire(edge(eye))), (0, 0, 4)), 4, 4 * area(eye)),
    ("polygon", prism(face(wire(edge(outline))), (0, 0, 4)), 7, 80.0),
)

waist = [(1, 0, 0), (3, 0, 1), (3, 0, 2), (2, 0, 4), (1, 0, 5), (2.5, 0, 6), (2, 0, 8)]
bent = spline(*BENT, waist)
top = spline(*BENT, [(0, 0, 0)] + waist[1:-1] + [TOP])
rim = spline(*BENT, [(5, 0, -1), (7, 0, -1), (7, 0, 1), (5, 0, 1), (4, 0, 0.5), (4, 0, -0.5), (5, 0, -1)])
sides = face(wire(line(O, waist[0]), edge(bent), line(waist[-1], TOP), line(TOP, O)))
save(
    "turned_creases",
    ("vase", turned(sides), 4, turned_volume(bent)),
    ("slice", turned(sides, 2.0), 6, turned_volume(bent) / math.pi),
    ("spindle", turned(face(wire(edge(top), line(TOP, O)))), 2, turned_volume(top)),
    ("ring", turned(face(wire(edge(rim)))), 2, turned_volume(rim)),
)

# A hole through a crease.
save("creased_hole", ("ridge", cut(roof, cylinder((4.6, 4.8, -1), (0, 0, 1), 1.2, 20)), 9, 400 - 4 * math.pi * 1.2**2))

# A patch with three sides: all of one side of its net is the same point.
net = []
for i in range(4):
    c, s = math.cos(math.pi * i / 6), math.sin(math.pi * i / 6)
    net.append([(0, 0, 3), (2 * c, 2 * s, 3.2), (4 * c, 4 * s, 2), (5 * c, 5 * s, 0.5)])
fan = prism(face(patch(net, ([0, 1], [4, 4]), ([0, 1], [4, 4])), 1e-6), (0, 0, -5))
save("fan", ("fan", fan, 5, 5 * area(spline([0, 1], [4, 4], [row[-1] for row in net]))))

with open(os.path.join(out, "expected_free.txt"), "w", newline="\n") as f:
    f.write("\n".join(expected) + "\n")
