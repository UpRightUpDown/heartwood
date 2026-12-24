"""Prints how every kernel compares with Heartwood, from results/*.json.

    python table.py                  to the screen, as Markdown
    python table.py --out FILE       into a file

A factor of 3 means that the other kernel needs three times as much as Heartwood. The goal is at least
1.5 on every case. For each case and each kernel the best of its ways of running counts, and only
right answers count. How the numbers are chosen is in README.md.
"""
import argparse, glob, json, os, sys
from common import HERE, RESULTS
from run_all import kernels

GOAL = 1.5
WRONG = 1e-5            # a volume that is further off is a wrong answer, for an exact kernel
SMALL = 0.25e6          # below this the peak of a process says nothing, as it grows in larger steps

MEASURES = {
    "cpu": ("Processor time on one thread, least of the runs", "time", lambda m: m.split()[0] == "1", lambda r: r["cpu_ms"][0], "ms"),
    "wall": ("Time on the wall with as many threads as the kernel likes, least of the runs", "time", lambda m: True, lambda r: r["wall_ms"][0], "ms"),
    "peak": ("Memory by which the process grows at its peak, on one thread", "memory", lambda m: True, lambda r: r["peak_bytes"] / 1e6, "MB"),
    "kept": ("Memory that the result keeps, on one thread", "memory", lambda m: True, lambda r: r["kept_bytes"] / 1e3, "kB"),
}


def fault(r, k):
    """Why a row does not count, or None."""
    if r.get("unsupported"): return "-"
    if r.get("error"): return "over " + r["error"].split("within ")[1] if "no answer within" in r["error"] else "failed"
    if r.get("count_right") is not None and not r["case"].startswith("C28") and abs(r["count"] - r["count_right"]) > 1e-4 * r["count_right"]: return "wrong"
    # A mesh kernel is off by its number of sides, and the table shows by how much. Some kernels
    # measure their own exact results with a mesh.
    if r.get("off") is not None and not r["off"] <= max(r.get("tolerance", 0), k.get("measures_to", WRONG), 2e-2 if "mesh" in k else 0): return "wrong"
    return None

def best(rows, k, part, fits, value):
    """For each case the best right row, or else the fault of one."""
    out = {}
    for r in rows.get(part) or []:
        why = fault(r, k)
        if not fits(r["mode"]): continue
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

