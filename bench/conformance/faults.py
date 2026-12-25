"""Writes faults.md: what does not pass the suite, sorted by the file at fault.

    python faults.py

The cases and their inputs come from results/heartwood.json, which run.py writes.
The causes below were found by hand. A case that fits none of them is listed at
the end, so that no failure can go unnoticed.
"""

import json
import math
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent

# The file, the function, which cases belong to it, the reason and the smallest input.
CAUSES = [
    (
        "crates/heartwood/src/primitives.rs",
        "all functions",
        lambda c: c["outcome"] == "crash",
        "A size of zero or below zero, or a tube wider than its ring, ends in a panic. The Rust "
        "functions return a body and no `Result`, so they have no other way to refuse.",
        "`cylinder(&Frame::WORLD, 0.0, 1.0)`",
    ),
    (
        "crates/heartwood/src/intersect/surfaces.rs",
        "`ruled` with `Rulings`",
        lambda c: "apex" in c["test"],
        "Two cones with a common apex meet in rulings. On each ruling the equation has the "
        "roots 0 and 0, because both constant terms vanish, so `b * b - a * c` is zero "
        "everywhere and has no change of sign. The function gives no curve and the apex twice. "
        "The labels then contradict each other, which is why the boolean refuses. The rulings "
        "are where `a` is zero. With the second apex 1e-8 higher there is no curve either, with "
        "1e-7 there is one or none, and from 1e-6 on the answer is right.",
        "`cone(f, 0, 5 tan 0.5, 5)` in the origin along z, and the same one leaning by 0.22 "
        "about its apex. Half angles of 0.4 and 0.7 with a lean of 0.5 fail as well.",
    ),
    (
        "crates/heartwood/src/intersect/surfaces.rs",
        "`cylinder_cylinder`, then `trace` in `intersect/branches.rs`",
        lambda c: "rods" in c["id"],
        "Two crossing cylinders whose radii differ by more than 0.2 and at most 1 times `TOL`. "
        "Below that range they are cut in two ellipses, above it in two loops, and both are "
        "right. Between them the tracer joins the loops in two points, although they pass each "
        "other 3e-4 mm apart, and gives four arcs. One of these is 5.8e-3 longer than its mirror "
        "images. The volume is wrong by up to 6e-3 and `check` and `audit` find nothing, but "
        "`Mass::error` says 1e-3 to 1e-2. Away from the origin 79 of 200 pairs in random "
        "directions fail with a difference of 3e-8, and 65 of 200 with 1e-7. In the origin none "
        "does, so rounding decides. The mesh of such a union with an angle of 0.02 took more "
        "than 45 s, and once its volume was half of the right one.",
        "`f = Frame::from_z((-0.8139993921669708, -2.429201055396807, -2.1976366406640553), "
        "(-0.7175568317259043, 0.3747958395613925, -0.5870607054563889))`, a cylinder of radius "
        "2.00000003 about `f.z` and one of radius 2 about `f.x`, both 10 long and centred.",
    ),
    (
        "crates/heartwood/src/topo/chart.rs",
        "`regions`, and `torus_face` in `mass.rs`",
        lambda c: "tangent-to-axis" in c["test"],
        "A circle that touches the axis, turned by less than a whole turn, gives a ring whose "
        "tube reaches the axis. Its two boundary circles run through the point on the axis, "
        "where the angle about the axis means nothing. `regions` puts the two loops into two "
        "groups, so `check` refuses a right body. For half a turn `mass` gives half of the "
        "volume as well. Turned in space, such a ring can pass the check with a volume that is off "
        "by 3e-3 to 2e-2 mm³. A circle 1e-9 off the axis works for every angle. I expect the fault "
        "where both files ask for the angle of a point, but did not step through it.",
        "Radius 1 about (1, 0), turned by π/2 (the check fails), by π (the check fails and the "
        "volume is 4.93 in place of 9.87) and by 3π/2 (right in the origin, not when turned).",
    ),
    (
        "crates/heartwood/src/sweep/contact.rs",
        "`check` with `touch`",
        lambda c: "touching-itself" in c["test"],
        "A hole that touches the outline in one point is refused as if it crossed it. The solid "
        "is sound: along that line two walls meet and four faces. A block with the same hole "
        "cut by a boolean gives it, with the right volume. A gap of 1.1e-7 is taken.",
        "A square from (0, 0) to (8, 8) and a circle of radius 2 about (2, 4).",
    ),
    (
        "crates/heartwood-step/src/assembly.rs",
        "the list of kinds that are not read",
        lambda c: "TESSELLATED_SOLID" in c["reason"],
        "`TESSELLATED_SOLID` is not read. The suite asks for a solid with flat faces from a file "
        "that has only the triangles of a prism.",
        "Any file of `step/read-tessellated-ap242`. Each has one upright prism on a regular "
        "polygon of 3 to 8 corners.",
    ),
    (
        "crates/heartwood-step/src/assembly.rs",
        "the function that asks for \"a representation\"",
        lambda c: "WITH_PARAMETERS" in c["reason"],
        "`SHAPE_REPRESENTATION_WITH_PARAMETERS` is a kind of `SHAPE_REPRESENTATION` and is not "
        "known as one.",
        "",
    ),
    (
        "crates/heartwood-step/src/assembly.rs",
        "the solids in no representation",
        lambda c: "in no representation" in c["reason"],
        "The file names no representation for its two solids, so the reader assumes the units of "
        "the first context and warns. The solids are read. The adapter counts the warning as a "
        "refusal, because the units are a guess.",
        "",
    ),
    (
        "crates/heartwood-step/src/solid.rs",
        "`settle_face` with `too_far`",
        lambda c: "away from the surface" in c["reason"],
        "An edge of the file lies farther than `MAX_GAP` (0.01 mm) from the surface of its face, "
        "because the file has few digits. The others in this list repair such an edge by "
        "cutting the two surfaces again.",
        "",
    ),
    (
        "crates/heartwood-step/src/solid.rs",
        "`finish` with `judge`",
        lambda c: c["test"].startswith("step/read-") and c["outcome"] == "fail",
        "The solid is given out with an edge up to 6e-4 mm off its face, or a vertex off the end "
        "of its edge. The reader checks with the width of the worst gap and is content, but the "
        "kernel's `check` at 1e-7 is not, and an edge has no tolerance of its own that could say "
        "so. Cutting the two surfaces again would put the edge on both. The gaps are in the files: "
        "OpenCASCADE finds them 4e-6 to 7e-6 mm wide in the free-form wall of the suite too.",
        "",
    ),
    (
        "crates/heartwood-step/src/solid.rs",
        "`finish`",
        lambda c: "contradict each other" in c["reason"],
        "A face whose loops and normal do not fit. I did not find out whether the file or the "
        "reader is wrong.",
        "",
    ),
]


