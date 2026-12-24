"""Joins whose tops differ by a little less than one tolerance, one after another.
The merged face takes the plane of the first operand, so the order decides where the error goes."""
import sys, math
import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
def off_faces(b):
    """Largest distance from points of an edge to the planes of its two faces."""
    w = 0
    for e in b.edges:
        for f in e.faces:
            n, p = f.normal, f.point
            for q in (e.start, e.end): w = max(w, abs(sum((x - y) * z for x, y, z in zip(q, p, n))))
    return w
def ok(b, t):
    try: b.check(t); return 'ok'
    except Exception as e: return str(e)[:70]
step = float(sys.argv[1]) if len(sys.argv) > 1 else .9e-7
for name in ('new block second (result + new)', 'new block first (new + result)'):
    print(name)
    b = blk((0, 0, 0), (10, 10, 10))
    for i in range(1, 13):
        c = blk((10 * i, 0, 0), (10 * i + 10, 10, 10 + i * step))
        try: b = b + c if 'second' in name else c + b
        except Exception as e: print('  refused at block', i + 1, e); break
        exact = sum(1000 + 100 * k * step for k in range(i + 1))
        top = sorted({round((f.point[2] - 10) / 1e-9) for f in b.faces if f.normal[2] > .9})
        print(f'  {i + 1:>2} blocks: faces {len(b.faces)}, tops (nm above 10) {top}, volume - exact {b.volume - exact:+.2e}, edge off face {off_faces(b):.2e}, largest vertex tolerance {max(v.tolerance for v in b.vertices):.1e}, check(1e-7) {ok(b, 1e-7)}')
    for a in (.1, .03, .01, .003, .001):
        n = len(b.edges)
        t = hw.block(400, 40, 40).translate(-200, -5, 0).rotate(a, (0, 1, 0)).translate(60, 0, 10)
        try: r = b - t; print(f'  then a slope of {a}: ok, faces {len(r.faces)}, check {ok(r, 1e-7)}, largest vertex tolerance {max(v.tolerance for v in r.vertices):.1e}')
        except Exception as e: print(f'  then a slope of {a}: refused, {e}')
