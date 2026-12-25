"""Runs the cases of cases.json on a kernel that has a Python interface.

This does the same as the Rust crate `kernel-bench` and prints the same lines. A kernel is an object
with some of the methods of `Kernel` below. See occt.py and manifold_bench.py.
"""
import ctypes, gc, json, math, os, statistics, sys, tempfile, time
from common import HERE, SplitMix64
sys.path.append(os.path.join(HERE, "..", "parts"))
from clock import counter, rate


class Unsupported(Exception):
    """The kernel has no such function."""


class Kernel:
    """Each function does its work before it returns. Edges and faces are named by a point on them."""
    touching = None      # "faces" or "parts" of faces, when the solids of the case only touch
    def make(self, shape): raise Unsupported
    def union(self, a, b): raise Unsupported
    def common(self, a, b): raise Unsupported
    def cut(self, a, b): raise Unsupported
    def union_all(self, all_): raise Unsupported
    def cut_all(self, a, tools): raise Unsupported
    def chain(self, a, steps):
        """Several booleans, each on the result of the one before: pairs of a name and a solid."""
        for op, b in steps: a = getattr(self, op)(a, b)
        return a
    def fillet(self, a, edges, r): raise Unsupported
    def chamfer(self, a, edges, d): raise Unsupported
    def shell(self, a, open_, t): raise Unsupported
    def offset(self, a, d): raise Unsupported            # all points that are at most d away
    def offset_faces(self, a, faces, d): raise Unsupported   # moves the faces out and keeps edges sharp
    def draft(self, a, faces, o, pull, angle): raise Unsupported   # tilts faces, so that the solid narrows along pull
    def drawing(self, a, way, chord): raise Unsupported  # something for lines
    def lines(self, out): return out                     # the length of the visible and of the hidden lines, never timed
    def sketch(self, s): raise Unsupported               # moves points and circles until all rules hold
    def solved(self, out): return out                    # the points and the radii of a sketch, never timed
    def placement(self, to): return to                   # a frame in the kernel's own form
    def place(self, a, to): raise Unsupported
    def volume(self, a): raise Unsupported
    def volume_all(self, all): return sum(map(self.volume, all))
    def exact_volume(self, a): return self.volume(a)     # to judge a result, never timed
    def section_area(self, out): return out              # the same, for what `section` returns
    def check(self, a): return None                      # what is wrong, or None
    def counts(self, a): return None                     # faces, edges, vertices
    def mesh(self, a, chord, angle): raise Unsupported   # returns something for mesh_facts
    def mesh_facts(self, m): raise Unsupported           # triangles, volume
    def inside(self, a, points): raise Unsupported
    def hits(self, a, rays): raise Unsupported
    def questions(self, rays): return rays               # points or rays in the kernel's own form
    def distance(self, a, b): raise Unsupported
    def clashes(self, all_, d): raise Unsupported        # how many pairs are less than d apart
    def section(self, a, o, n): raise Unsupported        # the area of the cut, or None
    def split(self, a, o, n): raise Unsupported          # the two parts
    def cross(self, a, b): raise Unsupported             # the curves of two surfaces, each as points
    def save(self, a, path): raise Unsupported
    def load(self, path): raise Unsupported


# ---- memory, as in memory.rs --------------------------------------------------------------------
class Counters(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint32), ("faults", ctypes.c_uint32)] + [
        (n, ctypes.c_size_t) for n in ("peak_working", "working", "p0", "p1", "p2", "p3", "pagefile", "peak_pagefile", "private")]

class Summary(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint32), ("_", ctypes.c_uint32)] + [(n, ctypes.c_size_t) for n in ("allocated", "committed", "reserved", "most")]

