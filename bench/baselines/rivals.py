"""Fetches and builds the rivals. Usage: python rivals.py FOLDER [NAME...]

FOLDER must lie outside this repository. Each kernel gets a folder of its own there, at the commit
that kernels.json names, and its program goes to FOLDER/bin. A kernel with an `adapter` runs through
the adapter of the brep-conformance suite, unchanged. Only the crate that connects it to the suite is
replaced by the one in protocol/, which can also run our cases. A kernel with a `runner` has a small
program in runners/. All kernels are built with the same settings as Heartwood, unless kernels.json
has a reason for others.

The kernels in C and C++ come together under the name `bridges`. They need CMake and a C++ compiler, on
Linux the packages that README.md names, and a Python environment of their own, which this script makes.

This runs the build scripts of the downloaded code. We read those of the listed commits.
"""
import hashlib, json, os, shutil, subprocess, sys, tarfile, time, urllib.request, venv, zipfile
from common import HERE

EXE = ".exe" if os.name == "nt" else ""
PROFILE = {"lto": '"thin"', "codegen-units": "4", "debug": "false"}

GITHUB = "https://github.com/"
ARCHIVES = [      # where from, its SHA-256, the folder it goes to, how many leading folders to drop, and which part
    ("CGAL/cgal/releases/download/v6.2.1/CGAL-6.2.1-library.zip", "db49ffa9d2c5a3386e0725983bf3478e3fd2ade43553f8fc3900e18554decd49", "cgal", 0, ""),
    ("CGAL/cgal/releases/download/v6.2.1/CGAL-6.2.1-win64-auxiliary-libraries-gmp-mpfr.zip", "606e242c7d3b2dcdd7a04143282b4594debbe6d182f9b094ece0f3c8c6bc7988", "cgal", 0, ""),
    ("boostorg/boost/releases/download/boost-1.93.0/boost-1.93.0-b2-nodocs.tar.gz", "cf649f7bb8113fcafbe5741727e70b39101c231247d20155a180de6c8f4ddb1d", "boost", 1, "boost-1.93.0/boost/"),
]
REPOSITORIES = [
    # The last word lists the submodules that are needed.
    ("BrunoLevy/geogram", "4a80bf36d5c0662931c95c69b787868d5c419138", "geogram",
     [f"src/lib/geogram/third_party/{p}" for p in ("OpenNL", "amgcl", "libMeshb", "rply")]),
    ("gcherchi/InteractiveAndRobustMeshBooleans", "7bd6c2697695f555f9a15d7e154e084d841316f0", "cherchi", []),
    ("SINTEF-Geometry/GoTools", "084589a911191e414be11302ac3aa5bb968d6732", "gotools", ["sisl", "ttl"]),
    ("solvespace/solvespace", "1afc496f30933c004e023fff542ec4d10f5d3d48", "solvespace",
     [f"extlib/{p}" for p in ("mimalloc", "eigen", "zlib", "libpng", "freetype", "libdxfrw", "pixman", "cairo")]),
]

def fetch(url, commit, folder, only=()):
    """One commit without its history. `only` names the parts to check out, as git's sparse patterns."""
    git = lambda *a: subprocess.run(["git", "-C", folder, *a], check=True)
    if not os.path.isdir(os.path.join(folder, ".git")):
        os.makedirs(folder)
        git("init", "-q"); git("config", "core.longpaths", "true"); git("remote", "add", "origin", url)
    if only: git("sparse-checkout", "set", "--no-cone", *only)
    git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
    git("checkout", "-q", "FETCH_HEAD")

def same_stack(program):
    """Gives a program on Windows the stack of 8 MB that Linux gives to each. Otherwise it gets 1 MB, and a
    kernel that calls itself deeply fails on one system only. The size stands in the header of the file."""
    data = bytearray(open(program, "rb").read())
    head = int.from_bytes(data[60:64], "little") + 24
    if data[head - 24:head - 20] != b"PE\0\0" or data[head:head + 2] != b"\x0b\x02": raise RuntimeError(f"{program} is no program for 64 bits")
    data[head + 72:head + 80] = (8 << 20).to_bytes(8, "little")
    open(program, "wb").write(data)

def build(name, k, top):
    folder, settings = os.path.join(top, name), {}
    here = lambda *p: os.path.join(*p).replace("\\", "/")
    if "adapter" in k:
        fetch(*k["adapter"], folder)
        settings['patch.crates-io.brep-protocol.path'] = json.dumps(here(HERE, "protocol"))
        code = folder
    else: code = os.path.join(HERE, "runners", k["runner"])
    for s in k.get("sources", ()):
        source = os.path.join(top, name + "-source")
        fetch(s["url"], s["commit"], source, s.get("only", ()))
        for crate, path in s["crates"].items():
            settings[f'patch."{s["url"]}".{crate}.path'] = json.dumps(here(source, path))
    for key, v in dict(PROFILE, **k.get("profile", {})).items(): settings[f"profile.release.{key}"] = v
    cmd = ["cargo"] + [x for key, v in settings.items() for x in ("--config", f"{key}={v}")]
    env = dict(os.environ, RUSTUP_TOOLCHAIN=os.environ.get("RUSTUP_TOOLCHAIN", "stable"), CARGO_TARGET_DIR=os.path.join(folder, "target"))
    start = time.time()
    subprocess.run(cmd + ["build", "--release", "-j", os.environ.get("BUILD_JOBS", "3")], cwd=code, env=env, check=True)
    out = os.path.join(folder, "target", "release")
    program = next(f for f in os.listdir(out) if f.endswith("-adapter" + EXE) or f == f"bench-{k.get('runner')}{EXE}")
    os.makedirs(os.path.join(top, "bin"), exist_ok=True)
    shutil.copy(os.path.join(out, program), os.path.join(top, "bin", name + EXE))
    if EXE: same_stack(os.path.join(top, "bin", name + EXE))
    print(f"{name}: built in {time.time() - start:.0f} s", flush=True)

