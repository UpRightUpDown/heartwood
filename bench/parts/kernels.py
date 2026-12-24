"""One set of modelling calls for each kernel. A part is written once against these calls, so every
kernel gets the same numbers and the same steps. Each kernel uses its own best call for a step: one
boolean with many tools where it has one, and its own sweeps.

    box cyl cone sphere torus     solids at a place `at`: a point or a Frame
    extrude(profile, h, at)       a Profile in the x-y plane of the place, pushed along its z
    revolve(profile, at, angle)   a Profile with x as the radius and y as the height, turned about z
    tube(r, points, bend)         a round rod along lines with rounded corners
    fuse(a, b, ...)  cut(a, b, ...)  common(a, b)
"""
import math, time
from shapes import PI, WORLD, Frame, frame, sweep, unit


class Kernel:
    world = WORLD

    def place(self, at):
        return self.world * frame(at)


class Heartwood(Kernel):
    name = "heartwood"

    def __init__(self):
        import heartwood as hw
        self.hw, self.version = hw, hw.__version__

    def at(self, at):
        f = self.place(at)
        return self.hw.Frame(f.o, f.z, f.x)

    def box(self, x, y, z, at=None): return self.hw.block(x, y, z, at=self.at(at))
    def cyl(self, r, h, at=None): return self.hw.cylinder(r, h, at=self.at(at))
    def cone(self, r0, r1, h, at=None): return self.hw.cone(r0, r1, h, at=self.at(at))
    def sphere(self, r, at=None): return self.hw.sphere(r, at=self.at(at))
    def torus(self, R, r, at=None): return self.hw.torus(R, r, at=self.at(at))

    def profile(self, p, at):
        out = self.hw.Profile(at)
        for w in (p.outer, *p.holes):
            if w.circle:
                out.circle(w.circle[:2], w.circle[2])
                continue
            out.move_to(*w.start)
            for s in w.segments:
                out.line_to(*s) if len(s) == 2 else out.arc_to(s[:2], s[2:4], clockwise=not s[4])
            out.close()
        return out

    def extrude(self, p, h, at=None): return self.hw.extrude(self.profile(p, self.at(at)), h)

    def revolve(self, p, at=None, angle=2 * PI):
        f = self.place(at)
        # The drawing's y is the axis. Its plane has the normal x cross z.
        flat = self.hw.Frame(f.o, tuple(-c for c in f.y), f.x)
        return self.hw.revolve(self.profile(p, flat), f.z, f.o, angle)

    def tube(self, r, points, bend):
        path = self.hw.Path.through([self.world.point(p) for p in points], bend)
        return self.hw.pipe(self.hw.Profile(path.start_frame).circle((0, 0), r), path)

    def fuse(self, a, *others):
        for b in others:
            a = a + b
        return a

    def cut(self, a, *tools): return a.subtract(*tools)
    def common(self, a, b): return a & b
    def finish(self, a): return a

    def measure(self, a):
        m, valid, why = a.mass, True, None
        try:
            a.check()
        except self.hw.InvalidBodyError as e:
            valid, why = False, str(e)
        c = a._counts()
        return dict(volume=m.volume, area=m.area, valid=valid, why=why, shells=len(a.shells), faces=c.faces, edges=c.edges)

    def audit(self, a):
        try:
            a.audit()
        except self.hw.InvalidBodyError as e:
            return str(e)

    def inside(self, a, points):
        """1 inside, 0 outside, -1 on the boundary, for as many of the points as there is time for."""
        import numpy as np
        code = dict(inside=1, outside=0, boundary=-1)
        return np.array([code[p.side] for p in a.locate_many(points, 1e-6)])

    def corners(self, a):
        """Points on the edges, to test the space around them."""
        return [e.point(t) for e in a.edges for t in (0, 0.37)]


