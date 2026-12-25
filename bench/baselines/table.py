"""Prints how every kernel compares with Heartwood, from results/*.json.

    python table.py                  to the screen, as Markdown
    python table.py --out FILE       into a file

A factor of 3 means that the other kernel needs three times as much as Heartwood. The goal is at least
1.5 on every case. For each case and each kernel the best of its ways of running counts, and only
right answers count. How the numbers are chosen is in README.md.
"""
import argparse, json, os, statistics, sys
from common import HERE, RESULTS
from run_all import kernels

OURS, GOAL = "heartwood", 1.5
CPU = lambda r: r["cpu_ms"][0]
WRONG = 1e-5            # a volume that is further off is a wrong answer, for an exact kernel
# Two amounts below these are not compared: a process grows in larger steps, and a result that is only a number keeps nothing.
SMALL = {"peak": 0.25, "kept": 1.0, "alone": 1.0}

MEASURES = {
    "cpu": ("Processor time on one thread, least of the runs", "time", lambda m: m.split()[0] == "1", CPU, "ms"),
    "wall": ("Time on the wall with as many threads as the kernel likes, least of the runs", "time", lambda m: True, lambda r: r["wall_ms"][0], "ms"),
    "peak": ("Memory by which the process grows at its peak, on one thread", "memory", lambda m: True, lambda r: r["peak_bytes"] / 1e6, "MB"),
    "kept": ("Memory that a result adds while the solids that it came from are still there", "memory", lambda m: True, lambda r: r["kept_bytes"] / 1e3, "kB"),
    "alone": ("Memory of a result once the solids that it came from are gone", "memory", lambda m: True, lambda r: None if r.get("alone_bytes") is None else r["alone_bytes"] / 1e3, "kB"),
}


def fault(r, k):
    """Why a row does not count, or None."""
    if r.get("unsupported"): return "-"
    if r.get("error"): return "over " + r["error"].split("within ")[1] if "no answer within" in r["error"] else "failed"
    if r.get("count_right") is not None and not r["case"].startswith("C28") and abs(r["count"] - r["count_right"]) > (2e-2 if "mesh" in k else 1e-4) * r["count_right"]: return "wrong"
    # A mesh kernel is off by its number of sides, and the table shows by how much. Some kernels
    # measure their own exact results with a mesh.
    if r.get("off") is not None and not r["off"] <= max(r.get("tolerance", 0), k.get("measures_to", WRONG), 2e-2 if "mesh" in k else 0): return "wrong"
    # C17/import reads the file that C17/export writes, and measures the solid.
    if r.get("off") is None and r.get("count_right") is None and "bytes" not in r and "peak_bytes" not in r: return "not checked"
    return None

def best(rows, k, part, fits, value):
    """For each case the best right row, or else the fault of one."""
    out = {}
    for r in rows.get(part) or []:
        why = fault(r, k)
        if not fits(r["mode"]) or not why and value(r) is None: continue
        old = out.get(r["case"])
        if why:
            # A kernel that is too slow is worth more words than one that fails, and that more than a missing function.
            if old is None or old[0] is None and (why.startswith("over"), why != "-") > (old[1].startswith("over"), old[1] != "-"):
                out[r["case"]] = (None, why, r)
        elif old is None or old[0] is None or value(r) < old[0]: out[r["case"]] = (value(r), None, r)
    return out

def number(v):
    return f"{v:,.0f}" if v >= 100 else f"{v:.1f}" if v >= 10 else f"{v:.2f}" if v >= .1 else f"{v:.3f}"

def times(f): return f"{f:,.0f}×" if f >= 10 else f"{f:.1f}×"

def small(name, v): return v < SMALL.get(name, 0)


def load():
    table = kernels(None)
    data = {n: json.load(open(os.path.join(RESULTS, n + ".json"), encoding="utf-8"))
            for n in table if os.path.exists(os.path.join(RESULTS, n + ".json"))}
    if OURS not in data: sys.exit("no results of Heartwood yet: run run_all.py")
    cases = {c["name"]: c for c in json.load(open(os.path.join(HERE, "cases.json")))["cases"]}
    for d in data.values():
        for r in d["time"]: judge(r, cases.get(r["case"], {}))
    return table, data, list(cases)

def judge(r, c):
    """Compares a row with its case again, which may have got its right answer after it was measured."""
    right = [v for v in (c.get("volume"), *c.get("also", ())) if v is not None]
    if r.get("volume") is not None and right: r["off"] = min(abs(r["volume"] / v - 1) for v in right)
    if r.get("count") is not None: r["count_right"] = c.get("inside", c.get("hits", c.get("close", c.get("curves"))))

