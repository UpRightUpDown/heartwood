"""Triangles of Heartwood and OpenCASCADE against the least number for the chord.

Both mesh the same STEP file. The error is the largest distance from the true
surface over 91 places in every triangle. "fair" is the count times error over
chord, divided by the least count: what a mesh of that kind would need if it
used up the whole chord. Run: theory_meshing_least.py <chord> [name ...]
"""
import sys, os, math, tempfile, time
import numpy as np
import heartwood as hw
from OCP.gp import gp_Pnt, gp_Vec, gp_Ax2, gp_Dir
from OCP.collections import Array2_gp_Pnt
from OCP.Geom import Geom_BezierSurface
from OCP.GeomConvert import GeomConvert
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace
from OCP.BRepPrimAPI import (BRepPrimAPI_MakePrism, BRepPrimAPI_MakeSphere, BRepPrimAPI_MakeTorus,
                             BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakeCone)
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRep import BRep_Tool
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_FACE
from OCP.TopoDS import TopoDS
from OCP.TopLoc import TopLoc_Location
from OCP.STEPControl import STEPControl_Writer, STEPControl_AsIs

M = np.array([[1, 0, 0, 0], [-5/6, 3, -1.5, 1/3], [1/3, -1.5, 3, -5/6], [0, 0, 0, 1]])
AT = np.linspace(-1, 1, 4)

class Graph:
    """z = f(x, y) over [-1, 1]^2 for a polynomial of degree 3 in x and in y."""
    def __init__(self, f):
        z = np.array([[f(x, y) for y in AT] for x in AT])
        self.net = M @ z @ M.T
        # Powers of x and y, from the values at the four places.
        v = np.linalg.inv(np.vander(AT, 4, increasing=True))
        self.c = v @ z @ v.T
    def jet(self, x, y):
        p = lambda t: np.stack([np.ones_like(t), t, t*t, t**3])
        d = lambda t: np.stack([0*t, np.ones_like(t), 2*t, 3*t*t])
        e = lambda t: np.stack([0*t, 0*t, 2+0*t, 6*t])
        g = lambda a, b: np.einsum('i...,ij,j...->...', a, self.c, b)
        return g(p(x), p(y)), g(d(x), p(y)), g(p(x), d(y)), g(e(x), p(y)), g(d(x), d(y)), g(p(x), e(y))
    def dist(self, P):
        x, y, z = P[:, 0].copy(), P[:, 1].copy(), P[:, 2]
        for _ in range(5):
            f, fx, fy, a, b, c = self.jet(x, y)
            r = f - z
            g0, g1 = x - P[:, 0] + r*fx, y - P[:, 1] + r*fy
            h0, h1, h2 = 1 + fx*fx + r*a, fx*fy + r*b, 1 + fy*fy + r*c
            det = h0*h2 - h1*h1
            x, y = x - (g0*h2 - g1*h1)/det, y - (g1*h0 - g0*h1)/det
        f = self.jet(x, y)[0]
        return np.sqrt((x - P[:, 0])**2 + (y - P[:, 1])**2 + (f - z)**2)
    def bends(self):
        t = (np.arange(600) + 0.5)/300 - 1
        x, y = np.meshgrid(t, t, indexing='ij')
        _, fx, fy, a, b, c = self.jet(x, y)
        w = 1 + fx*fx + fy*fy
        k = (a*c - b*b)/w**2
        s = np.sqrt(np.abs(k)*w)/300**2
        return s[k > 0].sum(), s[k <= 0].sum()
    def shape(self):
        n = Array2_gp_Pnt(1, 4, 1, 4)
        for i in range(4):
            for j in range(4):
                n.SetValue(i + 1, j + 1, gp_Pnt(AT[i], AT[j], self.net[i, j]))
        s = GeomConvert.SurfaceToBSplineSurface_s(Geom_BezierSurface(n))
        f = BRepBuilderAPI_MakeFace(s, 1e-7).Face()
        return BRepPrimAPI_MakePrism(f, gp_Vec(0, 0, -4)).Shape()
    def mine(self, P):
        return np.abs(P[:, :, 2] - self.jet(P[:, :, 0], P[:, :, 1])[0]).max(axis=1) < 1e-6

class Round:
    def __init__(self, shape, dist, pos, neg, mine=lambda P: np.ones(len(P), bool)):
        self.shape, self.dist, self.mine, self.bends = (lambda: shape), dist, mine, (lambda: (pos, neg))