def _windows():
    k = ctypes.WinDLL("kernel32")
    k.GetCurrentProcess.restype = k.GetProcessHeap.restype = k.VirtualAlloc.restype = ctypes.c_void_p
    k.K32GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.POINTER(Counters), ctypes.c_uint32]
    k.HeapCompact.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    k.HeapAlloc.restype, k.HeapAlloc.argtypes = ctypes.c_void_p, [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_size_t]
    k.HeapSummary.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.POINTER(Summary)]
    k.VirtualAlloc.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_uint32]
    def read():
        c = Counters(size=ctypes.sizeof(Counters))
        k.K32GetProcessMemoryInfo(k.GetCurrentProcess(), ctypes.byref(c), c.size)
        return c
    heap = k.GetProcessHeap()
    def held():
        s = Summary(size=ctypes.sizeof(Summary))
        k.HeapSummary(heap, 0, ctypes.byref(s))
        return s.allocated
    def watch():
        # What was freed before stays with the heap and would hide what comes next. So fill the gaps.
        k.HeapCompact(heap, 0)
        for size in (1 << 18, 1 << 16, 1 << 14, 1 << 12, 1 << 10, 512, 256, 128, 64):
            for _ in range(200000):
                before = read().private
                k.HeapAlloc(heap, 0, size)
                if read().private > before: break
        # Windows cannot forget a peak, so take memory up to the old one and keep it.
        gap = read().peak_pagefile - read().private
        if gap > 0: k.VirtualAlloc(None, gap, 0x3000, 4)
        return read().peak_pagefile
    return held, watch, lambda: read().peak_pagefile

def _linux():
    def status(name):
        return next((int(l.split()[1]) * 1024 for l in open("/proc/self/status") if l.startswith(name)), 0)
    def watch():
        open("/proc/self/clear_refs", "w").write("5")
        return status("VmHWM:")
    try:
        # glibc 2.33 and newer. The eighth number is what the program holds, the fifth what it holds in blocks of their own.
        info = ctypes.CDLL(None).mallinfo2
        info.restype = type("Info", (ctypes.Structure,), dict(_fields_=[(f"n{i}", ctypes.c_size_t) for i in range(10)]))
        held = lambda: (lambda i: i.n7 + i.n4)(info())
    except AttributeError: held = lambda: status("RssAnon:")
    return held, watch, lambda: status("VmHWM:")

held, watch, peak = _windows() if sys.platform == "win32" else _linux()


# ---- cases --------------------------------------------------------------------------------------
SCRATCH = os.path.join(tempfile.gettempdir(), f"kernel-bench-{os.getpid()}.step")

def questions(ask):
    """Points, and the direction of a ray for each, as random.rs makes them."""
    g = SplitMix64(ask["seed"])
    span = [(l - .05 * (h - l), 1.1 * (h - l)) for l, h in zip(ask["lo"], ask["hi"])]
    points = [tuple(l + g.f64() * s for l, s in span) for _ in range(ask["n"])]
    def way():
        z = 2 * g.f64() - 1; a = 2 * math.pi * g.f64(); q = math.sqrt(1 - z * z)
        return q * math.cos(a), q * math.sin(a), z
    return points, [way() for _ in points]

def each(s):
    """The solids of an entry: one, or `repeat` of them along x and y, `step` apart, first along y."""
    if "repeat" not in s: return [s]
    (nx, ny), step, (x, y, z) = s["repeat"], s["step"], s["at"]
    return [dict(s, at=[x + i * step, y + j * step, z]) for i in range(nx) for j in range(ny)]

class Curves:
    """Curves are one result, not a list of solids."""
    def __init__(self, lines): self.lines = lines

def outline_area(s, p):
    """The area inside the outline of a sketch."""
    total = 0
    for a, b, *arc in s["outline"]:
        (ax, ay), (bx, by) = p[a], p[b]
        total += (ax * by - ay * bx) / 2
        if arc:
            (mx, my), turn = p[arc[0]], arc[1]
            way = lambda x, y: math.atan2(y - my, x - mx)
            swept = turn * (way(bx, by) - way(ax, ay)) % (2 * math.pi)
            total += turn * ((ax - mx) ** 2 + (ay - my) ** 2) / 2 * (swept - math.sin(swept))
    return total

def broken_rule(s, p, radii):
    """Which rule of a sketch is missed by the most, if by more than a millionth of a millimetre."""
    d = lambda a, b: (p[b][0] - p[a][0], p[b][1] - p[a][1])
    miss = dict(
        at=lambda a, x, y: math.dist(p[a], (x, y)),
        horizontal=lambda a, b: d(a, b)[1], vertical=lambda a, b: d(a, b)[0],
        distance=lambda a, b, l: math.dist(p[a], p[b]) - l,
        radius=lambda c, r: radii[c] - r, equal=lambda c, e: radii[c] - radii[e],
        on=lambda a, c: math.dist(p[a], p[s["circles"][c][0]]) - radii[c],
        # How far the end of the second line is beside the right angle.
        square=lambda a, b, e, f: sum(x * y for x, y in zip(d(a, b), d(e, f))) / math.dist(p[a], p[b]))
    worst, k = max((abs(miss[r[0]](*r[1:])), k) for k, r in enumerate(s["rules"]))
    return None if worst <= 1e-6 else f"rule {k}, {s['rules'][k][0]}, is missed by {worst:.1e}"

