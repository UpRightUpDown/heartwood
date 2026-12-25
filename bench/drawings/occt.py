"""Times the hidden line removal of OpenCASCADE on STEP files, from above and from the direction
(-1, 1, -1), and counts the lines.

    pip install cadquery-ocp
    python occt.py a.step b.step        prints a line for each file, view and algorithm

`exact` is HLRBRep_Algo. `poly` is HLRBRep_PolyAlgo with the triangles that it needs. The clock covers
everything from the shape to the last compound of edges. A run that takes longer than LIMIT seconds is
stopped, and KIND=exact leaves out the other algorithm. The same views of Heartwood: `heartwood-bench draw times a.step`.
"""
import multiprocessing as mp, os, sys, time

LIMIT = float(os.environ.get("LIMIT", 60))
VIEWS = dict(top=((0, 0, 1), (1, 0, 0)), iso=((1, -1, 1), (1, 1, 0)))
KINDS = ["VCompound", "Rg1LineVCompound", "OutLineVCompound", "HCompound", "Rg1LineHCompound", "OutLineHCompound"]


def load(name):
    from OCP.STEPControl import STEPControl_Reader
    r = STEPControl_Reader()
    r.ReadFile(name)
    r.TransferRoots()
    return r.OneShape()


def edges(shape):
    from OCP.TopAbs import TopAbs_ShapeEnum
    from OCP.TopExp import TopExp_Explorer
    if shape is None or shape.IsNull():
        return 0
    e, n = TopExp_Explorer(shape, TopAbs_ShapeEnum.TopAbs_EDGE), 0
    while e.More():
        n += 1
        e.Next()
    return n


def run(name, view, exact, out):
    from OCP.BRepMesh import BRepMesh_IncrementalMesh
    from OCP.HLRAlgo import HLRAlgo_Projector
    from OCP.HLRBRep import HLRBRep_Algo, HLRBRep_HLRToShape, HLRBRep_PolyAlgo, HLRBRep_PolyHLRToShape
    from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
    z, x = VIEWS[view]
    projector = HLRAlgo_Projector(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(*z), gp_Dir(*x)))
    best, counts, spent = float("inf"), None, 0
    while spent < 1 and (counts is None or spent < 0.5 * LIMIT):
        shape = load(name)
        t = time.perf_counter()
        if exact:
            a = HLRBRep_Algo()
            a.Add(shape, 0)
            a.Projector(projector)
            a.Update()
            a.Hide()
            s = HLRBRep_HLRToShape(a)
        else:
            BRepMesh_IncrementalMesh(shape, 0.05, False, 0.3, False)
            a = HLRBRep_PolyAlgo()
            a.Load(shape)
            a.Projector(projector)
            a.Update()
            s = HLRBRep_PolyHLRToShape()
            s.Update(a)
        got = [getattr(s, k)() for k in KINDS]
        d = time.perf_counter() - t
        best, spent = min(best, d), spent + d
        counts = [edges(g) for g in got]
    out.put((best, counts))


if __name__ == "__main__":
    mp.set_start_method("spawn")
    for name in sys.argv[1:]:
        for view in VIEWS:
            for exact in dict(exact=[True], poly=[False]).get(os.environ.get("KIND"), [True, False]):
                q = mp.Queue()
                p = mp.Process(target=run, args=(name, view, exact, q))
                p.start()
                try:
                    best, c = q.get(timeout=LIMIT)
                    text = f"{best * 1e3:.2f} ms visible {sum(c[:3])} hidden {sum(c[3:])} {c}"
                except Exception:
                    text = f"stopped after {LIMIT:.0f} s" if p.is_alive() else "crashed"
                p.kill()
                print(os.path.basename(name), view, "exact" if exact else "poly", text, flush=True)
