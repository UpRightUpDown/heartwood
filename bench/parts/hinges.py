"""Hinges: barrels that run into plates."""
from shapes import *


def barrel(R, t, g):
    """The section of a barrel of radius R with a plate of thickness t that runs into it at the bottom
    and ends at g from its axis: its area, and its outline without the end of the plate."""
    c = math.sqrt(R * R - (R - t) ** 2)
    a = math.acos((R - t) / R)
    return PI * R * R + g * t - (R * R * a - (R - t) * c) / 2, 2 * PI * R - R * a + 2 * g - c


def leaf(k, R, t, g, L, W, l, own):
    """One leaf along +x. Its plate touches the barrel's lowest line."""
    solids = [k.box(L - g, W, t, (g, 0, 0))]
    for i in own:
        solids += [k.cyl(R, l, Frame((0, i * l, R), Y)), k.box(g, l, t, (0, i * l, 0))]
    return solids


@part()
def one_leaf(k, n):
    R, t, L, l, r, m = n(6, 8), n(4, 5), n(40, 50), n(15, 12), n(3, 3.5), n(5, 7)
    g, W, own = R + 1, m * l, range(0, m, 2)
    holes = [(L - 12, W * (i + 0.5) / 3) for i in range(3)]
    body = k.cut(k.fuse(*leaf(k, R, t, g, L, W, l, own)), k.cyl(r, W, Frame((0, 0, R), Y)),
                 *[k.cyl(2.5, t, (*p, 0)) for p in holes], *[k.cone(2.5, 4.5, 2, (*p, t - 2)) for p in holes])
    S, P = barrel(R, t, g)
    q, (v, a) = len(own), frustum(2.5, 4.5, 2)
    return body, lambda: (
        (L - g) * W * t + q * l * (S - PI * r * r) - 3 * (PI * 6.25 * (t - 2) + v),
        2 * (L - g) * (W + t) + 2 * W * t - q * l * t + q * (P * l + 2 * PI * r * l + 2 * S - 2 * PI * r * r)
        + 3 * (5 * PI * (t - 2) + a - PI * (6.25 + 20.25)))


@part()
def closed_pair(k, n):
    """Two leaves whose barrels take turns and touch with their ends, made one body."""
    R, t, L, l, r, m = n(6, 8), n(4, 5), n(30, 40), n(12, 15), n(3, 3.5), n(6, 4, 8)
    g, W = R + 1, m * l
    other = [k.box(L - g, W, t, (-L, 0, 0))]
    for i in range(1, m, 2):
        other += [k.cyl(R, l, Frame((0, i * l, R), Y)), k.box(g, l, t, (-g, i * l, 0))]
    body = k.cut(k.fuse(*leaf(k, R, t, g, L, W, l, range(0, m, 2)), *other), k.cyl(r, W, Frame((0, 0, R), Y)))
    S, P = barrel(R, t, g)
    q = S - PI * R * R                                  # the plate next to the barrel
    return body, lambda: (
        2 * (L - g) * W * t + m * l * (S - PI * r * r),
        4 * (L - g) * (W + t) + 4 * W * t - m * l * t + m * P * l + 2 * PI * r * W
        + 2 * PI * (R * R - r * r) + 2 * m * q)


@part()
def clevis(k, n):
    """A fork with round ends on a round shank."""
    R, L, w, g, r, s, H = n(15, 18), n(35, 40), n(36, 40), n(14, 12), n(6, 7), n(10, 12), n(30, 40)
    # The outline in the x-z plane: straight walls, then half a circle about the pin.
    f = Frame((0, w / 2, 0), (0, -1, 0), X)
    p = Profile(Wire((-R, 0)).line(R, 0).line(R, L).arc((0, L), (-R, L)).done(), circle(0, L, r))
    body = k.fuse(k.extrude(p, w, f), k.cyl(s, H, (0, 0, -H)))
    d = n(12, 14)
    body = k.cut(body, k.box(2 * R, g, L + R - d, (-R, -g / 2, d)))
    S = p.area - 2 * R * d
    A = 2 * p.area + p.length * w + 2 * PI * s * H + 2 * S - g * (p.length - 2 * R - 2 * d) + 2 * R * g
    return body, lambda: (p.area * w + PI * s * s * H - S * g, A)