def num(x):
    return repr(float(x)).removesuffix(".0")


def size(a):
    """The numbers of a shape without its place, which plays no part in these faults."""
    if not a:
        return ""
    kind = a.get("kind", "")
    if kind in ("extrude", "revolve"):
        loops = []
        for loop in a["profile"]:
            if len(loop) == 1 and "arc" in loop[0]:
                x = loop[0]["arc"]
                loops.append(f"circle of radius {num(x['radius'])} about ({num(x['center'][0])}, {num(x['center'][1])})")
            elif all("line" in s for s in loop):
                p = [s["line"][0] for s in loop]
                loops.append(f"square from ({num(p[0][0])}, {num(p[0][1])}) to ({num(p[2][0])}, {num(p[2][1])})")
            else:
                arc = next(s["arc"] for s in loop if "arc" in s)
                loops.append(f"sector of radius {num(arc['radius'])}, half angle {num(arc['sweep'])}")
        by = f"{num(a['height'])} high" if kind == "extrude" else f"turned by {num(a['angle'])}"
        return ", ".join(loops) + ", " + by
    text = kind
    for k, v in a.items():
        if isinstance(v, (int, float)):
            text += f", {k} {num(v)}"
        elif k == "size":
            text += " of " + " by ".join(map(num, v))
    return text


def given(c):
    if "file" in c:
        return f"`{c['file']}`"
    if c["id"].startswith("fixture-slab-read"):
        return "`slab-with-spline-top.stp` of the suite"
    if "apex" in c["test"]:
        a, b = c["a"], c["b"]
        lean = math.acos(max(-1.0, min(1.0, sum(x * y for x, y in zip(a["frame"]["z"], b["frame"]["z"])))))
        half = [next(s["arc"]["sweep"] for s in x["profile"][0] if "arc" in s) for x in (a, b)]
        return f"half angles {half[0]:.6g} and {half[1]:.6g}, lean {lean:.6g}, apex at {a['frame']['origin']}"
    if "rods" in c["id"]:
        return f"{size(c['a'])}; {size(c['b'])}"
    return "" if c["test"] == "step/read-tessellated-ap242" else size(c.get("a"))


def main():
    with open(HERE / "results" / "heartwood.json", encoding="utf-8") as f:
        run = json.load(f)
    left = list(run["not_passed"])
    parts = []
    for file, where, fits, why, small in CAUSES:
        cases = [c for c in left if fits(c)]
        left = [c for c in left if c not in cases]
        if cases:
            parts.append((file, where, why, small, cases))
    out = [
        "# What does not pass the suite, by the file at fault",
        "",
        f"`faults.py` writes this list from `results/heartwood.json`. There are {len(run['not_passed'])} cases.",
        "The whole input of each one, with its place in space, is in that file under its id.",
        "",
        "| File | Cases | Outcome |",
        "|---|---|---|",
    ]
    files = {}
    for file, *_, cases in parts:
        files.setdefault(file, []).extend(cases)
    kinds = {"fail": "wrong or unsound", "refused": "refused", "crash": "panic", "timeout": "too slow"}
    for file, cases in files.items():
        said = [f"{sum(c['outcome'] == k for c in cases)} {v}" for k, v in kinds.items() if any(c["outcome"] == k for c in cases)]
        out.append(f"| `{file}` | {len(cases)} | {', '.join(said)} |")
    last = None
    for file, where, why, small, cases in parts:
        if file != last:
            out += ["", f"## {file}"]
            last = file
        n = len(cases)
        out += ["", f"### {where[:1].upper() + where[1:] if where[0] != '`' else where} ({n} case{'s' * (n > 1)})", "", why]
        if small:
            out += ["", f"Smallest input: {small}"]
        out.append("")
        for c in cases:
            what = given(c)
            # The panics are many and differ in nothing but the shape.
            said = "" if c["outcome"] == "crash" or "TESSELLATED" in c["reason"] else re.sub(r"\s+", " ", c["reason"])
            out.append(f"* `{c['id']}`" + (f": {what}" if what else "") + (f". Says: {said}" if said else ""))
    if left:
        out += ["", "## Not looked into", ""] + [f"* `{c['id']}` ({c['test']}): {c['reason']}" for c in left]
    (HERE / "faults.md").write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(run['not_passed'])} cases, {len(left)} without a cause")


if __name__ == "__main__":
    main()
