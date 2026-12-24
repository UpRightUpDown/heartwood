"""Plates with a thin slot between two arcs. The chords of the arcs cross, the
sweep does not notice, and the mesh is reported as good.
Run: theory_meshing_slot.py [chord]"""
import sys, math, io, contextlib
import numpy as np
import heartwood as hw
sys.argv = [sys.argv[0], *(sys.argv[1:2] or ["0.01"])]
src = open(__file__.replace('_slot', '_cross')).read().split("def look")[0]
exec(src)

def twice(p, t):
    """Area at the top of the plate that is covered more than once, by a net."""
    c = p[t]
    c = c[np.all(np.abs(c[:, :, 2] - 2) < 1e-9, axis=1)][:, :, :2]
    return c

seen = 0
for wall in (0.006, 0.003, 0.0015):
    for big in np.linspace(5.02, 7.5, 60):
        up = lambda x, z, a=0.3: hw.Frame((x*math.cos(a), x*math.sin(a), z), (0, 0, 1), (math.cos(a), math.sin(a), 0))
        moon = hw.cylinder(5, 4, at=up(0, -1)) - hw.cylinder(big, 6, at=up(big - 5 + wall, -2))
        body = hw.block(18, 18, 2, at=hw.Frame((-9, -9, 0), (0, 0, 1), (1, 0, 0))) - moon
        m = body.mesh(chord=CHORD)
        p, t = np.asarray(m.positions), np.asarray(m.triangles)
        x = crossings(p, t)
        seen += 1
        if x:
            print(f"width {wall}, radii 5 and {big:.3f}: {len(t)} triangles, closed {m.is_closed}, bad {len(m.bad_faces)}, valid {body.is_valid}, crossings {x}", flush=True)
print(seen, "slots")
