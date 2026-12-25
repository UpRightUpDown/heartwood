"""The final run: is Heartwood 1.5 times ahead of every other kernel, case by case, and is that certain?

    python final.py run --rivals ../../../rivals     measures until every case is decided or 40 rounds are done
    python final.py run --hours 10                   the same, and stops in time
    python final.py report                           writes the verdicts; also possible while the run goes on
    python final.py report --table                   fills results/KERNEL.json from the run too, for table.py

It needs nobody. It measures only while the computer is quiet, and can be stopped at any time, also by
a power cut: the next start goes on from there. The measurements are lines in results/final/*.jsonl,
and only those of programs and cases that are still the same count. So after a change to Heartwood the
long first look at the other kernels stays valid.

How it decides is in README.md, under "The final run".
"""
import argparse, ctypes, functools, gzip, hashlib, importlib.metadata, json, math, os, platform, queue, random, signal, statistics, subprocess, sys, time
from argparse import Namespace
import psutil
import run_all, table as tables
from common import HERE, RESULTS
from run_all import ALL, ROOT, Lines, kernels, label, wanted
from table import GOAL, MEASURES, OURS, small

FOLDER = os.path.join(RESULTS, "final")
NAME = platform.system().lower()

SECONDS = 0.4                   # how long one process repeats a case; the rounds are what counts
LOOKS = (8, 12, 18, 27, 40)     # the rounds after which a verdict is possible
RISK = 0.005                    # the chance at each look that the true ratio lies below the interval, and above it
FAR = 3 * GOAL                  # three rounds are enough for a kernel that is always further away than this,
FARTHER = 10                    # and one for a kernel that needs ten times as much
KEEP = {"time": 1.3, "memory": 1.1}     # ways of running a kernel that come so near its best one go into the rounds
FINE, ROUGH = 0.03, 0.10        # how narrow an interval has to be while the goal is open, and once it is decided
STEADY = 1.02                   # three amounts of memory that differ by less than this are enough
CALM = 30                       # seconds for which the computer has to be quiet before the clock is used
PATIENCE = 600                  # seconds that no kernel gets more of for one case


# ---- the statistics -----------------------------------------------------------------------------
@functools.lru_cache(None)
def cut(n):
    """How many of `n` sorted values can be left out at each end, so that the true median lies outside
    of the rest with a chance of at most RISK on each side. It is the same for every distribution."""
    k, chance = 0, 0.5 ** n
    while chance <= RISK:
        k += 1
        chance += math.comb(n, k) * 0.5 ** n
    return k - 1

class Estimate:
    """What the rounds say about the ratio of one kernel to Heartwood."""
    def __init__(self, ratios, first, part):
        self.n = len(ratios)
        self.mid = statistics.median(ratios) if ratios else first
        self.low, self.high, self.sure, self.far = 0.0, math.inf, False, False
        look = max((l for l in LOOKS if l <= self.n), default=None)
        if part == "memory" and self.n >= 3 and max(ratios) <= STEADY * min(ratios):
            # Memory hardly varies. The whole range counts, and a little on both sides.
            self.low, self.high, self.sure = min(ratios) / STEADY, max(ratios) * STEADY, True
        elif look:
            # Only the rounds up to the last look, as every look is a chance to be wrong.
            seen = sorted(ratios[:look])
            self.mid = statistics.median(seen)
            self.low, self.high, self.sure = seen[cut(look)], seen[-1 - cut(look)], True
        elif self.n >= 3 and (min(ratios) >= FAR or max(ratios) <= GOAL / 3):
            # So far from the goal that the verdict needs no more. The range of the rounds shows how much they differ.
            self.low, self.high, self.sure, self.far = min(ratios), max(ratios), True, True
        elif first >= FARTHER: self.low = FAR
    def width(self): return self.high / self.low - 1 if self.low else math.inf

def nearest(rivals): return min(rivals, key=lambda n: rivals[n].mid)

def wants_more(rivals):
    """The kernels that need another round before the case is done."""
    if not rivals: return []
    lost, near = any(e.high < GOAL for e in rivals.values()), nearest(rivals)
    def open_(n, e):
        if e.n >= LOOKS[-1]: return False
        decided = lost or e.low >= GOAL
        if n == near: return not e.sure or not e.far and e.width() > (ROUGH if decided else FINE)
        return not decided and e.width() > FINE
    return [n for n, e in rivals.items() if open_(n, e)]