def judge(r, c):
    """How far a result is off. For a drawing the worse of both lengths counts. Where nothing is hidden, what is there
    is compared with the visible lines."""
    far = lambda v, all_: min((abs(v / w - 1) if w else v / (r["volume"] or 1) for w in all_), default=None)
    right = [v for v in (c.get("volume"), *c.get("also", ())) if v is not None]
    if r.get("volume") is not None and right: r["off"] = max(far(r["volume"], right), far(r["hidden"], c["hidden"]) if "hidden" in r else 0)
    if r.get("count") is not None: r["count_right"] = c.get("inside", c.get("hits", c.get("close", c.get("curves"))))
    # Some cases are right only when a small change is there.
    if "strict" in c: r["strict"] = c["strict"]
    return r

class Case:
    def __init__(self, k, c, groups):
        self.k, self.name, self.c = k, c["name"], c
        k.touching = c.get("touching")
        self.shapes = [one for g in c["make"] for s in groups[g] for one in each(s)]
        self.before, self.timed = (list(map(self.ready, c[p])) for p in ("before", "timed"))

    def ready(self, s):
        """Turns what a step needs into the kernel's own form, outside the clock."""
        if s[0] == "move_all": return [s[0], s[1], list(map(self.k.placement, s[2]))]
        if s[0] not in ("points", "rays"): return s
        points, ways = questions(s[2])
        return [s[0], s[1], self.k.questions(list(zip(points, ways)) if s[0] == "rays" else points)]

    def step(self, s, on):
        k, op, at = self.k, s[0], on.__getitem__
        if op in ("union", "common", "cut"): return getattr(k, op)(at(s[1]), at(s[2]))
        if op == "chain": return k.chain(at(s[1]), [(o, at(b)) for o, b in s[2]])
        if op == "versions":
            made, a = [], at(s[1])
            for o, b in s[2]: a = getattr(k, o)(a, at(b)); made.append(a)
            return made
        if op == "build": return k.make(s[1])
        if op == "offset": return k.offset(at(s[1]), s[2])
        if op == "offset_faces": return k.offset_faces(at(s[1]), s[2], s[3])
        if op == "draft": return k.draft(at(s[1]), *s[2:])
        if op == "drawing": return k.drawing(at(s[1]), s[2], s[3])
        if op == "sketch": return Curves(k.sketch(s[1]))
        if op == "union_all": return k.union_all(on[slice(*s[1])])
        if op == "cut_all": return k.cut_all(at(s[1]), on[slice(*s[2])])
        if op in ("fillet", "chamfer", "shell"): return getattr(k, op)(at(s[1]), s[2], s[3])
        if op == "move_all": return [k.place(at(s[1]), to) for to in s[2]]
        if op == "volume": return k.volume(at(s[1]))
        if op == "volume_all": return k.volume_all(on[slice(*s[1])])
        if op == "mesh": return k.mesh(at(s[1]), s[2], s[3])
        if op == "points": return k.inside(at(s[1]), s[2])
        if op == "rays": return k.hits(at(s[1]), s[2])
        if op == "distance": return k.distance(at(s[1]), at(s[2]))
        if op == "distance_all": return sum(map(k.distance, on[slice(*s[1])], on[slice(*s[2])]))
        if op == "clashes": return k.clashes(on[slice(*s[1])], s[2])
        if op in ("section", "split"): return getattr(k, op)(at(s[1]), s[2], s[3])
        if op == "cross": return Curves(k.cross(s[1], s[2]))
        if op == "save": return k.save(at(s[1]), SCRATCH)
        if op == "load": return k.load(os.path.join(HERE, s[1]) if len(s) > 1 else SCRATCH)
        raise ValueError(op)

    def go(self, steps, on):
        """What the steps make, in order."""
        new, on = [], list(on)
        for s in steps:
            out = self.step(s, on)
            new.append(out); on.extend(out if isinstance(out, list) else [out])
        return new

    def prepare(self):
        made = [self.k.make(s) for s in self.shapes]
        for out in self.go(self.before, made): made.extend(out if isinstance(out, list) else [out])
        return made

    def describe(self, out):
        k, op, c = self.k, self.timed[-1][0], self.c
        def volume(v):
            if v is None: return dict(volume=None, off=None)
            right = [r for r in (c.get("volume"), *c.get("also", ())) if r is not None]
            return dict(volume=v, off=min((abs(v / r - 1) for r in right), default=None))
        if op == "mesh":
            n, v = k.mesh_facts(out)
            return dict(volume(v), triangles=n)
        if op == "section": return volume(k.section_area(out))
        if op in ("volume", "volume_all", "distance", "distance_all"): return volume(out)
        if op in ("points", "rays", "clashes"): return dict(count=out, count_right=c.get("inside", c.get("hits", c.get("close"))))
        if op == "cross":
            return dict(volume(sum(math.dist(p, q) for l in out.lines for p, q in zip(l, l[1:]))), count=len(out.lines), count_right=c.get("curves"))
        if op == "save": return dict(bytes=os.path.getsize(SCRATCH))
        if op == "drawing":
            visible, hidden = k.lines(out)
            return judge(dict(volume=visible, hidden=hidden), c)
        if op == "sketch":
            points, radii = k.solved(out.lines)
            area, broken = outline_area(self.timed[-1][1], points), broken_rule(self.timed[-1][1], points, radii)
            return dict(volume(area), issue=broken)
        if op in ("move_all", "split", "versions"): return volume(sum(map(k.exact_volume, out)))
        n = k.counts(out)
        return dict(volume(k.exact_volume(out)), issue=k.check(out), **({"counts": n} if n else {}))

    def tidy(self):
        if os.path.exists(SCRATCH): os.remove(SCRATCH)


