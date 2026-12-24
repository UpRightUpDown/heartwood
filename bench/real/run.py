"""Runs a part of a set of real STEP files through Heartwood and OpenCASCADE, on Linux.

    python3 bench/real/run.py abc/0/3 --first 0 --count 500 --minutes 50

It builds the program, installs OpenCASCADE into an environment of its own, downloads the files into a
new directory, and runs four of them at a time. Every file has a process of its own with limits on time
and memory. The results go to standard output, one line for each file. `report.py` reads them.
"""
import argparse, base64, collections, json, os, re, resource, selectors, signal, subprocess, sys, tempfile, threading, time, zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import sources

OCP = "cadquery-ocp==8.0.1.1.0"
# Seconds for one step, for looking at its result, and for all steps of one kernel on a file.
STEP, WHOLE = 30, 150
READ = 60
MEMORY = 3 << 30
# Programs that write STEP files. Only a name of this list is ever printed.
PROGRAMS = ["Onshape", "SolidWorks", "Open CASCADE", "FreeCAD", "CATIA", "Creo", "Pro/ENGINEER", "Inventor", "Autodesk",
            "Fusion", "Rhino", "Solid Edge", "SIEMENS", "NX", "Parasolid", "ACIS", "ST-DEVELOPER", "Alibre", "SpaceClaim",
            "Kompas", "ZW3D", "TopSolid", "T-FLEX", "IronCAD", "SketchUp", "VariCAD", "PTC", "CADENAS", "Unigraphics"]


class Program:
    """A process that answers in lines of JSON and is stopped when it takes too long."""
    def __init__(self, command, memory, **more):
        def limits():
            resource.setrlimit(resource.RLIMIT_AS, (memory, memory))
            resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        self.errors = tempfile.TemporaryFile()
        self.p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.errors,
                                  preexec_fn=limits, start_new_session=True, **more)
        self.wait = selectors.DefaultSelector()
        self.wait.register(self.p.stdout, selectors.EVENT_READ)
        self.rest, self.lines = b"", collections.deque()

    def line(self, until):
        """The next line, "late" when it does not come in time, or None at the end."""
        while not self.lines:
            left = until - time.monotonic()
            if left <= 0 or not self.wait.select(left): return "late"
            data = os.read(self.p.stdout.fileno(), 1 << 16)
            if not data: return None
            *whole, self.rest = (self.rest + data).split(b"\n")
            self.lines.extend(whole)
        return json.loads(self.lines.popleft())

    def stop(self):
        if self.errors.closed: return ""
        try: os.killpg(self.p.pid, signal.SIGKILL)
        except ProcessLookupError: pass
        self.p.wait()
        self.errors.seek(0, os.SEEK_END)
        self.errors.seek(max(0, self.errors.tell() - 2000))
        said = self.errors.read().decode("utf-8", "replace")
        for x in (self.errors, self.p.stdin, self.p.stdout, self.wait):
            try: x.close()
            except OSError: pass
        return said


def follow(program, out, deadline):
    """Collects the answers about one file. Returns what the process was doing when it had to be stopped or
    died, or None when it came to its end."""
    now, more, clock = "read", {}, time.monotonic()
    while True:
        limit = READ if now == "read" else STEP
        got = program.line(min(clock + limit, deadline))
        if got is None or got == "late":
            name = now.split(":")[0]
            line = dict(step=name, **more)
            if ":" in now: line["look"] = "late" if got else "died"
            elif got: line["late"] = round(time.monotonic() - clock, 1)
            else: line["died"] = True
            return name, line, bool(got)
        if "end" in got: return None
        if "start" in got:
            now, clock = got["start"], time.monotonic()
            more = {k: got[k] for k in ("s", "mem") if k in got}
        else: out.append(got)


def attempts(start, out):
    """Starts again after a step that killed the process, without the steps that are done. Reading and the
    masses are done again, because the others need them."""
    deadline = time.monotonic() + WHOLE
    while True:
        again = lambda l: "step" not in l or l["step"] == "read" or l["step"].endswith("/mass") and "volume" in l
        out[:] = [l for l in out if not again(l)]
        done = [l["step"] for l in out]
        program = start(done)
        stopped = follow(program, out, deadline)
        if stopped is None: return program
        name, line, late = stopped
        code = program.p.poll()
        said = program.stop()
        if not late:
            line["code"] = program.p.returncode if code is None else code
            tail = [l for l in said.splitlines() if l.strip()]
            line["said"] = tail[-1][:200] if tail else ""
        out.append(line)
        if name == "read" or time.monotonic() > deadline: return None


def heartwood(binary, path, most):
    out = []
    def start(done):
        args = [str(binary), "real", str(path), "--most", str(most)] + (["--skip", ",".join(done)] if done else [])
        return Program(args, MEMORY, env=dict(os.environ, RAYON_NUM_THREADS="1"))
    program = attempts(start, out)
    if program: program.stop()
    return out


