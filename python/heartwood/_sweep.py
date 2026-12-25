"""Profiles, paths and the bodies they sweep out."""

import math
from ctypes import byref, c_double, c_void_p
from typing import NamedTuple

from ._body import Body, made
from ._library import (
    ArgumentError,
    HwDraw,
    HwFrame,
    HwSegment,
    HwStep,
    HwVec3,
    KindError,
    Object,
    library,
    listed,
)
from ._values import ORIGIN, axis, frame_of, number, numbers, placement, rows, struct

(
    _MOVE_TO,
    _LINE_TO,
    _ARC_THROUGH,
    _ARC_TO,
    _TANGENT_ARC_TO,
    _ELLIPSE_ARC_TO,
    _CLOSE,
    _CIRCLE,
    _ELLIPSE,
    _RECTANGLE,
    _ROUNDED_RECTANGLE,
    _SLOT,
) = range(12)
_PATH_LINE_TO, _PATH_ARC_THROUGH, _PATH_TANGENT_ARC_TO, _PATH_CLOSE = range(4)


class _Drawing:
    """Steps that become an object of the library when they are first needed."""

    __slots__ = ("_object", "_steps")

    def __init__(self):
        self._steps, self._object = [], None

    def _add(self, step):
        self._steps.append(step)
        self._object = None
        return self

    def _built(self):
        if self._object is None:
            out = c_void_p()
            self._make(byref(out))
            self._object = Object(out.value)
        return self._object


def _need(thing, kind):
    if not isinstance(thing, kind):
        raise KindError(f"a {kind.__name__} is needed here, not {type(thing).__name__}")
    return thing._built()


_KINDS = {0: "line", 2: "arc", 3: "circle", 5: "ellipse", 9: "nurbs"}


class Segment(NamedTuple):
    """The shape of a segment of a profile, or of a piece of a sketch."""

    #: "line", "arc", "circle", "ellipse" for all or a part of one, or "nurbs".
    kind: str
    start: tuple
    end: tuple
    #: The way it runs around its centre from start to end.
    clockwise: bool
    #: For arcs, circles and ellipses.
    center: tuple | None
    #: One number for an arc or a circle, and both half axes for an ellipse.
    radii: tuple
    #: The angle of the first half axis of an ellipse, and those of its two ends.
    tilt: float
    angles: tuple
    #: For free-form curves: the degree, the knots, and x, y and weight of each
    #: control point.
    nurbs: tuple | None
    #: Where it came from. In a profile of a sketch these are the numbers of the curve
    #: and of the piece. In one that was drawn they are the wire and the segment in it.
    #: After `a + b`, `a - b` or `a & b` the curves of `b` are counted on from the
    #: largest number in `a`.
    curve: int
    segment: int
    #: Whether an offset made it for the corner after that segment.
    corner: bool
    #: The closed boundary that it belongs to, or None for a piece, and whether that is
    #: a hole.
    wire: int | None
    hole: bool


def segments_of(thing, segments, nurbs):
    out = []
    for i, s in enumerate(listed(segments, HwSegment, thing)):
        kind, v = _KINDS[s.kind], tuple(s.v)
        start, end = (s.start.x, s.start.y), (s.end.x, s.end.y)
        center, radii, tilt, angles, curve = None, (), 0.0, (), None
        if kind in ("arc", "circle", "ellipse"):
            center = v[:2]
        if kind == "arc":
            radii = (math.dist(center, start),)
        elif kind == "circle":
            radii = v[2:3]
        elif kind == "ellipse":
            radii, tilt, angles = v[2:4], v[4], v[5:7]
        elif kind == "nurbs":
            x = list(listed(nurbs, c_double, thing, i))
            degree, count = int(x[0]), int(x[1])
            knots, rest = x[2 : count + degree + 3], x[count + degree + 3 :]
            points = tuple(tuple(rest[k : k + 3]) for k in range(0, len(rest), 3))
            curve = (degree, tuple(knots), points)
        where = s.curve, s.segment, bool(s.corner), number(s.wire), bool(s.hole)
        clockwise = kind not in ("line", "nurbs") and s.turn == 1
        shape = start, end, clockwise, center, radii, tilt, angles, curve
        out.append(Segment(kind, *shape, *where))
    return out