def verdict(rivals):
    """reached: every kernel is certainly 1.5 times behind. missed: one of them certainly is not."""
    if not rivals: return "alone"
    if any(e.high < GOAL for e in rivals.values()): return "missed"
    return "reached" if all(e.low >= GOAL for e in rivals.values()) else "open"

def between(rivals):
    """The bounds of the ratio to the best rival, whichever that is, or None as long as there are none."""
    sure = [e for e in rivals.values() if e.sure]
    return (min(e.low for e in sure), min(e.high for e in sure)) if rivals and rivals[nearest(rivals)].sure else None


# ---- the measurements that are there ------------------------------------------------------------
def digest(*parts):
    h = hashlib.blake2b(digest_size=6)
    for p in parts: h.update(p if isinstance(p, bytes) else p.encode())
    return h.hexdigest()

def contents(path):
    with open(path, "rb") as f: return f.read()

def print_of_kernel(k):
    """Changes when the program of a kernel does. For one in Python these are its scripts and its library."""
    parts = [contents(f) for f in k["needs"]] + [json.dumps(k["settings"])]
    scripts = [p for p in k["program"][1:] if p.endswith(".py")]
    if scripts:
        parts += [contents(p) for p in (*scripts, os.path.join(HERE, "pybench.py"), os.path.join(HERE, "common.py"))]
        if k["program"][0] == sys.executable:
            for name in ("cadquery-ocp", "manifold3d", "numpy"):
                try: parts.append(name + importlib.metadata.version(name))
                except importlib.metadata.PackageNotFoundError: pass
    return digest(*parts)

def print_of_case(c, groups):
    """Changes when a case asks for something else. Another right answer does not: rows are judged again."""
    steps = [c[p] for p in ("before", "timed")]
    files = [contents(os.path.join(HERE, s[1])) for p in steps for s in p if s[0] == "load" and len(s) > 1]
    return digest(json.dumps([[groups[g] for g in c["make"]], steps]), *files)

