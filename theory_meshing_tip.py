"""How often a cone with a small notch comes out as a flat disc. Random small
notches, at the usual chord and angle."""
import math, random, heartwood as hw, numpy as np
exec(open('theory_meshing_notch.py').read().split('for name, body')[0])
g = random.Random(3)
all_, flat, first = 0, 0, None
for n in range(300):
    a, h = g.uniform(0, 6.28), g.uniform(1, 9)
    d = 10**g.uniform(-4, -1.3)
    r = 5 - h/2
    p = (r*math.cos(a), r*math.sin(a), h); out = (2*math.cos(a), 2*math.sin(a), 1)
    t = np.array((-math.sin(a), math.cos(a), 0)); up = np.cross(out, t); up /= np.linalg.norm(up)
    s = g.uniform(0, 3.14)
    try: b = hw.cone(5, 0, 10) - notch(p, out, tuple(t*math.cos(s) + up*math.sin(s)), d)
    except hw.HeartwoodError: continue
    m = b.mesh(chord=0.01, angle=0.5)
    all_ += 1
    if m.volume < 0.5*b.volume:
        flat += 1
        first = first or (h, d, s)
print(f"{all_} cones with a notch, {flat} without their tip; bad faces and open meshes never reported; first: height {first}")
