"""Places where the same question is asked twice, or where coincidence is chained."""
import sys, math
import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
def ok(b, t=1e-7):
    try: b.check(t); return 'ok'
    except Exception as e: return str(e)[:60]
def tell(b): return f'faces {len(b.faces)} edges {len(b.edges)} vertices {len(b.vertices)} volume {b.volume:.9f} largest vertex tolerance {max([v.tolerance for v in b.vertices] or [0]):.1e} check {ok(b)}'
def run(f):
    try: return tell(f())
    except Exception as e: return f'refused: {e}'
what = sys.argv[1]
if what == 'tilt':
    # Two pads on one plate, tilted by the same angle; only their size differs. Then both in one body.
    plate = blk((0, 0, 0), (200, 200, 10))
    for ang in (1e-10, 5e-10, 9e-10, 2e-9, 5e-9, 1e-8, 5e-8, 1e-7, 3e-7, 1e-6):
        turn = lambda b: b.rotate(-ang, (0, 1, 0), (10, 0, 10))
        s, l = turn(blk((10, 10, 10), (12, 12, 15))), turn(blk((10, 20, 10), (160, 170, 15)))
        print(f'tilt {ang:.0e} (rise over the large pad {150 * ang:.1e})')
        for n, p in (('small', s), ('large', l), ('both ', s + l)): print('   ', n, run(lambda: plate + p))
if what == 'facets':
    # A corner rounded by k facets, each shorter than the tolerance.
    for k, e in ((10, 5e-8), (100, 5e-8), (1000, 5e-8), (100, 2e-7), (1000, 2e-7), (100, 1e-6), (1000, 1e-6), (1000, 5e-6)):
        rad = k * e / (math.pi / 2)
        pts = [(0, 0), (10, 0)] + [(10 - rad + rad * math.cos(math.pi / 2 * i / k), 10 - rad + rad * math.sin(math.pi / 2 * i / k)) for i in range(k + 1)] + [(0, 10)]
        p = hw.prism(pts, 10); c = blk((5, 5, 5), (20, 20, 20))
        print(f'{k} facets of {e:.0e}, rounding {rad:.1e}: {tell(p)}\n      cut {run(lambda: p - c)}')
if what == 'film':
    a = blk((0, 0, 0), (100, 100, 10))
    for h in (1e-9, 1e-8, 5e-8, .99e-7, 1.01e-7, 1.5e-7, 2e-7, 3e-7, 5e-7, 1e-6, 2e-6, 1e-5):
        print(f'step {h:.2e}: exact change of volume {1600 * h:.3e}')
        for n, f, v in (('add   ', lambda: a + blk((20, 20, 5), (60, 60, 10 + h)), 1600 * h), ('cut   ', lambda: a - blk((20, 20, 10 - h), (60, 60, 15)), -1600 * h), ('common', lambda: a & blk((20, 20, 10 - h), (60, 60, 15)), 1600 * h - 1e5)):
            try: b = f(); print(f'    {n} change {b.volume - (0 if n == "common" else 1e5) :.6e}, faces {len(b.faces)}, check {ok(b)}') if not b.is_empty else print(f'    {n} empty')
            except Exception as e: print(f'    {n} refused: {e}')