class Book:
    """The measurements of one computer. The file only grows, so a stop costs one line at most."""
    def __init__(self, path, prints, cases):
        self.path, self.prints, self.cases, self.rows, self.pairs, self.heads = path, prints, cases, {}, {}, []
        if not os.path.exists(path): return
        with open(path, "rb+") as f:
            whole = f.read()
            end = whole.rfind(b"\n") + 1
            # A line without an end was cut off by a crash.
            if end < len(whole): f.truncate(end)
        for l in whole[:end].splitlines(): self.take(json.loads(l))
    def take(self, r):
        if "computer" in r: self.heads.append(r)
        elif "pairs" in r:
            if r["print"] == self.prints.get(r["kernel"]): self.pairs[r["kernel"]] = r["pairs"]
        elif r["case"] in self.cases and r["print"] == self.key(r["kernel"], r["case"]):
            if r["part"] == "time": tables.judge(r, self.cases[r["case"]])
            self.rows.setdefault((r["case"], r["part"]), []).append(r)
    def key(self, kernel, case): return f"{self.prints.get(kernel)}/{self.cases[case]['print']}"
    def add(self, r):
        os.makedirs(os.path.dirname(self.path), exist_ok=True)
        with open(self.path, "a", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n")
            f.flush(); os.fsync(f.fileno())
        self.take(r)

class Field:
    """One case on one part, time or memory: who takes part, in which ways, and what the rounds say."""
    def __init__(self, book, table, case, part):
        self.table, self.case, self.part = table, case, part
        self.rows = book.rows.get((case, part), [])
        self.ways, self.faults = {}, {}
        for r in book.rows.get((case, "time"), []):
            # The runs for the time look at the answer. A way of running that was ever wrong does not count.
            if r["kernel"] in table and (r["kernel"], r["mode"]) not in self.faults:
                why = tables.fault(r, table[r["kernel"]])
                if why: self.faults[r["kernel"], r["mode"]] = why
        for r in self.rows:
            if r["kernel"] in table and part == "memory" and r.get("error"): self.faults.setdefault((r["kernel"], r["mode"]), "failed")
    def right(self, kernel): return [r for r in self.rows if r["kernel"] == kernel and (kernel, r["mode"]) not in self.faults]
    def why(self, kernel):
        """Why a kernel has no number, or None if it was not asked yet."""
        return next((w for (n, _), w in self.faults.items() if n == kernel), None)
    def values(self, kernel, measure):
        """What the kernel needs in each round, in the way that was best in it, and its best ways."""
        _, _, fits, value, _ = MEASURES[measure]
        rows = [(r, value(r)) for r in self.right(kernel) if fits(r["mode"])]
        rows = [(r, v) for r, v in rows if v is not None]
        first = {}
        for r, v in rows: first.setdefault(r["mode"], v)
        if not first: return {}, [], None
        ways = [m for m, v in first.items() if v <= KEEP[self.part] * max(min(first.values()), 1e-6)]
        rounds = {}
        for r, v in rows:
            if r["mode"] in ways: rounds.setdefault(r["round"], []).append((v, r["mode"]))
        # A round counts when all of the best ways ran in it. The first look only chose them.
        best = {i: min(v) for i, v in rounds.items() if len(v) == len(ways) and not i.startswith("first")}
        return best, ways, min(first.values())
    def compare(self, measure):
        """The best ways of Heartwood and an estimate for each of the others, or None without a number of Heartwood."""
        mine, ways, first = self.values(OURS, measure)
        out = dict(ours=None, ways={OURS: ways}, rivals={}, best={}, amounts={})
        if first is None: return out
        out["ours"] = own = statistics.median(v for v, _ in mine.values()) if mine else first
        for n in self.table:
            if n == OURS: continue
            theirs, ways, first = self.values(n, measure)
            if first is None: continue
            amount = statistics.median(v for v, _ in theirs.values()) if theirs else first
            if small(measure, amount) and small(measure, own): continue
            floor = lambda v: max(v, 1e-6)
            both = [floor(theirs[i][0]) / floor(mine[i][0]) for i in theirs if i in mine]
            out["rivals"][n] = Estimate(both, floor(first) / floor(own), self.part)
            out["ways"][n], out["amounts"][n] = ways, amount
            named = [m for _, m in theirs.values()] or ways
            out["best"][n] = max(set(named), key=named.count)
        return out


# ---- the computer -------------------------------------------------------------------------------
if os.name == "nt":
    class Times(ctypes.Structure):
        _fields_ = [(n, ctypes.c_int64) for n in ("user", "kernel", "period_user", "period_kernel")] + [(n, ctypes.c_uint32) for n in ("faults", "all", "active", "ended")]
    class Limits(ctypes.Structure):
        # JOBOBJECT_EXTENDED_LIMIT_INFORMATION. Only the flags matter here.
        _fields_ = [("times", ctypes.c_int64 * 2), ("flags", ctypes.c_uint32), ("sizes", ctypes.c_size_t * 2), ("active", ctypes.c_uint32),
                    ("affinity", ctypes.c_size_t), ("classes", ctypes.c_uint32 * 2), ("io", ctypes.c_uint64 * 6), ("memory", ctypes.c_size_t * 4)]
    _k = ctypes.WinDLL("kernel32", use_last_error=True)
    _k.CreateJobObjectW.restype = _k.GetCurrentProcess.restype = ctypes.c_void_p
    _k.CreateJobObjectW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p]
    _k.AssignProcessToJobObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    _k.SetInformationJobObject.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
    _k.QueryInformationJobObject.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32, ctypes.c_void_p]
    @functools.lru_cache(None)
    def job():
        """A job that this program and all that it starts belong to. It adds up their time, also of those that have ended, and ends them all with this program."""
        j = _k.CreateJobObjectW(None, None)
        limits = Limits(flags=0x2000)
        if not (_k.SetInformationJobObject(j, 9, ctypes.byref(limits), ctypes.sizeof(limits)) and _k.AssignProcessToJobObject(j, _k.GetCurrentProcess())):
            raise ctypes.WinError(ctypes.get_last_error())
        return j
    def own():
        """Seconds of processor time that this program and all that it started have used."""
        t = Times()
        _k.QueryInformationJobObject(job(), 1, ctypes.byref(t), ctypes.sizeof(t), None)
        return (t.user + t.kernel) / 1e7
