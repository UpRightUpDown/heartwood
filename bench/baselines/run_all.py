"""Runs every kernel on every case, one after another, and keeps the results in results/.

    python run_all.py                            everything; many hours, on a machine with nothing else to do
    python run_all.py --quick                    short runs that only show faults, about an hour
    python run_all.py --kernels occt,heartwood --cases C4,C9 --parts time

kernels.json lists the kernels, how they start and which ways of running them are tried. A kernel
whose program is not there is left out, with a note. A case that crashes a program or takes too long
costs only itself: the program starts again with the next one. A partial run replaces only the rows
that it measured.
"""
import argparse, json, os, platform, queue, subprocess, sys, tempfile, threading, time
import psutil
import fuzz
from common import HERE, RESULTS

ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
EXE = ".exe" if os.name == "nt" else ""
ALL = psutil.cpu_count()


def kernels(rivals):
    """The kernels by name, each with its program and its modes: threads, options and which cases."""
    table = json.load(open(os.path.join(HERE, "kernels.json"), encoding="utf-8"))
    for name, k in table.items():
        words = dict(root=ROOT, here=HERE, exe=EXE, scripts="Scripts" if EXE else "bin", lib="" if EXE else "lib", so=".dll" if EXE else ".so", python=sys.executable, rivals=os.path.abspath(rivals or "."))
        program = k.get("program") or ["{rivals}/bin/" + name + "{exe}"]
        k["program"] = [p.format(**words) for p in program]
        # The files without which it cannot run.
        k["needs"] = [k["program"][0]] + ([k["library"].format(**words)] if "library" in k else [])
        k["settings"] = {key: v.format(**words) for key, v in k.get("settings", {}).items()}
        k["modes"] = k.get("modes") or [[1, ""]] + ([[2, "", "large"], [4, "", "large"], [0, ""]] if k["threads"] else [])
    return table

