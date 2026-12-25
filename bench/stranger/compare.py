"""Compares the parts of python/examples/parts with the same parts in OpenCASCADE.

    pip install cadquery
    python bench/stranger/compare.py check [part ...]   volumes, faces, STEP, meshes, audits
    python bench/stranger/compare.py time [part ...]    median of 9 runs with one thread
    python bench/stranger/compare.py lines              lines of code for each part

Each prints one line of JSON for a part, so that several can run side by side.
"""

import os

os.environ["RAYON_NUM_THREADS"] = "1"

import ast
import importlib
import json
import statistics
import sys
import tempfile
import time
import warnings
from pathlib import Path

import cadquery as cq
import occ_parts
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps

import heartwood as hw

PARTS = Path(__file__).resolve().parents[2] / "python/examples/parts"
NAMES = sorted(p.stem for p in PARTS.glob("*.py") if "\ndef part(" in p.read_text("utf8"))
assert NAMES, "no parts found"


def bodies(part):
    return part if isinstance(part, list) else [part]


def of_heartwood(parts):
    volume = sum(b.volume for b in parts)
    if not volume:
        return 0.0, 0.0, [0.0] * 3, 0
    centre = [sum(b.volume * b.centroid[i] for b in parts) / volume for i in range(3)]
    return volume, sum(b.area for b in parts), centre, sum(len(b.faces) for b in parts)


def of_occ(solids, eps=None):
    """Mass properties as cadquery gives them, or with the integration refined to eps."""
    volume, area, centre = 0.0, 0.0, [0.0] * 3
    for solid in solids:
        v, a = GProp_GProps(), GProp_GProps()
        if eps is None:
            BRepGProp.VolumeProperties_s(solid.wrapped, v)
            BRepGProp.SurfaceProperties_s(solid.wrapped, a)
        else:
            BRepGProp.VolumeProperties_s(solid.wrapped, v, eps)
            BRepGProp.SurfaceProperties_s(solid.wrapped, a, eps)
        c = v.CentreOfMass()
        volume += v.Mass()
        area += a.Mass()
        centre = [s + v.Mass() * x for s, x in zip(centre, (c.X(), c.Y(), c.Z()))]
    faces = sum(len(s.Faces()) for s in solids)
    return volume, area, [c / volume for c in centre], faces


def differ(a, b):
    """Relative differences of volume and area, distance of the centres, faces."""
    apart = sum((x - y) ** 2 for x, y in zip(a[2], b[2])) ** 0.5
    return [a[0] / b[0] - 1, a[1] / b[1] - 1, apart, a[3], b[3]]


