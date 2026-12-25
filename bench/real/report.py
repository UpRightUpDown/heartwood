"""Puts the results of many runs together: a table of all steps, and what goes wrong, by cause.

    python bench/real/report.py target/remote/1224-*/run-*.txt
    python bench/real/report.py --causes LOGS                       the causes, over all steps
    python bench/real/report.py --cause "the mesh is open" LOGS     the solids behind a cause
    python bench/real/report.py --file NAME LOGS                    all that is known about one file
"""
import argparse, base64, collections, glob, json, re, statistics, sys, zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import judge


def records(logs):
    out = {}
    for log in logs:
        for path in glob.glob(log) or [log]:
            with open(path, encoding="utf-8", errors="replace") as f:
                for line in f:
                    if line.startswith("R "):
                        r = json.loads(zlib.decompress(base64.b64decode(line[2:])))
                        # A file that ran twice counts once, with its last results.
                        set_ = r["source"].split("/")[0]
                        out[set_, r["name"].split("_")[0] if set_ == "abc" else r["name"]] = r
    return list(out.values())


def document(name):
    """The files of one document, or of one directory, are often the same part in many sizes."""
    return name.rpartition("/")[0] or name.partition("_")[2] or name


def share(c):
    """The part that was right, of those where it is known."""
    n = sum(c.values()) - c["unclear"]
    return f"{100 * c['right'] / n:.1f}%" if n else ""


def ms(s): return f"{1e3 * s:.3g}" if s < 1 else f"{1e3 * s:,.0f}"


# Steps that spend their time in the same part of the kernel.
PARTS = {"fine": "mesh", "halves": "a boolean", "join": "a boolean", "drill": "a boolean", "slide": "a boolean", "shift": "a boolean"}


