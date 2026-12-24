"""Numbers behind three statements of the report, by dense sampling."""
import math, numpy as np
n = 60
W = np.array([[i, j, n - i - j] for i in range(n + 1) for j in range(n + 1 - i)])/n
def off(T, f): 
    T = np.array(T, float); P = W@T
    return np.abs(f(P[:, 0], P[:, 1]) - W@f(T[:, 0], T[:, 1])).max()
print("1. Rows on z = (k1 x^2 + k2 y^2)/2 with chord 1: step s, gap h, foot of the third corner at p*s")
bow, sad = (lambda x, y: (x*x + y*y)/2), (lambda x, y: (x*x - y*y)/2)
for name, f, s2, h2, phases in (('bowl, staggered', bow, 6, 4.5, [0.5]), ('bowl, any phase', bow, 4, 4, np.linspace(0, 1, 21)), ('saddle, staggered', sad, 8, 10, [0.5]), ('saddle, any phase', sad, 8, 8, np.linspace(0, 1, 21)), ('the code now', sad, 3.84, 3.84, np.linspace(0, 1, 21))):
    s, h = math.sqrt(s2), math.sqrt(h2)
    e = max(off([[0, 0], [s, 0], [p*s, h]], f) for p in phases)
    best = math.sqrt(27)/2 if f is bow else 2*math.sqrt(5)
    print(f"   {name}: worst error {e:.4f}, area {s*h/2:.4f}, {best/(s*h/2):.3f} times the least number")
print("2. A saddle with rows turned by any angle from the rulings: |q(step)| = |q(gap)| = 8 with the gap conjugate to the row")
for deg in (5, 20, 45, 70, 85):
    a = math.radians(deg); u = np.array([math.cos(a), math.sin(a)]); w = np.array([math.cos(a), -math.sin(a)])  # q = xy form 2xy: conjugate of u
    q = lambda e: 2*e[0]*e[1]
    s, h = math.sqrt(8/abs(q(u))), math.sqrt(8/abs(q(w)))
    f = lambda x, y: x*y
    e = max(off([[0, 0], s*u, p*s*u + h*w], f) for p in np.linspace(0, 1, 11))
    print(f"   {deg} degrees: worst error {e:.4f}, area {abs(s*h*(u[0]*w[1] - u[1]*w[0]))/2:.3f}")
print("3. An edge across a cone between radii r1 and r2: distance at the middle against the largest")
for ratio in (1, 0.5, 0.2, 0.1, 0.03, 0.01):
    r1, r2, t = 1.0, ratio, 0.3
    k = np.linspace(0, 1, 200001)
    x, y = (1 - k)*r1 + k*r2*math.cos(t), k*r2*math.sin(t)
    d = (1 - k)*r1 + k*r2 - np.hypot(x, y)
    print(f"   r2/r1 = {ratio}: middle {d[100000]:.6f}, largest {d.max():.6f} at {k[d.argmax()]:.3f}, ratio {d.max()/d[100000]:.3f}, formula {2*(r1 + r2)/(math.sqrt(r1) + math.sqrt(r2))**2:.3f}")
print("4. The largest distance of a straight edge from a cone in closed form, against 200001 places, for 2000 random edges")
g = np.random.default_rng(1); worst = 0; far = 0
for _ in range(2000):
    r1, r2 = g.uniform(0.01, 1, 2); a = g.uniform(0.01, 1.5)
    p, q = np.array([r1, 0]), np.array([r2*math.cos(a), r2*math.sin(a)])
    d = q - p; A, B, C, m = d@d, p@d, p@p, r2 - r1
    exact = r1 - m*B/A - math.sqrt(max(C - B*B/A, 0)*(1 - m*m/A))
    t = np.linspace(0, 1, 2001); P = p + t[:, None]*d
    e = r1 + m*t - np.hypot(P[:, 0], P[:, 1])
    worst = max(worst, abs(e.max() - exact)); far = max(far, exact/e[1000])
print(f"   largest difference {worst:.2e}; the largest distance is up to {far:.2f} times the one at the middle")
