"""Says for each step on each solid whether it was right, from the numbers that both kernels gave.

Every rule compares things that are measured in different ways: a volume with that of the other kernel
and with that of the triangles, two halves with the whole, the area of a cut with the lines in which the
plane crosses the triangles. A verdict has a word and a cause:

    right     the numbers agree
    refused   the kernel returned an error, which is its right, but no result
    wrong     it returned a result, and the result does not fit
    panic, late, died
    unclear   the kernels differ, and the third way does not tell who is right
"""
import re

STEPS = ["read", "check", "audit", "mass", "mesh", "fine", "save", "step", "turn", "section", "distance", "halves",
         "join", "drill", "slide", "shift"]
# How far two volumes may differ: a millionth, and a strip along the whole surface that is as thick as
# the edges are off their faces, but at least a nanometre.
PART, SKIN = 1e-6, 1e-6
GAP = "the boundary has a gap"
KNOWN = "[the reader says how far the edges are off]"


# Which kinds of faces an error is about. `real.rs` adds this at the end of the text.
KINDS = re.compile(r" \[([a-z -]+)\]| \((\w+ between [a-z -]+)\)")


def cause(text):
    """The text of an error without the numbers and the kinds of faces in it."""
    # The same words for two causes. In this one a curve that lies in both faces ends inside them.
    text = text.replace(" [no pair of surfaces]", ", although each pair of surfaces alone is no problem")
    text = KINDS.sub("", text)
    text = re.sub(r"\(-?[\d.e+-]+(, -?[\d.e+-]+)+\)", "(..)", text)
    return re.sub(r"-?\d+(\.\d+)?(e[+-]?\d+)?", "N", text)


def words(l):
    """All that a kernel said about a step, with the numbers."""
    of = l.get("of") or []
    of = of if isinstance(of, list) else [of]
    said = [l.get(k) for k in ("panic", "refused", "said", "look_panic")] + [x.get(k) for x in of for k in ("check", "audit")]
    return " | ".join([s for s in said if s] + list(l.get("warnings") or [])[:1] * ("solids" in l and l["solids"] != 1))


class Kernel:
    """What one kernel said about one file."""
    def __init__(self, lines, ours):
        self.ours = ours
        self.steps = {l["step"]: l for l in lines if "step" in l}
        self.solids = {l["solid"]: l for l in lines if "solid" in l}
        self.pairs = dict(next((l["match"] for l in lines if "match" in l), []))
    def get(self, i, name): return self.steps.get(f"{i}/{name}")


def broke(l):
    """The verdict on a step that has no result."""
    if "tool" in l: return "tool", l["tool"]
    if "panic" in l: return "panic", cause(l["panic"])
    if "late" in l: return "late", "it did not end in time"
    if "died" in l or l.get("look") == "died":
        said = l.get("said", "")
        return "died", "memory" if "memory" in said or "bad_alloc" in said.lower() else cause(said) or f"signal {l.get('code')}"
    if "refused" in l: return "refused", cause(l["refused"])
    if l.get("look") == "late": return "unclear", "the result was not measured in time"
    if "look_panic" in l: return "panic", "while the result was measured: " + cause(l["look_panic"])
    return None


class Solid:
    """The truth about one solid, as far as it is known, and the rules."""
    def __init__(self, i, volume, area, off, box, loose=False):
        # `loose` is a solid whose edges the reader says are off its faces, and whose boundary therefore has
        # gaps. The auditor finds them again in every result.
        self.i, self.v, self.a, self.off, self.loose = i, volume, area, off, loose
        # A solid without an end has no numbers in its box. `check` refuses it.
        sides = [b - a for a, b in zip(*box) if a is not None and b is not None] or [0.0]
        self.size = sum(x * x for x in sides) ** 0.5
        self.long = max(sides) or 1.0
    def room(self, part=PART): return part * abs(self.v) + self.a * (SKIN + self.off)

    def body(self, of, part=PART):
        """What the judges of a kernel said about a body that an operation made."""
        if "check" in of: return "wrong", "check of the result: " + cause(of["check"])
        if "audit" in of and not (self.loose and GAP in of["audit"]): return "wrong", "audit of the result: " + cause(of["audit"])
        if of["volume"] < -self.room(): return "wrong", "the volume of the result is negative"
        return None

    def same(self, of):
        bad = self.body(of)
        if bad: return bad
        if abs(of["volume"] - self.v) > self.room(): return "wrong", "the volume is another"
        if abs(of["area"] - self.a) > 1e-5 * self.a + 40 * self.size * self.off: return "wrong", "the area is another"
        return "right", ""

    def mesh(self, l):
        if l.get("closed") is False: return "wrong", "the mesh is open"
        if abs(l["volume"] - self.v) > 1.5 * l["chord"] * self.a + self.room(): return "wrong", "the volume of the mesh is another"
        if l["bad"]: return "wrong", "the mesh has faces that cross themselves, and says so"
        return "right", ""
    fine = mesh

    def save(self, l):
        if not l["same"]: return "wrong", "saving again gives other bytes"
        return self.same(l["of"])
    def step(self, l):
        if l["solids"] != 1:
            w = l.get("warnings") or ["nothing was said"]
            return "refused" if w[0].startswith("solid") else "wrong", cause(w[0])
        return self.same(l["of"])
    def turn(self, l): return self.same(l["of"])
    def join(self, l): return self.same(l["of"])

    def halves(self, l):
        one, two = l["of"]
        for of in (one, two):
            bad = self.body(of)
            if bad: return bad
        if abs(one["volume"] + two["volume"] - self.v) > self.room(): return "wrong", "the two parts do not add up to the solid"
        return "right", ""
    drill = slide = shift = halves


