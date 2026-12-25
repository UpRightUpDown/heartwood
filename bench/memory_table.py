"""Measures the memory of every kernel on every shared case, several programs at a time.

    python memory_table.py --rivals ../../rivals --out memory.json
    python memory_table.py --table memory.json

It runs the programs of baselines/kernels.json with their command `memory`, in the first way of each that
has one thread, and never touches baselines/results. Other programs do not change these numbers, so this
needs no quiet computer, and a second run measures only what is missing in the file. A kernel without
results in baselines/results also runs its cases once for the time, as only right answers count.
"""
import argparse, json, os, sys, threading
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "baselines"))
import run_all, table

OURS = "heartwood"
KEYS = [("peak", "peak_bytes", 0.25e6, 1e6, "MB"), ("kept", "kept_bytes", 1e3, 1e3, "kB"), ("alone", "alone_bytes", 1e3, 1e3, "kB")]

class Quick:
    """The settings that the functions of run_all.py look at."""
    quick, limit = True, 60

def measure(a):
    names = [n for n in a.kernels.split(",") if n]
    kernels = {n: k for n, k in run_all.kernels(a.rivals).items() if (not names or n in names) and os.path.exists(k["program"][0])}
    cases = [c["name"] for c in json.load(open(os.path.join(run_all.HERE, "cases.json")))["cases"]]
    found = json.load(open(a.out)) if os.path.exists(a.out) else {}
    lock = threading.Lock()
    def keep(name, part, case, row):
        with lock:
            found.setdefault(name, {}).setdefault(part, {})[case] = row
            with open(a.out + ".new", "w") as f: json.dump(found, f)
            os.replace(a.out + ".new", a.out)
        return row
    def one(job):
        name, case = job
        k = kernels[name]
        mode = next(m for m in k["modes"] if m[0] == 1)
        run = lambda f: next(f(k, mode, [case], Quick))
        if name not in answers:
            row = found.get(name, {}).get("time", {}).get(case) or keep(name, "time", case, run(run_all.times))
            if table.fault(row, k): return
        keep(name, "memory", case, run(run_all.memory))
    # The answers that a kernel gave before. What it gets wrong or cannot do is left out.
    answers = right(kernels, {n: {} for n in kernels if os.path.exists(os.path.join(run_all.RESULTS, n + ".json"))})
    jobs = [(n, c) for n in kernels for c in cases if c in answers.get(n, cases) and c not in found.get(n, {}).get("memory", {})]
    print(f"{len(jobs)} cases of {len(kernels)} kernels", flush=True)
    with ThreadPoolExecutor(a.jobs) as pool: list(pool.map(one, jobs))

def right(kernels, found):
    """The cases that a kernel gets right, by name."""
    out = {}
    for name in found:
        path = os.path.join(run_all.RESULTS, name + ".json")
        rows = found[name].get("time") or {}
        rows = list(rows.values()) or json.load(open(path, encoding="utf-8"))["time"]
        out[name] = {r["case"] for r in rows if not table.fault(r, kernels[name])}
    return out

# This one has an allocator of its own, and the heap of the system knows nothing about it.
APART = {"solvespace": ("kept", "alone")}

def show(a):
    found, kernels = json.load(open(a.table)), run_all.kernels(None)
    cases, good = [c["name"] for c in json.load(open(os.path.join(run_all.HERE, "cases.json")))["cases"]], right(kernels, found)
    def value(n, c, what, key):
        if c not in good[n] or what in APART.get(n, ()): return None
        return (found[n]["memory"].get(c) or {}).get(key)
    title = lambda n: kernels[n]["title"]
    if a.every:
        for what, key, least, unit, word in KEYS:
            names = [n for n in found if any(value(n, c, what, key) is not None for c in cases)]
            print(f"\n## {WORDS[what]}, in {word}\n\n| Case | " + " | ".join(map(title, names)) + " |\n|---|" + "---:|" * len(names))
            for c in cases:
                row = [value(n, c, what, key) for n in names]
                if row[0] is not None and any(v is not None for v in row[1:]):
                    print(f"| {c} | " + " | ".join("" if v is None else table.number(v / unit) for v in row) + " |")
        return
    late = {(what, exact): [] for what, *_ in KEYS for exact in (False, True)}
    count = dict.fromkeys(late, 0)
    print("| Case | " + " | ".join(f"{w} | exact | mesh" for w in ("Peak in MB", "Added in kB", "Alone in kB")) + " |\n|---|" + "---:|---|---|" * 3)
    for c in cases:
        cells = []
        for what, key, least, unit, _ in KEYS:
            own = value(OURS, c, what, key)
            rivals = sorted((v, n) for n in found if n != OURS and (v := value(n, c, what, key)) is not None)
            groups = [[r for r in rivals if ("mesh" in kernels[r[1]]) == mesh][:1] for mesh in (False, True)]
            if own is None or not rivals: cells += ["", "", ""]; continue
            behind = False
            for exact, first in ((False, rivals[:1]), (True, groups[0])):
                if not first: continue
                count[what, exact] += 1
                # Two small amounts say nothing about each other.
                if own * 1.5 > first[0][0] and not (own < least and first[0][0] < least):
                    late[what, exact].append(c); behind = True
            cells.append(("**%s**" if behind else "%s") % table.number(own / unit))
            cells += [f"{table.number(g[0][0] / unit)} {title(g[0][1])}" if g else "" for g in groups]
        if any(cells): print(f"| {c} | " + " | ".join(cells) + " |")
    for what, *_ in KEYS:
        for exact in (False, True):
            rows = late[what, exact]
            print(f"\n- **{WORDS[what]}, against {'exact kernels only' if exact else 'all'}**: {len(rows)} of {count[what, exact]} cases need more than two thirds of the best: " + (", ".join(rows) or "none") + ".")

WORDS = dict(peak="Peak", kept="What a result adds beside its operands", alone="What a result takes on its own")

if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rivals", default=os.environ.get("BENCH_RIVALS"))
    ap.add_argument("--kernels", default="", help="names from kernels.json, with commas")
    ap.add_argument("--jobs", type=int, default=max((os.cpu_count() or 2) - 1, 1))
    ap.add_argument("--out", default="memory.json")
    ap.add_argument("--table", metavar="FILE", help="print the table of a file that was measured before")
    ap.add_argument("--every", action="store_true", help="with --table, the numbers of every kernel")
    a = ap.parse_args()
    show(a) if a.table else measure(a)
