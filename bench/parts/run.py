"""Builds every part with every kernel, compares the results, and measures time and memory.

    python run.py                      everything, in one go
    python run.py --only gears cams    parts whose name contains one of these words
    python run.py --stages check --seeds 0 1 2 3
    python run.py --stages time --budget 1

Needs numpy, psutil, cadquery-ocp and manifold3d, and Heartwood on PYTHONPATH."""
import argparse, json, math, os, platform, queue, statistics, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import psutil

import clock

HERE = Path(__file__).parent
NAMES = ("heartwood", "occt", "manifold")


class Worker:
    """A kernel in its own process. It starts anew after a crash or when a part takes too long."""

    def __init__(self, kernel, *args, core=None):
        self.kernel, self.args, self.core, self.p, self.version = kernel, args, core, None, None

    def start(self):
        env = dict(os.environ, RAYON_NUM_THREADS="1", OMP_NUM_THREADS="1", PYTHONUNBUFFERED="1")
        if self.core is not None:
            env["PARTS_CORE"] = str(self.core)
        self.p = subprocess.Popen([sys.executable, str(HERE / "worker.py"), self.kernel, *map(str, self.args)], text=True, cwd=HERE,
                                  env=env, encoding="utf8", stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.lines = queue.Queue()
        threading.Thread(target=self.listen, args=(self.p, self.lines), daemon=True).start()
        self.version = json.loads(self.lines.get(timeout=120))["version"]

    @staticmethod
    def listen(p, lines):
        for line in p.stdout:
            lines.put(line)
        lines.put(None)

    def stop(self):
        if self.p is None:
            return
        try:                                            # python.exe may be a launcher with a child
            for c in psutil.Process(self.p.pid).children(recursive=True):
                c.kill()
        except psutil.NoSuchProcess:
            pass
        self.p.kill()
        self.p.wait()
        self.p = None

    def ask(self, limit, **request):
        if self.p is None:
            self.start()
        try:
            self.p.stdin.write(json.dumps(request) + "\n")
            self.p.stdin.flush()
            line = self.lines.get(timeout=limit)
        except queue.Empty:
            self.stop()
            return dict(error=f"no answer in {limit} s", stuck=True)
        except OSError:
            line = None
        if line is None:
            code = self.p.poll()
            self.stop()
            return dict(error=f"the process died (exit code {code})", crash=True)
        return json.loads(line)


def off(a, b):
    return abs(a / b - 1) if b else abs(a)


def judge(kernel, r, exact, part, finer=None):
    """What is wrong with a result, in a few words. An empty list means nothing."""
    if "error" in r:
        return [r["error"]]
    out = [] if r["valid"] else ["its own check rejects it" + (f": {r['why']}" if r["why"] else "")]
    r["off"] = off(r["volume"], exact[0]) if exact else None
    r["area_off"] = off(r["area"], exact[1]) if exact and exact[1] else None
    if kernel == "manifold":
        # A mesh of a round part is off by design: a polygon with 256 sides has 1e-4 less area than its
        # circle. With twice the sides the error must be of that size, or have fallen to less than half.
        for i, (what, key) in enumerate((("volume", "off"), ("area", "area_off"))):
            e = r[key]
            if e and e > 1e-9:
                fine = off(finer[what], exact[i]) if finer and "error" not in finer else e
                if fine > 2e-4 and fine > 0.45 * e:
                    out.append(f"{what} off by {e:.1e}, and by {fine:.1e} with twice the sides")
    else:
        out += [f"{w} off by {r[k]:.1e}" for w, k in (("volume", "off"), ("area", "area_off")) if r[k] and r[k] > 1e-7]
        if r.get("wrong_points"):
            out.append(f"{r['wrong_points']} of {r['points']} points on the wrong side")
        if r.get("audit"):
            out.append(f"audit: {r['audit']}")
    if r.get("flakes"):
        # They have area but no volume, so the area above is off because of them.
        out = [f for f in out if not f.startswith("area")] + [f"{r['flakes']} loose flakes without thickness, area off by {r['area_off'] or 0:.1e}"]
    if not part.touching:
        have, want = (r["solids"], part.lumps) if "solids" in r else (r["shells"], part.lumps + part.hollows)
        if have != want:
            out.append(f"{have} lumps instead of {want}" if "solids" in r else f"{have} shells instead of {want}")
    return out


def stage_check(parts, seeds, kernels, args, PARTS):
    """Seeds by parts by kernels. Every job has its own workers."""
    todo = [(p, s) for s in seeds for p in parts]
    rows, lock = {}, threading.Lock()
    def job(mine):
        ws = {k: Worker(k) for k in kernels}
        finer = Worker("manifold", 256)
        for name, seed in mine:
            got = {k: w.ask(args.limit, do="check", part=name, seed=seed, points=300 if k == "occt" else args.points) for k, w in ws.items()}
            exact = next((r["exact"] for r in got.values() if r.get("exact")), None)
            other = got.get("occt", {})
            if exact and exact[1] is None and "area" in other:
                exact = [exact[0], other["area"]]       # no closed form: the area of OpenCASCADE instead
            for k, r in got.items():
                fine = None
                if k == "manifold" and "error" not in r and exact and max(off(r["volume"], exact[0]), off(r["area"], exact[1] or r["area"])) > 1e-9:
                    fine = finer.ask(args.limit, do="check", part=name, seed=seed)
                r["faults"] = judge(k, r, exact, PARTS[name], fine)
                with lock:
                    rows[f"{name} {seed} {k}"] = r
                    if r["faults"]:
                        print(f"  {name} seed {seed} {k}: {'; '.join(r['faults'])}", flush=True)
        for w in (*ws.values(), finer):
            w.stop()
        return {k: w.version for k, w in ws.items()}
    with ThreadPoolExecutor(args.jobs) as pool:
        versions = list(pool.map(job, [todo[i::args.jobs] for i in range(args.jobs)]))[0]
    return rows, versions


def stage_time(parts, kernels, args):
    """One kernel at a time, all on the same core, and all kernels for a part right after each other."""
    core = clock.fastest_core() if args.core is None else args.core
    rate, ws, rows = clock.rate(), {k: Worker(k, core=core) for k in kernels}, {}
    for name in parts:
        for k, w in ws.items():
            a, t = psutil.cpu_times(), time.perf_counter()
            r = w.ask(args.limit, do="time", part=name, seed=0, budget=args.budget, rate=rate)
            b, t = psutil.cpu_times(), time.perf_counter() - t
            # Cores that other programs kept busy meanwhile.
            r["others"] = max(0.0, (b.user + b.system - a.user - a.system) / t - r.get("cores", 1))
            rows[f"{name} 0 {k}"] = r
    for w in ws.values():
        w.stop()
    return rows


def stage_memory(parts, kernels, args):
    """A fresh process for each part and kernel."""
    def job(x):
        w = Worker(x[1])
        r = w.ask(args.limit, do="memory", part=x[0], seed=0)
        w.stop()
        return f"{x[0]} 0 {x[1]}", r
    with ThreadPoolExecutor(args.jobs) as pool:
        return dict(pool.map(job, [(p, k) for p in parts for k in kernels]))


def table(result, parts, seeds, kernels):
    checks, times, mems = (result.get(s, {}) for s in ("check", "time", "memory"))
    ms = lambda r: f"{r['ms']:9.2f}" if r and "ms" in r else f"{'-':>9}"
    mb = lambda r, f: f"{r[f] / 1e6:7.2f}" if r and r.get(f) is not None else f"{'-':>7}"
    print(f"\n{'':26}{'processor time in ms':^45}{'':2}{'kept, MB':^23}{'':2}{'results that are right':^24}")
    print(f"{'part':<26}{'Heartwood':>9}{'OCCT':>9}{'+merge':>9}{'Manifold':>9}{'gain':>9}  {'Heart.':>7}{'OCCT':>7}{'Manif.':>7}    {'Heart.':>7}{'OCCT':>7}{'Manif.':>7}")
    gains = {k: [] for k in ("occt", "merged", "manifold")}
    for p in parts:
        t = {k: times.get(f"{p} 0 {k}") for k in NAMES}
        h, o, m = (t[k] and t[k].get("ms") for k in NAMES)
        both = o and t["occt"].get("unify_ms") and o + t["occt"]["unify_ms"]
        for key, v in (("occt", o), ("merged", both), ("manifold", m)):
            if h and v:
                gains[key].append(v / h)
        good = [f"{sum(not r['faults'] for r in rs)}/{len(rs)}" if (rs := [checks[f"{p} {s} {k}"] for s in seeds if f"{p} {s} {k}" in checks]) else "-" for k in NAMES]
        q = [mems.get(f"{p} 0 {k}") for k in NAMES]
        print(f"{p:<26}{ms(t['heartwood'])}{ms(t['occt'])}" + (f"{both:9.2f}" if both else f"{'-':>9}") + ms(t["manifold"])
              + (f"{o / h:8.1f}x" if h and o else f"{'-':>9}") + "  " + "".join(mb(x, "kept") for x in q) + "    " + "".join(f"{g:>7}" for g in good))
    print()
    for key, what in (("occt", "OpenCASCADE"), ("merged", "OpenCASCADE with merged faces"), ("manifold", "Manifold")):
        if gains[key]:
            g = sorted(gains[key])
            print(f"Time of {what} over Heartwood: median {statistics.median(g):.1f}, least {g[0]:.2f}, most {g[-1]:.0f}, under 1.5 in {sum(x < 1.5 for x in g)} of {len(g)} parts")
    shares = [r["cores"] for r in times.values() if "cores" in r]
    if shares:
        s = statistics.median(shares)
        print(f"While a kernel was timed it had {s:.2f} of its core" + ("." if s > 0.9 else ", so the machine was busy. Processor time leaves the waiting out, but repeat this on a quiet machine."))
    for field, what in (("kept", "Memory kept"), ("peak", "Most memory while building")):
        for k in NAMES[1:]:
            g = [mems[f"{p} 0 {k}"][field] / mems[f"{p} 0 heartwood"][field] for p in parts
                 if mems.get(f"{p} 0 {k}", {}).get(field) and mems.get(f"{p} 0 heartwood", {}).get(field)]
            if g:
                print(f"{what}, {k} over Heartwood: median {statistics.median(g):.1f}, least {min(g):.2f}, most {max(g):.0f}")
    for k in kernels:
        rs = [r for key, r in checks.items() if key.endswith(k)]
        if rs:
            print(f"{k}: {sum(not r['faults'] for r in rs)} of {len(rs)} results are right")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("--only", nargs="*", default=[])
    a.add_argument("--stages", nargs="*", default=["check", "time", "memory"], choices=["check", "time", "memory", "table"])
    a.add_argument("--kernels", nargs="*", default=list(NAMES), choices=NAMES)
    a.add_argument("--seeds", nargs="*", type=int, default=[0, 1, 2, 3])
    a.add_argument("--points", type=int, default=2000, help="for the inside test of Heartwood; OpenCASCADE gets 300")
    a.add_argument("--budget", type=float, default=0.3, help="seconds of processor time for each part and kernel")
    a.add_argument("--core", type=int, help="the core to time on; the fastest one if not given")
    a.add_argument("--limit", type=float, default=300, help="seconds until a part counts as stuck")
    a.add_argument("--jobs", type=int, default=2, help="processes at once for check and memory; timing always has one")
    a.add_argument("--out", default=str(HERE / "results.json"))
    args = a.parse_args()
    sys.argv = [sys.argv[0], "referee"]
    import worker
    parts = [p for p in worker.PARTS if not args.only or any(w in p for w in args.only)]
    out = Path(args.out)
    result = json.loads(out.read_text()) if out.exists() else {}
    start = time.time()
    for stage in args.stages:
        if stage == "check":
            rows, versions = stage_check(parts, args.seeds, args.kernels, args, worker.PARTS)
            result["versions"] = {**result.get("versions", {}), **versions}
        elif stage == "time":
            rows = stage_time(parts, args.kernels, args)
        elif stage == "memory":
            rows = stage_memory(parts, args.kernels, args)
        else:
            continue
        result.setdefault(stage, {}).update(rows)
        result.setdefault("machine", {})[stage] = dict(system=platform.platform(), processor=platform.processor(), threads=os.cpu_count(),
                                                       python=platform.python_version(), when=time.strftime("%Y-%m-%d %H:%M"))
        out.write_text(json.dumps(result, indent=1))
        print(f"{stage}: {time.time() - start:.0f} s", flush=True)
        start = time.time()
    table(result, parts, args.seeds, args.kernels)


if __name__ == "__main__":
    main()
