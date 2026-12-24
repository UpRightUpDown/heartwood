"""Counts what an operation of Heartwood costs, in numbers that do not depend on the computer.

    python efficiency.py                         the cases and parts of docs/research/23-efficiency.md
    python efficiency.py C1 C4/N32/multi         some cases
    python efficiency.py --parts gears/spur      some of the parts in bench/parts
    python efficiency.py --program OLD C1        with another build of heartwood-bench

It needs valgrind on Linux and a release build of heartwood-bench and heartwood-capi. Callgrind counts
the instructions inside the timed part of a case only, or inside the C interface for a part. Dhat counts
the allocations there, and the bytes that memcpy and memmove move. Copies that the compiler writes as
plain moves do not pass through memcpy and are not seen.
"""
import argparse, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CASES = ["C1", "C4/N4/seq", "C4/N4/multi", "C4/N32/seq", "C4/N32/multi", "C5"] + [
    f"C14/{kind}/{d}" for d in ("1e-9", "1e-7", "1e-5", "1e-3") for kind in ("gap", "overlap", "step")] + ["C20/assembly1000"]
PARTS = ["gears/gear_with_hub", "housings/gearbox", "pipes/flanged_tee"]
PART = "import sys; sys.path[:0] = [{parts!r}, {python!r}]; import worker, kernels; worker.build(kernels.Heartwood(), {name!r}, 0)"


def environment(library):
    return dict(os.environ, RAYON_NUM_THREADS="1", HEARTWOOD_LIBRARY=str(library))

def short(name):
    """The name of a function without its hash, its parameters and the longest of its types."""
    name = re.sub(r"'\d+$", "", name)
    name = re.sub(r"::h[0-9a-f]{16}(\.llvm\.\d+)?$", "", name)
    while re.search(r"<[^<>]{40,}>", name): name = re.sub(r"<[^<>]{40,}>", "..", name)
    return name.replace("heartwood::", "")[:110]

def callgrind(command, inside, folder, env):
    """All instructions, and those of each function itself, with what was inlined into it."""
    out = Path(folder) / f"callgrind.{abs(hash(tuple(command)))}"
    run = ["valgrind", "--tool=callgrind", f"--toggle-collect={inside}", "--compress-strings=no", "--compress-pos=no", f"--callgrind-out-file={out}"]
    subprocess.run(run + command, check=True, capture_output=True, env=env)
    own, now, below = {}, None, False
    for line in out.read_text().splitlines():
        if line.startswith("fn="): now = short(line[3:])
        elif line.startswith("calls="): below = True
        elif line[:1].isdigit():
            # The line after `calls=` has the cost of what was called, which has a place of its own.
            if not below: own[now] = own.get(now, 0) + int((line.split() + ["0"])[1])
            below = False
    out.unlink()
    rows = sorted(((n, f) for f, n in own.items()), reverse=True)
    return sum(own.values()), rows

def dhat(mode, command, inside, folder, env):
    """Blocks and bytes that were allocated, or copied, below a function whose name matches `inside`."""
    out = Path(folder) / f"dhat.{mode}.{abs(hash(tuple(command)))}"
    subprocess.run(["valgrind", "--tool=dhat", f"--mode={mode}", "--num-callers=80", f"--dhat-out-file={out}"] + command, check=True, capture_output=True, env=env)
    found = json.loads(out.read_text())
    out.unlink()
    here = {i for i, f in enumerate(found["ftbl"]) if re.search(inside, f)}
    rows = [p for p in found["pps"] if here.intersection(p["fs"])]
    return sum(p["tbk"] for p in rows), sum(p["tb"] for p in rows)

def measure(job):
    """One of the three counts for one case. Each runs as a program of its own, so they run side by side."""
    what, kind, name, a, folder = job
    env = environment(a.library)
    if kind == "case": command, inside, pattern = [str(a.program), "once", name], "*measured_region*", "measured_region"
    else:
        code = PART.format(parts=str(HERE / "parts"), python=str(ROOT / "python"), name=name)
        command, inside, pattern = [sys.executable, "-c", code], "heartwood_capi::fail::call*", "heartwood_capi::fail::call"
    try:
        if what == "instructions":
            total, rows = callgrind(command, inside, folder, env)
            return dict(name=name, instructions=total, functions=rows[:a.top])
        count, size = dhat(what, command, pattern, folder, env)
        return dict(allocations=count, allocated=size) if what == "heap" else dict(copies=count, copied=size)
    except subprocess.CalledProcessError as e:
        return dict(name=name, error=e.stderr[-300:].decode(errors="replace"))

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("names", nargs="*", help="cases by their full names, or parts with --parts")
    ap.add_argument("--parts", action="store_true")
    ap.add_argument("--program", type=Path, default=ROOT / "target/release/heartwood-bench")
    ap.add_argument("--library", type=Path, default=ROOT / "target/release/libheartwood_capi.so")
    ap.add_argument("--top", type=int, default=20)
    ap.add_argument("--jobs", type=int, default=max((os.cpu_count() or 2) - 1, 1))
    ap.add_argument("--quick", action="store_true", help="only the instructions")
    ap.add_argument("--json", type=Path, help="keep the numbers in this file, too")
    a = ap.parse_args()
    kind = "part" if a.parts else "case"
    jobs = [(kind, n) for n in a.names] or [("case", n) for n in CASES] + [("part", n) for n in PARTS]
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(a.jobs) as pool:
        whats = ["instructions"] if a.quick else ["instructions", "heap", "copy"]
        # The longest ones first, so that none of them is left alone at the end.
        late = sorted(jobs, key=lambda j: "N32" not in j[1])
        found = {(j, w): pool.submit(measure, (w, *j, a, folder)) for j in late for w in whats}
        rows = [{k: v for w in whats for k, v in found[j, w].result().items()} for j in jobs]
    for r in rows:
        if "error" in r:
            print(f"{r['name']}: FAILED {r['error']}")
            continue
        more = "" if a.quick else f", {r['allocations']:,} allocations of {r['allocated']:,} bytes, {r['copied']:,} bytes copied in {r['copies']:,} copies"
        print(f"{r['name']}: {r['instructions']:,} instructions{more}")
        for n, f in r["functions"]:
            print(f"  {n:>14,} {100 * n / r['instructions']:5.1f}%  {f}")
    if a.json: a.json.write_text(json.dumps(rows, indent=1) + "\n")

if __name__ == "__main__": main()
