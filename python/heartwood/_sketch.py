"""Sketches of loose curves, and the regions that they enclose."""

from ctypes import byref, c_double, c_size_t, c_uint32, c_void_p, cast
from typing import NamedTuple

from ._library import HwCurve2, HwGap, HwPiece, HwVec2, Object, library, listed
from ._sweep import Profile, segments_of
from ._values import number, numbers, placement, whole

(
    _LINE,
    _ARC_THROUGH,
    _ARC_AROUND,
    _CIRCLE,
    _ELLIPSE,
    _ELLIPSE_ARC,
    _SPLINE,
    _CLOSED_SPLINE,
    _BEZIER,
) = range(9)


class Gap(NamedTuple):
    """An end of a curve that nearly reaches another curve."""

    curve: int
    #: Whether it is the start of the curve and not its end.
    at_start: bool
    other: int
    #: The end, and the closest place on the other curve.
    start: tuple
    end: tuple
    size: float
    closed: bool
    #: Which end of the other curve is near, "start" or "end". None between them.
    other_end: str | None = None


class Piece(NamedTuple):
    """A piece of a curve between two places where curves meet or end."""

    #: The curves that run along here, each with whether the piece runs the same way.
    curves: tuple
    start: tuple
    end: tuple
    #: The regions beside it, or None.
    left: int | None
    right: int | None
    #: Whether it bounds nothing.
    loose: bool
    #: Numbers of the places at its ends. Pieces that meet have the same.
    points: tuple


class Sketch:
    """Loose curves in the x-y plane of a frame.

    They may cross, overlap and touch in any way. Every method that draws gives the
    number of the curve. `regions` cuts the curves wherever they meet.
    """

    __slots__ = ("_curves", "_frame", "_points")

    def __init__(self, at=None):
        self._frame, self._curves, self._points = placement(at), [], []

    def __len__(self):
        return len(self._curves)

    def _draw(self, kind, *values, points=None, clockwise=False):
        curve = HwCurve2(kind, bool(clockwise), values)
        if points is not None:
            points = [numbers(p, 2, "points") for p in points]
            array = (HwVec2 * len(points))(*points)
            # The structure has only the address.
            self._points.append(array)
            curve.points, curve.count = cast(array, c_void_p), len(points)
        self._curves.append(curve)
        return len(self._curves) - 1

    def line(self, start, end):
        return self._draw(_LINE, *numbers(start, 2, "start"), *numbers(end, 2, "end"))

    def arc_through(self, start, middle, end):
        """The arc from one point through another to a third."""
        start, end = numbers(start, 2, "start"), numbers(end, 2, "end")
        return self._draw(_ARC_THROUGH, *start, *numbers(middle, 2, "middle"), *end)

    def arc_around(self, center, start, end, clockwise=False):
        """The arc around a centre from one point to another."""
        center, start = numbers(center, 2, "center"), numbers(start, 2, "start")
        end = numbers(end, 2, "end")
        return self._draw(_ARC_AROUND, *center, *start, *end, clockwise=clockwise)

    def circle(self, center, radius):
        return self._draw(_CIRCLE, *numbers(center, 2, "center"), radius)

    def ellipse(self, center, radii, tilt=0.0):
        center, radii = numbers(center, 2, "center"), numbers(radii, 2, "radii")
        return self._draw(_ELLIPSE, *center, *radii, tilt)

    def ellipse_arc(self, center, radii, tilt, start, end):
        """The part of an ellipse between two angles, measured from its first half axis.
        It runs clockwise when the second angle is smaller."""
        center, radii = numbers(center, 2, "center"), numbers(radii, 2, "radii")
        return self._draw(_ELLIPSE_ARC, *center, *radii, tilt, start, end)

    def spline(self, points, closed=False):
        """A smooth curve through points."""
        return self._draw(_CLOSED_SPLINE if closed else _SPLINE, points=points)

    def bezier(self, points):
        """The curve with these control points."""
        return self._draw(_BEZIER, points=points)

    def regions(self, *, report=0.01, close=0.0):
        """All bounded regions, as `Regions`.

        Ends that miss another curve by up to `report` are listed in `gaps`. Those that
        miss by up to `close` are moved onto it first.
        """
        curves = (HwCurve2 * len(self._curves))(*self._curves)
        out = c_void_p()
        library.hw_sketch_regions(
            self._frame, curves, len(curves), report, close, byref(out)
        )
        return Regions(out.value)


class Regions:
    """The regions of a sketch, numbered from 0 from left to right."""

    __slots__ = ("_object",)

    def __init__(self, handle):
        self._object = Object(handle)

    def __len__(self):
        out = c_size_t()
        library.hw_regions_count(self._object, byref(out))
        return out.value

    def area(self, region):
        """Area of a region without its holes."""
        out = c_double()
        library.hw_regions_area(self._object, whole(region, 32, "region"), byref(out))
        return out.value

    def at(self, x, y):
        """The number of the region around a point, or None when it is outside of all
        or on a curve."""
        out = c_uint32()
        library.hw_regions_at(self._object, x, y, byref(out), None)
        return number(out.value)

    def piece_at(self, x, y):
        """The number of the piece that a point lies on, or None. The pieces have the
        order of `pieces`."""
        region, piece = c_uint32(), c_uint32()
        library.hw_regions_at(self._object, x, y, byref(region), byref(piece))
        return number(piece.value)

    @property
    def segments(self):
        """The shapes of all pieces, in the order of `pieces`, as a list of `Segment`."""
        functions = library.hw_regions_segments, library.hw_regions_nurbs
        return segments_of(self._object, *functions)

    def profile(self, *regions) -> Profile:
        """One or several regions as a profile. Curves between two of them vanish.
        Without a number all regions are joined."""
        which = [whole(r, 32, "region") for r in regions or range(len(self))]
        array = (c_uint32 * len(which))(*which)
        return Profile._made(library.hw_regions_profile, self._object, array, len(which))

    @property
    def pieces(self):
        """The pieces of all curves, as a list of `Piece`."""
        out = []
        for p in listed(library.hw_regions_pieces, HwPiece, self._object):
            source = (p.curve, bool(p.forward))
            if p.piece < len(out):
                out[-1] = out[-1]._replace(curves=(*out[-1].curves, source))
                continue
            start, end = (p.start.x, p.start.y), (p.end.x, p.end.y)
            left, right = number(p.left), number(p.right)
            points = tuple(p.points)
            out.append(Piece((source,), start, end, left, right, bool(p.loose), points))
        return out

    @property
    def gaps(self):
        """Ends that nearly reach another curve, as a list of `Gap`."""
        out = []
        for g in listed(library.hw_regions_gaps, HwGap, self._object):
            start = getattr(g, "from")
            ends = (start.x, start.y), (g.to.x, g.to.y)
            near = {0: "start", 1: "end"}.get(g.other_end)
            size = g.size, bool(g.closed), near
            out.append(Gap(g.curve, bool(g.at_start), g.other, *ends, *size))
        return out
