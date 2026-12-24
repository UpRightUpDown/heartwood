"""Where the files come from, and how a part of a set is downloaded.

Every file is data of a stranger. Each download goes into a new, empty directory, and nothing runs
from inside it. Only the files that a run uses are downloaded, once for each run.

    abc/0/3        block 3 of chunk 0 of the ABC data set
    kicad          the KiCad library of 3D models
    freecad        the parts library of FreeCAD
"""
import hashlib, os, re, subprocess, urllib.request
from pathlib import Path

AGENT = {"User-Agent": "heartwood-test"}

# The archive of New York University, which holds the data set, was closed for maintenance when this
# was written. This copy has the first three chunks. Each was downloaded once as a whole, and its MD5
# is the one that the authors publish in https://deep-geometry.github.io/abc-dataset/data/md5.yml.
ABC = "https://www.modelscope.cn/datasets/Mask2X/abc_dataset/resolve/master/step/abc_{:04}_step_v00.7z"
# The first 32 bytes of the archives that had the right MD5. They hold the length and a checksum of
# the index at the end, and the index has a checksum of every file. So a run that downloads one block
# still knows that it got the files of the data set.
START = {
    0: "377abcaf271c0004774fe7b5127d045f0000000028000000000000007492a5dc",
    1: "377abcaf271c00043528b5d0cf3290580000000028000000000000003719c615",
    2: "377abcaf271c0004750e685bd62cd92e000000002800000000000000b90888d0",
}
GIT = {
    "kicad": ("https://gitlab.com/kicad/libraries/kicad-packages3D.git", "4a6e8abdfbf6755da658a166776997053f93cb63"),
    "freecad": ("https://github.com/FreeCAD/FreeCAD-library.git", "abe9eaf5243196137c68b25dda740b30dae6a423"),
}


def order(name):
    """Mixes the files, always in the same way. Neighbours often come from one document."""
    return hashlib.sha256(name.encode()).hexdigest()


def part(url, first, last, to):
    """Writes the bytes from `first` to `last` of a file into the same place of `to`."""
    q = urllib.request.Request(url, headers={**AGENT, "Range": f"bytes={first}-{last}"})
    with urllib.request.urlopen(q, timeout=120) as r:
        if r.status != 206: raise RuntimeError(f"the server answers {r.status} to a request for a part")
        with open(to, "r+b") as f:
            f.seek(first)
            while data := r.read(1 << 20): f.write(data)
            if f.tell() != last + 1: raise RuntimeError("the download ended early")


def size_of(url):
    q = urllib.request.Request(url, headers={**AGENT, "Range": "bytes=0-31"})
    with urllib.request.urlopen(q, timeout=120) as r:
        return int(r.headers["Content-Range"].split("/")[1]), r.read()


def abc(chunk, block, first, count, into):
    url = ABC.format(chunk)
    size, start = size_of(url)
    if start.hex() != START[chunk]: raise RuntimeError("this is not the archive that was checked")
    # A file with holes: only the index and one block are there, each in its place.
    archive = into / "archive.7z"
    with open(archive, "wb") as f: f.truncate(size); f.write(start)
    part(url, size - (1 << 20), size - 1, archive)
    listing = subprocess.run(["7z", "l", "-slt", str(archive)], check=True, capture_output=True, text=True).stdout
    files, packed = {}, {}
    for entry in listing.split("----------\n", 1)[1].split("\n\n"):
        e = dict(l.split(" = ", 1) for l in entry.splitlines() if " = " in l)
        if not e.get("Block"): continue
        files.setdefault(int(e["Block"]), []).append(e["Path"])
        if e.get("Packed Size"): packed[int(e["Block"])] = int(e["Packed Size"])
    names = sorted(files[block], key=order)
    print(f"abc chunk {chunk} has {len(files)} blocks, and block {block} has {len(names)} files", flush=True)
    names = names[first:first + count]
    before = 32 + sum(packed[b] for b in range(block))
    part(url, before, before + packed[block] - 1, archive)
    wanted = into / "wanted.txt"
    wanted.write_text("\n".join(names))
    subprocess.run(["7z", "e", "-y", "-bso0", "-bsp0", f"-o{into / 'files'}", str(archive), f"@{wanted}"], check=True)
    archive.unlink()
    return [(Path(n).name.split("_")[0], into / "files" / Path(n).name) for n in names]


def git(name, first, count, into):
    url, commit = GIT[name]
    d = into / "files"
    run = lambda *a, **k: subprocess.run(["git", "-C", str(d), "-c", "core.hooksPath=/dev/null", *a], check=True, **k)
    d.mkdir()
    run("init", "-q")
    run("remote", "add", "origin", url)
    run("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
    names = run("ls-tree", "-r", "-z", "--name-only", commit, capture_output=True).stdout.decode().split("\0")
    names = sorted((n for n in names if re.search(r"\.(step|stp)$", n, re.I)), key=order)
    print(f"{name} has {len(names)} files", flush=True)
    names = names[first:first + count]
    out = []
    for i, n in enumerate(names):
        # The file is written under a number, so no name of a stranger becomes a path here.
        out.append((n, d / f"{i}.step"))
    wanted = into / "wanted.txt"
    wanted.write_bytes(b"\0".join(n.encode() for n in names))
    # One request brings all contents.
    blobs = run("ls-tree", "-r", "-z", commit, capture_output=True).stdout.decode().split("\0")
    ids = {b.split("\t", 1)[1]: b.split()[2] for b in blobs if b}
    run("fetch", "-q", "--no-tags", "--filter=blob:none", "--stdin", "origin", input="\n".join(ids[n] for n in names).encode())
    for n, path in out:
        with open(path, "wb") as f: run("cat-file", "blob", ids[n], stdout=f)
    return out


def fetch(source, first, count, into):
    """Downloads some files of a set. Returns a name and a path for each."""
    into = Path(into)
    if any(into.iterdir()): raise RuntimeError("the directory is not empty")
    if source.startswith("abc/"):
        _, chunk, block = source.split("/")
        return abc(int(chunk), int(block), first, count, into)
    return git(source, first, count, into)