def small(name, v): return name == "peak" and v < SMALL / 1e6


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.out: sys.stdout = open(a.out, "w", encoding="utf-8", newline="\n")
    else: sys.stdout.reconfigure(encoding="utf-8")
    table = kernels(None)
    data = {n: json.load(open(os.path.join(RESULTS, n + ".json"), encoding="utf-8"))
            for n in table if os.path.exists(os.path.join(RESULTS, n + ".json"))}
    order = [c["name"] for c in json.load(open(os.path.join(HERE, "cases.json")))["cases"]]
    ours, others = "heartwood", [n for n in data if n != "heartwood"]
    if ours not in data: sys.exit("no results of Heartwood yet: run run_all.py")
    title = lambda n: table[n]["title"]
    print("# Heartwood and the others\n")
    rows = [r for d in data.values() for r in d["time"]]
    if any(r.get("quick") for r in rows): print("**Some of these numbers come from quick runs on a busy machine. They only show where to look.**\n")
    busy = sum((r.get("other_cores") or 0) > 1 for r in rows)
    print(f"{data[ours]['machine']}. During {busy} of {len(rows)} timings other programs kept more than one core busy.\n")

    behind = []
    for name, (what, part, fits, value, unit) in MEASURES.items():
        found = {n: best(data[n], table[n], part, fits, value) for n in data}
        print(f"## {what}\n")
        print(f"The first column is Heartwood in {unit}. The others are factors, with {unit} in brackets.\n")
        print("| Case | Heartwood | " + " | ".join(map(title, others)) + " |")
        print("|---|---:|" + "---:|" * len(others))
        for c in order:
            mine = found[ours].get(c)
            if not mine and not any(c in found[n] for n in others): continue
            v = mine[0] if mine else None
            cells = []
            for n in others:
                o = found[n].get(c)
                if not o: cells.append(""); continue
                if o[0] is None: cells.append(o[1]); continue
                text = number(o[0])
                if v is not None and not (small(name, o[0]) and small(name, v)):
                    f = max(o[0], 1e-6) / max(v, 1e-6)
                    text = f"{times(f)} ({text})" if f >= GOAL else f"**{times(f)}** ({text})"
                    if f < GOAL: behind.append((name, c, n, v, o[0], f, unit, o[2]["mode"]))
                if "mesh" in table[n] and part == "time" and (o[2].get("off") or 0) > 1e-12: text += f", off by {o[2]['off']:.0e}"
                cells.append(text)
            left = "not run" if not mine else number(v) if v is not None else dict([("-", "no function")]).get(mine[1], mine[1])
            print(f"| {c} | {left} | " + " | ".join(cells) + " |")
        print()

    print("## Where Heartwood needs more than two thirds of another kernel\n")
    if not behind: print("Nowhere.\n")
    else:
        print("| Case | Measure | Heartwood | The other | Factor | Kernel | Its way of running |\n|---|---|---:|---:|---:|---|---|")
        for name, c, n, v, o, f, unit, mode in sorted(behind, key=lambda b: b[5]):
            print(f"| {c} | {name} | {number(v)} {unit} | {number(o)} {unit} | {f:.2f} | {title(n)} | {mode} |")
        print()

    print("## How many cases each kernel gets right\n")
    print("Any way of running it counts. `invalid` are right volumes that the kernel's own check turns down.\n")
    print("| Kernel | Licence | Right | Wrong | Failed | Too slow | No function | Invalid |\n|---|---|---:|---:|---:|---:|---:|---:|")
    for n in data:
        found = best(data[n], table[n], "time", lambda m: True, lambda r: r["cpu_ms"][0])
        why = [f[1] for f in found.values()]
        invalid = sum(1 for f in found.values() if f[1] is None and f[2].get("issue"))
        slow = sum(1 for w in why if w and w.startswith("over"))
        print(f"| {title(n)} | {table[n]['licence']} | {why.count(None)} | {why.count('wrong')} | {why.count('failed')} | {slow} | {why.count('-')} | {invalid} |")
    print("\nThe wrong answers, with how far the volume is off:\n")
    for n in others:
        bad = [(c, f[2]) for c, f in best(data[n], table[n], "time", lambda m: True, lambda r: r["cpu_ms"][0]).items() if f[1] == "wrong"]
        if bad: print(f"- {title(n)}: " + ", ".join(f"{c} ({r['off']:.0e})" if r.get("off") is not None else f"{c} ({r['count']:,} instead of {r['count_right']:,})" for c, r in bad))
    print()

    print("## What Heartwood gets wrong or cannot do\n")
    seen = {}
    for r in data[ours]["time"]:
        why = r.get("error") or r.get("unsupported") and "no function for it yet"
        if not why and fault(r, table[ours]): why = f"wrong: {r.get('volume')}, off by {r.get('off')}"
        if not why and r.get("off") is not None and r["off"] > r["tolerance"]: why = f"off by {r['off']:.1e}, where {r['tolerance']:.0e} is allowed"
        if not why and r.get("issue"): why = "its own check says: " + r["issue"]
        if why: seen.setdefault(why, []).append(r["case"])
    for why, cs in seen.items(): print(f"- {', '.join(dict.fromkeys(cs))}: {why}")

    print("\n## The random pairs of C18\n")
    print("| Kernel | Wrong | Refused | Median ms | Slowest 1% from | Slowest |\n|---|---:|---:|---:|---:|---:|")
    for n in data:
        f = data[n].get("fuzz")
        if not f: continue
        t = f["least_cpu_ms"] or dict(median=0, p99=0, slowest=0)
        share = lambda k: f"{f[k]} ({f[k] / f['pairs']:.1%})"
        print(f"| {title(n)} | {share('wrong')} | {share('refused')} | {t['median']:.3f} | {t['p99']:.3f} | {t['slowest']:.3f} |")

    threads(data, table, order)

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

if __name__ == "__main__": main()
