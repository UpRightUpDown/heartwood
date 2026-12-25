"""Letters and scales. Each stroke is a slot, and strokes share their round ends."""
from shapes import *

# Strokes on a grid three units high and two wide.
LETTERS = dict(
    H=[((0, 0), (0, 3)), ((2, 0), (2, 3)), ((0, 1.5), (2, 1.5))], E=[((0, 0), (0, 3)), ((0, 3), (2, 3)), ((0, 1.5), (2, 1.5)), ((0, 0), (2, 0))],
    L=[((0, 0), (0, 3)), ((0, 0), (2, 0))], T=[((1, 0), (1, 3)), ((0, 3), (2, 3))], I=[((1, 0), (1, 3))],
    F=[((0, 0), (0, 3)), ((0, 3), (2, 3)), ((0, 1.5), (2, 1.5))], O=[((0, 0), (2, 0)), ((2, 0), (2, 3)), ((2, 3), (0, 3)), ((0, 3), (0, 0))])


def ink(strokes, r):
    """Area and outline of strokes of radius r that meet at right angles."""
    at = {}
    S = P = 0
    for p, q in strokes:
        l = math.dist(p, q)
        S, P = S + 2 * r * l, P + 2 * l
        d = ((q[0] - p[0]) / l, (q[1] - p[1]) / l)
        for e, v in ((p, d), (q, (-d[0], -d[1]))):
            at.setdefault(e, []).append(v)
        for e in {e for s in strokes for e in s} - {p, q}:    # a stroke that passes the end of another one
            if abs(math.dist(p, e) + math.dist(e, q) - l) < 1e-9:
                at.setdefault(e, []).extend([d, (-d[0], -d[1])])
    for v in at.values():
        straight = any(abs(a[0] + b[0]) + abs(a[1] + b[1]) < 1e-9 for a in v for b in v)
        if len(v) == 1:
            S, P = S + PI * r * r / 2, P + PI * r
        elif len(v) == 2 and not straight:
            S, P = S + PI * r * r / 4 - r * r, P + PI * r / 2 - 2 * r
        elif len(v) == 3:
            S, P = S - 2 * r * r, P - 4 * r
    return S, P


def text(word, u, x0, y0):
    return [[tuple((x0 + u * (3 * i + x), y0 + u * y) for x, y in s) for s in LETTERS[c]] for i, c in enumerate(word)]


@part()
def name_plate(k, n):
    """A word cut into a plate, one tool for each stroke."""
    word, u, r, t, d = n("HELLO", "TITLE", "FILTH"), n(8, 10), n(1.5, 2), n(6, 5), n(1, 2)
    a, b = u * (3 * len(word) + 1), 5 * u
    strokes = text(word, u, u, u)
    body = k.cut(k.extrude(Profile(rect(0, 0, a, b, 4)), t), *[k.extrude(Profile(slot(*p, *q, r)), d, (0, 0, t - d)) for l in strokes for p, q in l])
    v, s = Profile(rect(0, 0, a, b, 4)).prism(t)
    marks = [ink(l, r) for l in strokes]
    return body, lambda: (v - d * sum(m[0] for m in marks), s + d * sum(m[1] for m in marks))


@part()
def raised_letters(k, n):
    """A word standing on a plate, with a frame of the same height around it."""
    word, u, r, t, d = n("TOOL", "HOTEL", "FOIL"), n(8, 10), n(1.5, 1), n(5, 4), n(1.5, 1)
    a, b = u * (3 * len(word) + 1), 5 * u
    strokes = text(word, u, u, u)
    o, i = Profile(rect(0, 0, a, b)), Profile(rect(2, 2, a - 2, b - 2))
    body = k.fuse(k.box(a, b, t), k.cut(k.extrude(o, d, (0, 0, t)), k.extrude(i, d, (0, 0, t))),
                  *[k.extrude(Profile(slot(*p, *q, r)), d, (0, 0, t)) for l in strokes for p, q in l])
    marks = [ink(l, r) for l in strokes]
    return body, lambda: (a * b * t + d * (o.area - i.area + sum(m[0] for m in marks)),
                          2 * a * b + (t + d) * o.length + d * (i.length + sum(m[1] for m in marks)))


@part()
def dial(k, n):
    """Marks at the rim of a disc, every fifth one longer, all open to the rim."""
    R, t, b, m, w, d, l = n(50, 60), n(6, 5), n(8, 10), n(60, 36, 72), n(1, 0.8), n(1, 0.5), n(5, 4)
    long = [i % 5 == 0 for i in range(m)]
    tools = [k.box(20, w, d, Frame(((R - (2 if g else 1) * l) * x + w / 2 * y, (R - (2 if g else 1) * l) * y - w / 2 * x, t - d), Z, (x, y, 0)))
             for g, (x, y, _) in zip(long, ring(m, 1))]
    body = k.cut(k.cyl(R, t), k.cyl(b, t), *tools)
    c, a = math.sqrt(R * R - w * w / 4), 2 * R * math.asin(w / 2 / R)
    S = P = 0
    for g in long:
        e = R - (2 if g else 1) * l
        S, P = S + under(R, w) - w * e, P + w + 2 * (c - e) - a
    return body, lambda: (PI * (R * R - b * b) * t - S * d, 2 * PI * (R * R - b * b + (R + b) * t) + P * d)
