"""Memory of the C4/N32/multi plate in OCCT and in Heartwood.

Usage: python memory.py PATH/TO/target/release/examples/memory.exe

Each kernel makes the same plate twice, and then ten more times, and keeps all of them. The
private memory of the process is read before and after the ten. So what the process needs to
start, and what the first boolean sets up once, does not count. Memory that a kernel frees but
the heap does not give back does count, for both alike.
"""
import gc, os, subprocess, sys
import psutil

FIRST, LAST, N = 2, 12, 32


def private(pid):
    m = psutil.Process(pid).memory_full_info()
    return getattr(m, "private", None) or m.uss


def report(name, before, after, faces):
    each = (after - before) / (LAST - FIRST)
    print(f"{name:<12}{each / 1e6:>10.2f} MB for each plate{each / faces:>10.0f} bytes for each face, {faces} faces")


def heartwood(exe):
    p = subprocess.Popen([os.path.abspath(exe), "hold", str(FIRST), str(LAST)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    seen = []
    for _ in range(2):
        faces = int(p.stdout.readline().split()[2])
        seen.append(private(p.pid))
        p.stdin.write("\n")
        p.stdin.flush()
    p.wait()
    report("Heartwood", *seen, faces)


def occt():
    from OCP import collections as col
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
    from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
    from OCP.TopAbs import TopAbs_ShapeEnum as TA
    from OCP.TopExp import TopExp
    from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt

    def listed(shapes):
        out = col.List_TopoDS_Shape()
        for s in shapes:
            out.Append(s)
        return out

    def plate():
        block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10 * N, 10 * N, 5)).Shape()
        at = [gp_Ax2(gp_Pnt(10 * i + 5, 10 * j + 5, -1), gp_Dir(0, 0, 1)) for i in range(N) for j in range(N)]
        cut = BRepAlgoAPI_Cut()
        cut.SetArguments(listed([block]))
        cut.SetTools(listed([BRepPrimAPI_MakeCylinder(a, 3, 7).Shape() for a in at]))
        cut.SetRunParallel(True)
        cut.Build()
        return cut.Shape()

    held, seen = [], []
    for count in (FIRST, LAST):
        while len(held) < count:
            held.append(plate())
        gc.collect()
        seen.append(private(psutil.Process().pid))
    found = col.IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher()
    TopExp.MapShapes_s(held[0], TA.TopAbs_FACE, found)
    report("OCCT", *seen, found.Extent())


if __name__ == "__main__":
    heartwood(sys.argv[1])
    occt()