def measure(data, table, name):
    """What every kernel needs for every case."""
    _, part, fits, value, _ = MEASURES[name]
    found = {n: best(data[n], table[n], part, fits, value) for n in data}
    if part == "memory":
        # These runs do not look at the answer, so the runs for the time decide whether it was right.
        for n in data:
            right = best(data[n], table[n], "time", lambda m: True, CPU)
            for c, o in found[n].items():
                if o[0] is not None and c in right and right[c][1]: found[n][c] = (None, right[c][1], o[2])
    return found

def compare(found, name):
    """The factor of every other kernel for each case that both get right, the smallest one first."""
    out = {}
    for c, mine in found[OURS].items():
        if mine[0] is None: continue
        rows = [(max(found[n][c][0], 1e-6) / max(mine[0], 1e-6), n) for n in found
                if n != OURS and c in found[n] and found[n][c][0] is not None and not (small(name, found[n][c][0]) and small(name, mine[0]))]
        if rows: out[c] = sorted(rows)
    return out

def goal(found, factors, table):
    print("## The goal, case by case\n")
    print("A case counts when Heartwood and at least one other kernel get it right. The closest of the others decides.")
    print("The second line of each measure leaves out the kernels that work on triangles.\n")
    print("| Measure | Others | Cases | At least 1.5 times ahead | Ahead by less | Behind |\n|---|---|---:|---:|---:|---:|")
    for name in MEASURES:
        for others, fits in (("all", lambda n: True), ("with exact surfaces", lambda n: "mesh" not in table[n])):
            f = [min(x for x, n in rows if fits(n)) for rows in factors[name].values() if any(fits(n) for _, n in rows)]
            if f: print(f"| {MEASURES[name][0]} | {others} | {len(f)} | {sum(x >= GOAL for x in f)} | {sum(1 <= x < GOAL for x in f)} | {sum(x < 1 for x in f)} |")
    print("\n## Where Heartwood needs more than two thirds of another kernel\n")
    if not any(rows[0][0] < GOAL for f in factors.values() for rows in f.values()): print("Nowhere.\n")
    for name, (what, *_, unit) in MEASURES.items():
        rows = sorted((r, c) for c, r in factors[name].items() if r[0][0] < GOAL)
        if not rows: continue
        print(f"### {what}\n")
        print(f"| Case | Heartwood in {unit} | The others, with {unit} in brackets |\n|---|---:|---|")
        for r, c in rows:
            print(f"| {c} | {number(found[name][OURS][c][0])} | " + ", ".join(f"{table[n]['title']} {f:.2f}× ({number(found[name][n][c][0])})" for f, n in r if f < GOAL) + " |")
        print()

def typical(factors, table, names):
    print("## Each kernel in one line\n")
    print("The median of its factors against Heartwood, over the cases that both get right, with the number of cases in brackets. More than 1 means that Heartwood needs less.\n")
    print("| Kernel | Processor time | Time on the wall | Memory at the peak | Memory a result adds | Memory of a result alone |\n|---|---:|---:|---:|---:|---:|")
    for n in names:
        if n == OURS: continue
        cells = [[f for rows in factors[name].values() for f, m in rows if m == n] for name in MEASURES]
        if any(cells): print(f"| {table[n]['title']} | " + " | ".join(f"{times(statistics.median(f))} ({len(f)})" if f else "" for f in cells) + " |")
    print()

def every_case(found, factors, name, table, order):
    what, part, *_, unit = MEASURES[name]
    others = [n for n in found if n != OURS]
    print(f"## {what}\n")
    print(f"The first column is Heartwood in {unit}. The others are factors, with {unit} in brackets.\n")
    print("| Case | Heartwood | " + " | ".join(table[n]["title"] for n in others) + " |")
    print("|---|---:|" + "---:|" * len(others))
    for c in order:
        mine = found[OURS].get(c)
        if not mine and not any(c in found[n] for n in others): continue
        factor, cells = {n: f for f, n in factors.get(c, [])}, []
        for n in others:
            o = found[n].get(c)
            if not o or o[0] is None: cells.append(o[1] if o else ""); continue
            text, f = number(o[0]), factor.get(n)
            if f is not None: text = f"{times(f)} ({text})" if f >= GOAL else f"**{times(f)}** ({text})"
            if "mesh" in table[n] and part == "time" and (o[2].get("off") or 0) > 1e-12: text += f", off by {o[2]['off']:.0e}"
            cells.append(text)
        left = "not run" if not mine else number(mine[0]) if mine[0] is not None else "no function" if mine[1] == "-" else mine[1]
        print(f"| {c} | {left} | " + " | ".join(cells) + " |")
    print()

