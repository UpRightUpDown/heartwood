"""Drift along chains, with the library that is already built (whole ladder, as a user calls it).
usage: drift.py <planar|curved> <steps> <seed> <turn 0|1> <offset from origin>"""
import sys, random, math, time
import heartwood as hw
kind, n, seed, turn, off = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), float(sys.argv[5])
r = random.Random(seed)
def direction():
    while True:
        v = [r.uniform(-1, 1) for _ in range(3)]
        l = math.sqrt(sum(x * x for x in v))
        if .1 < l < 1: return tuple(x / l for x in v)
def tool():
    p = [r.uniform(0, 10) for _ in range(3)]
    s = 10 * r.uniform(.08, .2)
    k = 0 if kind == 'planar' else r.randrange(4)
    b = [lambda: hw.block(2 * s, 2 * s, 2 * s), lambda: hw.cylinder(.6 * s, 3 * s), lambda: hw.sphere(s), lambda: hw.cone(s, .4 * s, 2.5 * s)][k]()
    return b.rotate(r.uniform(0, 6), direction()).translate(*p)
def dist(p, q): return math.sqrt(sum((a - b) ** 2 for a, b in zip(p, q)))
o = (off, -.7 * off, .4 * off)
b = hw.block(10, 10, 10).translate(*o)
corners = [v.point for v in b.vertices]
moves, refused, changed, t0 = [], 0, 0, time.time()
marks = {1, 3, 10, 30, 100, 200, 300, 500, n}
for i in range(1, n + 1):
    t = tool().translate(*o)
    for a, d, c in moves: t = t.rotate(a, d, c)
    try:
        piece, cut = b & t, b - t
        full = cut + piece
    except Exception as e:
        refused += 1; continue
    if len(full.faces) != len(b.faces) or abs(full.volume / b.volume - 1) > 1e-7: changed += 1
    b = full
    if turn and i % 10 == 0:
        m = (r.uniform(0, 6), direction(), tuple(x + y for x, y in zip(o, (3, 1, -2))))
        b = b.rotate(*m); moves.append(m)
    if i in marks:
        h = b
        for a, d, c in reversed(moves): h = h.rotate(-a, d, c)
        w = max(min(dist(c, v.point) for v in h.vertices) for c in corners)
        print(f'{i:>4} steps, refused {refused}, faces/volume changed {changed}: faces {len(b.faces)}, vertices {len(b.vertices)}, corner drift {w:.2e}, volume error {b.volume / 1000 - 1:+.2e}, check {b.is_valid}, {time.time() - t0:.0f}s', flush=True)
    if time.time() - t0 > 55: print('time is up at', i); break