# ---- time ---------------------------------------------------------------------------------------
cycles = counter()
ASIDE = [0., 0]

def aside(op):
    """Runs something in the middle of a function that must not count, such as finding an edge by a
    point: a real program holds the edge already."""
    t, c = time.perf_counter(), cycles()
    out = op()
    ASIDE[1] += cycles() - c; ASIDE[0] += time.perf_counter() - t
    return out

class Times:
    per_ms = None
    def __init__(self):
        Times.per_ms = Times.per_ms or rate() / 1e3
        self.wall, self.cpu = [], []
    def add(self, op):
        gc.disable()
        ASIDE[:] = 0., 0
        t, c = time.perf_counter(), cycles()
        out = op()
        c, t = cycles() - c - ASIDE[1], time.perf_counter() - t - ASIDE[0]
        gc.enable()
        self.wall.append(t * 1e3); self.cpu.append(c / self.per_ms)
        return out
    def row(self):
        both = lambda v: [min(v), statistics.median(v)]
        return dict(n=len(self.wall), wall_ms=both(self.wall), cpu_ms=both(self.cpu))

def repeat(c):
    budget, facts, times = float(os.environ.get("BENCH_SECONDS", 1.5)), None, Times()
    while True:
        on = c.prepare()
        # Who waits in vain can tell from this line whether the solids or the case took so long.
        if facts is None: print(json.dumps(dict(prepared=c.name)), flush=True)
        out = times.add(lambda: c.go(c.timed, on))
        last = times.wall[-1]
        if facts is None:
            facts, least = c.describe(out[-1]), 1 if budget < 1 and last > 500 else 3 if last > 3e3 else 5  # a quick look needs one long run
            if last <= 20e3: times = Times()
            start = time.perf_counter()
        del on, out
        n, spent = len(times.wall), time.perf_counter() - start
        if (n == 1 and last > 20e3) or n >= 200 or (n >= least and spent > budget) or (n >= 1 and spent > 60):
            return dict(times.row(), **facts)

def guarded(c, name, f):
    try: return dict(case=name, **f())
    except Unsupported: return dict(case=name, unsupported=True)
    except Exception as e:
        # Python on Windows goes on after a crash inside a library, whose memory is damaged then. End here
        # as Linux does, so that run_all.py starts a new program for the next case.
        if isinstance(e, OSError) and "access violation" in str(e):
            print(e, file=sys.stderr, flush=True)
            os._exit(139)
        return dict(case=name, error=f"{type(e).__name__}: {e}"[:300])
    finally:
        if c: c.tidy()

