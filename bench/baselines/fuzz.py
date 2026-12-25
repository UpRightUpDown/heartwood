"""Judges the answers to the 500 random pairs of C18. run_all.py calls this. The rules are in cases.md."""
import statistics

IDENTITY = 1e-5      # relative to vol A + vol B
REFERENCE = 5e-3     # relative to min(vol A, vol B); the references are good to about 1e-3
OPS = ("union", "common", "cut")

def judge(p, r, mesh):
    """What is wrong with one pair. A refusal is an answer, too, but not a right one."""
    if r.get("error"): return ["refused"]
    bad = [r[o] for o in OPS if r[o].get("error")]
    if bad: return ["refused"]
    why, va, vb = [], r["va"], r["vb"]
    v = {o: r[o]["volume"] for o in OPS}
    if any(r[o].get("issue") for o in OPS): why.append("invalid")
    if not mesh and abs(va / p["vol_a"] - 1) + abs(vb / p["vol_b"] - 1) > 1e-5: why.append("primitive")
    if abs(va + vb - v["union"] - v["common"]) > IDENTITY * (va + vb): why.append("union+common")
    if abs(va - v["common"] - v["cut"]) > IDENTITY * (va + vb): why.append("cut+common")
    # A polyhedron has less volume than its solid, so a mesh kernel gets a wider band.
    if abs(v["common"] - p["ref_overlap"]) > (1e-2 if mesh else REFERENCE) * min(va, vb): why.append("reference")
    return why

def spread(v):
    """The median, the time that 1% of the runs exceed, and the slowest."""
    v = sorted(v)
    return dict(median=statistics.median(v), p99=v[min(int(len(v) * .99), len(v) - 1)], slowest=v[-1]) if v else None

def judge_all(P, rows, mesh):
    failures = []
    for p, r in zip(P, rows):
        why = judge(p, r, mesh)
        if not why: continue
        said = r.get("error") or next((r[o]["error"] for o in OPS if r[o].get("error")), None) or next((r[o]["issue"] for o in OPS if r[o].get("issue")), None)
        failures.append(dict(id=p["id"], lattice=p["lattice"], kinds=[p["a"]["kind"], p["b"]["kind"]], why=why, said=said,
                             volumes=None if "refused" in why else [r["va"], r["vb"], *(r[o]["volume"] for o in OPS), p["ref_overlap"]]))
    ran = [r[o] for r in rows if not r.get("error") for o in OPS if "wall_ms" in r[o]]
    refused = sum("refused" in f["why"] for f in failures)
    return dict(pairs=len(P), refused=refused, wrong=len(failures) - refused,
                least_cpu_ms=spread([o["cpu_ms"][0] for o in ran]), least_wall_ms=spread([o["wall_ms"][0] for o in ran]), failures=failures)

def sentence(f):
    ms = f["least_cpu_ms"] or dict(median=0, p99=0, slowest=0)
    return (f"{f['wrong']} wrong and {f['refused']} refused of {f['pairs']}; median {ms['median']:.3f} ms, "
            f"slowest 1% from {ms['p99']:.3f} ms, slowest {ms['slowest']:.3f} ms")