def causes(groups, most):
    """The same cause in all steps counts once."""
    whole = collections.defaultdict(list)
    for (step, verdict, why, sound), found in groups:
        if step == "warning" or not sound: continue
        why = re.sub(r"^(subtract|union|intersect|the plane could not cut the solid|check of the result|audit of the result): ", "", why)
        if verdict in ("late", "died"): why += f" ({PARTS.get(step, step)})"
        whole[verdict == "unclear", why] += [(r, f, step) for r, f in found]
    print("\nThe causes, by the number of files with a solid that they hit in any step\n")
    files = lambda found: {(r["source"], r["name"]) for r, _, _ in found}
    for (unclear, why), found in sorted(whole.items(), key=lambda g: (g[0][0], -len(files(g[1])))):
        names = {n for _, n in files(found)}
        steps = collections.Counter(s for _, _, s in found).most_common()
        kinds = collections.Counter(a or b for _, f, _ in found for a, b in set(judge.KINDS.findall(f.get("text", "")))).most_common(6)
        print(f"{len(names):5} files {len({document(n) for n in names}):5} documents {len({(r['name'], f['solid']) for r, f, _ in found}):5} solids  {'(unclear) ' if unclear else ''}{why}")
        print("          in " + ", ".join(f"{s} {n}" for s, n in steps) + ("; about " + ", ".join(f"{k} {n}" for k, n in kinds) if kinds else ""))
        seen = list(dict.fromkeys(f"{r['source']} {r['name'].rpartition('/')[2]}" for r, f, _ in sorted(found, key=lambda x: x[0]["file"]["faces"])))
        for n in seen[:most]: print(f"          {n}")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    a = argparse.ArgumentParser()
    a.add_argument("logs", nargs="+"); a.add_argument("--cause"); a.add_argument("--step"); a.add_argument("--file"); a.add_argument("--most", type=int, default=2)
    a.add_argument("--all", action="store_true", help="also what goes wrong with solids that were not sound when they were read")
    a.add_argument("--rows", type=int, default=60); a.add_argument("--causes", action="store_true", help="put the steps together, and name the smallest files")
    a = a.parse_args()
    all_ = records(a.logs)
    if a.file:
        for r in all_:
            if a.file in r["name"]:
                print(json.dumps(r["file"]))
                for who in ("ours", "theirs"):
                    for l in r[who]: print(who, json.dumps(l))
                for f in judge.facts(r): print({k: v for k, v in f.items() if v not in ("", None)})
        return
    broken = [r for r in all_ if "broken" in r]
    fine = [r for r in all_ if "broken" not in r]
    print(f"{len(all_)} files, {len(broken)} of them broke the tool itself")
    for r in broken[:5]: print("  ", r["name"], r["broken"][:300])
    empty = [r for r in fine if not r["file"]["solids"] + r["file"]["facets"]]
    print(f"{len(empty)} files hold no solid: {collections.Counter(('sheets' if r['file']['sheets'] else 'tessellated' if r['file']['tessellated'] else 'nothing') for r in empty)}")
    print("programs:", collections.Counter(r["file"]["program"] for r in fine).most_common(12))

    tally = {w: collections.defaultdict(collections.Counter) for w in ("ours", "theirs")}
    groups = collections.defaultdict(list)
    times = collections.defaultdict(list)
    solids = good = loose = 0
    due = sum(r["file"]["solids"] + r["file"]["facets"] for r in fine)
    for r in fine:
        facts = judge.facts(r)
        # A solid that is not sound to begin with does not count for the later steps.
        starts = {i: True for i in (l["solid"] for l in r["ours"] if "solid" in l)}
        for f in facts:
            if f["who"] != "ours" or f["solid"] is None or f["verdict"] == "right": continue
            # Gaps that the reader knows of are no fault of the solid.
            known = f["step"] == "audit" and f["why"].startswith(judge.GAP) and f["why"].endswith(judge.KNOWN)
            loose += known
            if f["step"] in ("check", "audit") and not known or f["step"] == "mass" and f["verdict"] != "unclear": starts[f["solid"]] = False
        # The same rule for the other kernel.
        bad = {f["solid"] for f in facts if f["who"] == "theirs" and f["step"] in ("check", "mass") and f["verdict"] == "wrong"}
        solids += len(starts); good += sum(starts.values())
        for f in facts:
            sound = f["solid"] is None or starts.get(f["solid"], True) or f["step"] in ("check", "audit", "mass")
            if f["step"] != "warning" and (sound if f["who"] == "ours" else f["step"] in ("check", "mass") or f["solid"] not in bad): tally[f["who"]][f["step"]][f["verdict"]] += f.get("count", 1)
            if f["who"] == "ours" and f["verdict"] != "right":
                groups[f["step"], f["verdict"], f["why"], sound].append((r, f))
        one = {l["step"]: l for l in r["ours"] if "step" in l}; two = {l["step"]: l for l in r["theirs"] if "step" in l}
        pairs = dict(next((l["match"] for l in r["theirs"] if "match" in l), []))
        for key, l in one.items():
            i, _, name = key.partition("/")
            other = two.get(f"{pairs.get(int(i))}/{name}" if name in ("mass", "check") else key) if name else two.get("read")
            if other and "s" in l and "s" in other and not judge.broke(l) and not judge.broke(other):
                times[name or "read"].append((l["s"], other["s"], r["name"]))
    print(f"\n{due} solids are written in the files, {solids} were read, {good} of them are sound, {loose} have gaps that the reader knows of\n")

    tools = collections.Counter(judge.broke(l)[1] for r in fine for w in ("ours", "theirs") for l in r[w] if "tool" in l)
    for text, n in tools.most_common(): print(f"MISTAKE OF THIS TOOL, {n} times: {text}")
    words = ["right", "refused", "wrong", "panic", "late", "died", "unclear"]
    print("| step | tried | " + " | ".join(words) + " | right | OpenCASCADE right | ms | OpenCASCADE ms | slowest ms | OpenCASCADE slowest ms |")
    print("|---" * (len(words) + 8) + "|")
    for step in judge.STEPS:
        c, o = tally["ours"][step], tally["theirs"][step]
        n = sum(c.values())
        if not n: continue
        t = times.get(step, [])
        med = [ms(statistics.median(x[k] for x in t)) if t else "" for k in (0, 1)]
        top = [ms(max(x[k] for x in t)) if t else "" for k in (0, 1)]
        print(f"| {step} | {n} | " + " | ".join(str(c[w] or "") for w in words) + f" | {share(c)} | {share(o)} | {med[0]} | {med[1]} | {top[0]} | {top[1]} |")

    if not a.causes: print("\nWhat goes wrong, by the number of files\n")
    order = sorted(groups.items(), key=lambda g: (-len({x[0]["name"] for x in g[1]}), g[0]))
    # What an unsound solid does later says little, so it is only counted.
    after = [x for (_, _, _, sound), found in order for x in found if not sound]
    if a.causes: causes(order, a.most); return
    if not a.all: order = [g for g in order if g[0][3]]
    shown = 0
    for (step, verdict, why, sound), found in order:
        if a.cause and a.cause not in why or a.step and a.step != step: continue
        if not a.cause and not a.step and shown >= a.rows: break
        shown += 1
        names = list(dict.fromkeys(x[0]["name"] for x in found))
        print(f"{len(names):5} files {len({document(n) for n in names}):5} documents {len(found):5} solids  {step:8} {verdict:8} {'' if sound else '(the solid was not sound) '}{why}")
        for r, f in found[:a.most]:
            n = " ".join(f"{x:.9g}" if isinstance(x, (int, float)) else str(x) for x in f.get("numbers", []))
            print(f"          {r['source']} {r['name']} solid {f['solid']}  {n}  {f.get('text', '')[:200]}")
    if after: print(f"\n{len(after)} more steps went wrong on {len({(r['name'], f['solid']) for r, f in after})} solids that were not sound when they were read")


if __name__ == "__main__": main()
