# After the lever: does the body still answer simple questions?
import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
L = 1000
for tilt in (0, 1e-10, 5e-10):
    plate = blk((0,0,0),(L,L,10)); pad = blk((-1,10,5),(1,12,10)).rotate(-tilt,(0,1,0),(0,0,10))
    for name, f in (('plate+pad', lambda: plate+pad), ('pad+plate', lambda: pad+plate)):
        b = f()
        miss = sum(len(b.raycast((x, y, 30.0), (0,0,-1))) != 2 for x in range(5, L, 50) for y in range(5, L, 50))
        print(f'tilt {tilt:.0e} {name}: rays from above that do not meet the plate twice: {miss} of 400')
        try:
            c = b - blk((900, 900, 5), (950, 950, 20)); print('   pocket cut at the far corner: faces', len(c.faces), 'volume removed', round(b.volume - c.volume, 3), 'of 12500')
        except Exception as e: print('   pocket cut at the far corner:', e)
