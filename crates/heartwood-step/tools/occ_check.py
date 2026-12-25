"""Reads STEP files with OpenCASCADE and says what it thinks of them.

Needs the `cadquery-ocp` package from PyPI. For each file it prints whether the
shape is valid and closed, what is in it, and the volume.

OpenCASCADE repairs what it reads, by adding missing seams for example. So a
file only passes when the shape has exactly the faces, edges and vertices that
are written in the file.

A volume in the file name behind " = " is compared to 2e-5. OpenCASCADE has to
approximate curves in the parameters of a surface when a file does not hold
them, which alone moves the volume of a cut ball by a few millionths, and that of
a cylinder with splines as caps by eleven.

    python occ_check.py directory
"""

import glob
import os
import sys

from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_ReturnStatus
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp, TopExp_Explorer
from OCP.TopoDS import TopoDS

try:
    from OCP.TopTools import TopTools_IndexedMapOfShape as ShapeMap
except ImportError:
    from OCP.collections import IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher as ShapeMap

to_edge = getattr(TopoDS, "Edge_s", None) or TopoDS.Edge


def count(shape, kind):
    m = ShapeMap()
    TopExp.MapShapes_s(shape, kind, m)
    n = m.Extent()
    if kind == T.TopAbs_EDGE:
        # At a pole or the tip of a cone OpenCASCADE keeps an edge of no length,
        # which a STEP file has no way to hold.
        n -= sum(BRep_Tool.Degenerated_s(to_edge(m.FindKey(i + 1))) for i in range(n))
    return n


def main():
    bad = 0
    files = sorted(glob.glob(os.path.join(glob.escape(sys.argv[1]), "*.step")))
    for path in files:
        reader = STEPControl_Reader()
        ok = reader.ReadFile(path) == IFSelect_ReturnStatus.IFSelect_RetDone
        reader.TransferRoots()
        shape = reader.OneShape()
        name = os.path.basename(path)[: -len(".step")]
        if not ok or shape is None or shape.IsNull():
            print(f"BAD {name}: nothing was read")
            bad += 1
            continue
        valid = BRepCheck_Analyzer(shape).IsValid()
        closed = True
        shells = TopExp_Explorer(shape, T.TopAbs_SHELL)
        while shells.More():
            closed &= shells.Current().Closed()
            shells.Next()
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(shape, props, 1e-9)
        volume = props.Mass()
        want = name.rsplit(" = ", 1)[-1]
        off = ""
        good = valid and closed and volume > 0 and count(shape, T.TopAbs_SOLID) > 0
        try:
            e = abs(volume / float(want) - 1.0)
            off = f"volume off by {e:.1e}"
            good &= e < 2e-5
        except ValueError:
            off = f"volume {volume:.9g}"
        kinds = [T.TopAbs_SOLID, T.TopAbs_FACE, T.TopAbs_EDGE, T.TopAbs_VERTEX]
        found = [count(shape, k) for k in kinds]
        text = open(path, encoding="ascii").read()
        solids = text.count("MANIFOLD_SOLID_BREP(") + text.count("BREP_WITH_VOIDS(")
        written = [solids] + [text.count(k) for k in ("ADVANCED_FACE(", "EDGE_CURVE(", "VERTEX_POINT(")]
        good &= found == written
        n = "/".join(map(str, found))
        if found != written:
            n += " but the file has " + "/".join(map(str, written))
        bad += not good
        print(f"{'ok ' if good else 'BAD'} {name}: valid {valid}, closed {closed}, {off}, solids/faces/edges/vertices {n}")
    print(f"{len(files)} files, {bad} bad")
    return bad > 0


sys.exit(main())
