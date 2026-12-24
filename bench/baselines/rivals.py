"""Fetches and builds the rivals that are written in Rust. Usage: python rivals.py FOLDER [NAME...]

FOLDER must lie outside this repository. Each kernel in kernels.json with an `adapter` gets a folder
of its own there, at the commit that kernels.json names, and its program goes to FOLDER/bin. The
adapters are those of the brep-conformance suite, unchanged. Only the crate that connects them to the
suite is replaced by the one in protocol/, which can also run our cases. All kernels are built with
the same settings as Heartwood, unless kernels.json has a reason for others.

This runs the build scripts of the downloaded code. We read those of the listed commits.
"""
import json, os, shutil, subprocess, sys, time
from common import HERE

EXE = ".exe" if os.name == "nt" else ""
PROFILE = {"lto": '"thin"', "codegen-units": "4", "debug": "false"}

def fetch(url, commit, folder, only=()):
    """One commit without its history. `only` names the parts to check out, as git's sparse patterns."""
    git = lambda *a: subprocess.run(["git", "-C", folder, *a], check=True)
    if not os.path.isdir(os.path.join(folder, ".git")):
        os.makedirs(folder)
        git("init", "-q"); git("config", "core.longpaths", "true"); git("remote", "add", "origin", url)
    if only: git("sparse-checkout", "set", "--no-cone", *only)
    git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
    git("checkout", "-q", "FETCH_HEAD")

def build(name, k, top):
    folder = os.path.join(top, name)
    fetch(*k["adapter"], folder)
    here = lambda *p: os.path.join(*p).replace("\\", "/")
    settings = {'patch.crates-io.brep-protocol.path': json.dumps(here(HERE, "protocol"))}
    for s in k.get("sources", ()):
        source = os.path.join(top, name + "-source")
        fetch(s["url"], s["commit"], source, s.get("only", ()))
        for crate, path in s["crates"].items():
            settings[f'patch."{s["url"]}".{crate}.path'] = json.dumps(here(source, path))
    for key, v in dict(PROFILE, **k.get("profile", {})).items(): settings[f"profile.release.{key}"] = v
    cmd = ["cargo"] + [x for key, v in settings.items() for x in ("--config", f"{key}={v}")]
    env = dict(os.environ, RUSTUP_TOOLCHAIN=os.environ.get("RUSTUP_TOOLCHAIN", "stable"))
    start = time.time()
    subprocess.run(cmd + ["build", "--release", "-j", os.environ.get("BUILD_JOBS", "3")], cwd=folder, env=env, check=True)
    out = os.path.join(folder, "target", "release")
    program = next(f for f in os.listdir(out) if f.endswith("-adapter" + EXE))
    os.makedirs(os.path.join(top, "bin"), exist_ok=True)
    shutil.copy(os.path.join(out, program), os.path.join(top, "bin", name + EXE))
    print(f"{name}: built in {time.time() - start:.0f} s", flush=True)

if __name__ == "__main__":
    if len(sys.argv) < 2 or os.path.abspath(sys.argv[1]).startswith(os.path.abspath(os.path.join(HERE, "..", ".."))):
        sys.exit(__doc__)
    table = json.load(open(os.path.join(HERE, "kernels.json"), encoding="utf-8"))
    for name in sys.argv[2:] or [n for n, k in table.items() if "adapter" in k]:
        try: build(name, table[name], os.path.abspath(sys.argv[1]))
        except (subprocess.CalledProcessError, StopIteration) as e: print(f"{name}: NOT built: {e}", flush=True)
