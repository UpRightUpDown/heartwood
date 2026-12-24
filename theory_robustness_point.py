import heartwood as hw
def blk(a, b): return hw.block(*[y - x for x, y in zip(a, b)]).translate(*a)
q = (4.871, 0.01, 4.871)
for z in (0, 3.78e-7):
  for x in (0, 7.2e-6):
    for t in (0, -5.59e-9):
        a = blk((0,0,0),(10,10,10)); b = blk((0,0,8),(6,6,14)).rotate(t,(-.897,.1215,.4248),(0,0,8)).translate(x,0,z)
        for n, f in (('a+b', lambda: a+b), ('b+a', lambda: b+a)):
            try: c = f()
            except Exception as e: print(z, x, t, n, e); continue
            hits = [(round(h.t if hasattr(h,'t') else h.distance, 6)) for h in c.raycast(q, (0.0193,1,.0353))]
            hits2 = [(round(h.t if hasattr(h,'t') else h.distance, 6)) for h in c.raycast(q, (-0.0317,-1,.0271))]
            print(z, x, t, n, 'faces', len(c.faces), 'contains', c.contains(q), 'locate', c.locate(q), hits, hits2)