class Profile(_Drawing):
    """A flat region: closed wires of lines and arcs in the x-y plane of a frame.

    Every drawing method adds to the profile and returns it, so calls can be
    chained. Wires may be drawn either way around. A wire inside an odd number of
    others is a hole. A mistake in the drawing gives a `ProfileError` when the
    profile is first used; it names the first segment that is wrong, counted from
    0.
    """

    __slots__ = ("_complete", "_frame")

    def __init__(self, at=None):
        super().__init__()
        self._frame, self._complete = placement(at), False

    @classmethod
    def _made(cls, function, *arguments):
        """The profile that a function makes, or None if it makes none. Nothing can
        be drawn on it any more."""
        out = c_void_p()
        function(*arguments, byref(out))
        if not out.value:
            return None
        new = cls()
        new._object, new._complete = Object(out.value), True
        return new

    def _add(self, step):
        if self._complete:
            raise ArgumentError("this profile was not drawn, so nothing can be added to it")
        return super()._add(step)

    def _make(self, out):
        steps = (HwDraw * len(self._steps))(*self._steps)
        library.hw_profile(self._frame, steps, len(steps), out)

    def _draw(self, kind, *numbers, clockwise=False):
        return self._add(HwDraw(kind, bool(clockwise), numbers))

    def move_to(self, x, y):
        """Starts a wire."""
        return self._draw(_MOVE_TO, x, y)

    def line_to(self, x, y):
        return self._draw(_LINE_TO, x, y)

    def arc_through(self, middle, end):
        """The arc through a point to another one."""
        middle, end = numbers(middle, 2, "middle"), numbers(end, 2, "end")
        return self._draw(_ARC_THROUGH, *middle, *end)

    def arc_to(self, center, end, clockwise=False):
        """The arc around a centre. The whole circle when `end` is where the wire
        is now."""
        center, end = numbers(center, 2, "center"), numbers(end, 2, "end")
        return self._draw(_ARC_TO, *center, *end, clockwise=clockwise)

    def tangent_arc_to(self, x, y):
        """The arc that goes on in the direction of the segment before it."""
        return self._draw(_TANGENT_ARC_TO, x, y)

    def ellipse_arc_to(self, center, radii, tilt, end, clockwise=False):
        """An arc of the ellipse whose first half axis is turned by `tilt` from the
        x axis. Both ends must lie on it."""
        center, radii = numbers(center, 2, "center"), numbers(radii, 2, "radii")
        end = numbers(end, 2, "end")
        return self._draw(_ELLIPSE_ARC_TO, *center, *radii, tilt, *end, clockwise=clockwise)

    def close(self):
        """Ends the wire, with a line back to its start unless it is there
        already."""
        return self._draw(_CLOSE)

    def polygon(self, corners):
        """A whole wire of lines."""
        corners = [numbers(corner, 2, "corners") for corner in corners]
        for i, corner in enumerate(corners):
            self._draw(_LINE_TO if i else _MOVE_TO, *corner)
        return self.close()

    def circle(self, center, radius):
        return self._draw(_CIRCLE, *numbers(center, 2, "center"), radius)

    def ellipse(self, center, radii, tilt=0.0):
        center, radii = numbers(center, 2, "center"), numbers(radii, 2, "radii")
        return self._draw(_ELLIPSE, *center, *radii, tilt)

    def rectangle(self, corner, opposite, radius=0.0):
        """Between two opposite corners, rounded when a radius is given."""
        ends = *numbers(corner, 2, "corner"), *numbers(opposite, 2, "opposite")
        if radius:
            return self._draw(_ROUNDED_RECTANGLE, *ends, radius)
        return self._draw(_RECTANGLE, *ends)

    def slot(self, start, end, radius):
        """The outline of a disc that moves from one point to another."""
        start, end = numbers(start, 2, "start"), numbers(end, 2, "end")
        return self._draw(_SLOT, *start, *end, radius)

    def placed(self, at):
        """The same drawing on another frame, as a new profile."""
        if self._complete:
            return Profile._made(library.hw_profile_place, self._built(), placement(at))
        new = Profile(at)
        new._steps = list(self._steps)
        return new

    @property
    def area(self):
        out = c_double()
        library.hw_profile_area(self._built(), byref(out))
        return out.value

    @property
    def segments(self):
        """The segments of all boundaries, as a list of `Segment`. The region is to the
        left of each."""
        functions = library.hw_profile_segments, library.hw_profile_nurbs
        return segments_of(self._built(), *functions)

    def offset(self, distance, *, sharp=False, tolerance=0.0):
        """The profile with its boundary moved outwards, or inwards by a negative
        distance. `None` when nothing is left.

        Parts may join, split and vanish. Corners are round, or sharp with
        `sharp=True`. A number leaves those round whose tip would be farther away
        than so many times the distance. `tolerance` bounds the error for ellipses and
        splines, and 0 stands for 1e-8. Lines and arcs are exact.
        """
        limit = 1000.0 if sharp is True else sharp or 0.0
        return Profile._made(library.hw_profile_offset, self._built(), distance, limit, tolerance)

    def _with(self, other, operation):
        if not isinstance(other, Profile):
            return NotImplemented
        return Profile._made(
            library.hw_profile_boolean, self._built(), other._built(), operation
        )

    def __add__(self, other):
        """Both together. They must lie in one plane."""
        return self._with(other, 0)

    def __sub__(self, other):
        """This one without the other. `None` when nothing is left."""
        return self._with(other, 1)

    def __and__(self, other):
        """What is in both. `None` when that is nothing."""
        return self._with(other, 2)


