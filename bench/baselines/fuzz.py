"""C18 driver. Usage: python fuzz.py occt|manifold, or python fuzz.py NAME -- COMMAND...
The worker is called with `fuzz START` appended and prints one JSON line per pair, so a crash or a
hang (30 s without a line) costs one pair and the worker restarts at the next."""
import queue, subprocess, sys, threading, time
from common import *

IDENTITY = 1e-5      # relative to vol A + vol B
REFERENCE = 5e-3     # relative to min(vol A, vol B); the references are good to about 1e-3
HANG_S = 30

def judge(p, r, mesh):
    why = []
    if r.get("error"): return ["error"]
    if not all(r[k + "_valid"] for k in ("fuse", "common", "cut")): why.append("invalid")
    va, vb = r["va"], r["vb"]; s = va + vb
    if not mesh and abs(va / p["vol_a"] - 1) + abs(vb / p["vol_b"] - 1) > 1e-5: why.append("primitive")
    if abs(va + vb - r["fuse"] - r["common"]) > IDENTITY * s: why.append("fuse+common")
    if abs(va - r["common"] - r["cut"]) > IDENTITY * s: why.append("cut+common")
    # a polyhedron has less volume than its solid, so a mesh kernel gets a wider band
    if abs(r["common"] - p["ref_overlap"]) > (1e-2 if mesh else REFERENCE) * min(va, vb): why.append("reference")
    return why

def main():
    name = sys.argv[1]
    cmd = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else \
        [sys.executable, os.path.join(HERE, dict(occt="occt.py", manifold="manifold_bench.py")[name])]
    P = json.load(open(os.path.join(HERE, "pairs.json"))); rows, nxt = [], 0
    while nxt < len(P):
        w = subprocess.Popen(cmd + ["fuzz", str(nxt)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        q = queue.Queue()
        def pump(f=w.stdout, q=q):
            for l in f: q.put(l)
            q.put(None)
        threading.Thread(target=pump, daemon=True).start()
        t = time.perf_counter(); wait = HANG_S + 30     # the first line includes start-up
        while nxt < len(P):
            try: l = q.get(timeout=wait)
            except queue.Empty: l = "hang"
            if l is None or l == "hang":
                w.kill(); rows.append(dict(id=nxt, error="hang over 30 s" if l else f"process died, exit {w.wait()}")); nxt += 1; break
            if not l.startswith("{"): continue
            rows.append(json.loads(l)); nxt += 1; wait = HANG_S
        if nxt >= len(P): w.kill()
    fails = []
    for p, r in zip(P, rows):
        r["why"] = judge(p, r, name == "manifold")
        if r["why"]: fails.append(dict(id=p["id"], seed=p["seed"], lattice=p["lattice"], kinds=[p["a"]["kind"], p["b"]["kind"]], why=r["why"], error=r.get("error"),
                                       **{k: r.get(k) for k in ("va", "vb", "fuse", "common", "cut")}, ref_overlap=p["ref_overlap"]))
    json.dump(rows, open(os.path.join(RESULTS, f"fuzz-{name}.json"), "w"), indent=0)
    json.dump(fails, open(os.path.join(RESULTS, f"fuzz-{name}-failures.json"), "w"), indent=1)
    rec = Recorder(name, f"{name}.json")
    for label, pick in (("C18/generic", 0), ("C18/lattice", 1)):
        ids = [i for i in range(len(P)) if i % 2 == pick]; f = [x for x in fails if x["id"] % 2 == pick]
        by = {}
        for x in f:
            for y in x["why"]: by[y] = by.get(y, 0) + 1
        t = [rows[i][k + "_ms"] for i in ids for k in ("fuse", "common", "cut") if k + "_ms" in rows[i]]
        rec.add(label, "serial", t, pairs=len(ids), failed=len(f), failure_rate=len(f) / len(ids), by_reason=by)
        print("  failing ids", [x["id"] for x in f])
if __name__ == "__main__": main()
