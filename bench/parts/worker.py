"""One kernel in a process of its own. Reads a JSON request on each line and answers with one line:
    {"part": NAME, "seed": 0, "do": "check"}   builds the part and measures it
    {"part": NAME, "seed": 0, "do": "time"}    builds it again and again
    {"part": NAME, "seed": 0, "do": "memory"}  once in a fresh process"""
import gc, importlib, json, math, os, statistics, sys, time
from pathlib import Path

import clock, kernels
from shapes import PARTS, WORLD, Numbers, pose

HERE = Path(__file__).parent
OURS = {"shapes", "kernels", "worker", "run", "clock"}
for f in sorted(HERE.glob("*.py")):
    if f.stem not in OURS:
        importlib.import_module(f.stem)


def build(k, name, seed, turned=True):
    """The part, and a function for its exact volume and area."""
    k.world = pose(name, seed) if turned else WORLD
    body, exact = PARTS[name](k, Numbers(name, seed))
    return k.finish(body), exact


def test_points(name, seed, count):
    """Points all over the part, and as many just beside its surface, with the truth about them. They
    come from the referee, so they favour no kernel."""
    import numpy as np
    (inside, lo, hi), _ = build(kernels.Referee(), name, seed)
    g = np.random.default_rng(seed + 1)
    P = g.uniform(lo, hi, (max(8 * count, 4000), 3))
    t = inside(P)
    n = min(t.sum(), (~t).sum(), count)
    a, b = P[t][:n].copy(), P[~t][:n].copy()
    for _ in range(40):                                 # halve the way between an inner and an outer point
        m = (a + b) / 2
        i = inside(m)
        a[i], b[~i] = m[i], m[~i]
    size = float(np.linalg.norm(hi - lo))
    d = g.normal(size=a.shape)
    near = a + d / np.linalg.norm(d, axis=1)[:, None] * size * 10 ** g.uniform(-5, -2, (len(a), 1))
    Q = g.permutation(np.concatenate([P[:count], near]))
    return Q, inside(Q)


def check(k, name, seed, points):
    t = time.perf_counter()
    body, exact = build(k, name, seed)
    out = dict(seconds=time.perf_counter() - t, **k.measure(body))
    out["exact"] = exact()
    if hasattr(k, "audit"):
        out["audit"] = k.audit(body)
    if points and hasattr(k, "inside"):
        P, truth = test_points(name, seed, points)
        got = k.inside(body, P)
        P, truth = P[:len(got)], truth[:len(got)]
        wrong = (got >= 0) & (got != truth)
        out.update(points=len(P), wrong_points=int(wrong.sum()), on_boundary=int((got < 0).sum()),
                   first_wrong=P[wrong][0].tolist() if wrong.any() else None)
    return out


def repeat(work, budget, rate):
    """Processor time and wall time of `work` in seconds, as means of batches of at least 20 ms. The first
    call does not count, unless it takes over three seconds: then it is the only one."""
    count = clock.counter()
    def batch(n):
        c, t = count(), time.perf_counter()
        for _ in range(n):
            work()
        return (count() - c) / rate / n, (time.perf_counter() - t) / n
    first = batch(1)
    if first[0] > 3:
        return [first], 1
    n, times, spent = max(1, math.ceil(0.02 / batch(1)[0])), [], 0.0
    gc.collect()
    gc.disable()
    while spent < budget or len(times) < 3:
        times.append(batch(n))
        spent += n * times[-1][0]
    gc.enable()
    return times, n * len(times)


def timed(k, name, seed, budget, rate):
    ts, runs = repeat(lambda: build(k, name, seed), budget, rate)
    cpu, wall = zip(*ts)
    out = dict(ms=min(cpu) * 1e3, ms_median=statistics.median(cpu) * 1e3, wall_ms=min(wall) * 1e3, runs=runs, cores=sum(cpu) / sum(wall))
    if hasattr(k, "unify"):
        body, _ = build(k, name, seed)
        ts, _ = repeat(lambda: k.unify(body), budget / 2, rate)
        out.update(unify_ms=min(t[0] for t in ts) * 1e3, unify_faces=k.measure(k.unify(body), 1e-3)["faces"])
    return out


def memory(k, name, seed):
    """What the process grows by at most while it builds the part once, and what each finished part keeps."""
    import psutil
    me = psutil.Process()
    def held():
        gc.collect()
        m = me.memory_full_info()
        return getattr(m, "private", None) or m.uss
    def peak():
        m = me.memory_info()
        if hasattr(m, "peak_pagefile"):
            return m.peak_pagefile
        import resource
        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    # A small part first, so that what a kernel sets up once does not count.
    k.finish(k.cut(k.fuse(k.cyl(5, 10), k.cyl(3, 10, (4, 0, 5))), k.box(3, 3, 3)))
    before, top = held(), peak()
    keep = [build(k, name, seed)[0]]
    rise = peak()
    keep.append(build(k, name, seed)[0])
    one = held()
    keep += [build(k, name, seed)[0] for _ in range(8)]
    return dict(peak=max(rise - before, 0) if rise > top else None, kept=(held() - one) / 8)


def answer(k, q):
    if q["do"] == "check":
        return check(k, q["part"], q["seed"], q.get("points", 0))
    if q["do"] == "time":
        return timed(k, q["part"], q["seed"], q["budget"], q["rate"])
    return memory(k, q["part"], q["seed"])


def main():
    out = os.fdopen(os.dup(1), "w", encoding="utf8")    # kernels may print, but not into the answers
    os.dup2(2, 1)
    if "PARTS_CORE" in os.environ:
        clock.pin(int(os.environ["PARTS_CORE"]))
    k = kernels.KERNELS[sys.argv[1]](*map(int, sys.argv[2:]))
    print(json.dumps(dict(version=k.version)), file=out, flush=True)
    for line in sys.stdin:
        try:
            r = answer(k, json.loads(line))
        except Exception as e:
            r = dict(error=f"{type(e).__name__}: {e}")
        print(json.dumps(r, default=float), file=out, flush=True)


if __name__ == "__main__":
    main()
