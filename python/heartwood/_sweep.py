"""Profiles, paths and the bodies they sweep out."""

from __future__ import annotations

import math
from ctypes import byref, c_double
from typing import Any, Iterable, Union, overload

from ._body import Body, made
from ._library import (
    ArgumentError,
    Handle,
    HwDraw,
    HwFrame,
    HwStep,
    HwVec3,
    KindError,
    Object,
    library,
)
from ._values import (
    ORIGIN,
    At,
    Frame,
    Point,
    axis,
    flat,
    frame_of,
    half,
    loose,
    missing,
    numbers,
    placement,
    real,
    rows,
    short,
    struct,
    whole,
)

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
    _ARC_RADIUS,
    _ROUND,
    _REGULAR_POLYGON,
) = range(15)
_PATH_LINE_TO, _PATH_ARC_THROUGH, _PATH_TANGENT_ARC_TO, _PATH_CLOSE = range(4)


class _Drawing:
    """Steps that become an object of the library when they are first needed."""

    __slots__ = ("_object", "_steps")

    def __init__(self) -> None:
        # None for an object of the library whose steps nobody knows.
        self._steps: list[Any] | None = []
        self._object: Object | None = None

    def _add(self, step: Any) -> None:
        if self._steps is None:
            raise ArgumentError("a profile from a section is complete")
        self._steps.append(step)
        self._object = None

    def _make(self, out: Any) -> None:
        raise NotImplementedError

    def _built(self) -> Object:
        if self._object is None:
            out = Handle()
            self._make(byref(out))
            self._object = Object(out)
        return self._object

    def __copy__(self) -> Any:
        """A drawing of its own, so that a step for one is not a step for both."""
        new = type(self).__new__(type(self))
        for slot in ("_object", "_frame", "_start", "_radius"):
            if hasattr(self, slot):
                setattr(new, slot, getattr(self, slot))
        new._steps = None if self._steps is None else list(self._steps)
        return new

    def __deepcopy__(self, memo: Any) -> Any:
        return self.__copy__()

    def __getstate__(self) -> Any:
        if self._steps is None:
            raise TypeError("a profile from a section cannot be pickled")
        # The object of the library is made again where the drawing arrives.
        names = ("_steps", "_frame", "_start", "_radius")
        state = {name: getattr(self, name) for name in names if hasattr(self, name)}
        if state.get("_radius") is not None:
            # An array of points has a type of its own, which another process does not know.
            state["_start"] = [(p.x, p.y, p.z) for p in state["_start"]]
        return state

    def __setstate__(self, state: Any) -> None:
        self._object = None
        for name, value in state.items():
            if name == "_start" and isinstance(value, list):
                value = rows(value, HwVec3, 3, "points")
            setattr(self, name, value)


def _need(thing: Any, kind: type[_Drawing]) -> Object:
    if not isinstance(thing, kind):
        raise KindError(f"a {kind.__name__} is needed here, not {short(thing)}")
    return thing._built()


