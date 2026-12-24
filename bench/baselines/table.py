"""Prints the result tables for docs/research/07-baselines.md from results/*.json."""
import json, os
from common import RESULTS
def load(k):
    f = os.path.join(RESULTS, k + ".json")
    return {(r["case"], r["mode"]): r for r in json.load(open(f))} if os.path.exists(f) else {}
O, M, S = load("occt"), load("manifold"), load("solidcore")
def ms(r):
    if r is None: return "not run"
    if r["ms_median"] is None: return "failed"
    v = r["ms_median"]
    s = f"{v:.2f}" if v < 10 else f"{v:.1f}" if v < 100 else f"{v:,.0f}"
    if r.get("valid") is False: s += " (invalid)"
    elif (r.get("rel_volume_error") or 0) > 1e-5 and r["kernel"] != "manifold": s += " (wrong volume)"
    return s
def fev(r): return "" if not r or r.get("faces") is None else f"{r['faces']} / {r['edges']} / {r['vertices']}"
order = ["C1", "C2", "C3", "C3/unify"] + [f"C4/N{n}/{k}" for n in (4, 10, 32) for k in ("seq", "multi")] + ["C5", "C6/common", "C6/fuse", "C7"]
rest = [c for c, _ in O if c.split("/")[0] in ("C8", "C9", "C10", "C11", "C12", "C13", "C14")]
order += sorted(dict.fromkeys(rest), key=lambda c: int(c.split("/")[0][1:]))
print("| Case | OCCT serial | OCCT parallel | OCCT faces / edges / vertices | SolidCore | Manifold (mesh) |\n|---|---:|---:|---|---:|---:|")
for c in order:
    o = O.get((c, "serial"))
    print(f"| {c} | {ms(o)} | {ms(O.get((c, 'parallel')))} | {fev(o)} | {ms(S.get((c, 'serial')))} | {ms(M.get((c, 'mesh-seg128')))} |")
print("\nother:")
for d in (O, M, S):
    for (c, m), r in d.items():
        if c.split("/")[0] in ("C15", "C16", "C17", "C18"):
            print(r["kernel"], c, m, ms(r), {k: v for k, v in r.items() if k in ("triangles", "queries", "us_per_query", "inside", "hits", "bytes", "failed", "by_reason", "volume", "n", "other_cores") and v is not None})
print("\nnotable:")
for d in (O, S):
    for (c, m), r in d.items():
        if r.get("error") or r.get("valid") is False or (r.get("rel_volume_error") or 0) > 1e-7: print(r["kernel"], c, m, "valid", r["valid"], "rel", r.get("rel_volume_error"), (r.get("error") or "")[:200], str(r.get("check", ""))[:200])
print("\nload over 3 cores:", [(k[0], k[1], r["other_cores"]) for d in (O, M, S) for k, r in d.items() if (r.get("other_cores") or 0) > 3])
