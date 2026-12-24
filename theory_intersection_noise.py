"""How large the rounding error of split control points is, in units of the
constant 2e-15 * (largest coordinate) that `intersect/free` adds to its bounds.
The same steps as `basis::split` in floats and in fractions."""
from fractions import Fraction as Fr
import random, math
random.seed(3)
def split(n, x, right):
    n = list(n); p = len(n) - 1; first = []
    for k in range(p + 1):
        first.append(n[0])
        for i in range(p - k):
            n[i] = tuple(a + (b - a) * x for a, b in zip(n[i], n[i + 1])) if MIX == 0 else tuple(a * (1 - x) + b * x for a, b in zip(n[i], n[i + 1]))
    return n if right else first
MIX = 1
def worst(p, ratio, levels, tries):
    top = 0.0
    for _ in range(tries):
        w = [ratio ** random.random() for _ in range(p + 1)]
        w[0], w[-1] = 1.0, 1.0
        if ratio < 1: w[p // 2] = ratio
        x = [1000.0 + random.random() for _ in range(p + 1)]
        f = [(a * b, b) for a, b in zip(x, w)]; e = [(Fr(a), Fr(b)) for a, b in f]
        for _ in range(levels):
            s = random.uniform(0.3, 0.7); r = random.random() < 0.5
            f, e = split(f, s, r), split(e, Fr(s), r)
        for (a, b), (c, d) in zip(f, e):
            top = max(top, abs(float(Fr(a / b) - c / d)))
    return top / (2e-15 * 1001)
print("rows: degree; columns: smallest weight over largest; 12 splits, 60 nets each; 1 is the constant")
ratios = (1.0, 0.1, 0.01, 1e-3, 1e-4)
print("      " + "".join(f"{r:>9g}" for r in ratios))
for p in (2, 3, 5, 9):
    print(f"p={p:<4d}" + "".join(f"{worst(p, r, 12 if p < 9 else 8, 60 if p < 9 else 25):9.2f}" for r in ratios), flush=True)