class Profile(_Drawing):
    """A flat region: closed wires of lines and arcs in the x-y plane of a frame.

    Every drawing method adds to the profile and returns it, so calls can be
    chained. Wires may be drawn either way around. A wire inside an odd number of
    others is a hole. A mistake in the drawing gives a `ProfileError` when the
    profile is first used. It says where in the drawing it is.

    A point is a tuple, or loose numbers: `line_to(3, 4)` is `line_to((3, 4))`.

    >>> plate = hw.Profile().rectangle((0, 0), (40, 20), radius=3).circle((10, 10), 2)
    >>> round(plate.area, 3)
    779.708
    """

    __slots__ = ("_frame",)

    def __init__(self, at: At | None = None) -> None:
        super().__init__()
        self._frame = placement(at)

    @classmethod
    def _of(cls, handle: Handle) -> Profile:
        """A profile of the library, whose steps nobody knows."""
        new = cls()
        new._object, new._steps = Object(handle), None
        return new

    def _make(self, out: Any) -> None:
        steps = self._steps or []
        library.hw_profile(self._frame, (HwDraw * len(steps))(*steps), len(steps), out)

    def _draw(self, kind: int, *values: Any, clockwise: Any = False) -> Profile:
        try:
            step = HwDraw(kind, bool(clockwise), values)
        except (TypeError, RuntimeError):
            # ctypes has several ways to say that one of these is no number.
            for value in values:
                real(value, "every number of a drawing")
            raise
        self._add(step)
        return self

    # One wire, step by step

    @overload
    def move_to(self, point: Point, /) -> Profile: ...
    @overload
    def move_to(self, x: float, y: float) -> Profile: ...
    def move_to(self, x: Any, y: Any = None) -> Profile:
        """Starts a wire.

        >>> triangle = hw.Profile().move_to(0, 0).line_to(4, 0).line_to(0, 3).close()
        >>> triangle.area
        6.0
        """
        if y is None:
            x, y = numbers(x, 2, "point")
        return self._draw(_MOVE_TO, x, y)

    @overload
    def line_to(self, point: Point, /, *, radius: float = 0) -> Profile: ...
    @overload
    def line_to(self, x: float, y: float, *, radius: float = 0) -> Profile: ...
    def line_to(self, x: Any, y: Any = None, *, radius: float = 0) -> Profile:
        """A line. With a radius, the corner between it and the next line is round.

        >>> hook = hw.Profile().move_to(0, 0).line_to(10, 0, radius=2).line_to(10, 10)
        >>> round(hook.line_to(0, 10).close().area, 4)
        99.1416
        """
        if y is None:
            x, y = numbers(x, 2, "point")
        self._draw(_LINE_TO, x, y)
        return self._draw(_ROUND, radius) if radius else self

    @overload
    def arc_through(self, middle: Point, end: Point) -> Profile: ...
    @overload
    def arc_through(self, mx: float, my: float, x: float, y: float, /) -> Profile: ...
    def arc_through(self, middle: Any, *more: Any, end: Any = None) -> Profile:
        """The arc through a point to another one.

        >>> half_disc = hw.Profile().move_to(-5, 0).arc_through((0, 5), (5, 0)).close()
        >>> round(half_disc.area, 4)
        39.2699
        """
        more = more if end is None else (*more, end)
        values = _points((middle, *more), "arc_through", "middle", "end")
        return self._draw(_ARC_THROUGH, *values)

    @overload
    def arc_to(self, center: Point, end: Point, clockwise: bool = False) -> Profile: ...
    @overload
    def arc_to(
        self, end: Point, *, radius: float, clockwise: bool = False, large: bool = False
    ) -> Profile: ...
    @overload
    def arc_to(
        self, x: float, y: float, /, *, radius: float, clockwise: bool = False, large: bool = False
    ) -> Profile: ...
    @overload
    def arc_to(
        self, cx: float, cy: float, x: float, y: float, /, *, clockwise: bool = False
    ) -> Profile: ...
    def arc_to(  # pyright: ignore[reportInconsistentOverload]
        self,
        *points: Any,
        center: Any = None,
        end: Any = None,
        clockwise: Any = False,
        radius: Any = None,
        large: Any = False,
    ) -> Profile:
        """The arc around a centre, or with a radius, to an end. It goes against the clock
        unless you say otherwise.

        With a centre it is the whole circle when `end` is where the wire is now. With a
        radius, two arcs go that way around: it is the short one, which is no more than a half
        circle, unless it has to be `large`.

        >>> quarter = hw.Profile().move_to(5, 0).arc_to((0, 0), (0, 5)).line_to(0, 0).close()
        >>> same = hw.Profile().move_to(5, 0).arc_to((0, 5), radius=5).line_to(0, 0).close()
        >>> round(quarter.area, 4), round(same.area, 4)
        (19.635, 19.635)
        """
        if len(points) in (3, 5) and isinstance(points[-1], bool):
            points, clockwise = points[:-1], points[-1]
        points = tuple(p for p in (center, *points, end) if p is not None)
        if radius is not None:
            if center is not None:
                raise ArgumentError("`arc_to` takes a center or a radius, and not both")
            x, y = _points(points, "arc_to", "end")
            return self._draw(_ARC_RADIUS, x, y, radius, bool(large), clockwise=clockwise)
        return self._draw(_ARC_TO, *_points(points, "arc_to", "center", "end"), clockwise=clockwise)

    @overload
    def tangent_arc_to(self, point: Point, /) -> Profile: ...
    @overload
    def tangent_arc_to(self, x: float, y: float) -> Profile: ...
    def tangent_arc_to(self, x: Any, y: Any = None) -> Profile:
        """The arc that goes on in the direction of the segment before it.

        >>> tongue = hw.Profile().move_to(0, 0).line_to(10, 0).tangent_arc_to(10, 4)
        >>> round(tongue.line_to(0, 4).close().area, 4)
        46.2832
        """
        if y is None:
            x, y = numbers(x, 2, "point")
        return self._draw(_TANGENT_ARC_TO, x, y)

    def ellipse_arc_to(
        self, center: Point, radii: Point, tilt: float, end: Point, clockwise: bool = False
    ) -> Profile:
        """An arc of the ellipse whose first half axis is turned by `tilt` from the
        x axis. Both ends must lie on it.

        >>> dome = hw.Profile().move_to(4, 0).ellipse_arc_to((0, 0), (4, 2), 0, (-4, 0)).close()
        >>> round(dome.area, 4)
        12.5664
        """
        middle, two = numbers(center, 2, "center"), numbers(radii, 2, "radii")
        ends = numbers(end, 2, "end")
        return self._draw(_ELLIPSE_ARC_TO, *middle, *two, tilt, *ends, clockwise=clockwise)

    def close(self) -> Profile:
        """Ends the wire, with a line back to its start unless it is there already. Every
        wire that `move_to` starts needs this, also when it has come back to its start.

        >>> hw.Profile().move_to(0, 0).line_to(2, 0).line_to(2, 2).close().area
        2.0
        """
        return self._draw(_CLOSE)

    # Whole wires

    def polygon(self, corners: Iterable[Point], radius: float = 0) -> Profile:
        """A whole wire of lines. `radius` rounds its corners. A corner with three numbers has
        a radius of its own as the third, which may be 0.

        >>> round(hw.Profile().polygon([(0, 0), (10, 0), (10, 10), (0, 10)], radius=2).area, 4)
        96.5664
        >>> round(hw.Profile().polygon([(0, 0), (10, 0, 2), (10, 10), (0, 10)]).area, 4)
        99.1416
        """
        kind = _MOVE_TO
        for corner in corners:
            own = radius
            try:
                x, y = corner
            except (TypeError, ValueError):
                try:
                    x, y, own = corner
                except (TypeError, ValueError):
                    raise ArgumentError(
                        "`corners` needs points of two numbers, or of three with a radius, "
                        f"not {short(corner)}"
                    ) from None
            self._draw(kind, x, y)
            if own:
                self._draw(_ROUND, own)
            kind = _LINE_TO
        return self.close()

    def regular_polygon(
        self,
        center: Point,
        sides: int,
        *,
        across_flats: float | None = None,
        across_corners: float | None = None,
        tilt: float = 0,
        radius: float = 0,
    ) -> Profile:
        """A polygon with equal sides, such as a hexagon. Its size is the width across flats,
        as a wrench measures it, or across corners. These are the diameters of the circles
        inside and around it.

        The first corner lies to the right of the centre, or turned from there by `tilt`.
        `radius` rounds the corners.

        >>> nut = hw.Profile().regular_polygon((0, 0), 6, across_flats=18).circle((0, 0), 5.1)
        >>> round(hw.extrude(nut, 10.8).volume, 3)
        2147.898
        """
        if (across_flats is None) == (across_corners is None):
            raise ArgumentError("`regular_polygon` takes across_flats or across_corners, one of them")
        size = (0, across_corners) if across_flats is None else (across_flats, 0)
        x, y = numbers(center, 2, "center")
        count = whole(sides, 32, "the number of sides")
        return self._draw(_REGULAR_POLYGON, x, y, count, *size, tilt, radius)

    @overload
    def circle(self, center: Point, radius: float) -> Profile: ...
    @overload
    def circle(self, center: Point, *, diameter: float) -> Profile: ...
    @overload
    def circle(self, x: float, y: float, /, radius: float) -> Profile: ...
    @overload
    def circle(self, x: float, y: float, /, *, diameter: float) -> Profile: ...
    def circle(  # pyright: ignore[reportInconsistentOverload]
        self, center: Any, *more: Any, radius: Any = None, diameter: Any = None
    ) -> Profile:
        """A whole circle.

        >>> round(hw.Profile().circle((0, 0), 5).circle((0, 0), diameter=8).area, 4)
        28.2743
        """
        if len(more) < 2 and not isinstance(center, (int, float)):
            # The usual way, without a detour.
            x, y = numbers(center, 2, "center")
            if more and radius is None:
                radius = more[0]
                more = ()
            if not more:
                return self._draw(_CIRCLE, x, y, half(radius, diameter))
        values = flat((center, *more), ("center",), _CIRCLE_WORDS, "circle")
        if len(values) == 3:
            if radius is not None:
                raise ArgumentError("`circle` has two radii")
            radius = values.pop()
        if len(values) != 2:
            raise ArgumentError(f"`circle` needs a center of two numbers, not {short(center)}")
        return self._draw(_CIRCLE, *values, half(radius, diameter))

    @overload
    def ellipse(self, center: Point, radii: Point, tilt: float = 0) -> Profile: ...
    @overload
    def ellipse(
        self, x: float, y: float, radius_x: float, radius_y: float, /, tilt: float = 0
    ) -> Profile: ...
    def ellipse(self, center: Any, *more: Any, radii: Any = None, tilt: Any = 0) -> Profile:  # pyright: ignore[reportInconsistentOverload]
        """A whole ellipse. `tilt` turns its first half axis from the x axis.

        >>> round(hw.Profile().ellipse((0, 0), (4, 2)).area, 4)
        25.1327
        """
        given = (center, *more) if radii is None else (center, radii, *more)
        values = flat(given, ("center", "radii"), _ELLIPSE_WORDS, "ellipse")
        if len(values) == 5:
            tilt = values.pop()
        if len(values) != 4:
            raise ArgumentError("`ellipse` needs a center and two radii")
        return self._draw(_ELLIPSE, *values, tilt)

    @overload
    def rectangle(self, corner: Point, opposite: Point, radius: float = 0) -> Profile: ...
    @overload
    def rectangle(
        self, x0: float, y0: float, x1: float, y1: float, /, radius: float = 0
    ) -> Profile: ...
    def rectangle(self, corner: Any, *more: Any, opposite: Any = None, radius: Any = 0) -> Profile:  # pyright: ignore[reportInconsistentOverload]
        """Between two opposite corners, rounded when a radius is given.

        >>> hw.Profile().rectangle((0, 0), (40, 20)).area
        800.0
        """
        if opposite is None and 0 < len(more) < 3 and not isinstance(corner, (int, float)):
            values = [*numbers(corner, 2, "corner"), *numbers(more[0], 2, "opposite")]
            radius = more[1] if len(more) == 2 else radius
            if radius:
                return self._draw(_ROUNDED_RECTANGLE, *values, radius)
            return self._draw(_RECTANGLE, *values)
        given = (corner, *more) if opposite is None else (corner, opposite, *more)
        values = flat(given, ("corner", "opposite"), _RECTANGLE_WORDS, "rectangle")
        if len(values) == 5:
            radius = values.pop()
        if len(values) != 4:
            raise ArgumentError("`rectangle` needs two opposite corners of two numbers")
        if radius:
            return self._draw(_ROUNDED_RECTANGLE, *values, radius)
        return self._draw(_RECTANGLE, *values)

    @overload
    def slot(self, start: Point, end: Point, radius: float) -> Profile: ...
    @overload
    def slot(self, start: Point, end: Point, *, width: float) -> Profile: ...
    @overload
    def slot(
        self, x0: float, y0: float, x1: float, y1: float, /, radius: float
    ) -> Profile: ...
    @overload
    def slot(
        self, x0: float, y0: float, x1: float, y1: float, /, *, width: float
    ) -> Profile: ...
    def slot(  # pyright: ignore[reportInconsistentOverload]
        self, start: Any, *more: Any, end: Any = None, radius: Any = None, width: Any = None
    ) -> Profile:
        """The outline of a disc that moves from one point to another. `start` and `end` are
        the centres of its round ends, so its length over all is their distance and the width.
        The width is twice the radius.

        >>> round(hw.Profile().slot((0, 0), (10, 0), width=4).area, 4)
        52.5664
        """
        given = (start, *more) if end is None else (start, end, *more)
        values = flat(given, ("start", "end"), _SLOT_WORDS, "slot")
        if len(values) == 5:
            if radius is not None:
                raise ArgumentError("`slot` has two radii")
            radius = values.pop()
        if len(values) != 4:
            raise ArgumentError("`slot` needs a start and an end of two numbers, and a radius")
        if width is not None:
            if radius is not None:
                raise ArgumentError("`slot` takes a radius or a width, and not both")
            radius = real(width, "the width") / 2
        elif radius is None:
            missing("radius or the width of the slot")
        return self._draw(_SLOT, *values, radius)

    def placed(self, at: At) -> Profile:
        """The same drawing on another frame, as a new profile.

        >>> disc = hw.Profile().circle((0, 0), 5)
        >>> hw.extrude(disc.placed((0, 0, 7)), 1).bounds.max.z
        8.0
        """
        if self._steps is None:
            out = Handle()
            library.hw_profile_place(self._object, placement(at), byref(out))
            return Profile._of(out)
        new = Profile(at)
        new._steps = list(self._steps)
        return new

    @property
    def area(self) -> float:
        """The area of the region, without its holes."""
        out = c_double()
        library.hw_profile_area(self._built(), byref(out))
        return out.value


