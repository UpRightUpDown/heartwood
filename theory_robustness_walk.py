import heartwood as hw
def blk(i, s): return hw.block(10,10,10+i*s).translate(10*i,0,0)
def tops(b, n):
    out = []
    for i in range(n):
        h = b.raycast((10*i+5, 5, 30), (0,0,-1))
        out.append(round((h[0].point[2]-10)/1e-7, 2) if hasattr(h[0],'point') else h[0])
    return out
for first in (True, False):
    b = blk(0, .9e-7)
    for i in range(1, 9):
        b = (b + blk(i, .9e-7)) if first else (blk(i, .9e-7) + b)
        try: chk = b.check() 
        except Exception as e: chk = e
        print('result+new' if first else 'new+result', i+1, 'blocks, faces', len(b.faces), 'top over each block in tolerances', tops(b, i+1), 'check', chk)