class Occt:
    """One process of OpenCASCADE for each thread. It is made anew when it dies, and now and then in any case."""
    def __init__(self, python): self.python, self.here = python, threading.local()
    def start(self, request):
        p, used = getattr(self.here, "at", (None, 0))
        if p is None or used >= 60 or p.errors.closed or p.p.poll() is not None:
            if p: p.stop()
            p, used = Program([self.python, "-I", str(HERE / "occt.py")], MEMORY + (2 << 30), cwd="/"), 0
            if p.line(time.monotonic() + 60) != {"ready": True}: raise RuntimeError("OpenCASCADE did not start: " + p.stop())
        self.here.at = p, used + 1
        p.p.stdin.write((json.dumps(request) + "\n").encode()); p.p.stdin.flush()
        return p
    def run(self, path, solids, work):
        out = []
        if attempts(lambda done: self.start(dict(file=str(path), solids=solids, work=work, skip=done)), out) is None:
            self.here.at = None, 0
        return out


def header(path):
    """What can be said about a file without a kernel."""
    text = path.read_bytes()
    n = lambda *names: sum(len(re.findall(rb"=\s*" + x + rb"\s*\(", text)) for x in names)
    head = text[:4000].decode("latin-1").lower()
    # A file may hold the volume and the area that the program that wrote it worked out.
    own = [float(x) for x in re.findall(rb"VOLUME_MEASURE\s*\(\s*([-+0-9.eE]+)\s*\)", text)[:4]]
    return dict(bytes=len(text), solids=n(rb"MANIFOLD_SOLID_BREP", rb"BREP_WITH_VOIDS"), facets=n(rb"FACETED_BREP"),
                sheets=n(rb"SHELL_BASED_SURFACE_MODEL"), tessellated=n(rb"TESSELLATED_SOLID"), faces=n(rb"ADVANCED_FACE"),
                program=next((p for p in PROGRAMS if p.lower() in head), "?"), volumes=own)


def shorten(x):
    """Twelve digits are enough to compare."""
    if isinstance(x, float): return float(f"{x:.12g}")
    if isinstance(x, dict): return {k: shorten(v) for k, v in x.items()}
    if isinstance(x, list): return [shorten(v) for v in x]
    return x


def one(binary, occt, source, name, path, most):
    out = dict(source=source, name=name, file=header(path))
    out["ours"] = ours = heartwood(binary, path, most)
    solids, by = [], {l["step"]: l for l in ours if "step" in l}
    for l in ours:
        if "solid" in l:
            m = by.get(f"{l['solid']}/mass", {})
            solids.append(dict(box=l["box"], volume=m.get("volume"), centroid=m.get("centroid")))
    work = sorted({int(s.split("/")[0]) for s in by if s.endswith("/mesh")})
    out["theirs"] = occt.run(path, solids, work or list(range(most)))
    return shorten(out)


def prepare():
    temp = Path(tempfile.mkdtemp(prefix="heartwood-real-"))
    env = temp / "python"
    build = subprocess.Popen(["cargo", "build", "--locked", "--release", "-q", "-p", "heartwood-bench"], cwd=ROOT)
    subprocess.run([sys.executable, "-m", "venv", str(env)], check=True)
    subprocess.run([str(env / "bin/pip"), "-q", "install", OCP], check=True)
    if build.wait(): sys.exit("the program could not be built")
    (temp / "download").mkdir()
    return ROOT / "target/release/heartwood-bench", str(env / "bin/python"), temp / "download"


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("source"); a.add_argument("--first", type=int, default=0); a.add_argument("--count", type=int, default=100)
    a.add_argument("--minutes", type=float, default=50); a.add_argument("--most", type=int, default=2)
    a = a.parse_args()
    begin = time.monotonic()
    said = lambda text: print(f"{time.monotonic() - begin:6.0f} s  {text}", flush=True)
    binary, python, into = prepare()
    said("built")
    files = sources.fetch(a.source, a.first, a.count, into)
    said(f"{len(files)} files are here")
    occt, lock, done, late = Occt(python), threading.Lock(), [0], []
    def job(item):
        name, path = item
        if time.monotonic() - begin > 60 * a.minutes: late.append(name); return
        try: r = one(binary, occt, a.source, name, path, a.most)
        except Exception as e: r = dict(source=a.source, name=name, broken=f"{type(e).__name__}: {e}")
        line = "R " + base64.b64encode(zlib.compress(json.dumps(r, separators=(",", ":")).encode(), 9)).decode()
        with lock:
            print(line, flush=True); done[0] += 1
            if done[0] % 50 == 0: said(f"{done[0]} files are done")
        path.unlink()
    with ThreadPoolExecutor(os.cpu_count()) as pool: list(pool.map(job, files))
    said(f"{done[0]} files are done, and there was no time for {len(late)}")


if __name__ == "__main__": main()