def answers(data, table):
    print("## How many cases each kernel gets right\n")
    print("Any way of running it counts. `invalid` are right volumes that the kernel's own check turns down.\n")
    print("| Kernel | Licence | Right | Wrong | Failed | Too slow | No function | Invalid |\n|---|---|---:|---:|---:|---:|---:|---:|")
    found = {n: best(data[n], table[n], "time", lambda m: True, CPU) for n in data}
    for n in data:
        why = [f[1] for f in found[n].values()]
        invalid = sum(1 for f in found[n].values() if f[1] is None and f[2].get("issue"))
        slow = sum(1 for w in why if w and w.startswith("over"))
        print(f"| {table[n]['title']} | {table[n]['licence']} | {why.count(None)} | {why.count('wrong')} | {why.count('failed')} | {slow} | {why.count('-')} | {invalid} |")
    print("\nThe wrong answers, with how far the volume is off:\n")
    for n in data:
        bad = [(c, f[2]) for c, f in found[n].items() if f[1] == "wrong"]
        if bad and n != OURS: print(f"- {table[n]['title']}: " + ", ".join(f"{c} ({r['off']:.0e})" if r.get("off") is not None else f"{c} ({r['count']:,} instead of {r['count_right']:,})" for c, r in bad))

    print("\n## What Heartwood gets wrong or cannot do\n")
    seen = {}
    for r in data[OURS]["time"]:
        why = r.get("error") or r.get("unsupported") and "no function for it yet"
        if not why and fault(r, table[OURS]): why = f"wrong: {r.get('volume')}, off by {r.get('off')}"
        if not why and r.get("off") is not None and r["off"] > r["tolerance"]: why = f"off by {r['off']:.1e}, where {r['tolerance']:.0e} is allowed"
        if not why and r.get("issue"): why = "its own check says: " + r["issue"]
        if why: seen.setdefault(why, []).append(r["case"])
    for why, cs in seen.items(): print(f"- {', '.join(dict.fromkeys(cs))}: {why}")

def pairs(data, table):
    print("\n## The random pairs of C18\n")
    print("`Rejected` are pairs where the kernel says itself that a result is no good: its own check turns it down, or it has lost its exact faces. `Wrong` are those where the kernel says nothing.\n")
    print("| Kernel | Pairs | Wrong | Rejected | Refused | Median ms | Slowest 1% from | Slowest |\n|---|---:|---:|---:|---:|---:|---:|---:|")
    for n in data:
        f = data[n].get("fuzz")
        if not f: continue
        t = f["least_cpu_ms"] or dict(median=0, p99=0, slowest=0)
        share = lambda k: f"{f[k]} ({f[k] / f['pairs']:.1%})"
        print(f"| {table[n]['title']} | {f['pairs']} | {share('wrong')} | {share('rejected')} | {share('refused')} | {t['median']:.3f} | {t['p99']:.3f} | {t['slowest']:.3f} |")

def threads(data, table, order):
    """How the large cases speed up with more threads."""
    print("\n## Large cases on more threads\n\nTime on the wall in ms, best way of running each kernel.\n")
    print("| Case | Kernel | 1 | 2 | 4 | all |\n|---|---|---:|---:|---:|---:|")
    large = {c["name"] for c in json.load(open(os.path.join(HERE, "cases.json")))["cases"] if c.get("large")}
    for c in order:
        if c not in large: continue
        for n in data:
            cells = [best(data[n], table[n], "time", lambda m: m.split()[0] == t, lambda r: r["wall_ms"][0]).get(c) for t in ("1", "2", "4", "all")]
            if sum(x is not None and x[0] is not None for x in cells) > 1:
                print(f"| {c} | {table[n]['title']} | " + " | ".join(number(x[0]) if x and x[0] is not None else "" for x in cells) + " |")

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.out: sys.stdout = open(a.out, "w", encoding="utf-8", newline="\n")
    else: sys.stdout.reconfigure(encoding="utf-8")
    table, data, order = load()
    print("# Heartwood and the others\n")
    rows = [r for d in data.values() for r in d["time"]]
    if any(r.get("quick") for r in rows): print("**Some of these numbers come from quick runs on a busy machine. They only show where to look.**\n")
    busy = sum((r.get("other_cores") or 0) > 1 for r in rows)
    print(f"{data[OURS]['machine']}. During {busy} of {len(rows)} timings other programs kept more than one core busy.\n")

    found = {name: measure(data, table, name) for name in MEASURES}
    factors = {name: compare(found[name], name) for name in MEASURES}
    goal(found, factors, table)
    typical(factors, table, data)
    answers(data, table)
    pairs(data, table)
    threads(data, table, order)
    print()
    for name in MEASURES: every_case(found[name], factors[name], name, table, order)

if __name__ == "__main__": main()
