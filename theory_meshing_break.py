"""Tries to break the promise that no triangle is farther than the chord from
the surface. Run: theory_meshing_break.py cone|torus|sphere|cylinder [seed count]
  or theory_meshing_break.py hidden"""
import sys, math, os, tempfile, random
import numpy as np
import heartwood as hw

W = np.array([[i, j, 12 - i - j] for i in range(13) for j in range(13 - i)])/12

def dist(kind, P):
    r = np.hypot(P[:, 0], P[:, 1])
    if kind == 'cone':          # radius 5 at z = 0, 0 at z = 10
        return np.abs((r - (5 - P[:, 2]*0.5))/math.hypot(1, 0.5))
    if kind == 'cylinder': return np.abs(r - 5)
    if kind == 'sphere': return np.abs(np.hypot(r, P[:, 2]) - 5)
    return np.abs(np.hypot(r - 5, P[:, 2]) - 2)

def body(kind):
    return {'cone': lambda: hw.cone(5, 0, 10), 'cylinder': lambda: hw.cylinder(5, 10), 'sphere': lambda: hw.sphere(5), 'torus': lambda: hw.torus(5, 2)}[kind]()

def rounds(kind, seed, count):
    g = random.Random(seed)
    worst = []
    for n in range(count):
        b = body(kind)
        cuts = []
        for _ in range(g.choice([1, 1, 2])):
            z = [g.gauss(0, 1) for _ in range(3)]
            o = [g.uniform(-4, 4), g.uniform(-4, 4), g.uniform(-2, 9) if kind in ('cone', 'cylinder') else g.uniform(-3, 3)]
            f = hw.Frame(o, z)
            cuts.append((g.choice(['cyl', 'half']), o, z, g.uniform(0.3, 3)))
            t = hw.cylinder(cuts[-1][3], 40, at=f) if cuts[-1][0] == 'cyl' else hw.cylinder(40, 40, at=f)
            try: b = b - t
            except hw.HeartwoodError: break
        if b.is_empty: continue
        faces = {f.id for f in b.faces if f.kind == kind and (kind != 'cylinder' or f.surface.radius == 5)}
        for chord in (0.3, 0.1, 0.01):
            m = b.mesh(chord=chord, angle=1.5)
            t = np.asarray(m.triangles)[np.isin(np.asarray(m.triangle_faces), list(faces))]
            if not len(t): continue
            P = np.asarray(m.positions)[t]
            d = dist(kind, np.einsum('wk,tkc->twc', W, P).reshape(-1, 3)).reshape(len(t), -1).max(axis=1)
            k = int(d.argmax())
            worst.append((d[k]/chord, chord, len(m.bad_faces), n, len(t), int((d > 1.001*chord).sum()), cuts, P[k].round(3).tolist()))
    worst.sort(key=lambda w: -w[0])
    good = [w for w in worst if not w[2]]
    print(f"{kind}: {len(worst)} meshes, {len(worst) - len(good)} with bad faces, {sum(w[0] > 1.001 for w in good)} of the good ones beyond the chord")
    for w in good[:4]: print(f"   {w[0]:.3f} chords at chord {w[1]}, body {w[3]}, {w[5]} of {w[4]} triangles; cuts {w[6]}; triangle {w[7]}")

def hidden():
    """A Bezier patch of degree 7 whose curvature is the plain one of a bowl at
    all the places where the mesher looks, and another in between."""
    from OCP.gp import gp_Pnt, gp_Vec
    from OCP.collections import Array2_gp_Pnt
    from OCP.Geom import Geom_BezierSurface
    from OCP.GeomConvert import GeomConvert
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace
    from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism
    from OCP.STEPControl import STEPControl_Writer, STEPControl_AsIs
    from numpy.polynomial import polynomial as pl
    n, size = 7, 10.0
    dd = np.array([1.0])
    for z in (0, 0.25, 0.5, 0.75, 1): dd = pl.polymul(dd, [-z, 1])
    g = pl.polyint(pl.polyint(dd))
    g = pl.polysub(g, [0, pl.polyval(1.0, g)])
    for bowl, wiggle in ((0.4, 0.0), (0.4, 1500.0), (0.4, 4000.0), (0.8, 4000.0)):
        h = pl.polyadd(wiggle*g, bowl*np.array([1, -4, 4.0]))
        h = np.concatenate([h, np.zeros(n + 1 - len(h))])
        # Powers to Bezier heights.
        bez = np.array([sum(math.comb(i, k)/math.comb(n, k)*h[k] for k in range(i + 1)) for i in range(n + 1)])
        a = Array2_gp_Pnt(1, n + 1, 1, n + 1)
        for i in range(n + 1):
            for j in range(n + 1): a.SetValue(i + 1, j + 1, gp_Pnt(size*i/n, size*j/n, bez[i] + bez[j]))
        s = GeomConvert.SurfaceToBSplineSurface_s(Geom_BezierSurface(a))
        s = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(s, 1e-7).Face(), gp_Vec(0, 0, -9)).Shape()
        path = os.path.join(tempfile.mkdtemp(), 'x.step')
        w = STEPControl_Writer(); w.Transfer(s, STEPControl_AsIs); w.Write(path)
        b = hw.load(path).bodies[0]
        top = lambda x, y: pl.polyval(x/size, h) + pl.polyval(y/size, h)
        for chord in (0.05, 0.02, 0.01, 0.003):
            m = b.mesh(chord=chord, angle=1.5)
            P = np.asarray(m.positions)[np.asarray(m.triangles)]
            P = P[np.abs(P[:, :, 2] - top(P[:, :, 0], P[:, :, 1])).max(axis=1) < 1e-6]
            Q = np.einsum('wk,tkc->twc', W, P)
            x, y, z = Q[..., 0], Q[..., 1], Q[..., 2]
            d1 = pl.polyder(h)
            # Height over the surface times the cosine of the slope, close to the distance.
            e = np.abs(z - top(x, y))/np.sqrt(1 + (pl.polyval(x/size, d1)/size)**2 + (pl.polyval(y/size, d1)/size)**2)
            e = e.max(axis=1)
            print(f"| bowl {bowl}, wiggle {wiggle}: chord {chord}, {len(P)} triangles, bad {len(m.bad_faces)}, worst {e.max()/chord:.2f} chords, {(e > 1.01*chord).sum()} triangles beyond", flush=True)

if sys.argv[1] == 'hidden': hidden()
else: rounds(sys.argv[1], int((sys.argv + ['1'])[2]) if len(sys.argv) > 2 else 1, int(sys.argv[3]) if len(sys.argv) > 3 else 40)
