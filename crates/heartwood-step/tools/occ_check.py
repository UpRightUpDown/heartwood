"""Reads STEP files with OpenCASCADE and says what it thinks of them.

Needs the `cadquery-ocp` package from PyPI. For each file it prints whether the
shape is valid as read, the kinds of shape in it, and the volume. A volume in
the file name behind " = " is compared.

    python occ_check.py directory [--raw]

`--raw` switches off the repairs that OpenCASCADE normally makes on import, as
far as it lets us, so a file cannot hide behind them.
"""

import glob
import os
import sys

from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_ReturnStatus
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_ShapeEnum as T
from OCP.TopExp import TopExp, TopExp_Explorer
from OCP.TopTools import TopTools_IndexedMapOfShape


def count(shape, kind):
    m = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, m)
    return m.Extent()


def main():
    bad = 0
    files = sorted(glob.glob(os.path.join(glob.escape(sys.argv[1]), "*.step")))
    for path in files:
        reader = STEPControl_Reader()
        ok = reader.ReadFile(path) == IFSelect_ReturnStatus.IFSelect_RetDone
        if "--raw" in sys.argv:
            reader.SetShapeFixParameters(type(reader.GetShapeFixParameters())())
            reader.SetShapeProcessFlags(type(reader.GetShapeProcessFlags()[0])())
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
            good &= e < 1e-6
        except ValueError:
            off = f"volume {volume:.9g}"
        kinds = [T.TopAbs_SOLID, T.TopAbs_FACE, T.TopAbs_EDGE, T.TopAbs_VERTEX]
        n = "/".join(str(count(shape, k)) for k in kinds)
        bad += not good
        print(f"{'ok ' if good else 'BAD'} {name}: valid {valid}, closed {closed}, {off}, solids/faces/edges/vertices {n}")
    print(f"{len(files)} files, {bad} bad")
    return bad > 0


sys.exit(main())