class Occt(Kernel):
    name = "occt"
    version = "8.0"
    PATIENCE = 0.4                                      # seconds for the points of one part, which can take 50 ms each

    def __init__(self):
        from OCP import (BRep, BRepAlgoAPI, BRepBuilderAPI, BRepCheck, BRepClass3d, BRepGProp, BRepOffsetAPI,
                         BRepPrimAPI, GProp, ShapeUpgrade, TopAbs, TopExp, TopoDS, collections, gp)
        self.gp, self.prim, self.build, self.algo = gp, BRepPrimAPI, BRepBuilderAPI, BRepAlgoAPI
        self.offset, self.brep, self.check, self.topods = BRepOffsetAPI, BRep, BRepCheck, TopoDS
        self.classify, self.gprop, self.props, self.up = BRepClass3d, BRepGProp, GProp, ShapeUpgrade
        self.kinds, self.states, self.explore, self.col = TopAbs.TopAbs_ShapeEnum, TopAbs.TopAbs_State, TopExp, collections

    def ax(self, f):
        g = self.gp
        return g.gp_Ax2(g.gp_Pnt(*f.o), g.gp_Dir(*f.z), g.gp_Dir(*f.x))

    def at(self, at): return self.ax(self.place(at))

    def box(self, x, y, z, at=None): return self.prim.BRepPrimAPI_MakeBox(self.at(at), x, y, z).Shape()
    def cyl(self, r, h, at=None): return self.prim.BRepPrimAPI_MakeCylinder(self.at(at), r, h).Shape()
    def cone(self, r0, r1, h, at=None): return self.prim.BRepPrimAPI_MakeCone(self.at(at), r0, r1, h).Shape()
    def sphere(self, r, at=None): return self.prim.BRepPrimAPI_MakeSphere(self.at(at), r).Shape()
    def torus(self, R, r, at=None): return self.prim.BRepPrimAPI_MakeTorus(self.at(at), R, r).Shape()

    def wire(self, w, f):
        g, edge = self.gp, self.build.BRepBuilderAPI_MakeEdge
        out = self.build.BRepBuilderAPI_MakeWire()
        point = lambda p: g.gp_Pnt(*f.point((*p, 0.0)))
        def round_(c, r, ccw):
            z = f.z if ccw else tuple(-v for v in f.z)
            return g.gp_Circ(g.gp_Ax2(point(c), g.gp_Dir(*z), g.gp_Dir(*f.x)), r)
        if w.circle:
            out.Add(edge(round_(w.circle[:2], w.circle[2], True)).Edge())
            return out.Wire()
        for p, q, c, ccw in w.pieces():
            if c is None:
                out.Add(edge(point(p), point(q)).Edge())
            else:
                out.Add(edge(round_(c, math.hypot(p[0] - c[0], p[1] - c[1]), ccw), point(p), point(q)).Edge())
        if not out.IsDone():
            raise RuntimeError(f"wire not made: {out.Error()}")
        return out.Wire()

    def face(self, p, f):
        g = self.gp
        plane = g.gp_Pln(g.gp_Ax3(self.ax(f)))
        make = self.build.BRepBuilderAPI_MakeFace(plane, self.wire(p.outer, f), True)
        for h in p.holes:
            w = self.wire(h, f)
            make.Add(self.topods.TopoDS.Wire(w.Reversed()) if h.circle else w)
        if not make.IsDone():
            raise RuntimeError(f"face not made: {make.Error()}")
        return make.Face()

    def extrude(self, p, h, at=None):
        f = self.place(at)
        return self.prim.BRepPrimAPI_MakePrism(self.face(p, f), self.gp.gp_Vec(*(c * h for c in f.z))).Shape()

    def revolve(self, p, at=None, angle=2 * PI):
        f, g = self.place(at), self.gp
        face = self.face(p, Frame(f.o, tuple(-c for c in f.y), f.x))
        axis = g.gp_Ax1(g.gp_Pnt(*f.o), g.gp_Dir(*f.z))
        if angle == 2 * PI:
            return self.prim.BRepPrimAPI_MakeRevol(face, axis).Shape()
        return self.prim.BRepPrimAPI_MakeRevol(face, axis, angle).Shape()

    def tube(self, r, points, bend):
        g, edge = self.gp, self.build.BRepBuilderAPI_MakeEdge
        out = self.build.BRepBuilderAPI_MakeWire()
        for s in rounded(points, bend):
            if s[0] == "line":
                out.Add(edge(*(g.gp_Pnt(*self.world.point(p)) for p in s[1:])).Edge())
            else:
                _, f, R, angle = s
                w = self.world * f
                out.Add(edge(g.gp_Circ(self.ax(w), R), 0.0, angle).Edge())
        d = unit(tuple(b - a for a, b in zip(points[0], points[1])))
        w = self.world * Frame(points[0], d)
        rim = self.build.BRepBuilderAPI_MakeWire(edge(g.gp_Circ(self.ax(w), r)).Edge()).Wire()
        disc = self.build.BRepBuilderAPI_MakeFace(rim).Face()
        made = self.offset.BRepOffsetAPI_MakePipe(out.Wire(), disc)
        if not made.IsDone():
            raise RuntimeError("pipe not made")
        return made.Shape()

    def listed(self, shapes):
        out = self.col.List_TopoDS_Shape()
        for s in shapes:
            out.Append(s)
        return out

    def boolean(self, op, a, tools):
        op.SetArguments(self.listed([a]))
        op.SetTools(self.listed(tools))
        op.SetRunParallel(False)
        op.Build()
        if not op.IsDone() or op.Shape().IsNull():
            raise RuntimeError("the boolean reports an error")
        return op.Shape()

    def fuse(self, a, *others): return self.boolean(self.algo.BRepAlgoAPI_Fuse(), a, others)
    def cut(self, a, *tools): return self.boolean(self.algo.BRepAlgoAPI_Cut(), a, tools)
    def common(self, a, b): return self.boolean(self.algo.BRepAlgoAPI_Common(), a, [b])
    def finish(self, a): return a

    def unify(self, a):
        """Merges faces that continue each other, which a fuse leaves apart and Heartwood does not."""
        u = self.up.ShapeUpgrade_UnifySameDomain(a, True, True, False)
        u.Build()
        return u.Shape()

    def subs(self, a, kind):
        m = self.col.IndexedMap_TopoDS_Shape_TopTools_ShapeMapHasher()
        self.explore.TopExp.MapShapes_s(a, getattr(self.kinds, "TopAbs_" + kind), m)
        return [m.FindKey(i) for i in range(1, m.Extent() + 1)]

    def mass(self, a, eps):
        out = []
        for f in (self.gprop.BRepGProp.VolumeProperties_s, self.gprop.BRepGProp.SurfaceProperties_s):
            p = self.props.GProp_GProps()
            f(a, p, eps)
            out.append(p.Mass())
        return out

    def measure(self, a, eps=1e-9):
        volume, area = self.mass(a, eps)
        solids, shells = len(self.subs(a, "SOLID")), len(self.subs(a, "SHELL"))
        return dict(volume=volume, area=area, valid=bool(self.check.BRepCheck_Analyzer(a).IsValid()), why=None,
                    solids=solids, shells=shells, faces=len(self.subs(a, "FACE")), edges=len(self.subs(a, "EDGE")))

    def inside(self, a, points):
        import numpy as np
        g, s, out = self.gp, self.states, []
        c = self.classify.BRepClass3d_SolidClassifier(a)
        end = time.perf_counter() + self.PATIENCE
        for p in points:
            if time.perf_counter() > end:
                break
            c.Perform(g.gp_Pnt(*map(float, p)), 1e-6)
            out.append({s.TopAbs_IN: 1, s.TopAbs_OUT: 0}.get(c.State(), -1))
        return np.array(out)