def cores(n):
    """`n` whole cores from the end, as the first ones serve the system. All of the machine for 0."""
    each = max(ALL // (psutil.cpu_count(logical=False) or ALL), 1)
    return list(range(ALL))[::-each][:n] if n else list(range(ALL))

def label(mode): return f"{mode[0] or 'all'} {mode[1]}".strip()

def start(k, mode, args, seconds=None):
    """Starts a program that keeps to its threads, by its settings and by the cores it may use. `seconds` is how long it repeats a case."""
    n, options = mode[0] or ALL, mode[1]
    env = dict(os.environ, RAYON_NUM_THREADS=str(n), OMP_NUM_THREADS=str(n), IGL_NUM_THREADS=str(n), BENCH_THREADS=str(n), BENCH_OPTIONS=options, BENCH_DIR=HERE, **k["settings"])
    if seconds: env["BENCH_SECONDS"] = str(seconds)
    me = psutil.Process()
    before = me.cpu_affinity() if hasattr(me, "cpu_affinity") else None
    try:
        # A new process has the cores of the one that starts it, before its first thread runs.
        if before: me.cpu_affinity(cores(mode[0]))
        return subprocess.Popen(k["program"] + args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace", env=env)
    finally:
        if before: me.cpu_affinity(before)

class Lines:
    """The rows that a program prints, each with a limit on the wait."""
    def __init__(self, process):
        self.p, self.q, self.last = process, queue.Queue(), ""
        threading.Thread(target=self.pump, daemon=True).start()
        self.errors = threading.Thread(target=self.listen, daemon=True)
        self.errors.start()
    def pump(self):
        for l in self.p.stdout:
            if l.startswith("{"): self.q.put(json.loads(l))
        self.q.put(None)
    def listen(self):
        """Keeps the last thing that the program complained about. Rust ends with a note on backtraces."""
        for l in self.p.stderr:
            if l.strip() and not l.startswith("note:"): self.last = l.strip()[:200]
    def next(self, limit):
        """The next row, or a text that says why there is none."""
        try: row = self.q.get(timeout=limit)
        except queue.Empty:
            self.p.kill(); self.p.wait()
            return f"no answer within {limit:.0f} s"
        return self.ended() if row is None else row
    def ended(self):
        """How the program came to its end."""
        code = self.p.wait() & 0xffffffff
        self.errors.join(1)
        return f"the program ended with code {code:#x}" + (f": {self.last}" if self.last else "")

class Load:
    """How many cores other programs kept busy. Rows with a high number are doubtful."""
    def __init__(self, process):
        # A program that stops at the start of a case may be gone by now.
        try: self.p = [psutil.Process(process.pid)]
        except psutil.Error: self.p = []
        self.a, self.t = self.busy(), time.perf_counter()
    def busy(self):
        c = psutil.cpu_times()
        # The Python of a virtual environment on Windows is a small program that starts the real one.
        try: own = sum(sum(p.cpu_times()[:2]) for q in self.p for p in (q, *q.children(recursive=True)))
        except psutil.Error: own = 0
        return c.user + c.system - own
    def cores(self):
        # The system counts in steps of 16 ms, so a short time can seem to hold more than all cores.
        return round(min(max(self.busy() - self.a, 0) / max(time.perf_counter() - self.t, 1e-3), ALL), 1)


def wanted(cases, only, kind):
    """The cases of a mode: all of them, or those that are large, touch, are a chain or a drawing."""
    asked = lambda c: not only or any(c["name"] == o or c["name"].startswith(o + "/") for o in only)
    fits = dict(large=lambda c: c.get("large"), touching=lambda c: c.get("touching"),
                chain=lambda c: any(s[0] == "chain" for s in c["timed"]),
                drawing=lambda c: c["timed"][-1][0] == "drawing").get(kind, lambda c: True)
    return [c["name"] for c in cases if asked(c) and fits(c)]

def times(k, mode, names, a):
    left = list(names)
    while left:
        p = start(k, mode, ["time", *left], 0.2 if a.quick else None); lines = Lines(p)
        while left:
            row = lines.next(a.limit)
            if isinstance(row, str):
                yield dict(case=left.pop(0), error=row)
                break
            if "start" in row: load = Load(p)
            if row.get("case") != left[0]: continue
            left.pop(0)
            yield dict(row, other_cores=load.cores())
        p.kill(); p.wait()

def memory(k, mode, names, a):
    for name in names:
        p = start(k, mode, ["memory", name], 0.2 if a.quick else None)
        # A case makes many results here, and may take up to 25 s with --quick when each of them is fast enough.
        row = Lines(p).next(a.limit + 25)
        p.kill(); p.wait()
        yield dict(case=name, error=row) if isinstance(row, str) else row

def pairs(k, mode, a):
    """The random pairs, in several programs at once when a quick look is enough."""
    P = json.load(open(os.path.join(HERE, "pairs.json")))[:a.pairs]
    rows = []
    while len(rows) < len(P):
        p = start(k, mode, ["fuzz", str(len(rows)), str(len(P))], 0.2 if a.quick else None); lines = Lines(p)
        while len(rows) < len(P):
            row = lines.next(a.limit)
            rows.append(dict(id=len(rows), error=row) if isinstance(row, str) else row)
            if isinstance(row, str): break
        p.kill(); p.wait()
    return fuzz.judge_all(P, rows, k)


def keep(name, out):
    """Writes the results of a kernel, one row in a line."""
    path, row = os.path.join(RESULTS, name + ".json"), lambda r: json.dumps(r, ensure_ascii=False)
    parts = [f"{row(key)}: " + ("[\n" + ",\n".join(map(row, v)) + "\n]" if isinstance(v, list) else row(v)) for key, v in out.items()]
    # The old file stays whole until the new one is.
    with open(path + ".new", "w", encoding="utf-8", newline="\n") as f: f.write("{\n" + ",\n".join(parts) + "\n}\n")
    os.replace(path + ".new", path)

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--kernels", help="names from kernels.json, with commas")
    ap.add_argument("--cases", help="sections such as C4 or C9/L3, with commas")
    ap.add_argument("--parts", default="time,memory,fuzz")
    ap.add_argument("--threads", help="only these numbers of threads, 0 for all of the machine")
    ap.add_argument("--rivals", default=os.environ.get("BENCH_RIVALS"), help="the folder that rivals.py filled")
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--small", action="store_true", help="leave out the cases that are marked large")
    ap.add_argument("--limit", type=float, help="seconds for one case; 600, or 60 with --quick")
    ap.add_argument("--pairs", type=int, help="only so many of the random pairs")
    ap.add_argument("--no-build", action="store_true", help="take Heartwood as it was built last")
    a = ap.parse_args()
    a.limit = a.limit or (60 if a.quick else 600)
    all_cases = json.load(open(os.path.join(HERE, "cases.json")))["cases"]
    split = lambda s: [x for x in (s or "").split(",") if x]
    table, cases = kernels(a.rivals), all_cases
    os.makedirs(RESULTS, exist_ok=True)
    if a.small: cases = [c for c in cases if not c.get("large")]
    threads = [int(t) for t in split(a.threads)]
    for name in split(a.kernels) or table:
        k = table[name]
        if "build" in k and not a.no_build: subprocess.run(k["build"], cwd=ROOT, check=True)
        missing = [f for f in k["needs"] if not os.path.exists(f)]
        if missing:
            print(f"{name}: left out, as there is no {missing[0]}. See README.md.")
            continue
        path = os.path.join(RESULTS, name + ".json")
        old = json.load(open(path, encoding="utf-8")) if os.path.exists(path) else {}
        # Rows of cases that are gone, or have another number now, say nothing.
        known = {c["name"] for c in all_cases}
        for part in ("time", "memory"): old[part] = [r for r in old.get(part, []) if r["case"] in known]
        out = dict(kernel=name, title=k["title"], machine=f"{platform.system()} {platform.release()}, {ALL} threads",
                   time=old["time"], memory=old["memory"], fuzz=old.get("fuzz"))
        for mode in k["modes"]:
            if threads and mode[0] not in threads: continue
            names = wanted(cases, split(a.cases), mode[2] if len(mode) > 2 else None)
            for part, f in (("time", times), ("memory", memory)):
                # Memory is compared on one thread.
                if part not in split(a.parts) or (part == "memory" and mode[0] != 1): continue
                for r in f(k, mode, names, a):
                    r["mode"], r["quick"] = label(mode), a.quick
                    out[part] = [o for o in out[part] if (o["case"], o["mode"]) != (r["case"], r["mode"])] + [r]
                    show(name, r); keep(name, out)
        if "fuzz" in split(a.parts) and not split(a.cases):
            out["fuzz"] = pairs(k, k["modes"][0], a)
            print(name, "random pairs:", fuzz.sentence(out["fuzz"]), flush=True); keep(name, out)

def show(name, r):
    if r.get("unsupported"): text = "no such function"
    elif r.get("error"): text = "FAILED " + r["error"][:120]
    elif "peak_bytes" in r: text = f"peak {r['peak_bytes'] / 1e6:9.2f} MB  kept {r['kept_bytes'] / 1e6:9.3f} MB"
    else:
        off = f"off {r['off']:.0e}" if r.get("off") is not None else ""
        text = f"wall {r['wall_ms'][0]:11.3f} ms  cpu {r['cpu_ms'][0]:11.3f} ms  {off} {(r.get('issue') or '')[:60]}"
    print(f"{name:11} {r['mode']:34} {r['case']:24} {text}", flush=True)

if __name__ == "__main__": main()
