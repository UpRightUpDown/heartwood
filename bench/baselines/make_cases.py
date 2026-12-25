"""Writes cases.json, the one list of cases that every runner reads. Usage: python make_cases.py

cases.md describes the cases in words and says what each kind of solid and step means.
"""
import json, math, os
import numpy as np
from common import (FLAT, HERE, PI, SplitMix64, bspline_heights, bspline_net, cone_cross_overlap, crossed_overlap, crossing,
                    plate_section, slab_overlaps, slab_section, sponge_section, torus_cyl_overlap, torus_section)
from exact import boxes_union, drills_union, ellipse_length, plate_lines

GROUPS, CASES = {}, []
X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
CIRCLE_SHARE = 1 - PI / 4            # what a fillet takes from a square of its radius


# ---- solids -------------------------------------------------------------------------------------
def solid(kind, at=(0, 0, 0), x=X, z=Z, **size):
    s = dict(kind=kind, at=list(at), **size)
    if tuple(x) != X or tuple(z) != Z:
        s.update(x=list(x), z=list(z))
    return s

def block(a, b): return solid("block", a, size=[q - p for p, q in zip(a, b)])
def rod(at, r, h, z=Z): return solid("cylinder", at, X if tuple(z) != X else Y, z, r=r, h=h)
def ball(at, r): return solid("sphere", at, r=r)
def heights(seed, lift=0.0): return [[h + lift for h in row] for row in bspline_net(seed)]

def grid(s, nx, ny, step):
    """The same solid `nx` times along x and `ny` times along y, first along y. It stays one entry of the file."""
    return dict(s, repeat=[nx, ny], step=step)

def turned(s, R, t):
    """A solid moved by the rotation `R` and then by `t`."""
    R, t = np.array(R, float), np.array(t, float)
    go = lambda v: [float(c) for c in R @ np.array(v, float)]
    return dict(s, at=[float(c) for c in R @ np.array(s["at"], float) + t], x=go(s.get("x", X)), z=go(s.get("z", Z)))

def rotation(axis, a):
    k = np.array(axis, float) / np.linalg.norm(axis)
    K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + math.sin(a) * K + (1 - math.cos(a)) * K @ K

TILT = rotation((1, 2, 3), math.sqrt(2))


# ---- cases --------------------------------------------------------------------------------------
def group(name, solids):
    GROUPS[name] = solids
    return name

def case(name, make, timed, volume=None, before=(), tol=1e-9, large=False, **more):
    """`make` lists solids, or names of groups. They get the numbers 0, 1, 2... in that order, and
    the result of each step gets the next number."""
    make = [make] if isinstance(make, str) else make
    names = [m if isinstance(m, str) else group(f"{name}#{i}", [m]) for i, m in enumerate(make)]
    c = dict(name=name, make=names, before=[list(s) for s in before], timed=[list(s) for s in timed], tol=tol)
    if volume is not None: c["volume"] = float(volume)
    if large: c["large"] = True
    CASES.append(dict(c, **more))

def pair(name, op, a, b, volume, **more): case(name, [a, b], [(op, 0, 1)], volume, **more)

def many(name, start, tools, count, volume, op="cut", **more):
    """The same tools one at a time, and all in one operation."""
    each = [[op, k] for k in range(1, count + 1)]
    case(name + "/seq", [start, tools], [("chain", 0, each)], volume, **more)
    all_ = ("cut_all", 0, [1, count + 1]) if op == "cut" else ("union_all", [0, count + 1])
    case(name + "/multi", [start, tools], [all_], volume, **more)