# What the loose numbers of a call are, for a message about too many of them.
_CIRCLE_WORDS = ("x", "y", "radius")
_ELLIPSE_WORDS = ("x", "y", "radius_x", "radius_y", "tilt")
_RECTANGLE_WORDS = ("x0", "y0", "x1", "y1", "radius")
_SLOT_WORDS = _RECTANGLE_WORDS


def _points(values: tuple[Any, ...], call: str, *names: str) -> list[float]:
    """Points of two numbers, each as a tuple or loose."""
    if len(values) == len(names):
        out: list[float] = []
        for value, name in zip(values, names):
            out += numbers(value, 2, name)
        return out
    given = flat(values, names, [f"{axis}_{name}" for name in names for axis in "xy"], call)
    if len(given) != 2 * len(names):
        raise ArgumentError(f"`{call}` needs the points {' and '.join(names)}, not {short(values)}")
    return given


class Path(_Drawing):
    """A chain of lines and arcs in space, for `pipe`.

    The methods add to the path and return it, as those of `Profile` do. `pipe`
    reports a step that fits no arc or has no length.

    >>> bend = hw.Path(0, 0, 0).line_to(0, 0, 40).tangent_arc_to(20, 0, 60)
    >>> round(bend.length, 4)
    71.4159
    """

    __slots__ = ("_radius", "_start")

    @overload
    def __init__(self, start: Point = ..., /) -> None: ...
    @overload
    def __init__(self, x: float, y: float, z: float, /) -> None: ...
    def __init__(self, start: Any = ORIGIN, *more: float) -> None:
        super().__init__()
        self._start: Any = HwVec3(*loose(start, more, 3, "start"))
        self._radius: float | None = None

    @classmethod
    def through(cls, points: Iterable[Point], radius: float = 0.0) -> Path:
        """Lines between points, with an arc of the given radius at every point
        between the first and the last. A radius of 0 leaves the corners sharp.

        >>> wire = hw.Path.through([(0, 0, 0), (10, 0, 0), (10, 10, 0)], radius=3)
        >>> round(wire.length, 4)
        18.7124
        """
        new = cls()
        new._start, new._radius = rows(points, HwVec3, 3, "points"), radius
        return new

    def _make(self, out: Any) -> None:
        if self._radius is None:
            steps = self._steps or []
            array = (HwStep * len(steps))(*steps)
            library.hw_path(byref(self._start), array, len(steps), out)
        else:
            library.hw_path_rounded(self._start, len(self._start), self._radius, out)

    def _go(self, kind: int, *values: float) -> Path:
        if self._radius is not None:
            raise ArgumentError("a path from Path.through is complete")
        try:
            self._add(HwStep(kind, 0, values))
        except (TypeError, RuntimeError):
            for value in values:
                real(value, "every number of a path")
            raise
        return self

    @overload
    def line_to(self, point: Point, /) -> Path: ...
    @overload
    def line_to(self, x: float, y: float, z: float, /) -> Path: ...
    def line_to(self, point: Any, *more: float) -> Path:
        """A straight line.

        >>> hw.Path().line_to(3, 4, 0).length
        5.0
        """
        if len(more) == 2:
            return self._go(_PATH_LINE_TO, point, *more)
        return self._go(_PATH_LINE_TO, *loose(point, more, 3, "point"))

    def arc_through(self, middle: Point, end: Point) -> Path:
        """The arc through a point to another one.

        >>> round(hw.Path(5, 0, 0).arc_through((0, 5, 0), (-5, 0, 0)).length, 4)
        15.708
        """
        return self._go(_PATH_ARC_THROUGH, *numbers(middle, 3, "middle"), *numbers(end, 3, "end"))

    @overload
    def tangent_arc_to(self, point: Point, /) -> Path: ...
    @overload
    def tangent_arc_to(self, x: float, y: float, z: float, /) -> Path: ...
    def tangent_arc_to(self, point: Any, *more: float) -> Path:
        """The arc that goes on in the direction of the step before it.

        >>> round(hw.Path().line_to(0, 0, 5).tangent_arc_to(4, 0, 9).length, 4)
        11.2832
        """
        if len(more) == 2:
            return self._go(_PATH_TANGENT_ARC_TO, point, *more)
        return self._go(_PATH_TANGENT_ARC_TO, *loose(point, more, 3, "point"))

    def close(self) -> Path:
        """Joins the end to the start, with a line unless they meet already. This
        is the last step.

        >>> hw.Path().line_to(3, 0, 0).line_to(3, 4, 0).close().length
        12.0
        """
        return self._go(_PATH_CLOSE)

    @property
    def start_frame(self) -> Frame:
        """A frame at the start with z along the path, to draw the profile on."""
        out = HwFrame()
        library.hw_path_start_frame(self._built(), byref(out))
        return frame_of(out)

    @property
    def length(self) -> float:
        """The length of all lines and arcs together."""
        out = c_double()
        library.hw_path_length(self._built(), byref(out))
        return out.value