class Manifold(Kernel):
    """Triangles, so circles are polygons with SEGMENTS sides, and round parts are a little off."""
    name = "manifold"
    SEGMENTS = 128

    def __init__(self, segments=None):
        import manifold3d as m
        import numpy as np
        self.m, self.np, self.M = m, np, m.Manifold
        self.n = segments or self.SEGMENTS
        self.version = "4.0.0"

    def put(self, body, at):
        f = self.place(at)
        return body.transform(self.np.array([f.x, f.y, f.z, f.o]).T)

    def box(self, x, y, z, at=None): return self.put(self.M.cube((x, y, z)), at)
    def cyl(self, r, h, at=None): return self.put(self.M.cylinder(h, r, r, self.n), at)

    def cone(self, r0, r1, h, at=None):
        if r0 == 0:                                     # the call wants its point at the top
            f = frame(at)
            at = Frame(f.point((0, 0, h)), tuple(-c for c in f.z), f.x)
            r0, r1 = r1, r0
        return self.put(self.M.cylinder(h, r0, r1, self.n), at)

    def sphere(self, r, at=None): return self.put(self.M.sphere(r, self.n), at)

    def torus(self, R, r, at=None):
        ring = [(R + r * math.cos(a), r * math.sin(a)) for a in (2 * PI * i / self.n for i in range(self.n))]
        return self.put(self.M.revolve(self.m.CrossSection([ring]), self.n), at)

    def section(self, p):
        return self.m.CrossSection([self.np.array(w.points(self.n) if w is p.outer or not w.circle else w.points(self.n)[::-1])
                                    for w in (p.outer, *p.holes)])

    def extrude(self, p, h, at=None): return self.put(self.M.extrude(self.section(p), h), at)

    def revolve(self, p, at=None, angle=2 * PI):
        return self.put(self.M.revolve(self.section(p), self.n, math.degrees(angle)), at)

    def tube(self, r, points, bend):
        np, rings = self.np, []
        d = unit(tuple(b - a for a, b in zip(points[0], points[1])))
        f = Frame(points[0], d)
        across = [np.array(f.x), np.array(f.y)]
        circle_ = [(r * math.cos(2 * PI * i / self.n), r * math.sin(2 * PI * i / self.n)) for i in range(self.n)]
        add = lambda o: rings.append([np.array(o) + u * across[0] + v * across[1] for u, v in circle_])
        add(points[0])
        for s in rounded(points, bend):
            if s[0] == "line":
                add(s[2])
                continue
            _, g, R, angle = s
            axis, steps = np.array(g.z), max(1, math.ceil(angle / (2 * PI) * self.n))
            turn = lambda v, t: v * math.cos(t) + np.cross(axis, v) * math.sin(t) + axis * (axis @ v) * (1 - math.cos(t))
            first = list(across)
            for i in range(1, steps + 1):
                across = [turn(v, angle * i / steps) for v in first]
                add(g.point((R * math.cos(angle * i / steps), R * math.sin(angle * i / steps), 0)))
        n, k = self.n, len(rings)
        at = lambda i, j: i * n + j % n
        tri = [t for i in range(k - 1) for j in range(n) for t in ((at(i, j), at(i, j + 1), at(i + 1, j + 1)), (at(i, j), at(i + 1, j + 1), at(i + 1, j)))]
        tri += [(0, j + 1, j) for j in range(1, n - 1)] + [(at(k - 1, 0), at(k - 1, j), at(k - 1, j + 1)) for j in range(1, n - 1)]
        mesh = self.m.Mesh64(np.array(rings).reshape(-1, 3), np.array(tri, dtype=np.uint64))
        return self.put(self.M(mesh), None)

    def fuse(self, *all_): return self.M.batch_boolean(list(all_), self.m.OpType.Add)
    def cut(self, *all_): return self.M.batch_boolean(list(all_), self.m.OpType.Subtract)
    def common(self, a, b): return self.M.batch_boolean([a, b], self.m.OpType.Intersect)

    def finish(self, a):
        a.num_tri()                                     # results are lazy until something asks
        return a

    def measure(self, a):
        ok = a.status() == self.m.Error.NoError
        lumps = [abs(b.volume()) for b in a.decompose()]
        solids = sum(v > 1e-6 * a.volume() for v in lumps)   # the others are flakes without thickness
        return dict(volume=a.volume(), area=a.surface_area(), valid=ok, why=None if ok else str(a.status()),
                    solids=solids, flakes=len(lumps) - solids, faces=a.num_tri(), edges=a.num_edge())


