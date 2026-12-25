"""Judges the answers to the 500 random pairs of C18. run_all.py calls this. The rules are in cases.md."""
import statistics

IDENTITY = 1e-5      # relative to vol A + vol B
REFERENCE = 5e-3     # relative to min(vol A, vol B); the references are good to about 1e-3
OPS = ("union", "common", "cut")

def judge(p, r, k):
    """What is wrong with one pair. A refusal is an answer, too, but not a right one."""
    mesh, coarse = "mesh" in k, k.get("measures_to", 0)
    if r.get("error"): return ["refused"]
    bad = [r[o] for o in OPS if r[o].get("error")]
    if bad: return ["refused"]
    why, va, vb = [], r["va"], r["vb"]
    v = {o: r[o]["volume"] for o in OPS}
    if any(r[o].get("issue") for o in OPS): why.append("invalid")
    # Some kernels measure their own exact results with a mesh, and get as much room as in the other cases.
    identity = max(IDENTITY, coarse) * (va + vb)
    if not mesh and abs(va / p["vol_a"] - 1) + abs(vb / p["vol_b"] - 1) > max(1e-5, coarse): why.append("primitive")
    if abs(va + vb - v["union"] - v["common"]) > identity: why.append("union+common")
    if abs(va - v["common"] - v["cut"]) > identity: why.append("cut+common")
    # A polyhedron has less volume than its solid, so a mesh kernel gets a wider band.
    if abs(v["common"] - p["ref_overlap"]) > max(1e-2 if mesh else REFERENCE, coarse) * min(va, vb): why.append("reference")
    return why

def spread(v):
    """The median, the time that 1% of the runs exceed, and the slowest."""
    v = sorted(v)
    return dict(median=statistics.median(v), p99=v[min(int(len(v) * .99), len(v) - 1)], slowest=v[-1]) if v else None

def judge_all(P, rows, k):
    failures = []
    for p, r in zip(P, rows):
        why = judge(p, r, k)
        if not why: continue
        said = r.get("error") or next((r[o]["error"] for o in OPS if r[o].get("error")), None) or next((r[o]["issue"] for o in OPS if r[o].get("issue")), None)
        failures.append(dict(id=p["id"], lattice=p["lattice"], kinds=[p["a"]["kind"], p["b"]["kind"]], why=why, said=said,
                             volumes=None if "refused" in why else [r["va"], r["vb"], *(r[o]["volume"] for o in OPS), p["ref_overlap"]]))
    ran = [r[o] for r in rows if not r.get("error") for o in OPS if "wall_ms" in r[o]]
    return dict(pairs=len(P), **count(failures),
                least_cpu_ms=spread([o["cpu_ms"][0] for o in ran]), least_wall_ms=spread([o["wall_ms"][0] for o in ran]), failures=failures)

def count(failures):
    """The failed pairs by kind. A pair is rejected if its volumes are right, but the kernel's own check
    turns a result down or a result has lost its exact faces."""
    refused, rejected = (sum(f["why"] == [w] for f in failures) for w in ("refused", "invalid"))
    return dict(wrong=len(failures) - refused - rejected, rejected=rejected, refused=refused)

def sentence(f):
    ms = f["least_cpu_ms"] or dict(median=0, p99=0, slowest=0)
    return (f"{f['wrong']} wrong, {f['rejected']} rejected by its own check and {f['refused']} refused of {f['pairs']}; median {ms['median']:.3f} ms, "
            f"slowest 1% from {ms['p99']:.3f} ms, slowest {ms['slowest']:.3f} ms")