def facts(record):
    """The solids of a file with what is known about them, and one (kernel, solid, step, verdict, cause) for
    each step. `solid` is None for the file as a whole."""
    out = []
    ours, theirs = Kernel(record["ours"], True), Kernel(record["theirs"], False)
    file = record["file"]
    add = lambda who, i, step, verdict, why="", **more: out.append(dict(who=who, solid=i, step=step, verdict=verdict, why=why, **more))

    # Reading. The text itself says how many solids there should be.
    due = file["solids"] + file["facets"]
    for who, k in (("ours", ours), ("theirs", theirs)):
        l = k.steps.get("read")
        if l is None: continue
        # The first runs asked OpenCASCADE for a second solid in files from which we read none.
        if "IndexError" in l.get("said", ""): continue
        bad = broke(l)
        if bad: add(who, None, "read", *bad); continue
        got = l["solids"]
        if who == "ours":
            left = [m for _, m in l["warnings"] if re.match(r"solid #\d+ was left out", m)]
            # Sheets that enclose nothing are no solids, and are left out with the same words.
            kinds = file.get("left")
            if kinds is None: left = sorted(left, key=lambda m: "do not close" in m)[:max(0, due - got)]
            else: left = [m for m in left if kinds.get(re.search(r"#(\d+)", m)[1], "") not in ("SHELL_BASED_SURFACE_MODEL", "OPEN_SHELL", "CLOSED_SHELL")]
            for m in left: add(who, None, "read", "refused", cause(re.sub(r"^solid #\d+ was left out: ", "", m)), text=m)
            for kind, m in l["warnings"]:
                if m not in left: add(who, None, "warning", "note", cause(m), text=m)
            due -= len(left)
        # A verdict for each solid that is written in the file.
        if got and due: add(who, None, "read", "right", count=min(got, due))
        if got < due:
            # The first runs kept only 20 warnings of each file.
            if l.get("warned", 0) > len(l.get("warnings") or []): how = "refused", "left out for a reason that was not kept"
            else: how = "wrong", "fewer solids than the file has, and nothing is said"
            add(who, None, "read", *how, count=due - got, numbers=[got, due])
        due = file["solids"] + file["facets"]

    for i, s in ours.solids.items():
        m = ours.get(i, "mass")
        if m is None: continue
        bad = broke(m)
        if bad: add("ours", i, "mass", *bad); continue
        j = theirs.pairs.get(i)
        t = theirs.steps.get(f"{j}/mass") if j is not None else None
        if t and "volume" not in t: t = None
        exact = theirs.get(i, "exact")
        w = exact["volume"] if exact and "volume" in exact else t and t.get("volume")
        loose = s["off"] > 1e-6 and GAP in ((ours.get(i, "audit") or {}).get("refused") or "")
        us = Solid(i, m["volume"], m["area"], s["off"], s["box"], loose)

        for name in ("check", "audit"):
            l = ours.get(i, name)
            if not l: continue
            verdict, why = broke(l) or ("right", "")
            # An edge that is off its faces leaves a gap. The reader may know that the file is not exact.
            if verdict == "refused": why += " " + KNOWN if s["off"] > 1e-6 else " [the reader says nothing]"
            add("ours", i, name, verdict, why, text=words(l) + f" [off {s['off']:.1e}]")
        if t:
            valid = theirs.steps.get(f"{j}/check", {}).get("valid")
            if valid is not None: add("theirs", i, "check", "right" if valid else "wrong", "" if valid else "BRepCheck_Analyzer finds it invalid")

        # The volume. The triangles of both kernels are the third way.
        if t is None:
            read = theirs.steps.get("read", {})
            if "solids" not in read: why = "OpenCASCADE did not read the file"
            elif not file["solids"] + file["facets"]: why = "a closed sheet, which OpenCASCADE does not take for a solid"
            elif not theirs.pairs: why = "OpenCASCADE had no time for this solid"
            else: why = "OpenCASCADE has no such solid"
            add("ours", i, "mass", "unclear", why, numbers=[us.v])
        else:
            gap = abs(us.v - w)
            room = 1e-5 * abs(w) + us.a * (SKIN + us.off) + 2 * m.get("error", 0)
            if gap <= room: add("ours", i, "mass", "right"); add("theirs", i, "mass", "right")
            else:
                # The triangles vote for the volume that they come much closer to.
                votes, n = [], [us.v, w]
                for k in (ours, theirs):
                    has = [l for l in (k.get(i, name) for name in ("mesh", "fine", "tie")) if l and "volume" in l and l.get("closed") is not False and not l["bad"]]
                    if not has: votes.append(None); continue
                    x = has[-1]["volume"]; n.append(x)
                    # Triangles inside a round face fall short, by the chord times the area at most. They can
                    # tell when that is little beside the gap, or when finer ones changed the volume by less.
                    settled = has[-1]["chord"] * us.a < gap / 3 or len(has) > 1 and abs(x - has[-2]["volume"]) < gap / 3
                    if not settled: votes.append(None); continue
                    votes.append("ours" if abs(x - us.v) < gap / 3 else "theirs" if abs(x - w) < gap / 3 else None)
                # A volume is wrong when the triangles of the same kernel speak against it. Triangles that
                # agree with their own kernel say little, because both may read the file differently.
                if votes[0] == "theirs" and votes[1] != "ours": add("ours", i, "mass", "wrong", "the volume", numbers=n); add("theirs", i, "mass", "right")
                elif votes[1] == "ours" and votes[0] != "theirs": add("ours", i, "mass", "right"); add("theirs", i, "mass", "wrong", "the volume", numbers=n)
                else:
                    own = (votes[0] == "ours") + (votes[1] == "theirs")
                    why = "the triangles of each kernel agree with their own" if own == 2 else "only the triangles of one kernel tell, and they agree with their own" if own else "the triangles do not tell" if len(n) > 2 else "there are no triangles of this solid"
                    why = "the volumes differ, and " + why
                    add("ours", i, "mass", "unclear", why, numbers=n); add("theirs", i, "mass", "unclear", "", numbers=n)

        for who, k in (("ours", ours), ("theirs", theirs)):
            # OpenCASCADE measures its results with its plain integral, so they are compared with that.
            solid = us if who == "ours" or t is None else Solid(i, t["volume"], t["area"], s["off"], s["box"])
            for name in STEPS[4:]:
                l = k.get(i, name)
                if l is None: continue
                bad = broke(l)
                if bad: add(who, i, name, *bad, s=l.get("s"), text=words(l)); continue
                if name == "section": verdict = cut(solid, ours.get(i, name), theirs.get(i, name), who)
                elif name == "distance": verdict = apart(solid, ours.get(i, name), theirs.get(i, name), who)
                else: verdict = getattr(solid, name)(l)
                more = dict(numbers=numbers(solid, l), text=words(l)) if verdict[0] not in ("right",) else {}
                add(who, i, name, *verdict, s=l.get("s"), **more)
    return out


