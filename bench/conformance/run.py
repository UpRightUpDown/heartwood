"""Runs the brep-conformance suite on Heartwood and sorts what does not pass.

    python run.py SUITE [--nist DIR] [--threads N] [--probe]

SUITE is a checkout of https://github.com/springcraft-ai/brep-conformance in
which `cargo build --release -p brep-conformance` has been run. The adapter
beside this file is built first. The result goes to results/heartwood.json: how
many cases of every test pass, and each case that Heartwood gets wrong or
refuses, with its input. `--probe` also calls functions that the adapter puts
together itself. Such a run finds faults and is no score, so it is only printed.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXE = ".exe" if os.name == "nt" else ""
BAD = ("fail", "crash", "timeout", "refused")


def reason(case):
    """Why a case does not pass, in the words of the kernel or of the suite."""
    said = [o["error"] for o in case["ops"] if o.get("error")]
    if case["outcome"] == "refused" and case.get("error"):
        said.insert(0, case["error"])
    wrong = [f"{c['clause']} {c['detail']}" for c in case["checks"] if not c["ok"]]
    if case["outcome"] == "crash":
        return (wrong + said + [case["why"]])[0]
    return ((said if case["outcome"] == "refused" else wrong) + wrong + said + ["no reason given"])[0]


def group(text):
    """The same words with other numbers are the same reason."""
    return re.sub(r"[-+−]?\d[\d.]*(e[-+]?\d+)?", "#", text)[:90]


def summary(run):
    """What is kept of a results file of the suite."""
    tests, bad = {}, []
    for case in run["cases"]:
        tests.setdefault(case["test"], Counter())[case["outcome"]] += 1
        if case["outcome"] in BAD:
            keep = {k: case[k] for k in ("id", "test", "outcome", "file") if k in case}
            keep["reason"] = reason(case)[:300]
            keep.update({k: case[k] for k in ("a", "b") if case.get(k) is not None})
            bad.append(keep)
    return {
        "suite": run["suite"],
        "contract": run["contract"],
        "kernel": run["kernel"],
        "tests": {t: dict(c) for t, c in sorted(tests.items())},
        "not_passed": bad,
    }


def show(s):
    total = Counter()
    for c in s["tests"].values():
        total.update(c)
    cases = sum(total.values())
    offered = cases - total["unsupported"]
    print(f"\nsuite {s['suite']}: {cases} cases, of which {offered} only use functions that Heartwood has")
    print(f"passed {total['pass']}: {total['pass'] / cases:.1%} of all, {total['pass'] / offered:.1%} of those")
    print(", ".join(f"{total[k]} {k}" for k in BAD))
    seen = {}
    for c in s["not_passed"]:
        seen.setdefault((c["test"], c["outcome"], group(c["reason"])), []).append(c)
    for (test, outcome, _), cs in sorted(seen.items(), key=lambda kv: (BAD.index(kv[0][1]), -len(kv[1]))):
        print(f"{len(cs):5}  {outcome:8} {test}\n{'':16}{cs[0]['id']}: {cs[0]['reason'][:180]}")


def save(s):
    path = HERE / "results/heartwood.json"
    path.parent.mkdir(exist_ok=True)
    s = dict(s)
    rows = ",\n".join("  " + json.dumps(c, ensure_ascii=False) for c in s.pop("not_passed"))
    head = json.dumps(s, ensure_ascii=False, indent=1)[:-2]
    path.write_text(f'{head},\n "not_passed": [\n{rows}\n ]\n}}\n', encoding="utf-8", newline="\n")
    print(f"\nsaved {path}")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("suite", type=Path)
    ap.add_argument("--nist", type=Path, help="NIST's STEP files, as the suite's nist/fetch.py leaves them")
    ap.add_argument("--threads", type=int, default=3)
    ap.add_argument("--family", help="only these tests, as the suite takes them; the result is not saved")
    ap.add_argument("--probe", action="store_true")
    a = ap.parse_args()
    subprocess.run(["cargo", "build", "--release", "-j", str(a.threads)], cwd=HERE, check=True)
    adapter = HERE / "target/release" / f"heartwood-conformance-adapter{EXE}"
    env = dict(os.environ, RAYON_NUM_THREADS="1", HEARTWOOD_PROBE="1" if a.probe else "0")
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "run.json"
        cmd = [a.suite.resolve() / "target/release" / f"brep-conformance{EXE}", "--adapter", adapter]
        cmd += ["--threads", str(a.threads), "--timeout", "60", "--out", out]
        cmd += ["--nist", a.nist.resolve()] if a.nist else ["--skip-nist"]
        cmd += ["--family", a.family] if a.family else []
        # The suite ends with a failing code when a case does not pass.
        subprocess.run([str(c) for c in cmd], env=env, stdout=subprocess.DEVNULL)
        run = json.loads(out.read_text(encoding="utf-8"))
    s = summary(run)
    show(s)
    if not (a.probe or a.family):
        save(s)


if __name__ == "__main__":
    main()
