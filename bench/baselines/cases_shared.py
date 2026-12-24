"""Case geometry used by more than one runner."""
def menger_tools(level):
    out = []
    for ax in range(3):
        for l in range(1, level + 1):
            w = 27 / 3 ** l; n = 3 ** (l - 1)
            for i in range(n):
                for j in range(n):
                    if any((i // 3 ** k) % 3 == 1 and (j // 3 ** k) % 3 == 1 for k in range(l - 1)): continue
                    u, v = 3 * w * i + w, 3 * w * j + w
                    a, b = [u, v], [u + w, v + w]
                    a.insert(ax, -1); b.insert(ax, 28)
                    out.append((*a, *b))
    return out

NEAR = (1e-9, 1e-7, 1e-5, 1e-3)
def near_cases():
    for d in NEAR:
        yield f"C14/gap/{d:.0e}", (2, 2, 10 + d, 8, 8, 16 + d), 1216.
        yield f"C14/overlap/{d:.0e}", (2, 2, 10 - d, 8, 8, 16), 1216.
        yield f"C14/step/{d:.0e}", (5, 0, 0, 15, 10, 10 + d), 1500 + 100 * d
