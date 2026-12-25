"""Plays the final run with invented kernels, whose true ratios are known. Takes a few seconds.

    python test_final.py
"""
import json, math, os, random, subprocess, sys, tempfile, time
import final
from final import GOAL, LOOKS, OURS, Book, Estimate, Run, summary, verdict

NOISE = random.Random(7)
final.say = lambda text: None

def noise():
    """A run is longer than it has to be: often a little, and now and then a lot."""
    return 1 + 0.02 * abs(NOISE.gauss(0, 1)) + (0.5 * NOISE.random() if NOISE.random() < 0.05 else 0)

def test_the_bounds():
    # The chance that the bound lies on the wrong side, counted out for a few numbers of rounds.
    assert [final.cut(n) for n in LOOKS] == [0, 1, 3, 6, 11], [final.cut(n) for n in LOOKS]

def test_how_often_a_verdict_is_wrong():
    """A rival just below the goal must not look like one above it, however often we look, and the other way round."""
    def play(true):
        ratios = []
        while len(ratios) < LOOKS[-1]:
            ratios.append(true * noise() / noise())
            e = {"rival": Estimate(ratios, true, "time")}
            if not final.wants_more(e): break
        return verdict(e)
    many = 3000
    for true, wrong in ((GOAL * 0.999, "reached"), (GOAL * 1.001, "missed")):
        share = sum(play(true) == wrong for _ in range(many)) / many
        assert share <= 0.03, (true, share)
    # Where the distance is clear, the verdict comes.
    for true, right in ((GOAL * 0.9, "missed"), (GOAL * 1.1, "reached")):
        share = sum(play(true) == right for _ in range(300)) / 300
        assert share >= 0.99, (true, share)

class Still:
    """A computer whose others are loud in some of the runs."""
    def __init__(self, loud=0.0): self.loud, self.waits = loud, 0
    def mark(self): return 0, 0, time.perf_counter()
    def others(self, since): return 0.0, NOISE.random() < self.loud
    def quiet(self): return True
    def wait(self): self.waits += 1

MS = {OURS: 1.0, "near": 1.2, "level": 1.5, "ahead": 2.0, "far": 6.0, "farther": 40.0, "wrong": 0.1, "without": 1.0}
CASES = {"A": ["near", "farther"], "B": ["ahead", "far", "wrong"], "C": ["level"], "D": ["farther"], "E": []}

class Play:
    """Invented kernels, a book in a folder that goes away, and a count of the processes."""
    def __init__(self, folder):
        self.path, self.asked, self.stop = os.path.join(folder, "book.jsonl"), [], math.inf
        self.table = {n: dict(title=n, licence="", modes=[[1, ""], [1, "slowly"], [0, ""]]) for n in MS}
        self.cases = {c: dict(name=c, make=[], before=[], timed=[["cut", 0, 1]], tol=1e-9, volume=8.0, print="1") for c in CASES}
        self.prints = dict.fromkeys(MS, "1")
    def ask(self, k, mode, part, case, limit):
        n = k["title"]
        if len(self.asked) >= self.stop: raise KeyboardInterrupt
        self.asked.append((n, case, part))
        if n != OURS and n not in CASES[case]: return dict(unsupported=True)
        ms = MS[n] * noise() * (3 if mode[1] else 1)
        if part == "memory": return dict(peak_bytes=int(1e7 * MS[n]), kept_bytes=int(1e4 * MS[n]), held=100, alone_bytes=int(1e5 * MS[n]))
        return dict(tolerance=1e-9, n=5, cpu_ms=[ms, ms], wall_ms=[ms / (1 if mode[0] else 2), ms], volume=9.0 if n == "wrong" else 8.0)
    def run(self, loud=0.0):
        book = Book(self.path, self.prints, self.cases)
        book.add(dict(computer="none", heartwood="none", rehearsal=False, at=0))
        try: Run(book, self.table, self.cases, Still(loud), self.ask, seed=1).everything()
        except KeyboardInterrupt: pass
        return summary(Book(self.path, self.prints, self.cases), self.table)

def judge(s):
    for measure, d in s["measures"].items():
        rows = d["cases"]
        assert rows["A"]["verdict"] == "missed" and rows["A"]["best"] == "near", (measure, rows["A"])
        assert rows["B"]["verdict"] == "reached" and rows["B"]["best"] == "ahead", (measure, rows["B"])
        assert "wrong" not in rows["B"]["rivals"]
        assert rows["D"]["verdict"] == "reached" and rows["E"]["verdict"] == "alone"
        for case, true in (("A", 1.2), ("B", 2.0), ("D", 40)):
            low, high = rows[case]["between"]
            assert low <= true * 1.02 and high >= true * 0.98 and high / low < 1.11, (measure, case, low, high)

def test_a_whole_run(folder):
    play = Play(folder)
    s = play.run(loud=0.1)
    judge(s)
    level = s["measures"]["cpu"]["cases"]["C"]
    assert level["verdict"] == "open" or level["rounds"] >= LOOKS[0], level
    # Whoever is far away is looked at once and no more, and what cannot be done is asked once in each way.
    count = lambda n, case, part: play.asked.count((n, case, part))
    assert count("farther", "A", "time") <= 3 * 2, count("farther", "A", "time")
    assert count("without", "A", "time") <= 3 * 2

def test_stops_and_goes_on(folder):
    """Stopped again and again, also in the middle of a line, it comes to the same verdicts with hardly more work."""
    whole = Play(os.path.join(folder, "whole")); os.makedirs(os.path.dirname(whole.path))
    judge(whole.run())
    parts = Play(os.path.join(folder, "parts")); os.makedirs(os.path.dirname(parts.path))
    for _ in range(100):
        parts.stop = len(parts.asked) + 97
        s = parts.run()
        if len(parts.asked) < parts.stop: break
        with open(parts.path, "ab") as f: f.write(b'{"round":"1","kern')
    judge(s)
    assert len(parts.asked) < 1.6 * len(whole.asked), (len(parts.asked), len(whole.asked))

def test_a_new_heartwood(folder):
    """The first look at the others stays valid when only Heartwood is new, and its own old rows do not count."""
    play = Play(folder)
    play.run()
    play.asked, play.prints = [], dict(play.prints, **{OURS: "2"})
    MS[OURS] = 0.5
    try: s = play.run()
    finally: MS[OURS] = 1.0
    row = s["measures"]["cpu"]["cases"]["A"]
    assert row["verdict"] == "reached" and 2.2 < row["ratio"] < 2.6, row
    assert not any(n == "without" for n, _, _ in play.asked)

def test_the_clock_of_the_computer():
    """What a program that has ended used is counted as ours, also when it had a child."""
    burn = "import time\nt = time.process_time()\nwhile time.process_time() < t + 0.5: pass\n"
    before = final.own()
    subprocess.run([sys.executable, "-c", burn + f"import subprocess, sys; subprocess.run([sys.executable, '-c', {burn!r}])"], check=True)
    assert 0.9 < final.own() - before < 5, final.own() - before

if __name__ == "__main__":
    for name, test in list(globals().items()):
        if not name.startswith("test_"): continue
        begin = time.perf_counter()
        if "folder" in test.__code__.co_varnames[:1]:
            with tempfile.TemporaryDirectory() as folder: test(folder)
        else: test()
        print(f"{name}: right, {time.perf_counter() - begin:.1f} s")