def extrude(profile: Profile, along: Union[float, Point], *, draft: float = 0.0) -> Body:
    """Pushes a profile to a height over its plane, or along a vector, which may be
    at a slant.

    A height is measured along z of the profile's frame. On `Frame.XZ` that is to -y, so
    `extrude(profile, -10)` fills the space from y = 0 to y = 10.

    With `draft` the walls lean by that angle in radians. A positive draft takes material
    away with growing distance from the profile. It needs a height, not a vector.

    >>> plate = hw.extrude(hw.Profile().rectangle((0, 0), (40, 20)), 5)
    >>> plate.volume
    4000.0
    >>> hw.extrude(hw.Profile(hw.Frame.XZ).circle((0, 0), 3), -10).bounds.max.y
    10.0
    """
    if hasattr(along, "__iter__"):
        if draft:
            raise ArgumentError("a draft needs a height, not a vector")
        return made(library.hw_extrude, _need(profile, Profile), byref(struct(along, "along")))
    if draft:
        return made(library.hw_extrude_drafted, _need(profile, Profile), along, draft)
    if not hasattr(along, "__float__"):
        raise KindError(f"`along` must be a height or a vector, not {short(along)}")
    return made(library.hw_extrude_between, _need(profile, Profile), 0.0, along)


def extrude_between(profile: Profile, start: float, end: float) -> Body:
    """Fills the space between two heights over the plane of the profile.

    >>> disc = hw.extrude_between(hw.Profile().circle((0, 0), 5), -1, 1)
    >>> disc.bounds.min.z, disc.bounds.max.z
    (-1.0, 1.0)
    """
    return made(library.hw_extrude_between, _need(profile, Profile), start, end)


def revolve(
    profile: Profile, direction: Point, about: Point = ORIGIN, angle: float = math.tau
) -> Body:
    """Turns a profile about an axis in its plane: the line through `about` in this
    direction. The angle is in radians, and is a full turn when it is left out.

    >>> cup = hw.Profile(hw.Frame.XZ).polygon([(0, 0), (20, 0), (20, 30), (18, 30), (18, 2), (0, 2)])
    >>> round(hw.revolve(cup, (0, 0, 1)).volume, 1)
    9198.6
    """
    return made(library.hw_revolve, _need(profile, Profile), byref(axis(about, direction)), angle)


def pipe(profile: Profile, path: Path) -> Body:
    """Moves a profile along a path that starts in its plane and square to it. Draw
    the profile on `path.start_frame` to get that.

    >>> path = hw.Path.through([(0, 0, 0), (0, 0, 50), (50, 0, 50)], radius=20)
    >>> tube = hw.pipe(hw.Profile(path.start_frame).circle((0, 0), 5).circle((0, 0), 4), path)
    >>> round(tube.volume / path.length, 4)
    28.2743
    """
    return made(library.hw_pipe, _need(profile, Profile), _need(path, Path))