def check(name):
    module, out = importlib.import_module(name), {"part": name}
    ours, theirs = bodies(module.part()), getattr(occ_parts, name)()
    a = of_heartwood(ours)
    out["heartwood_exact"] = a[0] / module.VOLUME - 1
    b = of_occ(theirs)
    out["occ_exact"] = b[0] / module.VOLUME - 1
    fine = of_occ(theirs, 1e-9)
    out["occ_fine_exact"] = fine[0] / module.VOLUME - 1
    out["occ_against_heartwood"] = differ(fine, a)
    out["occ_valid"] = all(s.isValid() for s in theirs)
    for body in ours:
        body.check()
        body.audit()
    with tempfile.TemporaryDirectory() as place, warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        ours_file, theirs_file = f"{place}/ours.step", f"{place}/theirs.step"
        hw.save(ours_file, ours)
        again = list(hw.load(ours_file).bodies)
        out["step_own"] = differ(of_heartwood(again), a)
        faults = []
        for body in again:
            try:
                body.check(1e-5)
            except hw.InvalidBodyError as error:
                faults.append(f"own: {error}")
        read = cq.importers.importStep(ours_file).solids().vals()
        out["step_occ_reads"] = differ(of_occ(read, 1e-9), a)
        out["step_occ_reads_valid"] = all(s.isValid() for s in read)
        cq.exporters.export(cq.Workplane(obj=cq.Compound.makeCompound(theirs)), theirs_file)
        native = f"{place}/ours.hw"
        hw.save(native, ours)
        try:
            # Every bit has come back when the same file can be written again.
            exact = hw.to_bytes(hw.load(native), "heartwood") == Path(native).read_bytes()
        except hw.HeartwoodError as error:
            exact = str(error).removeprefix(f"{native}: ")
        out["native_file"] = exact
        file = hw.load(theirs_file)
        out["step_of_occ"] = differ(of_heartwood(list(file.bodies)), a)
        for body, tolerance in zip(file.bodies, file.tolerances):
            try:
                body.check(max(1e-5, tolerance))
            except hw.InvalidBodyError as error:
                faults.append(f"of occ: {error}")
        out["faults"] = faults
    out["warnings"] = [str(w.message).replace(place, "") for w in said]
    chord = 0.05
    meshes = [body.mesh(chord=chord) for body in ours]
    out["mesh_closed"] = all(m.is_closed and not len(m.bad_faces) for m in meshes)
    out["mesh_triangles"] = sum(len(m) for m in meshes)
    out["mesh_volume"] = sum(m.volume for m in meshes) / a[0] - 1
    out["mesh_within"] = all(abs(m.volume - b.volume) <= chord * b.area for m, b in zip(meshes, ours))
    return out


def median(build):
    build()
    times = []
    for _ in range(9):
        start = time.perf_counter()
        build()
        times.append(time.perf_counter() - start)
    return statistics.median(times) * 1000


def measure(name):
    ours = median(importlib.import_module(name).part)
    return {"part": name, "heartwood_ms": ours, "occ_ms": median(getattr(occ_parts, name))}


def needed(path, start):
    """The lines of code that a function needs, with all it calls in its own file and in
    the lists and helpers of the parts. Imports, comments and texts do not count."""
    seen, lines = set(), set()

    def visit(path, name):
        if (path, name) in seen or not path.exists():
            return
        seen.add((path, name))
        text = path.read_text("utf8")
        tree, code = ast.parse(text), text.splitlines()
        modules = {
            a.asname or a.name: a.name
            for n in tree.body if isinstance(n, ast.Import) for a in n.names
        }
        for node in tree.body:
            names = set()
            if isinstance(node, ast.FunctionDef):
                names = {node.name}
            elif not isinstance(node, (ast.Import, ast.ImportFrom, ast.If, ast.Expr)):
                names = {
                    n.id for n in ast.walk(node)
                    if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)
                }
            if isinstance(node, ast.Expr) and "sys.path" in ast.unparse(node):
                continue
            if name not in names:
                continue
            first = node.lineno
            told = set()
            for n in ast.walk(node):
                if isinstance(n, ast.Expr) and isinstance(n.value, ast.Constant):
                    told |= set(range(n.lineno, n.end_lineno + 1))
            for i in range(first, node.end_lineno + 1):
                line = code[i - 1].strip()
                if line and not line.startswith("#") and i not in told:
                    lines.add((path, i))
            for n in ast.walk(node):
                if isinstance(n, ast.Attribute) and isinstance(n.value, ast.Name):
                    if n.value.id in modules:
                        visit(PARTS / f"{modules[n.value.id]}.py", n.attr)
                if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Load):
                    visit(path, n.id)

    visit(path, start)
    return len(lines)


def count(name):
    here = Path(__file__).with_name("occ_parts.py")
    ours = needed(PARTS / f"{name}.py", "part")
    return {"part": name, "heartwood_lines": ours, "occ_lines": needed(here, name)}


if __name__ == "__main__":
    what = {"check": check, "time": measure, "lines": count}[sys.argv[1]]
    for name in sys.argv[2:] or NAMES:
        try:
            print(json.dumps(what(name)), flush=True)
        except Exception as error:
            print(json.dumps({"part": name, "error": f"{type(error).__name__}: {error}"}), flush=True)