def patience(): return max(4 * float(os.environ.get("BENCH_SECONDS", 1.5)), 2)

def growth(add):
    """Bytes that each call adds to what the program holds, and the number of calls. The rules are those of kernel-bench."""
    gc.collect()
    low, start, n = held(), time.perf_counter(), 0
    while True:
        add(); n += 1
        spent = (time.perf_counter() - start) / patience()
        if n >= 100 or (n >= 10 and spent > 1) or spent > 5:
            gc.collect()
            return max(held() - low, 0) // n, n

def memory(k, c):
    """The growth at the peak, what a result adds beside its operands, and what it takes without them. See kernel-bench."""
    # What a kernel sets up once does not belong to the case.
    a, b = k.make(dict(kind="block", at=[0, 0, 0], size=[3, 3, 1])), k.make(dict(kind="cylinder", at=[0, 0, 0], r=1, h=2))
    a = k.cut(a, b)
    try: k.volume(a)
    except Unsupported: pass
    del a, b
    gc.collect()
    begin = time.perf_counter()
    on = c.prepare()
    gc.collect()
    low = watch()
    all_ = [c.go(c.timed, on)]
    high = peak() - low
    once = time.perf_counter() - begin
    kept, n = growth(lambda: all_.append(c.go(c.timed, on)))
    del on; all_.clear()
    # Where one run takes longer than the time for all of them, this is left out.
    alone = growth(lambda: all_.append(c.go(c.timed, c.prepare())))[0] if once <= patience() else None
    return dict(peak_bytes=max(high, 0), kept_bytes=kept, held=n, alone_bytes=alone)


# ---- random pairs -------------------------------------------------------------------------------
RUNS = 5

def boolean(k, op, a, b):
    times = Times()
    for run in range(RUNS + 1):
        x, y = k.make(a), k.make(b)
        out = times.add(lambda: getattr(k, op)(x, y))
        if run == 0:
            times, row = Times(), dict(volume=k.exact_volume(out), issue=k.check(out))
    return dict(row, **times.row())

def pair(k, p):
    def shape(s):
        d = dict(zip(dict(box="xyz", cylinder="rh", sphere="r", cone=("r0", "r1", "h"), torus=("major", "minor"))[s["kind"]], s["dims"]))
        if s["kind"] == "box": d = dict(size=s["dims"])
        column = lambda j: [row[j] for row in s["rot"]]
        return dict(kind="block" if s["kind"] == "box" else s["kind"], at=s["t"], x=column(0), z=column(2), **d)
    a, b = shape(p["a"]), shape(p["b"])
    row = dict(id=p["id"], va=k.exact_volume(k.make(a)), vb=k.exact_volume(k.make(b)))
    for op in ("union", "common", "cut"):
        try: row[op] = boolean(k, op, a, b)
        except Unsupported: raise
        except Exception as e: row[op] = dict(error=f"{type(e).__name__}: {e}"[:200])
    return row


def run(k, args):
    say = lambda row: print(json.dumps(row), flush=True)
    if args[:1] == ["fuzz"]:
        first, last = int(args[1]), int(args[2]) if len(args) > 2 else None
        for p in json.load(open(os.path.join(HERE, "pairs.json")))[first:last]:
            try: say(pair(k, p))
            except Exception as e: say(dict(id=p["id"], error=f"{type(e).__name__}: {e}"))
        return
    if args[:1] not in (["time"], ["memory"]): return print("use: time [CASE...] | memory CASE | fuzz FROM [TO]")
    data = json.load(open(os.path.join(HERE, "cases.json")))
    chosen = lambda n: len(args) == 1 or any(n == a or n.startswith(a + "/") for a in args[1:])
    for c in data["cases"]:
        name = c["name"]
        if args[0] == "memory" and name == args[1]:
            c = Case(k, c, data["groups"]); say(guarded(c, name, lambda: memory(k, c)))
        elif args[0] == "time" and chosen(name):
            say(dict(start=name)); c = Case(k, c, data["groups"])
            say(guarded(c, name, lambda: dict(tolerance=c.c["tol"], **repeat(c))))