def unpack(url, digest, folder, drop, part):
    """Downloads an archive, checks it, and unpacks it without its first folders."""
    done = os.path.join(folder, os.path.basename(url) + ".done")
    if os.path.exists(done): return
    data = urllib.request.urlopen(GITHUB + url).read()
    if hashlib.sha256(data).hexdigest() != digest: raise ValueError(f"{url} is not the file that we know")
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, os.path.basename(url))
    with open(path, "wb") as f: f.write(data)
    if path.endswith(".zip"): zipfile.ZipFile(path).extractall(folder)
    else:
        with tarfile.open(path) as t:
            for m in t:
                if not m.name.startswith(part): continue
                m.name = "/".join(m.name.split("/")[drop:])
                t.extract(m, folder, filter="data")
    os.remove(path)
    open(done, "w").close()

def bridges(top):
    start, sources, out = time.time(), os.path.join(top, "bridge-sources"), os.path.join(top, "bridge-build")
    env = os.path.join(top, "python")
    python = os.path.join(env, "Scripts" if EXE else "bin", "python" + EXE)
    if not os.path.exists(python): venv.create(env, with_pip=True)
    subprocess.run([python, "-m", "pip", "install", "-q", "--only-binary", ":all:", "libigl==2.6.3", "planegcs==0.9.6", "numpy", "psutil"], check=True)
    for url, digest, folder, drop, part in ARCHIVES: unpack(url, digest, os.path.join(sources, folder), drop, part)
    for url, commit, folder, parts in REPOSITORIES:
        fetch(GITHUB + url, commit, os.path.join(sources, folder))
        if parts: subprocess.run(["git", "-C", os.path.join(sources, folder), "submodule", "update", "-q", "--init", "--depth", "1", "--", *parts], check=True)
    slashes = lambda p: p.replace("\\", "/")
    def attempt(what, *cmd):
        """One kernel that cannot be built must not keep the others from it."""
        try: subprocess.run(cmd, check=True); return True
        except (subprocess.CalledProcessError, OSError) as e: print(f"{what}: NOT built: {e}", flush=True); return False
    def prepare(what, folder, *settings):
        return attempt(what, "cmake", "-S", os.path.join(HERE, "bridges"), "-B", folder, "-DSOURCES=" + slashes(sources), "-DCMAKE_BUILD_TYPE=Release", *settings), folder
    ours = prepare("the bridges", out)
    # The booleans of Cherchi et al. change the way the processor rounds. GCC moves arithmetic across that
    # change, also with the options of the authors, and then they crash on most cases. Clang does not.
    clang = ours if EXE else prepare("cherchi", os.path.join(top, "cherchi-build"), "-DCMAKE_C_COMPILER=clang", "-DCMAKE_CXX_COMPILER=clang++")
    # SolveSpace wants to be the top project, so it gets our bridge as an addition.
    apart = os.path.join(top, "solvespace-build")
    solvespace = attempt("solvespace", "cmake", "-S", os.path.join(sources, "solvespace"), "-B", apart, "-DCMAKE_BUILD_TYPE=Release", "-DENABLE_GUI=OFF", "-DENABLE_CLI=ON", "-DENABLE_TESTS=OFF",
                         "-DCMAKE_POSITION_INDEPENDENT_CODE=ON", "-DCMAKE_PROJECT_solvespace_INCLUDE=" + slashes(os.path.join(HERE, "bridges", "solvespace.cmake"))), apart
    ready = os.path.join(top, "bridges")
    os.makedirs(ready, exist_ok=True)
    for target in ("corefine", "nef", "geogram_bridge", "cherchi", "sisl_bridge", "gotools_bridge", "solvespace_bridge", "solvespace_sketch"):
        can, where = {"solvespace_bridge": solvespace, "solvespace_sketch": solvespace, "cherchi": clang}.get(target, ours)
        if can: attempt(target, "cmake", "--build", where, "--config", "Release", "--target", target, "-j", os.environ.get("BUILD_JOBS", "3"))
    for place in (out, clang[1], apart, os.path.join(sources, "cgal", "auxiliary", "gmp", "bin")):
        for folder, _, files in os.walk(place):
            for f in files:
                if f.endswith((".dll", ".so")) and "debug" not in folder.lower(): shutil.copy(os.path.join(folder, f), ready)
    print(f"bridges: built in {time.time() - start:.0f} s", flush=True)

if __name__ == "__main__":
    if len(sys.argv) < 2 or os.path.abspath(sys.argv[1]).startswith(os.path.abspath(os.path.join(HERE, "..", ".."))):
        sys.exit(__doc__)
    table = json.load(open(os.path.join(HERE, "kernels.json"), encoding="utf-8"))
    top = os.path.abspath(sys.argv[1])
    for name in sys.argv[2:] or [n for n, k in table.items() if "adapter" in k or "runner" in k] + ["bridges"]:
        try: bridges(top) if name == "bridges" else build(name, table[name], top)
        except (subprocess.CalledProcessError, StopIteration, OSError, ValueError) as e: print(f"{name}: NOT built: {e}", flush=True)
