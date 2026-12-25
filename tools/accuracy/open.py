#!/usr/bin/env python3
"""Makes a copy of the kernel in which everything is public.

The tool measures functions that the kernel keeps to itself. The copy goes into
`open/heartwood`. It differs from the kernel in the word `pub` only, so it
computes the same bits.
"""
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OUT = HERE / "open" / "heartwood"

ITEM = re.compile(r"^(unsafe |const |async )*(fn|struct|enum|trait|mod|const|static|type|use) ")
FIELD = re.compile(r"^    [a-z_][a-z0-9_]*: ")
METHOD = re.compile(r"^    (const )?(fn|const) ")


def opened(text: str) -> str:
    text = re.sub(r"\bpub\((crate|super|self|in [a-z:]+)\)", "pub", text)
    out, block = [], None
    for line in text.split("\n"):
        if line.startswith("impl"):
            block = None if re.search(r"\bfor\b [^<]", line.split("{")[0]) else "impl"
        elif re.match(r"^(pub )?struct .*\{$", line):
            block = "struct"
        elif re.match(r"^(#\[cfg\(test\)\]|mod tests)", line) or line == "}":
            block = None
        if ITEM.match(line):
            if re.match(r"^(pub )?struct .*\(", line):
                line = re.sub(r"\((?!pub)", "(pub ", line, count=1)
            line = "pub " + line
        elif block == "struct" and FIELD.match(line):
            line = "    pub " + line[4:]
        elif block == "impl" and METHOD.match(line):
            line = "    pub " + line[4:]
        out.append(line)
    return "\n".join(out)


def main() -> None:
    shutil.rmtree(OUT, ignore_errors=True)
    source = ROOT / "crates" / "heartwood"
    for path in sorted(source.joinpath("src").rglob("*.rs")):
        to = OUT / path.relative_to(source)
        to.parent.mkdir(parents=True, exist_ok=True)
        to.write_text(opened(path.read_text()))
    manifest = (
        "[package]\n"
        'name = "heartwood"\nversion = "0.1.0"\nedition = "2024"\n\n'
        '[features]\ndefault = ["parallel"]\nparallel = ["dep:rayon"]\n\n'
        '[dependencies]\nlibm = "0.2"\n'
        'smallvec = { version = "1", features = ["const_generics", "union"] }\n'
        'rayon = { version = "1", optional = true }\n'
    )
    OUT.joinpath("Cargo.toml").write_text(manifest)


if __name__ == "__main__":
    main()