else:
    def own():
        """Seconds of processor time that this program and all programs that it started and that have ended have used."""
        return sum(os.times()[:4])

def busy():
    """Seconds that all processors together have worked. What a host takes away from a virtual computer counts too."""
    c = psutil.cpu_times()
    return sum(getattr(c, n, 0) for n in ("user", "nice", "system", "irq", "softirq", "steal"))

class Computer:
    """Knows what the rest of the computer does, and keeps it awake."""
    def __init__(self, limit):
        self.limit, self.calm, self.told, self.awake = limit, 0.0, 0.0, None
        own()
        if os.name == "nt": _k.SetThreadExecutionState(ctypes.c_uint32(0x80000001))
        else:
            # The program holds the lock for as long as its input is open.
            try: self.awake = subprocess.Popen(["systemd-inhibit", "--what=idle:sleep", "--why=benchmark", "cat"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except OSError: pass
    def mark(self): return busy(), own(), time.perf_counter()
    def others(self, since):
        """How many cores others kept busy since the mark, and whether that is too many."""
        b, o, t = (x - y for x, y in zip(self.mark(), since))
        cores = max(b - o, 0) / max(t, 1e-3)
        loud = self.limit is not None and cores > self.limit
        self.calm = 0.0 if loud else self.calm + t
        return round(cores, 2), loud
    def quiet(self): return self.limit is None or self.calm >= CALM and not self.trouble()
    def trouble(self):
        power, memory = psutil.sensors_battery() if hasattr(psutil, "sensors_battery") else None, psutil.virtual_memory()
        if power and not power.power_plugged: return "the computer runs on its battery"
        if memory.available < 0.25 * memory.total: return "other programs leave less than a quarter of the memory"
    def wait(self):
        """Looks at the computer for five seconds, and says every ten minutes why nothing happens."""
        since = self.mark()
        time.sleep(5)
        cores, loud = self.others(since)
        if (loud or self.trouble()) and time.perf_counter() - self.told > 600:
            self.told = time.perf_counter()
            say("waiting: " + (self.trouble() or f"other programs keep {cores} cores busy, and {self.limit} are allowed"))

def duration(s): return f"{s:.0f} seconds" if s < 120 else f"{s / 60:.0f} minutes"
def say(text): print(time.strftime("%d %b %H:%M  ") + text, flush=True)


# ---- measuring ----------------------------------------------------------------------------------
def ask(k, mode, part, case, limit):
    """One process for one case: its row, or one that says why there is none."""
    p = run_all.start(k, mode, [part, case], SECONDS)
    lines, begin, ready = Lines(p), time.perf_counter(), None
    try:
        while True:
            left = begin + limit - time.perf_counter()
            if left <= 0:
                row = dict(error=f"no answer within {limit:.0f} s")
                # The solids were ready, so this is the least that the case itself takes.
                if ready: row["at_least_ms"] = round((time.perf_counter() - ready) * 1e3)
                return row
            try: row = lines.q.get(timeout=min(left, 1))
            except queue.Empty:
                if psutil.virtual_memory().available < 0.04 * psutil.virtual_memory().total: return dict(error="took all of the computer's memory")
                continue
            if row is None: return dict(error=lines.ended())
            if "prepared" in row: ready = time.perf_counter()
            if row.get("case") == case: return row
    finally:
        # Wait for the end, so that its processor time is counted. The Python of a virtual environment on Windows is a small program that starts the real one.
        try: family = psutil.Process(p.pid).children() if os.name == "nt" and k["program"][0].endswith("python.exe") else []
        except psutil.Error: family = []
        for q in family:
            try: q.kill()
            except psutil.Error: pass
        p.kill(); p.wait()

TELLS = ("tolerance", "n", "cpu_ms", "wall_ms", "volume", "hidden", "count", "triangles", "bytes", "counts", "issue", "unsupported", "error", "at_least_ms", "peak_bytes", "kept_bytes", "held", "alone_bytes")

class Run:
    """Fills a book. `ask` and `computer` are given, so that a test can play them."""
    def __init__(self, book, table, cases, computer, ask=ask, until=math.inf, seed=None):
        self.book, self.table, self.cases, self.computer, self.ask, self.until = book, table, cases, computer, ask, until
        self.random, self.least = random.Random(seed), {}

    def field(self, case, part): return Field(self.book, self.table, case, part)

    def one(self, name, mode, part, case, turn):
        """Measures and keeps a row, unless the computer was too busy. Then the answer is False."""
        if time.time() > self.until: raise TimeoutError
        k, since, fast = self.table[name], self.computer.mark(), self.least.get((case, part))
        # A case that Heartwood cannot do has no comparison, only a look at who can.
        limit = min(max(30 * fast, 30), PATIENCE) if fast else PATIENCE if name == OURS else 60
        row = self.ask(k, mode, part, case, limit)
        if fast and "no answer" in row.get("error", "") and limit < PATIENCE:
            # It may be that only the solids took so long. A case that is known to take ten times as long is settled.
            mine = self.field(case, "time").values(OURS, "wall")[2]
            if part == "memory" or not mine or row.get("at_least_ms", 0) < FARTHER * mine: row = self.ask(k, mode, part, case, PATIENCE)
        cores, loud = self.computer.others(since)
        # Memory does not depend on what others do.
        if loud and part == "time": return False
        row = {key: row[key] for key in TELLS if row.get(key) is not None}
        self.book.add(dict(round=turn, kernel=name, mode=label(mode), case=case, part=part, print=self.book.key(name, case), at=int(time.time()), others=cores, took=round(time.perf_counter() - since[2], 1), **row))
        return True

    def turns(self, todo, part, case, turn):
        """One round: every way of every kernel once, in random order."""
        self.random.shuffle(todo)
        took = lambda: [r["took"] for r in self.field(case, part).right(OURS) if not r.get("error")]
        if (OURS, [1, ""]) in todo and not took():
            # How long the others may take follows from our own time, so it has to be known before.
            if not self.one(OURS, [1, ""], part, case, "limit" + turn): return False
        if took(): self.least[case, part] = min(took())
        return all(self.one(n, m, part, case, turn) for n, m in todo)

    def unseen(self, case, part):
        """The ways of running that were not tried yet."""
        done, field = {(r["kernel"], r["mode"]) for r in self.book.rows.get((case, part), [])}, self.field(case, "time")
        fits = lambda n, m: (n, label(m)) not in done and (part == "time" or m[0] == 1 and (n, label(m)) not in field.faults)
        return [(n, m) for n, k in self.table.items() for m in k["modes"] if fits(n, m) and case in wanted([self.cases[case]], None, m[2] if len(m) > 2 else None)]

    def needed(self, case, part):
        """The ways of running that another round needs."""
        field, ways = self.field(case, part), set()
        for measure, (_, p, *_) in MEASURES.items():
            if p != part: continue
            c = field.compare(measure)
            more = wants_more(c["rivals"])
            for n in more and [OURS, *more]: ways |= {(n, w) for w in c["ways"][n]}
        # Someone who falls out of every second round must not keep this going.
        if sum(r["kernel"] == OURS for r in field.rows) > 2 * LOOKS[-1] * len(self.table[OURS]["modes"]): return []
        return [(n, m) for n, k in self.table.items() for m in k["modes"] if (n, label(m)) in ways]

    def over(self, what, work):
        """Does the work for each entry of a list, the time when the computer is quiet and the memory when it is not."""
        what, missed = list(what), 0
        self.random.shuffle(what)
        while what:
            if time.time() > self.until: raise TimeoutError
            quiet = self.computer.quiet()
            next_ = next((i for i, (_, part) in enumerate(what) if quiet or part == "memory"), None)
            if next_ is None: self.computer.wait(); continue
            case, part = what.pop(next_)
            if not work(case, part): missed += 1
        return missed

    def everything(self):
        # The first look: every way of every kernel once. The memory comes later, as it needs to know who is right.
        for part in ("time", "memory"):
            while True:
                left = [(c, part) for c in self.cases if self.unseen(c, part)]
                if not left: break
                say(f"first look at the {part}: {len(left)} cases, {sum(len(self.unseen(*x)) for x in left)} measurements")
                self.over(left, lambda case, part: self.turns(self.unseen(case, part), part, case, f"first{time.time_ns():x}"))
        # Then rounds, one for each open case, until there is none.
        while True:
            left = [(c, part) for c in self.cases for part in ("time", "memory") if self.needed(c, part)]
            if not left: break
            took = lambda c, part: sum(min(r["took"] for r in self.book.rows[c, part] if (r["kernel"], r["mode"]) == (n, label(m))) for n, m in self.needed(c, part))
            say(f"{len(left)} questions are open, and a round for each of them takes about {duration(sum(took(*x) for x in left))}")
            missed = self.over(left, lambda case, part: self.turns(self.needed(case, part), part, case, f"{time.time_ns():x}"))
            if missed: say(f"{missed} rounds did not count, as other programs were busy")

    def pairs(self):
        """The random pairs of C18, which say how often a kernel is wrong."""
        for n, k in self.table.items():
            if n in self.book.pairs: continue
            while not self.computer.quiet():
                if time.time() > self.until: raise TimeoutError
                self.computer.wait()
            say(f"random pairs: {k['title']}")
            result = run_all.pairs(k, k["modes"][0], Namespace(pairs=None, quick=False, limit=60))
            self.book.add(dict(kernel=n, print=self.book.prints[n], pairs=result))


# ---- the report ---------------------------------------------------------------------------------
NAMES = {"cpu": "Processor time on one thread", "wall": "Time on the wall, with as many threads as a kernel likes",
         "peak": "Memory at the peak", "kept": "Memory that a result adds", "alone": "Memory of a result alone"}
WORDS = {"reached": "yes", "missed": "**no**", "open": "open", "alone": "no rival"}

def summary(book, table):
    """All verdicts, for a program to read."""
    exact, out = {n for n in table if "mesh" not in table[n]}, {}
    for measure, (_, part, _, _, unit) in MEASURES.items():
        cases = {}
        for case in book.cases:
            f = Field(book, table, case, part)
            c = f.compare(measure)
            if c["ours"] is None: continue
            row = dict(ours=c["ours"], verdict=verdict(c["rivals"]), exact=verdict({n: e for n, e in c["rivals"].items() if n in exact}), rivals={})
            for n, e in sorted(c["rivals"].items(), key=lambda x: x[1].mid):
                row["rivals"][n] = dict(ratio=e.mid, amount=c["amounts"][n], rounds=e.n, way=c["best"][n], **(dict(low=e.low, high=e.high) if e.sure else {}))
            if c["rivals"]:
                n = nearest(c["rivals"])
                row.update(best=n, ratio=c["rivals"][n].mid, rounds=c["rivals"][n].n, between=between(c["rivals"]))
            cases[case] = row
        out[measure] = dict(unit=unit, cases=cases)
    ours = {c: Field(book, table, c, "time") for c in book.cases}
    faults = {c: f.why(OURS) for c, f in ours.items() if not f.right(OURS) and f.why(OURS)}
    return dict(goal=GOAL, computer=book.heads[-1]["computer"], heartwood=book.heads[-1]["heartwood"], rehearsal=any(h["rehearsal"] for h in book.heads),
                titles={n: k["title"] for n, k in table.items()}, faults=faults, measures=out)

def ratio(row):
    b = row.get("between")
    say = lambda f: tables.times(f)[:-1] if f >= 10 else f"{f:.2f}"
    return f"{say(row['ratio'])} | " + (f"{say(b[0])} to {say(b[1])}" if b else "too few rounds")

def write(s, out):
    p = lambda *text: print(*text, file=out)
    p("# The final run\n")
    if s["rehearsal"]: p("**This is a rehearsal on a busy computer. The numbers show that the program works, and nothing else.**\n")
    p(f"{s['computer']}. Heartwood {s['heartwood']}.\n")
    p(f"A ratio of 3 means that the best rival needs three times as much as Heartwood. The goal is {GOAL}. It is reached when the whole range of uncertainty is at {GOAL} or above, for every rival, and missed when it is below for one of them. README.md says how the range is found.\n")
    p("| Measure | Cases with a rival | Reached | Missed | Open | Reached against exact kernels |\n|---|---:|---:|---:|---:|---:|")
    count = lambda rows, key, *what: sum(r[key] in what for r in rows)
    for m, d in s["measures"].items():
        rows = d["cases"].values()
        p(f"| {NAMES[m]} | {count(rows, 'verdict', 'reached', 'missed', 'open')} | {count(rows, 'verdict', 'reached')} | {count(rows, 'verdict', 'missed')} | {count(rows, 'verdict', 'open')} | {count(rows, 'exact', 'reached')} of {count(rows, 'exact', 'reached', 'missed', 'open')} |")
    for key, title in (("missed", "Where the goal is missed"), ("open", "Where it is open")):
        p(f"\n## {title}\n")
        rows = sorted((r["ratio"], m, c, r) for m, d in s["measures"].items() for c, r in d["cases"].items() if r["verdict"] == key)
        if not rows: p("Nowhere."); continue
        p("| Measure | Case | Heartwood | Best rival | Ratio | Between | Rounds |\n|---|---|---:|---|---:|---|---:|")
        for _, m, c, r in rows: p(f"| {NAMES[m].split(',')[0]} | {c} | {tables.number(r['ours'])} {s['measures'][m]['unit']} | {s['titles'][r['best']]} | {ratio(r)} | {r['rounds']} |")
    if s["faults"]: p("\n## What Heartwood cannot do\n\n" + "\n".join(f"- {c}: {'no function for it' if w == '-' else w}" for c, w in s["faults"].items()))
    for m, d in s["measures"].items():
        p(f"\n## {NAMES[m]}\n\n| Case | Heartwood in {d['unit']} | Best rival | Ratio | Between | Rounds | Goal reached |\n|---|---:|---|---:|---|---:|---|")
        for c, r in d["cases"].items():
            p(f"| {c} | {tables.number(r['ours'])} | " + (f"{s['titles'][r['best']]} | {ratio(r)} | {r['rounds']}" if "best" in r else "| | |") + f" | {WORDS[r['verdict']]} |")

def fill_tables(book, table):
    """The rows of results/KERNEL.json, each from all rounds: the least of all runs and the median of the medians."""
    for n in table:
        out = dict(kernel=n, title=table[n]["title"], machine=book.heads[-1]["computer"], time=[], memory=[], fuzz=book.pairs.get(n))
        for (case, part), rows in book.rows.items():
            ways = {}
            for r in rows:
                if r["kernel"] == n: ways.setdefault(r["mode"], []).append(r)
            for rs in ways.values():
                row = {k: v for k, v in rs[-1].items() if k not in ("round", "kernel", "part", "print", "at", "others")}
                good = [r for r in rs if not r.get("error") and not r.get("unsupported")]
                for key in ("wall_ms", "cpu_ms"):
                    if good and key in good[0]: row[key] = [min(r[key][0] for r in good), statistics.median(r[key][1] for r in good)]
                for key in ("peak_bytes", "kept_bytes", "alone_bytes"):
                    if good and key in good[0]: row[key] = round(statistics.median(r[key] for r in good if key in r))
                if part == "time" and good: row["n"] = sum(r["n"] for r in good)
                out[part].append(dict(row, rounds=len(rs), other_cores=max(r["others"] for r in rs), quick=False))
        run_all.keep(n, out)

def computer():
    name = platform.processor()
    if os.path.exists("/proc/cpuinfo"): name = next((l.split(":")[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")), name)
    return f"{platform.system()} {platform.release()}, {name}, {ALL} threads, {psutil.virtual_memory().total / 2**30:.0f} GB"

def heartwood():
    git = lambda *a: subprocess.run(["git", *a], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    return git("rev-parse", "--short", "HEAD") + (" with changes" if git("status", "--porcelain", "--", "crates") else "")

def lock(path):
    """Two runs at once would disturb each other. The system gives the lock back when the program ends, however it ends."""
    f = open(path, "w")
    try:
        if os.name == "nt": __import__("msvcrt").locking(f.fileno(), 2, 1)
        else: __import__("fcntl").flock(f, 6)
    except OSError: sys.exit(f"{path} is locked: another final run is at work")
    return f

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=("run", "report"))
    ap.add_argument("--rivals", default=os.environ.get("BENCH_RIVALS"), help="the folder that rivals.py filled")
    ap.add_argument("--hours", type=float, help="stop after so long")
    ap.add_argument("--cases", help="sections such as C4 or C9/L3, with commas")
    ap.add_argument("--kernels", help="names from kernels.json, with commas; Heartwood is always there")
    ap.add_argument("--others", type=float, default=0.5, help="how many cores other programs may keep busy (0.5)")
    ap.add_argument("--rehearse", action="store_true", help="do not wait for a quiet computer, and keep the results apart")
    ap.add_argument("--no-build", action="store_true", help="take Heartwood as it was built last")
    ap.add_argument("--no-pairs", action="store_true", help="leave out the random pairs")
    ap.add_argument("--table", action="store_true", help="fill results/KERNEL.json as well, which table.py reads")
    ap.add_argument("--name", help="of the files in results/final, if not that of the system")
    a = ap.parse_args()
    split = lambda s: [x for x in (s or "").split(",") if x]
    table = {n: k for n, k in kernels(a.rivals).items() if n == OURS or not a.kernels or n in split(a.kernels)}
    os.makedirs(FOLDER, exist_ok=True)
    name = a.name or NAME + ("-rehearsal" if a.rehearse else "")
    path = os.path.join(FOLDER, name + ".jsonl")
    if a.what == "run":
        held = lock(path + ".lock")
        if not a.no_build: subprocess.run(table[OURS]["build"], cwd=ROOT, check=True)
    for n in list(table):
        missing = [f for f in table[n]["needs"] if not os.path.exists(f)]
        if missing: say(f"{n} is left out, as there is no {missing[0]}"); del table[n]
    if OURS not in table: sys.exit("Heartwood is not built")
    data = json.load(open(os.path.join(HERE, "cases.json"), encoding="utf-8"))
    names = set(wanted(data["cases"], split(a.cases), None))
    cases = {c["name"]: dict(c, print=print_of_case(c, data["groups"])) for c in data["cases"] if c["name"] in names}
    book = Book(path, {n: print_of_kernel(k) for n, k in table.items()}, cases)
    if a.what == "run":
        here = computer()
        if any(h["computer"] != here for h in book.heads): sys.exit(f"{path} is from another computer: {book.heads[0]['computer']}. Give this one a --name.")
        seed = random.SystemRandom().getrandbits(48)
        book.add(dict(computer=here, heartwood=heartwood(), rehearsal=a.rehearse, others=a.others, seed=seed, at=int(time.time()), kernels=book.prints))
        signal.signal(signal.SIGTERM, signal.default_int_handler)
        r = Run(book, table, cases, Computer(None if a.rehearse else a.others), until=time.time() + 3600 * a.hours if a.hours else math.inf, seed=seed)
        try:
            r.everything()
            if not a.no_pairs and not a.cases: r.pairs()
            say("done")
        except TimeoutError: say("the time is up; the next start goes on from here")
        except KeyboardInterrupt: say("stopped; the next start goes on from here")
        held.close()
    if not book.heads: sys.exit(f"nothing was measured yet: {path} is not there")
    s = summary(book, table)
    base = os.path.join(FOLDER, name)
    with open(base + ".md", "w", encoding="utf-8", newline="\n") as f: write(s, f)
    with open(base + ".json", "w", encoding="utf-8", newline="\n") as f: json.dump(s, f, ensure_ascii=False, indent=1)
    # The measurements themselves, for whoever wants to check the verdicts.
    with open(base + ".jsonl.gz", "wb") as f: f.write(gzip.compress(contents(path), mtime=0))
    if a.table: fill_tables(book, table)
    for m, d in s["measures"].items():
        v = [r["verdict"] for r in d["cases"].values()]
        say(f"{NAMES[m].split(',')[0]}: reached {v.count('reached')}, missed {v.count('missed')}, open {v.count('open')}")
    say(f"written: {base}.md")

if __name__ == "__main__": main()
