"""planegcs, FreeCAD's solver for sketches, through the package planegcs. Usage: see pybench.py.

The package is a thin layer over the C++ classes. A sketch takes about two calls of it for each rule, which is a
small part of the time of a solution.
"""
import os, sys
from pybench import Kernel, run
import planegcs

class Planegcs(Kernel):
    def sketch(self, s):
        g = planegcs.SketchSolver()
        given = lambda v: g.add_param(v, True)
        fixed = {r[1]: r[2:] for r in s["rules"] if r[0] == "at"}
        points = [g.add_point_from_params(*map(given, fixed[i])) if i in fixed else g.add_point(x, y) for i, (x, y) in enumerate(s["points"])]
        circles = [g.add_circle(points[c], g.add_param(r)) for c, r in s["circles"]]
        for kind, a, *more in s["rules"]:
            if kind == "horizontal": g.horizontal_points(points[a], points[more[0]])
            elif kind == "vertical": g.vertical_points(points[a], points[more[0]])
            elif kind == "distance": g.p2p_distance(points[a], points[more[0]], given(more[1]))
            elif kind == "radius": g.circle_radius(circles[a], given(more[0]))
            elif kind == "equal": g.equal_radius_cc(circles[a], circles[more[0]])
            elif kind == "on": g.point_on_circle(points[a], circles[more[0]])
            elif kind == "square": g.perpendicular(g.add_line(points[a], points[more[0]]), g.add_line(points[more[1]], points[more[2]]))
        status = g.solve()
        if status not in (planegcs.SolveStatus.Success, planegcs.SolveStatus.Converged): raise RuntimeError(str(status))
        return g, points, circles
    def solved(self, out):
        g, points, circles = out
        return [g.get_point(p) for p in points], [g.get_circle_radius(c) for c in circles]

if __name__ == "__main__": run(Planegcs(), sys.argv[1:])
