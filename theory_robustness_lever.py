# A small pad, tilted a little, joined to a large plate that is turned off the axes. Where does the top of the plate end up?
import heartwood as hw, math
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
ax, w = (1, 2, 3), .4
turn = lambda b: b.rotate(w, ax)
def rot(p, t, k):
    n = math.sqrt(sum(x*x for x in k)); k = [x/n for x in k]; c, s = math.cos(t), math.sin(t)
    d = sum(x*y for x, y in zip(k, p)); x = (k[1]*p[2]-k[2]*p[1], k[2]*p[0]-k[0]*p[2], k[0]*p[1]-k[1]*p[0])
    return [p[i]*c + x[i]*s + k[i]*d*(1-c) for i in range(3)]
L = 1000
for flat in (True, False):
    m = (lambda b: b) if flat else turn
    v = (lambda p: p) if flat else (lambda p: rot(p, w, ax))
    for tilt in (1e-10, 5e-10, 3e-9, 1e-8, 4e-8):
        for grow in (0,):
            plate = m(blk((0,0,0),(L,L,10)))
            pad = m(blk((-1,10,5),(1,12,10)).rotate(-tilt,(0,1,0),(0,0,10)))
            for name, f in (('plate+pad', lambda: plate+pad), ('pad+plate', lambda: pad+plate)):
                try:
                    b = f(); o = v([L-1, L-1, 20]); d = v([0,0,-1])
                    h = b.raycast(o, d)[0]; t = getattr(h, 't', getattr(h, 'distance', None))
                    print(f'along axes {flat} tilt {tilt:.0e} {name}: faces {len(b.faces)} top at the far corner moved by {(10-t)/1e-7:8.2f} tolerances, volume moved by {b.volume - (10*L*L+2*5):.3g} mm3')
                except Exception as e: print(f'along axes {flat} tilt {tilt:.0e} {name}: {type(e).__name__} {e}')
