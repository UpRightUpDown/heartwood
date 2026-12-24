"""Cylinder of radius 1 and a cone that share the ruling x = 1, y = 0.
Reference volumes from OpenCASCADE and from a slice integral, not from us."""
import faulthandler; faulthandler.dump_traceback_later(100, exit=True)
import math
import numpy as np
from geometry_hw import *
from OCP.gp import gp_Ax2, gp_Pnt, gp_Dir
from OCP.BRepPrimAPI import BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakeCone
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp

def dr(t, a):
    t, a = math.radians(t), math.radians(a)
    return np.array((math.sin(t) * math.cos(a), math.sin(t) * math.sin(a), math.cos(t)))

def slices(p, d, half, h, n=400, m=500):
    """Area of the common part at each height, by a grid over the disc."""
    r = np.sqrt((np.arange(m) + 0.5) / m); a = 2 * math.pi * (np.arange(m) + 0.5) / m
    x, y = (r[:, None] * np.cos(a)).ravel()[::3], (r[:, None] * np.sin(a)).ravel()[::3]
    z0, z1 = -3.0, 3.0; dz = (z1 - z0) / n; s = 0.0
    for z in z0 + dz * (np.arange(n) + 0.5):
        q0, q1, q2 = x - p[0], y - p[1], z - p[2]
        t = q0 * d[0] + q1 * d[1] + q2 * d[2]
        s += np.count_nonzero((t >= 0) & (t <= h) & (t * t >= math.cos(half) ** 2 * (q0 * q0 + q1 * q1 + q2 * q2))) * dz
    return s * math.pi / len(x)

p, half, h = np.array((1.0, 0, -2)), math.radians(25), 3.5
for az in (90, 130, 50, 180):
    d = dr(25, az)
    x = np.cross(d, (0.3, 0.5, 0.81)); x /= np.linalg.norm(x)
    c = hw.cone(0, h * math.tan(half), h, at=Frame(tuple(p), tuple(d), tuple(x)))
    y = hw.cylinder(1, 6, at=Frame((0, 0, -3)))
    out = {}
    for n, f in (("a&b", lambda: y & c), ("b&a", lambda: c & y)):
        try:
            r = f(); out[n] = f"{r.volume:.6f}"
            for t in ("check", "audit"):
                try: getattr(r, t)(); out[n] += f" {t} ok"
                except Exception as e: out[n] += f" {t}: {str(e)[:40]}"
        except Exception as e: out[n] = str(e)[:50]
    oc = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(*p), gp_Dir(*d)), 0.0, h * math.tan(half), h).Shape()
    oy = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, -3), gp_Dir(0, 0, 1)), 1.0, 6.0).Shape()
    g = GProp_GProps(); BRepGProp.VolumeProperties_s(BRepAlgoAPI_Common(oy, oc).Shape(), g)
    print(f"direction {az}: ours {out}  OpenCASCADE {g.Mass():.6f}  slices {slices(p, d, half, h):.4f}", flush=True)