def rounded(points, bend):
    """The lines and arcs of a path with rounded corners: ("line", a, b) or ("arc", frame, radius, angle),
    where the arc starts on the x axis of its frame."""
    here = tuple(map(float, points[0]))
    for a, b, c in zip(points, points[1:], points[2:]):
        u, v = unit(tuple(q - p for p, q in zip(a, b))), unit(tuple(q - p for p, q in zip(b, c)))
        angle = math.acos(max(-1.0, min(1.0, sum(p * q for p, q in zip(u, v)))))
        back = bend * math.tan(angle / 2)
        start = tuple(p - back * d for p, d in zip(b, u))
        side = unit(tuple(q - p * math.cos(angle) for p, q in zip(u, v)))      # towards the centre
        centre = tuple(p + bend * d for p, d in zip(start, side))
        if math.dist(here, start) > 1e-9:
            yield "line", here, start
        normal = tuple(u[(i + 1) % 3] * side[(i + 2) % 3] - u[(i + 2) % 3] * side[(i + 1) % 3] for i in range(3))
        yield "arc", Frame(centre, normal, tuple(-d for d in side)), bend, angle
        here = tuple(p + back * d for p, d in zip(b, v))
    yield "line", here, tuple(map(float, points[-1]))


class Referee(Kernel):
    """No kernel at all. A body is a formula that tells for each point whether it is inside, made from
    the same calls. It decides when two kernels disagree. A body is (inside, low corner, high corner)."""
    name = "referee"

    def __init__(self):
        import numpy as np
        self.np = np

    def local(self, at, test, corners):
        np, f = self.np, self.place(at)
        o, A = np.array(f.o), np.array([f.x, f.y, f.z])
        def inside(P):
            q = (P - o) @ A.T
            return test(q[:, 0], q[:, 1], q[:, 2])
        lo, hi = corners
        c = np.array([f.point((x, y, z)) for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])])
        return inside, c.min(0), c.max(0)

    def box(self, x, y, z, at=None):
        return self.local(at, lambda a, b, c: (a > 0) & (a < x) & (b > 0) & (b < y) & (c > 0) & (c < z), ((0, 0, 0), (x, y, z)))

    def cyl(self, r, h, at=None):
        return self.local(at, lambda a, b, c: (a * a + b * b < r * r) & (c > 0) & (c < h), ((-r, -r, 0), (r, r, h)))

    def cone(self, r0, r1, h, at=None):
        m = max(r0, r1)
        def test(a, b, c):
            return (self.np.hypot(a, b) < r0 + (r1 - r0) * c / h) & (c > 0) & (c < h)
        return self.local(at, test, ((-m, -m, 0), (m, m, h)))

    def sphere(self, r, at=None):
        return self.local(at, lambda a, b, c: a * a + b * b + c * c < r * r, ((-r, -r, -r), (r, r, r)))

    def torus(self, R, r, at=None):
        return self.local(at, lambda a, b, c: (self.np.hypot(a, b) - R) ** 2 + c * c < r * r, ((-R - r, -R - r, -r), (R + r, R + r, r)))

    def flat(self, p, x, y):
        """Inside a profile: an odd number of crossings to the right."""
        np = self.np
        odd = np.zeros(len(x), bool)
        for w in (p.outer, *p.holes):
            if w.circle:
                a, b, r = w.circle
                odd ^= (x - a) ** 2 + (y - b) ** 2 < r * r
                continue
            for p0, q0, c, ccw in w.pieces():
                if c is None:
                    if p0[1] != q0[1]:
                        across = (p0[1] > y) != (q0[1] > y)
                        odd ^= across & (x < p0[0] + (y - p0[1]) * (q0[0] - p0[0]) / (q0[1] - p0[1]))
                    continue
                r = math.hypot(p0[0] - c[0], p0[1] - c[1])
                t = sweep(p0, q0, c, ccw)
                e = p0 if ccw else q0
                first = math.atan2(e[1] - c[1], e[0] - c[0])
                h = r * r - (y - c[1]) ** 2
                root = np.sqrt(np.maximum(h, 0))
                for sign in (1, -1):
                    on = (np.arctan2(y - c[1], sign * root) - first) % (2 * PI) < abs(t)
                    odd ^= (h > 0) & on & (x < c[0] + sign * root)
        return odd

    def extrude(self, p, h, at=None):
        q = self.np.array(p.outer.points(64))
        m = 1.01 * abs(q).max()
        return self.local(at, lambda a, b, c: (c > 0) & (c < h) & self.flat(p, a, b), ((-m, -m, 0), (m, m, h)))

    def revolve(self, p, at=None, angle=2 * PI):
        np = self.np
        q = np.array(p.outer.points(64))
        m, lo, hi = 1.01 * q[:, 0].max(), q[:, 1].min() - 1, q[:, 1].max() + 1
        def test(a, b, c):
            return self.flat(p, np.hypot(a, b), c) & (np.arctan2(b, a) % (2 * PI) < angle)
        return self.local(at, test, ((-m, -m, lo), (m, m, hi)))

    def tube(self, r, points, bend):
        rods = []
        for s in rounded(points, bend):
            if s[0] == "line":
                d = tuple(b - a for a, b in zip(*s[1:]))
                rods.append(self.cyl(r, math.sqrt(sum(c * c for c in d)), Frame(s[1], d)))
            else:
                from shapes import Profile, circle
                rods.append(self.revolve(Profile(circle(s[2], 0, r)), s[1], s[3]))
        return self.fuse(*rods)

    def fuse(self, *all_):
        np = self.np
        def inside(P):
            out = all_[0][0](P)
            for b in all_[1:]:
                out |= b[0](P)
            return out
        return inside, np.min([b[1] for b in all_], 0), np.max([b[2] for b in all_], 0)

    def cut(self, a, *tools):
        def inside(P):
            out = a[0](P)
            for b in tools:
                out &= ~b[0](P)
            return out
        return inside, a[1], a[2]

    def common(self, a, b):
        np = self.np
        return (lambda P: a[0](P) & b[0](P)), np.maximum(a[1], b[1]), np.minimum(a[2], b[2])

    def finish(self, a): return a


KERNELS = dict(heartwood=Heartwood, occt=Occt, manifold=Manifold, referee=Referee)
