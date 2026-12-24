"""Writes the STEP files of C23 with OpenCASCADE and rounds their coordinates. Usage: python make_steps.py

Many programs write 5 or 6 decimals. Then faces, edges and corners no longer meet exactly. The files
stay in the repository, so that every kernel reads the same ones.
"""
import os, re
from common import HERE
from make_cases import rounded_parts
from occt import Occt, quiet

quiet()
os.makedirs(os.path.join(HERE, "steps"), exist_ok=True)
for part, (solids, volume, *_) in rounded_parts().items():
    k = Occt()
    body, *tools = map(k.make, solids)
    for t in tools: body = k.cut(body, t)
    print(part, "off by", k.exact_volume(body) / volume - 1, k.check(body) or "valid")
    path = k.save(body, os.path.join(HERE, "steps", "exact.step"))
    text = open(path).read()
    os.remove(path)
    # The header names the time and the program. Neither belongs into a test file.
    text = re.sub(r"FILE_NAME\(.*?\);", "FILE_NAME('','',(''),(''),'','','');", text, flags=re.S)
    for digits in (5, 6):
        number = lambda m: f"{float(m[0]):.{digits}f}"
        lines = lambda m: m[1] + re.sub(r"-?\d+\.\d*(E[-+]?\d+)?", number, m[2])
        out = re.sub(r"(CARTESIAN_POINT\('[^']*',)(\(.*?\))", lines, text, flags=re.S)
        with open(os.path.join(HERE, "steps", f"{part}-{digits}.step"), "w", newline="\n") as f: f.write(out)
