"""A small notch, cut by the edge of a turned box, whose two sides become one
chord each. The face then has a hole with two corners and no area."""
import math, heartwood as hw, numpy as np
r2 = math.sqrt(0.5)
def notch(point, out, along, depth):
    """A box of size 4 with an edge through point - depth*out along `along`,
    its two sides at 45 degrees to `out`."""
    p, o, a = (np.array(v, float) for v in (point, out, along))
    o /= np.linalg.norm(o); a /= np.linalg.norm(a); s = np.cross(a, o)
    edge = p - depth*o
    x, y = (o + s)*r2, (o - s)*r2
    z = np.cross(x, y)
    f = hw.Frame(list(edge - 2*z), list(z), list(x))
    return hw.block(4, 4, 4, at=f)
for name, body, point, out, along, floor in (
    ('ball r 5', hw.sphere(5), (0, 0, 5), (0, 0, 1), (0, 1, 0), None),
    ('cone 5, 0, 10', hw.cone(5, 0, 10), (2.5, 0, 5), (2, 0, 1), (0, 1, 0), None),
    ('cone 5, 0, 10, notch upright', hw.cone(5, 0, 10), (2.5, 0, 5), (2, 0, 1), (-1, 0, 2), None),
    ('cylinder r 5', hw.cylinder(5, 10), (5, 0, 5), (1, 0, 0), (0, 1, 0), None),
    ('torus 5, 2', hw.torus(5, 2), (7, 0, 0), (1, 0, 0), (0, 1, 0), None)):
    for depth in (0.02, 0.005):
        b = body - notch(point, out, along, depth)
        for chord in (0.3, 0.1, 0.03, 0.01):
            m = b.mesh(chord=chord, angle=0.5)
            n = np.bincount(np.asarray(m.triangle_faces), minlength=len(b.faces))
            wrong = '   WRONG' if abs(m.volume/b.volume - 1) > 0.2 else ''
            print(f"{name}, depth {depth}, chord {chord}: valid {b.is_valid}, triangles per face {n.tolist()}, bad {m.bad_faces}, closed {m.is_closed}, volume {m.volume:.3f} of {b.volume:.3f}{wrong}")
