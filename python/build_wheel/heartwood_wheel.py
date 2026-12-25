"""Builds the wheel of the package: the Python files and the shared library for one system.

This is the build backend that `pyproject.toml` names (PEP 517 and 660). It needs only the
standard library, because `pip` would otherwise have to fetch a build tool to copy ten files.
It is no part of the package.

    pip install ./python            builds the library with cargo if it is not there yet
    pip install -e ./python         uses the files where they are
    python python/build_wheel/heartwood_wheel.py dist    writes a wheel into a directory

One wheel works for every Python from 3.9 on, because the package calls the library through
ctypes. It works for one system and processor, and its name says which. These variables
change what is built:

- `HEARTWOOD_LIBRARY`: a shared library that is there already
- `HEARTWOOD_PLATFORM`: the tag for the system, for a library that was built for another one
"""

from __future__ import annotations

import base64
import hashlib
import os
import re
import shutil
import subprocess
import sys
import sysconfig
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
NAMES = {"win32": "heartwood_capi.dll", "darwin": "libheartwood_capi.dylib"}
LIBRARY = NAMES.get(sys.platform, "libheartwood_capi.so")


def _field(name: str) -> str:
    """A text of pyproject.toml. Python 3.9 has no reader for it."""
    text = (HERE / "pyproject.toml").read_text("utf8")
    found = re.search(rf'^{name} = "(.*)"$', text, re.M)
    assert found, f"pyproject.toml has no {name}"
    return found[1]


def _library() -> Path:
    """The shared library, which cargo builds from the sources around this directory."""
    given = os.environ.get("HEARTWOOD_LIBRARY")
    if given:
        return Path(given).resolve()
    beside = HERE / "heartwood" / LIBRARY
    if beside.exists():
        return beside
    project = HERE.parent
    if not (project / "crates" / "heartwood-capi").is_dir():
        raise SystemExit(f"there is no {beside} and no source code to build it from")
    if not shutil.which("cargo"):
        raise SystemExit(
            "the shared library of Heartwood has to be built, and that needs Rust. Install it "
            "from https://rustup.rs, or set HEARTWOOD_LIBRARY to a library that is there"
        )
    # The usual profile keeps tables for debuggers, which are three quarters of the file.
    env = {**os.environ, "CARGO_PROFILE_RELEASE_STRIP": "true", "CARGO_PROFILE_RELEASE_DEBUG": "false"}
    place = project / "target" / "wheel"
    command = ["cargo", "build", "--locked", "--release", "-p", "heartwood-capi", "--lib"]
    subprocess.run([*command, "--target-dir", str(place)], cwd=project, env=env, check=True)
    return place / "release" / LIBRARY


def _needed(library: Path) -> tuple[int, int]:
    """The newest version of glibc that a library asks for. The names of the versions stand in
    the file as text."""
    found = re.findall(rb"GLIBC_(\d+)\.(\d+)", library.read_bytes())
    return max(((int(a), int(b)) for a, b in found), default=(2, 17))


def _platform(library: Path) -> str:
    """The tag of the system, as pip knows it."""
    given = os.environ.get("HEARTWOOD_PLATFORM")
    if given:
        return given
    tag = re.sub(r"[-.]", "_", sysconfig.get_platform())
    if tag.startswith("linux") and b"GLIBC_" in library.read_bytes():
        # Such as manylinux_2_34_x86_64: every Linux with this version of glibc or later.
        major, minor = _needed(library)
        return f"manylinux_{major}_{minor}_{tag[len('linux_'):]}"
    if tag.startswith("macosx"):
        # The library is built for this processor and for the oldest system of Rust.
        machine = os.uname().machine
        return f"macosx_{'11_0' if machine == 'arm64' else '10_12'}_{machine}"
    return tag


def _metadata() -> str:
    readme = (HERE / "README.md").read_text("utf8")
    lines = [
        "Metadata-Version: 2.4",
        f"Name: {_field('name')}",
        f"Version: {_field('version')}",
        f"Summary: {_field('description')}",
        f"Requires-Python: {_field('requires-python')}",
        f"License-Expression: {_field('license')}",
        "Project-URL: Source, https://github.com/UpRightUpDown/heartwood",
        "Classifier: Typing :: Typed",
        "Description-Content-Type: text/markdown",
    ]
    return "\n".join(lines) + "\n\n" + readme


def _write(place: str, tag: str, files: dict[str, bytes]) -> str:
    """Writes a wheel with these files, and gives its name."""
    base = f"{_field('name')}-{_field('version')}"
    info = f"{base}.dist-info"
    pure = "true" if tag.endswith("-any") else "false"
    wheel = f"Wheel-Version: 1.0\nGenerator: heartwood_wheel\nRoot-Is-Purelib: {pure}\nTag: {tag}\n"
    files = {
        **files,
        f"{info}/METADATA": _metadata().encode(),
        f"{info}/WHEEL": wheel.encode(),
    }
    for licence in ("LICENSE-MIT", "LICENSE-APACHE"):
        source = HERE.parent / licence
        if source.exists():
            files[f"{info}/licenses/{licence}"] = source.read_bytes()
    record = ""
    for name, data in files.items():
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        record += f"{name},sha256={digest},{len(data)}\n"
    files[f"{info}/RECORD"] = (record + f"{info}/RECORD,,\n").encode()
    name = f"{base}-{tag}.whl"
    with zipfile.ZipFile(Path(place, name), "w", zipfile.ZIP_DEFLATED) as out:
        for path, data in files.items():
            # A fixed time, so that the same files give the same wheel.
            entry = zipfile.ZipInfo(path, (2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.external_attr = (0o755 if path.endswith((".so", ".dylib")) else 0o644) << 16
            out.writestr(entry, data)
    return name


# What pip calls


def get_requires_for_build_wheel(config_settings: object = None) -> list[str]:
    return []


get_requires_for_build_editable = get_requires_for_build_wheel


def build_wheel(
    wheel_directory: str, config_settings: object = None, metadata_directory: str | None = None
) -> str:
    library = _library()
    sources = sorted((HERE / "heartwood").glob("*.py")) + [HERE / "heartwood" / "py.typed"]
    files = {f"heartwood/{p.name}": p.read_bytes() for p in sources}
    files[f"heartwood/{LIBRARY}"] = library.read_bytes()
    return _write(wheel_directory, f"py3-none-{_platform(library)}", files)


def build_editable(
    wheel_directory: str, config_settings: object = None, metadata_directory: str | None = None
) -> str:
    """A wheel with a path that leads here. The package finds the library in `target`."""
    built = [HERE.parent / "target" / kind / LIBRARY for kind in ("release", "debug")]
    if not any(p.exists() for p in [HERE / "heartwood" / LIBRARY, *built]):
        print("The library is not built yet. Run `cargo build --release -p heartwood-capi`.")
    return _write(wheel_directory, "py3-none-any", {"heartwood.pth": f"{HERE}\n".encode()})


if __name__ == "__main__":
    target = Path(sys.argv[1] if len(sys.argv) > 1 else "dist")
    target.mkdir(parents=True, exist_ok=True)
    print(target / build_wheel(str(target)))