def menger_tools(level):
    for axis in range(3):
        for l in range(1, level + 1):
            w, n = 27 / 3 ** l, 3 ** (l - 1)
            for i in range(n):
                for j in range(n):
                    if any((i // 3 ** k) % 3 == 1 and (j // 3 ** k) % 3 == 1 for k in range(l - 1)): continue
                    a, b = [3 * w * i + w, 3 * w * j + w], [3 * w * i + 2 * w, 3 * w * j + 2 * w]
                    a.insert(axis, -1); b.insert(axis, 28)
                    yield block(a, b)

def simple():
    pair("C1", "cut", block((0, 0, 0), (100, 60, 20)), rod((50, 30, -5), 10, 30), 120000 - 2000 * PI)
    pair("C2", "union", block((0, 0, 0), (10, 10, 10)), block((5, 5, 5), (15, 15, 15)), 1875)
    pair("C3", "union", block((0, 0, 0), (20, 20, 10)), block((20, 5, 0), (30, 15, 10)), 5000)
    for n in (4, 10, 32):
        group(f"plate{n}", [block((0, 0, 0), (10 * n, 10 * n, 5))])
        group(f"holes{n}", [rod((10 * i + 5, 10 * j + 5, -1), 3, 7) for i in range(n) for j in range(n)])
        many(f"C4/N{n}", f"plate{n}", f"holes{n}", n * n, plate_volume(n), large=n == 32)
    # Many more holes, all at once. Time that grows with the square of their number shows only here.
    group("plate128", [block((0, 0, 0), (1280, 1280, 5))])
    group("holes128", [grid(rod((5, 5, -1), 3, 7), 128, 128, 10)])
    case("C4/N128/multi", ["plate128", "holes128"], [("cut_all", 0, [1, 128 * 128 + 1])], plate_volume(128), large=True)
    case("C5", ["plate32", "holes32", rod((10, 10, -1), 1, 7)], [("cut", 1026, 1025)], plate_volume(32) - 5 * PI,
         [("cut_all", 0, [1, 1025])], large=True)
    a, b = rod((-15, 0, 0), 5, 30, X), rod((0, -15, 0), 5, 30, Y)
    pair("C6/common", "common", a, b, 2000 / 3)
    pair("C6/fuse", "union", a, b, 1500 * PI - 2000 / 3)
    pair("C7", "union", rod((0, 0, -20), 5, 40), rod((-20, 0, 0), 3, 40, X), 1360 * PI - crossed_overlap(5, 3))
    pair("C8/sphere-box", "cut", ball((0, 0, 0), 10), block((0, 0, 0), (20, 20, 20)), 3500 * PI / 3)
    pair("C8/sphere+sphere", "union", ball((0, 0, 0), 10), ball((12, 0, 0), 10), 7168 * PI / 3)
    pair("C8/cone-cylinder", "cut", solid("cone", r0=10, r1=4, h=20), rod((-15, 0, 8), 2, 30, X), 1040 * PI - cone_cross_overlap())
    ring = group("ring", [solid("torus", major=10, minor=3)])
    pair("C8/torus-box", "cut", ring, block((0, 0, -5), (20, 20, 5)), 135 * PI ** 2)
    pair("C8/torus*cylinder", "common", ring, rod((10, 0, -5), 2, 10), torus_cyl_overlap())
    group("sponge", [block((0, 0, 0), (27, 27, 27))])
    for L in (1, 2, 3):
        T = group(f"sponge{L}", list(menger_tools(L)))
        many(f"C9/L{L}", "sponge", T, len(GROUPS[T]), 19683 * (20 / 27) ** L, large=L == 3)

def plate_volume(n): return 500. * n * n - 45 * PI * n * n

def tangent():
    b, less = group("low-block", [block((0, 0, 0), (20, 20, 10))]), 4000 - 250 * PI
    pair("C10/tangent-hole", "cut", b, rod((5, 10, -1), 5, 12), less)
    pair("C10/tangent-boss", "union", b, rod((5, 10, 10), 5, 10), 4000 + 250 * PI)
    pair("C10/cyl+cyl-tangent", "union", rod((0, 0, 0), 5, 10), rod((10, 0, 0), 5, 10), 500 * PI)
    pair("C10/cyl-cyl-inner-tangent", "cut", rod((0, 0, 0), 5, 10), rod((2, 0, -1), 3, 12), 160 * PI)
    case("C10/coincident-wall", [b, rod((10, 10, 5), 5, 6), rod((10, 10, -1), 5, 7)], [("cut", 3, 2)], less, [("cut", 0, 1)])
    hole = rod((10, 10, -1), 5, 12)
    case("C10/same-hole-again", [b, hole, hole], [("cut", 3, 2)], less, [("cut", 0, 1)])

def blends():
    a, b, c = 34, 24, 14
    group("blend-block", [block((0, 0, 0), (40, 30, 20))])
    mid = [(x, y, z) for x in (0, 20, 40) for y in (0, 15, 30) for z in (0, 10, 20) if (x == 20) + (y == 15) + (z == 10) == 1]
    round_ = [("fillet", 0, mid, 3)]
    rounded = a * b * c + 6 * (a * b + b * c + c * a) + 9 * PI * (a + b + c) + 36 * PI
    case("C11/fillet-box12", "blend-block", round_, rounded)
    # The outline is drawn in x and z, so the second axis of its frame is -z.
    corners = [(0, 0), (0, 40), (8, 40), (8, 8), (40, 8), (40, 0)]
    group("bracket", [solid("prism", x=X, z=Y, outline=[[x, -z] for x, z in corners], h=30)])
    first = [("fillet", 0, [(8, 15, 8)], 6), ("fillet", 1, [(0, 15, 0)], 14)]
    v1 = 30 * (576 + 36 * CIRCLE_SHARE - 196 * CIRCLE_SHARE)
    case("C11/bracket-fillet1", "bracket", first, v1)
    arc = lambda r: (14 - r / math.sqrt(2), 0, 14 - r / math.sqrt(2))
    front = [arc(6), arc(14), (27, 0, 0), (40, 0, 4), (27, 0, 8), (8, 0, 27), (4, 0, 40), (0, 0, 27)]
    # At depth t the outline has moved in by d(t). Its area falls by the length of the outline times
    # d, and each of the four sharp corners gives d² back. The two arcs cancel.
    v2 = v1 - (120 + 10 * PI) * 4 * CIRCLE_SHARE + 4 * 8 * (5 / 3 - PI / 2)
    second = ("fillet", 2, front, 2)
    case("C11/bracket-fillet2", "bracket", [second], v2, first, tol=1e-7)
    # Where three chamfers meet, a kernel may put a small flat. Both ways are right.
    case("C11/chamfer-box12", "blend-block", [("chamfer", 0, mid, 3)], 22542, also=[22524])
    case("C12", "blend-block", [("shell", 0, [(20, 15, 20)], 2)], 7152)
    case("C12/cup", [rod((0, 0, 0), 10, 30)], [("shell", 0, [(0, 0, 30)], 1)], PI * (100 * 30 - 81 * 29))
    # Around the inner corner the wall may stay as thick as it is elsewhere, or have an edge. Both ways are right.
    legs = [(0, 0), (60, 0), (60, 20), (20, 20), (20, 60), (0, 60)]
    case("C12/tray", [solid("prism", outline=[list(map(float, p)) for p in legs], h=30)], [("shell", 0, [(10, 10, 30)], 2)], 2000 * 30 - 1536 * 28,
         also=[2000 * 30 - (1536 + 4 * CIRCLE_SHARE) * 28])
    # The upper rims of 100 holes. What goes away is a ring, whose volume is its section times the way of its centre.
    drilled, rims = ("cut_all", 0, [1, 101]), [(10 * i + 8, 10 * j + 5, 5) for i in range(10) for j in range(10)]
    group("plate10", [block((0, 0, 0), (100, 100, 5))])
    group("holes10", [rod((10 * i + 5, 10 * j + 5, -1), 3, 7) for i in range(10) for j in range(10)])
    lost = lambda area, moment: 100 * 2 * PI * (3 * area + moment)
    case("C11/fillet-rims100", ["plate10", "holes10"], [("fillet", 101, rims, 1)], plate_volume(10) - lost(CIRCLE_SHARE, 5 / 6 - PI / 4), [drilled])
    case("C11/chamfer-rims100", ["plate10", "holes10"], [("chamfer", 101, rims, 1)], plate_volume(10) - lost(1 / 2, 1 / 6), [drilled])
    return round_, rounded, [*first, second], v2

def free_form():
    slab = lambda seed, at=(0, 0, 0): solid("slab", at, heights=heights(seed), depth=20)
    in_box, overlap = slab_overlaps()
    s1, s2 = group("slab1", [slab(1)]), group("slab2", [slab(2, (15, 12, 22))])
    tool = block((10, 10, 5), (30, 30, 40))
    pair("C13/slab-box", "cut", s1, tool, 32000 - in_box)
    pair("C13/slab-slab", "cut", s1, s2, 32000 - overlap)
    pair("C13/slab+slab", "union", s1, s2, 64000 - overlap)
    pair("C13/slab*slab", "common", s1, s2, overlap, tol=1e-8)
    # The same tops on a flat floor at z = -10, turned and moved together. The second one lies upside
    # down over the first, so its top is a roof at 21 - h2 with x and y as before and y mirrored.
    R, t = TILT, (120, -80, 45)
    field = lambda seed, at, x=X, z=Z: turned(solid("field", at, x, z, heights=heights(seed, 10)), R, t)
    f1, f2 = field(1, (0, 0, -10)), field(2, (15, 52, 31), X, (0, 0, -1))
    in_box, overlap = slab_overlaps(upside_down=True)
    whole = lambda seed: field_volume(heights(seed, 10))
    a, b = group("field1", [f1]), group("field2", [f2])
    pair("C25/field-box", "cut", a, turned(tool, R, t), whole(1) - in_box)
    pair("C25/field-field", "cut", a, b, whole(1) - overlap)
    pair("C25/field+field", "union", a, b, whole(1) + whole(2) - overlap)

def surfaces():
    """Only the curves in which two free-form surfaces meet, for libraries that have no solids."""
    sheet = lambda seed, at, **axes: solid("sheet", at, heights=heights(seed), **axes)
    a = sheet(1, (0, 0, 0))
    for name, b, upside_down in (("C28/crossing", sheet(2, (15, 12, 2)), False), ("C28/roof", sheet(2, (15, 52, 21), z=(0, 0, -1)), True)):
        curves, length = crossing(upside_down)
        CASES.append(dict(name=name, make=[], before=[], timed=[["cross", a, b]], tol=1e-2, volume=length, curves=curves))

def field_volume(h):
    w = [(FLAT[i + 4] - FLAT[i]) / 4 for i in range(8)]
    return sum(h[i][j] * w[i] * w[j] for i in range(8) for j in range(8))

def flush():
    base = turned(block((0, 0, 0), (10, 10, 10)), TILT, (0, 0, 0))
    group("tilted-cube", [base])
    for d in (1e-9, 1e-7, 1e-5, 1e-3):
        e = f"1e-{round(-math.log10(d))}"
        for name, p, q, v in (("gap", (2, 2, 10 + d), (8, 8, 16 + d), 1216), ("overlap", (2, 2, 10 - d), (8, 8, 16), 1216),
                              ("step", (5, 0, 0), (15, 10, 10 + d), 1500 + 100 * d)):
            # A kernel may join the bodies or not when d is below its tolerance.
            slack = (100 if name == "step" else 36) * d / v if d <= 1e-5 else 0
            pair(f"C14/{name}/{e}", "union", "tilted-cube", turned(block(p, q), TILT, (0, 0, 0)), v, tol=1e-9 + slack)

def use(round_, rounded, bracket, bracket_volume):
    """Meshes, questions and files."""
    drill = lambda n: [("cut_all", 0, [1, n * n + 1])]
    hole = [("cut", 0, 1)]
    quarter, away = block((0, 0, -5), (20, 20, 5)), block((0, 0, 0), (20, 20, 20))
    parts = {
        "plate32": (["plate32", "holes32"], drill(32), 1025, plate_volume(32), True),
        "ball": ([ball((0, 0, 0), 10), away], hole, 2, 3500 * PI / 3, False),
        "ring": (["ring", quarter], hole, 2, 135 * PI ** 2, False),
        "slab": (["slab1"], [], 0, 32000, False),
        "rounded-block": (["blend-block"], round_, 1, rounded, False),
        "bracket": (["bracket"], bracket, 3, bracket_volume, False),
    }
    for name, (make, before, last, v, large) in parts.items():
        case(f"C15/{name}", make, [("mesh", last, 0.01, 0.5)], v, before, tol=1e-2, large=large)
    for name in ("plate32", "bracket"):
        make, before, last, v, large = parts[name]
        case(f"C16/mass/{name}", make, [("volume", last)], v, before, large=large)
    n = 100000
    for name, lo, hi, make, before, last in (
            ("plate10", (0, 0, 0), (100, 100, 5), ["plate10", "holes10"], drill(10), 101),
            ("ring", (-13, -13, -3), (13, 13, 3), *parts["ring"][:3]),
            ("bracket", (0, 0, 0), (40, 30, 40), *parts["bracket"][:3])):
        ask = dict(seed=16, n=n, lo=lo, hi=hi)
        inside, hits = answers(name, ask)
        case(f"C16/points/{name}", make, [("points", last, ask)], None, before, large=True, **({"inside": inside} if inside else {}))
        case(f"C16/rays/{name}", make, [("rays", last, ask)], None, before, large=True, **({"hits": hits} if hits else {}))
    make, before, last, v, _ = parts["plate32"]
    case("C17/export", make, [("save", last)], None, before, large=True)
    case("C17/import", make, [("load",)], v, [*before, ("save", last)], large=True)
    for part, (_, v, tool, took) in rounded_parts().items():
        for digits in (5, 6):
            f = f"steps/{part}-{digits}.step"
            # Rounding moves each face by about half of the last digit.
            case(f"C27/read/{part}-{digits}", [], [("load", f)], v, tol=1e-5)
            case(f"C27/cut/{part}-{digits}", [tool], [("cut", 1, 0)], v - took, [("load", f)], tol=1e-5)

def questions(ask):
    g = SplitMix64(ask["seed"])
    span = [(l - .05 * (h - l), 1.1 * (h - l)) for l, h in zip(ask["lo"], ask["hi"])]
    p = np.array([[l + g.f64() * s for l, s in span] for _ in range(ask["n"])])
    za = np.array([(2 * g.f64() - 1, 2 * PI * g.f64()) for _ in range(ask["n"])])
    q = np.sqrt(1 - za[:, 0] ** 2)
    return p, np.stack([q * np.cos(za[:, 1]), q * np.sin(za[:, 1]), za[:, 0]], 1)

def answers(name, ask):
    """How many points are inside and how often the rays meet the surface, from formulas."""
    p, d = questions(ask)
    x, y, z = p.T
    if name == "ring":
        inside = (np.hypot(np.hypot(x, y) - 10, z) < 3) & ~((x > 0) & (y > 0))
        # Where a ray meets the tube: |q|^2 + 91 = 20 times the distance from the axis, squared on both sides.
        b, c, e, f, g = 2 * (p * d).sum(1), (p * p).sum(1) + 91, *(400 * v for v in (1 - d[:, 2] ** 2, 2 * (p * d)[:, :2].sum(1), x * x + y * y))
        low = np.zeros((len(p), 4, 4)); low[:, 1, 0] = low[:, 2, 1] = low[:, 3, 2] = 1
        low[:, 0] = -np.stack([2 * b, b * b + 2 * c - e, 2 * b * c - f, c * c - g], 1)
        t = np.linalg.eigvals(low)
        there = p[:, None] + np.where(abs(t.imag) < 1e-7, t.real, -1)[..., None] * d[:, None]
        hits = ((abs(t.imag) < 1e-7) & (t.real > 0) & ~((there[..., 0] > 0) & (there[..., 1] > 0))).sum()
        # And the two flat ends, at x = 0 and at y = 0.
        for i, j in ((0, 1), (1, 0)):
            t = -p[:, i] / d[:, i]; q = p + t[:, None] * d
            hits += ((t > 0) & (np.hypot(q[:, j] - 10, q[:, 2]) < 3)).sum()
        return int(inside.sum()), int(hits)
    # OpenCASCADE and springrep count the same in the bracket.
    if name == "bracket": return 25098, 73274
    near = np.hypot((x - 5) - 10 * np.round((x - 5) / 10), (y - 5) - 10 * np.round((y - 5) / 10)) < 3
    slab = (x > 0) & (x < 100) & (y > 0) & (y < 100) & (z > 0) & (z < 5)
    # Along each ray: the stretch in the block, without the stretches in the holes. No two holes meet.
    with np.errstate(divide="ignore"):
        t0, t1 = (np.zeros(3) - p) / d, (np.array([100., 100., 5.]) - p) / d
    a, b = np.minimum(t0, t1).max(1), np.maximum(t0, t1).min(1)
    a0 = np.maximum(a, 0)
    hits = np.where(b > a0, (a > 0).astype(int) + 1, 0)
    for i in range(10):
        for j in range(10):
            u, v = x - (10 * i + 5), y - (10 * j + 5)
            A = d[:, 0] ** 2 + d[:, 1] ** 2; B = u * d[:, 0] + v * d[:, 1]; D = B * B - A * (u * u + v * v - 9)
            r = np.sqrt(np.maximum(D, 0)); s, e = (-B - r) / A, (-B + r) / A
            on = (D > 0) & (np.minimum(e, b) > np.maximum(s, a0)) & (b > a0)
            # Going in at s takes one end of a stretch, coming out at e the other one.
            hits += np.where(on, (s > a0).astype(int) + (e < b).astype(int), 0)
            # Where the hole reaches the end of the stretch, that end is no longer on the solid.
            hits -= np.where(on, ((s <= a0) & (a > 0)).astype(int) + (e >= b).astype(int), 0)
    return int((slab & ~near).sum()), int(hits.sum())

def about(s, o, axis, angle):
    """A solid turned about an axis through `o`."""
    R = rotation(axis, angle)
    return turned(s, R, np.array(o, float) - R @ np.array(o, float))

def relations():
    """Distances, clashes, sections and splits."""
    ring = lambda R, r, at=(0, 0, 0): solid("torus", at, major=R, minor=r)
    slab = lambda seed, at=(0, 0, 0): solid("slab", at, heights=heights(seed), depth=20)
    group("turned-plate10", [about(s, (50, 50, 0), Z, .3) for s in GROUPS["plate10"] + GROUPS["holes10"]])
    for s in GROUPS["turned-plate10"]: s["at"][2] += 7
    # There is no formula for the last five. OpenCASCADE and Heartwood agree on these numbers.
    two = {
        "boxes": (block((0, 0, 0), (10, 10, 10)), about(block((20, 3, 4), (30, 13, 14)), (25, 8, 9), (1, 2, 3), 1), 6.3478184640),
        "rods": (rod((0, 0, 0), 2, 20), about(rod((9, 0, 0), 3, 20), (9, 0, 10), (1, .2, 0), .8), 3.8252260813),
        "rings": (ring(10, 3), about(ring(8, 2, (3, 2, 9)), (3, 2, 9), (1, .3, 0), .4), 1.24632819),
        "cone-ring": (solid("cone", r0=4, r1=1, h=9), about(ring(8, 2, (14, 2, 9)), (14, 2, 9), (1, .3, 0), 1.1), 2.99933518),
        "slab-ball": (slab(1), ball((17, 21, 19), 3), 6.37800833),
        "slab-ring": (slab(1), about(ring(8, 2, (20, 20, 20)), (20, 20, 20), (1, .3, 0), .4), 4.87140401),
        "slab-slab": (slab(1), slab(2, (5, 3, 26)), 2.81082101),
    }
    def distance(name, make, before, a, b, d):
        tol = 1e-8           # as far as the numbers above are written out
        case(f"C19/{name}", make, [("distance", a, b)], d, before, tol=tol, large=name == "plate10-plate10")
        # The same question again, for a kernel that remembers what it found out about a solid.
        case(f"C19/{name}/again", make, [("distance", a, b)], d, [*before, ("distance", a, b)], tol=tol)
    for name, (a, b, d) in two.items(): distance(name, [a, b], [], 0, 1, d)
    drill = ("cut_all", 0, [1, 101])
    distance("plate10-pin", ["plate10", "holes10", rod((45, 45, -5), 2.5, 20)], [drill], 102, 101, .5)
    distance("plate10-plate10", ["plate10", "holes10", "turned-plate10"], [drill, ("cut_all", 101, [102, 202])], 202, 203, 2)
    pairs = [p for p in json.load(open(os.path.join(HERE, "pairs.json"))) if not p["lattice"]]
    group("random-a", [from_pair(p["a"]) for p in pairs])
    group("random-b", [from_pair(p["b"], 12) for p in pairs])
    # Heartwood and springrep found this number, equal to 15 digits.
    case("C19/random", ["random-a", "random-b"], [("distance_all", [0, 250], [250, 500])], 1410.67700241004, large=True)

    plates, holes, pins = [], [], []
    for i in range(10):
        for j in range(10):
            for k in range(10):
                x, y, z, kind = 10 * i, 10 * j, 4 * k, (i + 2 * j + 3 * k) % 3
                if kind == 0:
                    plates.append(block((x, y, z), (x + 10, y + 10, z + 3))); holes.append(rod((x + 5, y + 5, z - 1), 2, 5))
                else: pins.append(rod((x + 5, y + 5, z - 1), 2, 5) if kind == 1 else rod((x + 5, y + 5, z - 2), 1.9, 6))
    n, p = len(plates), len(pins)
    group("assembly", plates + holes + pins)
    # The plates get their holes first, so the pins and the drilled plates stand in a row.
    case("C20/assembly1000", ["assembly"], [("clashes", [2 * n, 3 * n + p], .2)], None,
         [("cut", i, n + i) for i in range(n)], large=True, close=864)

    drilled = lambda n: ([f"plate{n}", f"holes{n}"], [("cut_all", 0, [1, n * n + 1])], n * n + 1, plate_volume(n))
    through = 100 * PI
    solids = {
        "block-hole": (["C1#0", "C1#1"], [("cut", 0, 1)], 2, 120000 - 2000 * PI, (50, 30, 10), (0, .1, 1), (6000 - through) * math.sqrt(1.01)),
        "torus": (["ring"], [], 0, 180 * PI ** 2, (0, 0, 1), (.3, .2, 1), torus_section()),
        "plate32": (*drilled(32), (0, 0, 2.5), Z, 320 ** 2 - 1024 * 9 * PI),
        "plate32-across": (*drilled(32), (160, 160, 2.5), (1, .3, .2), plate_section(32, (160, 160, 2.5), (1, .3, .2))),
        "menger2": (["sponge", "sponge2"], [("cut_all", 0, [1, len(GROUPS["sponge2"]) + 1])], len(GROUPS["sponge2"]) + 1, 10800, (13.5,) * 3, (1, 1, 1), sponge_section()),
        "slab": (["slab1"], [], 0, 32000, (20, 20, 0), (1, .3, .1), slab_section()),
    }
    for name, (make, before, last, v, o, n, area) in solids.items():
        case(f"C21/{name}", make, [("section", last, o, n)], area, before, large="32" in name)
        case(f"C22/{name}", make, [("split", last, o, n)], v, before, large="32" in name)

def from_pair(s, along_x=0):
    """A solid of pairs.json in the form of cases.json."""
    names = dict(cylinder=("r", "h"), sphere=("r",), cone=("r0", "r1", "h"), torus=("major", "minor"))
    size = dict(size=s["dims"]) if s["kind"] == "box" else dict(zip(names[s["kind"]], s["dims"]))
    column = lambda j: [row[j] for row in s["rot"]]
    t = s["t"]
    return solid("block" if s["kind"] == "box" else s["kind"], (t[0] + along_x, *t[1:]), column(0), column(2), **size)

def history():
    """A block with one feature after another: through holes, bosses, pockets and countersinks."""
    group("base", [block((0, 0, 0), (200, 100, 20))])
    def feature(k, r=3):
        x, y = 10 * (k % 20) + 5, 10 * (k // 20) + 5
        return [("cut", rod((x, y, -1), r, 22), -20 * PI * r * r), ("union", rod((x, y, 20), 3, 5), 45 * PI),
                ("cut", block((x - 3, y - 3, 12), (x + 3, y + 3, 21)), -288),
                ("cut", solid("cone", (x, y, 14), r0=1, r1=5, h=8), -42 * PI)][k % 4]
    for n in (50, 100, 200):
        F = [feature(k) for k in range(n)]
        v = 400000 + sum(f[2] for f in F)
        tools = group(f"features{n}", [f[1] for f in F])
        steps = [[op, k + 1] for k, (op, *_) in enumerate(F)]
        case(f"C23/H{n}/build", ["base", tools], [("chain", 0, steps)], v, large=n == 200)
        # The fifth feature becomes a wider hole. A kernel has no history of its own, so all that
        # follows runs again on the body from before the change.
        wide = feature(4, 3.5)
        case(f"C23/H{n}/change", ["base", tools, wide[1]], [("chain", n + 2, [["cut", n + 1], *steps[5:]])],
             v - F[4][2] + wide[2], [("chain", 0, steps[:4])], large=n == 200)

def versions():
    """A program that can undo keeps every step. Here 100 versions of a part stay alive at once."""
    group("spots32", [grid(rod((30, 30, -1), 1, 7), 10, 10, 20)])
    case("C31/plate32", ["plate32", "holes32", "spots32"], [("versions", 1125, [["cut", 1025 + k] for k in range(100)])],
         100 * plate_volume(32) - 5050 * 5 * PI, [("cut_all", 0, [1, 1025])], large=True)
    build = next(c for c in CASES if c["name"] == "C23/H100/build")["timed"][0]
    took = {"rod": -20 * PI * 9}
    each = [took["rod"], 45 * PI, -288, -42 * PI]
    volumes = np.cumsum([each[k % 4] for k in range(100)]) + 400000
    case("C31/H100", ["base", "features100"], [("versions", 0, build[2])], volumes.sum())

def small_cuts():
    """One cut on a part with very many faces. Each pocket has five of them."""
    for name, n in (("80k", 126), ("200k", 200)):
        size = 10. * n
        make = [group(f"plate-{name}", [block((0, 0, 0), (size, size, 5))]), group(f"pockets-{name}", [grid(block((2, 2, 2), (8, 8, 6)), n, n, 10)])]
        pocketed = [("cut_all", 0, [1, n * n + 1])]
        # Through the floor of a pocket the cut meets two small faces. Between four pockets it meets the top, which has all the holes in it.
        for where, tool in (("floor", rod((size / 2 + 5, size / 2 + 5, -1), 2, 3.5)), ("top", rod((size / 2, size / 2, 3), 2, 3))):
            case(f"C30/{name}/{where}", [*make, tool], [("cut", n * n + 2, n * n + 1)], 392. * n * n - 8 * PI, pocketed, large=True, strict=5e-7)

def random_cuts():
    """500 cuts at random places, one after another. Most of them meet the walls of earlier ones."""
    g = SplitMix64(29)
    lows = [[95 * g.f64() for _ in range(3)] for _ in range(500)]
    boxes = [(p, [x + 5 + 10 * g.f64() for x in p]) for p in lows]
    group("cube", [block((0, 0, 0), (100, 100, 100))])
    group("random-boxes", [block(p, q) for p, q in boxes])
    chain = [("chain", 0, [["cut", k] for k in range(1, 501)])]
    case("C32/boxes", ["cube", "random-boxes"], chain, 1e6 - boxes_union(boxes, 100))
    # Blind holes from above, of every depth. Many of them overlap.
    drills = [(4 + 92 * g.f64(), 4 + 92 * g.f64(), 1 + 2 * g.f64(), 2 + 16 * g.f64()) for _ in range(500)]
    group("slab20", [block((0, 0, 0), (100, 100, 20))])
    group("random-drills", [rod((x, y, 20 - d), r, d + 1) for x, y, r, d in drills])
    case("C32/drills", ["slab20", "random-drills"], chain, 2e5 - drills_union(drills))

def drawings():
    """The lines of a part from one side, the visible and the hidden ones. The answer is their length in the picture."""
    oblique, above, chord = (-2, 3, -5), (0, 0, -1), 1e-3
    def draw(name, make, before, last, way, lines, **more):
        visible, *hidden = lines
        case(f"C29/{name}", make, [("drawing", last, way, chord)], visible, before, tol=1e-3, hidden=hidden, **more)
    draw("block-hole", ["C1#0", "C1#1"], [("cut", 0, 1)], 2, oblique, plate_lines((100, 60, 20), 10, 1, oblique))
    draw("ring", ["ring"], [], 0, oblique, (2 * ellipse_length(10, 10 * 5 / math.sqrt(38)), 0.))
    plate = (["plate32", "holes32"], [("cut_all", 0, [1, 1025])], 1025)
    draw("plate32", *plate, oblique, plate_lines((320, 320, 5), 3, 1024, oblique), large=True)
    # From above each lower edge lies under an upper one. A kernel may report it as hidden, or leave it out.
    rims = 4 * 320 + 1024 * 6 * PI
    draw("plate32/above", *plate, above, (rims, 0., rims), large=True)

def modelling():
    """Offsets, drafts, lofts and helices."""
    a, b, c, d = 40, 30, 20, 2
    round_ = a * b * c + 2 * (a * b + b * c + c * a) * d + PI * (a + b + c) * d ** 2 + 4 / 3 * PI * d ** 3
    sides = [(0, 15, 10), (40, 15, 10), (20, 0, 10), (20, 30, 10)]
    case("C33/block-round", "blend-block", [("offset", 0, d)], round_)
    case("C33/block-sharp", "blend-block", [("offset_faces", 0, [*sides, (20, 15, 0), (20, 15, 20)], d)], (a + 2 * d) * (b + 2 * d) * (c + 2 * d))
    walls = [(10 * i + 8, 10 * j + 5, 2.5) for i in range(10) for j in range(10)]
    faces = [*walls, (0, 50, 2.5), (100, 50, 2.5), (50, 0, 2.5), (50, 100, 2.5), (50, 50, 0), (50, 50, 5)]
    drilled = [("cut_all", 0, [1, 101])]
    case("C33/plate10-sharp", ["plate10", "holes10"], [("offset_faces", 101, faces, 0.5)], 101 ** 2 * 6 - 100 * PI * 2.5 ** 2 * 6, drilled)

    # The draft narrows the part along z, so the sides lean in and the holes widen.
    angle = math.radians(5)
    t, h = math.tan(angle), 5
    case("C34/block", "blend-block", [("draft", 0, sides, (0, 0, 0), Z, angle)], a * b * c - (a + b) * t * c ** 2 + 4 / 3 * t ** 2 * c ** 3)
    case("C34/plate10", ["plate10", "holes10"], [("draft", 101, faces[:-2], (0, 0, 0), Z, angle)],
         100 ** 2 * h - 200 * t * h ** 2 + 4 / 3 * t ** 2 * h ** 3 - 100 * PI * (9 * h + 3 * t * h ** 2 + t ** 2 * h ** 3 / 3), drilled)

    def loft(name, corners, scales, heights, smooth):
        outline = [[10 * math.cos(2 * PI * k / corners), 10 * math.sin(2 * PI * k / corners)] for k in range(corners)]
        area = corners / 2 * 100 * math.sin(2 * PI / corners)
        volume = sum(area * (z1 - z0) / 3 * (p * p + p * q + q * q) for p, q, z0, z1 in zip(scales, scales[1:], heights, heights[1:]))
        case(name, [], [("build", solid("loft", outline=outline, scales=scales, heights=heights, smooth=smooth))], volume)
    loft("C35/ruled", 6, [1, .5], [0, 20], False)
    # Straight from one section to the next, so that every way of putting a smooth surface through them gives the same.
    loft("C35/smooth", 12, [1, .9, .75, .7, .5], [0, 4, 10, 12, 20], True)

    # A profile that lies in a plane with the axis sweeps the volume of its ring for each turn, also when it rises.
    screw = lambda outline, rise, turns, at=(0, 0, 0): solid("screw", at, outline=[list(map(float, p)) for p in outline], rise=rise, turns=turns)
    case("C36/spring", [], [("build", screw([(9, 0), (11, 0), (11, 2), (9, 2)], 4., 10))], 10 * 2 * PI * 10 * 4)
    # The groove reaches out of the rod, and both of its ends lie inside.
    groove = screw([(8.5, 0), (10.5, -1), (10.5, 1)], 2.5, 10, (0, 0, 5))
    inside = lambda r: r ** 3 / 3 - 8.5 * r ** 2 / 2
    case("C36/thread", [rod((0, 0, 0), 10, 40), groove], [("cut", 0, 1)], 4000 * PI - 10 * 2 * PI * (inside(10) - inside(8.5)))

def sketches():
    """Outlines that rules hold together, as in the window for sketches of a program for CAD. Each starts from numbers
    that are a little off, or from the answer for another size."""
    def sketch(name, points, circles, rules, outline, area, start=None, large=False):
        rng = SplitMix64(len(name) + 37)
        off = lambda v, d: v + d * (2 * rng.f64() - 1)
        first = start or dict(points=[[off(x, 1.), off(y, 1.)] for x, y in points], circles=[[c, off(r, .2 * r)] for c, r in circles])
        case(name, [], [("sketch", dict(first, rules=rules, outline=outline))], area, tol=1e-8, large=large)

    def plate(w):
        """A plate with round corners, a slot and two holes."""
        h, r = 60., 8.
        points = [[r, 0.], [w - r, 0.], [w, r], [w, h - r], [w - r, h], [r, h], [0., h - r], [0., r],
                  [r, r], [w - r, r], [w - r, h - r], [r, h - r],                       # the middles of the corners
                  [30., 24.], [70., 24.], [70., 36.], [30., 36.], [30., 30.], [70., 30.], [15., 30.], [85., 30.]]
        circles = [[8, r], [9, r], [10, r], [11, r], [16, 6.], [17, 6.], [18, 4.], [19, 4.]]
        rules = [["at", 0, r, 0.]]
        for k, (a, b) in enumerate([(0, 1), (2, 3), (4, 5), (6, 7)]):
            rules += [["vertical" if k % 2 else "horizontal", a, b],
                      ["on", a, k], ["on", b, (k + 1) % 4], ["square", a, b, a, 8 + k], ["square", a, b, b, 8 + (k + 1) % 4]]
        rules += [["radius", 0, r], ["equal", 0, 1], ["equal", 0, 2], ["equal", 0, 3], ["distance", 7, 2, w], ["distance", 0, 5, h]]
        rules += [["at", 16, 30., 30.], ["distance", 16, 17, 40.], ["horizontal", 12, 13], ["radius", 4, 6.], ["equal", 4, 5]]
        for a, b, m, n in ((12, 13, 16, 17), (14, 15, 17, 16)):
            rules += [["on", a, m - 12], ["on", b, n - 12], ["square", a, b, a, m], ["square", a, b, b, n]]
        for hole, beside in ((18, 16), (19, 17)): rules += [["horizontal", hole, beside], ["distance", hole, beside, 15.]]
        rules += [["radius", 6, 4.], ["equal", 6, 7]]
        # Arcs name their middle and their way around, against the clock or with it.
        outline = [[0, 1], [1, 2, 9, 1], [2, 3], [3, 4, 10, 1], [4, 5], [5, 6, 11, 1], [6, 7], [7, 0, 8, 1],
                   [15, 14], [14, 13, 17, -1], [13, 12], [12, 15, 16, -1]]
        area = w * h - (4 - PI) * r * r - 40 * 12 - PI * 36
        return points, circles, rules, outline, area
    sketch("C37/plate", *plate(100.))
    narrow, wide = plate(100.), plate(130.)
    sketch("C37/plate/wider", *wide, start=dict(points=narrow[0], circles=narrow[1]))

    def stairs(n):
        rise, tread = ([4. + (3 * k) % d for k in range(n)] for d in (5, 7))
        points, x, y, area = [[0., 0.], [sum(tread), 0.]], sum(tread), 0., 0.
        rules = [["at", 0, 0., 0.], ["horizontal", 0, 1]]
        for k in range(n):
            area += x * rise[k]
            y += rise[k]; points.append([x, y])
            x -= tread[k]; points.append([x, y])
            a = 2 * k + 1
            rules += [["vertical", a, a + 1], ["distance", a, a + 1, rise[k]], ["horizontal", a + 1, a + 2], ["distance", a + 1, a + 2, tread[k]]]
        rules.append(["vertical", len(points) - 1, 0])
        ring = [[k, (k + 1) % len(points)] for k in range(len(points))]
        return points, [], rules, ring, area
    sketch("C37/stairs20", *stairs(20))
    sketch("C37/stairs300", *stairs(300), large=True)

    def truss(n):
        """Rods between two rows of joints. Only their lengths are given."""
        points = [[6. * k + (7 * k % 5) / 5, 10. * (k % 2) + (3 * k % 7) / 7] for k in range(n + 2)]
        points = [[x - points[0][0], y - points[0][1]] for x, y in points]
        far = lambda a, b: math.dist(points[a], points[b])
        rules = [["at", 0, 0., 0.], ["at", 1, *points[1]]]
        rules += [["distance", k, k + d, far(k, k + d)] for k in range(n + 1) for d in (1, 2) if 1 < k + d < n + 2]
        ring = [*range(0, n + 2, 2), *reversed(range(1, n + 2, 2))]
        cross = lambda a, b: points[a][0] * points[b][1] - points[a][1] * points[b][0]
        edges = list(zip(ring, ring[1:] + ring[:1]))
        return points, [], rules, [list(e) for e in edges], sum(cross(a, b) for a, b in edges) / 2
    sketch("C37/truss20", *truss(20))
    sketch("C37/truss100", *truss(100))

def assembly():
    places = [dict(at=[60. * (k % 10), 60. * (k // 10 % 10), 20. * (k // 100)], **axes(k)) for k in range(1000)]
    make, drill, v = ["plate4", "holes4"], ("cut_all", 0, [1, 17]), 1000 * plate_volume(4)
    case("C24/place", make, [("move_all", 17, places)], v, [drill], large=True)
    case("C24/mass", make, [("volume_all", [18, 1018])], v, [drill, ("move_all", 17, places)], large=True)

def axes(k):
    a = 0.1 * k
    return dict(x=[math.cos(a), math.sin(a), 0.], z=[0., 0., 1.])

def stacks():
    """Boxes that only touch. A kernel that knows this may glue them."""
    for name, (nx, ny, nz) in {"grid3": (3, 3, 3), "grid7x4x4": (7, 4, 4), "grid6": (6, 6, 6), "grid10": (10, 10, 10)}.items():
        g = group(name, [block((10 * i, 10 * j, 10 * k), (10 * i + 10, 10 * j + 10, 10 * k + 10))
                         for k in range(nz) for j in range(ny) for i in range(nx)])
        n = nx * ny * nz
        case(f"C26/{name}", g, [("union_all", [0, n])], 1000. * n, large=n == 1000, touching="faces")
    # A brick wall. Every second row stands half a brick to the side, so faces overlap in part.
    for rows, cols in ((6, 6), (20, 20)):
        g = group(f"wall{rows}", [block((20 * i + 10 * (k % 2), 0, 8 * k), (20 * i + 10 * (k % 2) + 20, 10, 8 * k + 8))
                                  for k in range(rows) for i in range(cols)])
        case(f"C26/wall{rows}", g, [("union_all", [0, rows * cols])], 1600. * rows * cols, large=rows == 20, touching="parts")


# ---- the parts of C27, which make_steps.py writes with OpenCASCADE -------------------------------
PART_TURN, PART_MOVE = rotation((3, 1, 2), 0.7), (31.4159, -27.1828, 14.1421)
def rounded_parts():
    """For each part: the solid and what is cut from it, its volume, and the hole that C27/cut adds."""
    move = lambda *solids: [turned(s, PART_TURN, PART_MOVE) for s in solids]
    corners = [(0, 0), (0, 40), (8, 40), (8, 8), (40, 8), (40, 0)]
    bracket = move(solid("prism", x=X, z=Y, outline=[[x, -z] for x, z in corners], h=30),
                   rod((25, 15, -1), 4, 10), rod((-1, 15, 28), 5, 10, X))
    wavy = move(solid("field", heights=heights(3, 10)), rod((12, 12, -1), 3, 40), rod((-1, 25, 6), 3, 42, X))
    over = lambda x, y: field_over_disc(heights(3, 10), x, y, 3)
    return dict(bracket=(bracket, 30 * 576 - 128 * PI - 200 * PI, *move(rod((33, 8, -1), 3, 10)), 72 * PI),
                wavy=(wavy, field_volume(heights(3, 10)) - over(12, 12) - 360 * PI, *move(rod((28, 12, -1), 3, 40)), over(28, 12)))

def field_over_disc(h, x, y, r):
    """The volume under the heights over a disc that no knot line crosses, where they are a polynomial."""
    a = np.arange(16) * PI / 8
    t, w = np.polynomial.legendre.leggauss(8)
    s, w = r * (t + 1) / 2, w * r / 2
    return float(sum(wi * si * PI / 8 * bspline_heights(h, x + si * np.cos(a), y + si * np.sin(a)).sum() for si, wi in zip(s, w)))

if __name__ == "__main__":
    simple(); tangent(); shapes = blends(); free_form(); surfaces(); flush(); use(*shapes); relations(); history(); assembly(); stacks()
    small_cuts(); versions(); random_cuts(); drawings(); modelling(); sketches()
    CASES.sort(key=lambda c: int(c["name"].split("/")[0][1:]))
    row = lambda x: json.dumps(x, separators=(",", ":"))
    groups = ",\n".join(f"{row(k)}:{row(v)}" for k, v in GROUPS.items())
    text = '{"groups":{\n' + groups + '\n},"cases":[\n' + ",\n".join(map(row, CASES)) + "\n]}\n"
    path = os.path.join(HERE, "cases.json")
    with open(path, "w", newline="\n") as f: f.write(text)
    print(f"{len(CASES)} cases, {len(text) / 1e3:.0f} kB in {path}")