class Path(_Drawing):
    """A chain of lines and arcs in space, for `pipe`.

    The methods add to the path and return it, as those of `Profile` do. `pipe`
    reports a step that fits no arc or has no length.
    """

    __slots__ = ("_radius", "_start")

    def __init__(self, start=ORIGIN):
        super().__init__()
        self._start, self._radius = struct(start, "start"), None

    @classmethod
    def through(cls, points, radius=0.0):
        """Lines between points, with an arc of the given radius at every point
        between the first and the last. A radius of 0 leaves the corners sharp."""
        new = cls()
        new._start, new._radius = rows(points, HwVec3, 3, "points"), radius
        return new

    def _make(self, out):
        if self._radius is None:
            steps = (HwStep * len(self._steps))(*self._steps)
            library.hw_path(byref(self._start), steps, len(steps), out)
        else:
            library.hw_path_rounded(self._start, len(self._start), self._radius, out)

    def _go(self, kind, *numbers):
        if self._radius is not None:
            raise ArgumentError("a path from Path.through is complete")
        return self._add(HwStep(kind, 0, numbers))

    def line_to(self, x, y, z):
        return self._go(_PATH_LINE_TO, x, y, z)

    def arc_through(self, middle, end):
        """The arc through a point to another one."""
        middle, end = numbers(middle, 3, "middle"), numbers(end, 3, "end")
        return self._go(_PATH_ARC_THROUGH, *middle, *end)

    def tangent_arc_to(self, x, y, z):
        """The arc that goes on in the direction of the step before it."""
        return self._go(_PATH_TANGENT_ARC_TO, x, y, z)

    def close(self):
        """Joins the end to the start, with a line unless they meet already. This
        is the last step."""
        return self._go(_PATH_CLOSE)

    @property
    def start_frame(self):
        """A frame at the start with z along the path, to draw the profile on."""
        out = HwFrame()
        library.hw_path_start_frame(self._built(), byref(out))
        return frame_of(out)

    @property
    def length(self):
        out = c_double()
        library.hw_path_length(self._built(), byref(out))
        return out.value


def extrude(profile, along, *, draft=0.0) -> Body:
    """Pushes a profile to a height over its plane, or along a vector, which may be
    at a slant.

    With `draft` the walls lean by that angle. A positive draft takes material away
    with growing distance from the profile. It needs a height, not a vector.
    """
    if hasattr(along, "__len__"):
        if draft:
            raise ArgumentError("a draft needs a height, not a vector")
        return made(library.hw_extrude, _need(profile, Profile), byref(struct(along, "along")))
    if draft:
        return made(library.hw_extrude_drafted, _need(profile, Profile), along, draft)
    return made(library.hw_extrude_between, _need(profile, Profile), 0.0, along)


def extrude_between(profile, start, end) -> Body:
    """Fills the space between two heights over the plane of the profile."""
    return made(library.hw_extrude_between, _need(profile, Profile), start, end)


def revolve(profile, direction, about=ORIGIN, angle=math.tau) -> Body:
    """Turns a profile about an axis in its plane: the line through `about` in this
    direction."""
    return made(library.hw_revolve, _need(profile, Profile), byref(axis(about, direction)), angle)


def pipe(profile, path) -> Body:
    """Moves a profile along a path that starts in its plane and square to it. Draw
    the profile on `path.start_frame` to get that."""
    return made(library.hw_pipe, _need(profile, Profile), _need(path, Path))
