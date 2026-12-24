"""Runs the scbench binary one case at a time, each with a time limit, and records the rows.
Usage: python run_solidcore.py PATH/TO/scbench [CASE_PREFIX ...]"""
import json, subprocess, sys
from common import Load, Recorder

LIMIT_S = 120
CASES = ["C1", "C2", "C3", "C4/N4/seq", "C4/N4/multi", "C4/N10/seq", "C4/N10/multi", "C6", "C7",
         "C8/sphere-box", "C8/sphere+sphere", "C8/cone-cylinder", "C8/torus-box", "C8/torus*cylinder",
         "C9/L1/seq", "C9/L1/multi", "C9/L2/seq", "C9/L2/multi",
         "C10/tangent-hole", "C10/tangent-boss", "C10/cyl+cyl-tangent", "C10/cyl-cyl-inner-tangent", "C10/coincident-wall", "C10/same-hole-again",
         "C11/fillet-box12", "C11/bracket-fillet1", "C11/bracket-fillet2", "C11/chamfer-box12", "C12", "C14",
         "C4/N32/seq", "C4/N32/multi", "C5", "C9/L3/seq", "C9/L3/multi"]
exe, only = sys.argv[1], sys.argv[2:]
rec = Recorder("solidcore", "solidcore.json")
for c in CASES:
    if only and not any(c == o or c.startswith(o + '/') for o in only): continue
    with Load():
        try:
            p = subprocess.run([exe, c], capture_output=True, text=True, timeout=LIMIT_S); out, err = p.stdout, None if p.returncode == 0 else f"process exit {p.returncode}"
        except subprocess.TimeoutExpired as e:
            out, err = (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or ""), f"no result within {LIMIT_S} s"
    seen = 0
    for l in out.splitlines():
        if not l.startswith("{"): continue
        r = json.loads(l); case = r.pop("case")
        seen += 1; x = r.pop("exact", None); t = r.pop("times", ())
        if x and r.get("volume") is not None: r.update(exact_volume=x, rel_volume_error=abs(r["volume"] / x - 1))
        rec.add(case, "serial", t, **r)
    if err or not seen: rec.add(c, "serial", error=err or "no output")