def torus(R, r):
    v = (np.arange(200000) + 0.5)/200000*2*math.pi
    s = np.sqrt(np.abs(np.cos(v))*r*(R + r*np.cos(v)))*2*math.pi*2*math.pi/200000
    d = lambda P: np.abs(np.hypot(np.hypot(P[:, 0], P[:, 1]) - R, P[:, 2]) - r)
    return Round(BRepPrimAPI_MakeTorus(R, r).Shape(), d, s[np.cos(v) > 0].sum(), s[np.cos(v) <= 0].sum())

CASES = {
    'sphere 1': Round(BRepPrimAPI_MakeSphere(1.0).Shape(), lambda P: np.abs(np.linalg.norm(P, axis=1) - 1), 4*math.pi, 0),
    'torus 3 1': torus(3.0, 1.0),
    'torus 1.5 1': torus(1.5, 1.0),
    'torus 10 1': torus(10.0, 1.0),
    'bowl x2+y2': Graph(lambda x, y: 0.3*(x*x + y*y)),
    'bowl 9x2+y2': Graph(lambda x, y: 0.45*x*x + 0.05*y*y),
    'saddle x2-y2': Graph(lambda x, y: 0.3*(x*x - y*y)),
    'saddle xy': Graph(lambda x, y: 0.6*x*y),
    'saddle turned': Graph(lambda x, y: 0.3*(x*x - y*y) + 0.52*x*y),
    'saddle 9x2-y2': Graph(lambda x, y: 0.45*x*x - 0.05*y*y),
    'monkey': Graph(lambda x, y: 0.3*(x**3 - 3*x*y*y)),
    'wave': Graph(lambda x, y: 1.6*(x**3 - x)*(y**3 - y)),
}

W = np.array([[i, j, 12 - i - j] for i in range(13) for j in range(13 - i)])/12

def measure(case, P):
    """Count of the triangles on the surface, and the largest error."""
    P = P[case.mine(P)]
    if not len(P): return 0, 0
    step = max(1, len(P)//2500)
    return len(P), case.dist(np.einsum('wk,tkc->twc', W, P[::step]).reshape(-1, 3)).max()

def occ(shape, chord, angle):
    BRepMesh_IncrementalMesh(shape, chord, False, angle, False)
    out, e = [], TopExp_Explorer(shape, TopAbs_FACE)
    while e.More():
        t = BRep_Tool.Triangulation_s(TopoDS.Face(e.Current()), TopLoc_Location())
        p = np.array([(q.X(), q.Y(), q.Z()) for q in (t.Node(i) for i in range(1, t.NbNodes() + 1))])
        out.append(p[np.array([t.Triangle(i).Get() for i in range(1, t.NbTriangles() + 1)]) - 1])
        e.Next()
    return np.concatenate(out)

def main():
    chord = float(sys.argv[1]); want = sys.argv[2:]
    print(f"{'surface':<15}{'chord':>8}{'least':>8} |{'ours':>8}{'ratio':>7}{'error':>7}{'fair':>6} |{'OCCT':>8}{'ratio':>7}{'error':>7}{'fair':>6}", flush=True)
    for name, c in CASES.items():
        if want and name.split()[0] not in want: continue
        s = c.shape()
        path = os.path.join(tempfile.mkdtemp(), 'x.step')
        w = STEPControl_Writer(); w.Transfer(s, STEPControl_AsIs); w.Write(path)
        b = hw.load(path)
        b = b.bodies[0] if hasattr(b, 'bodies') else b[0]
        b = b[0] if isinstance(b, (list, tuple)) else b
        pos, neg = c.bends()
        least = pos/(math.sqrt(27)/2*chord) + neg/(math.sqrt(20)*chord)
        m = b.mesh(chord=chord, angle=1.5)
        P = np.asarray(m.positions)[np.asarray(m.triangles)]
        n, e = measure(c, P)
        t0 = time.time(); Q = occ(s, chord, 1.5); t1 = time.time(); k, g = measure(c, Q); t2 = time.time(); print(f"  occ {t1-t0:.1f} s, measure {t2-t1:.1f} s", file=sys.stderr)
        f = lambda n, e: f"{n:>8}{n/least:>7.2f}{e/chord:>7.3f}{n*e/chord/least:>6.2f}"
        print(f"{name:<15}{chord:>8.0e}{least:>8.0f} |{f(n, e)} |{f(k, g)}   saddle part {neg/(pos+neg):.0%}", flush=True)
main()