def numbers(solid, l):
    of = l.get("of")
    if isinstance(of, list): return [solid.v, *(x["volume"] for x in of)]
    if of: return [solid.v, of["volume"], solid.a, of["area"]]
    return [solid.v] + [l[k] for k in ("volume", "area", "dist", "slices", "bad") if k in l]


def cut(solid, a, b, who):
    """The area of a section, beside that of the other kernel and that of the triangles."""
    mine, other = (a, b) if who == "ours" else (b, a)
    x = mine["area"]
    near = lambda y, r: abs(x - y) <= r
    # The border of the section is about as long as the surface divided by the length of the solid.
    border = 4 * solid.a / solid.long
    if other and "area" in other and near(other["area"], 1e-5 * abs(x) + border * (SKIN + solid.off)): return "right", ""
    slices = a and a.get("slices")
    if slices:
        lo, hi = min(slices), max(slices)
        r = 1e-4 * solid.size * border + 1e-9
        if lo - r <= x <= hi + r: return "right", ""
        return "wrong", "the area of the section"
    return "unclear", "the area of the section differs, and there are no triangles"


def apart(solid, a, b, who):
    mine, other = (a, b) if who == "ours" else (b, a)
    room = 1e-6 * solid.size + 2 * solid.off + 1e-7
    # The copy lies so far beside the solid that this much is free between their boxes.
    free = 0.05 * solid.size - room
    if mine["dist"] < free: return "wrong", "the distance is smaller than the gap between the boxes"
    if not other or "dist" not in other or other["dist"] < free: return "unclear", "the other kernel has no distance"
    # Both kernels name two points, so the smaller distance is one that exists. But a point on
    # an edge may lie off the surface, as far as the reader accepts it.
    if mine["dist"] > other["dist"] + room + 0.01: return "wrong", "there is a smaller distance"
    if mine["dist"] > other["dist"] + room: return "unclear", "the other distance is smaller by less than edges may lie off their faces"
    return "right", ""
