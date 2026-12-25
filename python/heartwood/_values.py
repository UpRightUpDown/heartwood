"""Points, frames and the results of measurements, and how they turn into the
structures of the C interface."""

from __future__ import annotations

import math
import operator
from ctypes import byref
from dataclasses import dataclass
from reprlib import repr as _repr
from typing import Any, ClassVar, Iterable, NamedTuple, NoReturn, Sequence, Union, overload

from ._library import (
    NONE,
    ArgumentError,
    HwAxis,
    HwFrame,
    HwMeshOptions,
    HwVec3,
    KindError,
)

#: A point or a direction: a `Vec3`, or any two or three numbers.
Point = Iterable[float]


def short(value: Any) -> str:
    """A value for a message, without the rest of a long one."""
    return _repr(value)


def whole(value: Any, bits: int, what: str) -> int:
    """A whole number from 0 up that has so many bits. ctypes would cut off the
    rest of a larger one, and turn a negative one into a large one."""
    try:
        number = operator.index(value)
    except TypeError:
        raise KindError(f"{what} must be a whole number, not {short(value)}") from None
    if not 0 <= number < 1 << bits:
        most = (1 << bits) - 1
        raise ArgumentError(f"{what} is {short(number)}, but must be from 0 to {most}")
    return number


def text(value: Any, what: str) -> bytes:
    """Text for the C interface, where a zero character would end it."""
    if not isinstance(value, str):
        raise KindError(f"{what} must be text, not {short(value)}")
    if "\0" in value:
        raise ArgumentError(f"{what} has a zero character in it")
    try:
        return value.encode()
    except UnicodeEncodeError:
        raise ArgumentError(f"{what} cannot be written as UTF-8") from None


def real(value: Any, what: str) -> float:
    """A number, for arguments that something is worked out from here."""
    try:
        return math.ldexp(value, 0)
    except (TypeError, OverflowError):
        raise KindError(f"{what} must be a number, not {short(value)}") from None


_WORDS = {2: "two", 3: "three", 4: "four"}


def numbers(values: Any, count: int, what: str) -> tuple[float, ...]:
    """The two or three numbers of the argument that is called `what`."""
    try:
        out = tuple(math.ldexp(v, 0) for v in values)
    except (TypeError, OverflowError):
        out = ()
    if len(out) != count:
        raise ArgumentError(f"`{what}` needs {_WORDS[count]} numbers, not {short(values)}")
    return out


def loose(first: Any, more: tuple[Any, ...], count: int, what: str) -> tuple[float, ...]:
    """A point that is given as a tuple, or as numbers one by one."""
    return numbers((first, *more) if more else first, count, what)


def flat(
    values: Iterable[Any], points: Sequence[str], names: Sequence[str], call: str
) -> list[float]:
    """The numbers of several arguments, where every point of two numbers may be a tuple or
    loose. `points` are the names of the points, which come first, and `names` those of all
    the numbers that there can be."""
    out: list[float] = []
    for i, v in enumerate(values):
        if isinstance(v, (int, float)):
            out.append(v)
        elif i < len(points) and not hasattr(v, "__float__"):
            out += numbers(v, 2, points[i])
        else:
            place = names[len(out)] if len(out) < len(names) else "a number"
            out.append(real(v, f"the {place.replace('_', ' ')} of `{call}`"))
    if len(out) > len(names):
        raise ArgumentError(f"`{call}` takes {', '.join(names)}, which is less than {short(out)}")
    return out


def half(radius: float | None, diameter: float | None, what: str = "radius") -> float:
    """The radius, when a call takes either that or a diameter."""
    if diameter is None:
        if radius is None:
            other = what.replace("radius", "diameter")
            raise ArgumentError(f"the {what} or the {other} is missing")
        return radius
    if radius is not None:
        other = what.replace("radius", "diameter")
        raise ArgumentError(f"there is a {what} and a {other}, but only one of them can be given")
    return real(diameter, f"the {what.replace('radius', 'diameter')}") / 2


def missing(what: str) -> NoReturn:
    raise ArgumentError(f"the {what} is missing")


class Vec3(NamedTuple):
    """A point or a direction. It is a tuple that can calculate: `a + b`, `a - b`,
    `2 * a`, `a / 2`, `-a`. Every function takes any three numbers instead.

    >>> hw.Vec3(1, 2, 3) + (0, 0, 1)
    Vec3(x=1, y=2, z=4)
    """

    x: float
    y: float
    z: float

    def __add__(self, other: Point) -> Vec3:  # type: ignore[override]
        x, y, z = other
        return Vec3(self.x + x, self.y + y, self.z + z)

    def __radd__(self, other: Point) -> Vec3:
        x, y, z = other
        return Vec3(self.x + x, self.y + y, self.z + z)

    def __sub__(self, other: Point) -> Vec3:
        x, y, z = other
        return Vec3(self.x - x, self.y - y, self.z - z)

    def __rsub__(self, other: Point) -> Vec3:
        return -self + other

    def __mul__(self, factor: float) -> Vec3:  # type: ignore[override]
        return Vec3(self.x * factor, self.y * factor, self.z * factor)

    def __rmul__(self, factor: float) -> Vec3:  # type: ignore[override]
        return Vec3(self.x * factor, self.y * factor, self.z * factor)

    def __truediv__(self, factor: float) -> Vec3:
        return Vec3(self.x / factor, self.y / factor, self.z / factor)

    def __neg__(self) -> Vec3:
        return Vec3(-self.x, -self.y, -self.z)

    def dot(self, other: Point) -> float:
        """The scalar product, which is 0 for directions at a right angle.

        >>> hw.Vec3(1, 2, 3).dot((1, 0, 0))
        1
        """
        x, y, z = other
        return self.x * x + self.y * y + self.z * z

    def cross(self, other: Point) -> Vec3:
        """The vector product, square to both.

        >>> hw.Vec3(1, 0, 0).cross((0, 1, 0))
        Vec3(x=0, y=0, z=1)
        """
        x, y, z = other
        return Vec3(self.y * z - self.z * y, self.z * x - self.x * z, self.x * y - self.y * x)

    @property
    def length(self) -> float:
        """The length of the vector."""
        return math.hypot(*self)

    def unit(self) -> Vec3:
        """The same direction with length 1.

        >>> hw.Vec3(0, 3, 4).unit()
        Vec3(x=0.0, y=0.6, z=0.8)
        """
        length = self.length
        if not 0 < length < math.inf:
            raise ArgumentError(f"{self} has no direction")
        return self / length


ORIGIN = Vec3(0.0, 0.0, 0.0)
Z = Vec3(0.0, 0.0, 1.0)


@dataclass(frozen=True, init=False)
class Frame:
    """A place with directions. `z` and `x` may have any length, and `x` is made
    square to `z`. Without `x` the frame picks one.

    `Frame.XY`, `Frame.XZ` and `Frame.YZ` lie at the origin, with their x and y
    along the two world axes of their name. So z is up for XY, to the front (the
    direction of -y) for XZ, and to the right (+x) for YZ.

    What is extruded or stands on a frame goes along its z. So on XZ it goes to -y, and
    `hw.extrude(profile, -10)` goes to +y.

    >>> hw.cylinder(2, 10, at=hw.Frame.XZ).bounds.min.y
    -10.0
    >>> slope = hw.Frame((0, 0, 5), z=(1, 0, 1))
    >>> slope.origin
    Vec3(x=0.0, y=0.0, z=5.0)
    """

    origin: Vec3
    z: Vec3
    x: Vec3

    XY: ClassVar[Frame]
    XZ: ClassVar[Frame]
    YZ: ClassVar[Frame]

    def __init__(self, origin: Point = ORIGIN, z: Point = Z, x: Point | None = None) -> None:
        for name, way in (("z", z), ("x", x)):
            if way is not None and not any(numbers(way, 3, name)):
                raise ArgumentError(f"`{name}` of a frame has no direction: it is {short(way)}")
        up = Vec3(*numbers(z, 3, "z")).unit()
        if x is None:
            right = Vec3(1.0, 0.0, 0.0) if abs(up.x) < 0.9 else Vec3(0.0, 1.0, 0.0)
        else:
            right = Vec3(*numbers(x, 3, "x")).unit()
        right = right - up * right.dot(up)
        if right.length < 1e-9:
            raise ArgumentError(f"z and x of a frame point the same way: {short(z)} and {short(x)}")
        object.__setattr__(self, "origin", Vec3(*numbers(origin, 3, "origin")))
        object.__setattr__(self, "z", up)
        object.__setattr__(self, "x", right.unit())

    @property
    def y(self) -> Vec3:
        """The third direction, square to z and x."""
        return self.z.cross(self.x)

    def point(self, x: float, y: float, z: float = 0.0) -> Vec3:
        """The point with these coordinates in the frame.

        >>> hw.Frame.XZ.at(0, 5, 0).point(1, 2)
        Vec3(x=1.0, y=5.0, z=2.0)
        """
        return self.origin + self.x * x + self.y * y + self.z * z

    @overload
    def at(self, origin: Point, /) -> Frame: ...
    @overload
    def at(self, x: float, y: float, z: float, /) -> Frame: ...
    def at(self, origin: Any, *more: float) -> Frame:
        """The same directions at another point.

        >>> hw.Frame.YZ.at(10, 0, 0).origin
        Vec3(x=10.0, y=0.0, z=0.0)
        """
        return Frame(loose(origin, more, 3, "origin"), self.z, self.x)


Frame.XY = Frame(x=(1, 0, 0))
Frame.XZ = Frame(z=(0, -1, 0), x=(1, 0, 0))
Frame.YZ = Frame(z=(1, 0, 0), x=(0, 1, 0))

#: Where something goes: a frame, or a point for a frame along the world axes.
At = Union[Frame, Point]


class Box(NamedTuple):
    """The smallest box along the world axes around something."""

    min: Vec3
    max: Vec3

    @property
    def size(self) -> Vec3:
        """The width, depth and height."""
        return self.max - self.min

    @property
    def center(self) -> Vec3:
        """The point in the middle."""
        return (self.min + self.max) / 2


class Mass(NamedTuple):
    """Mass properties. `Body.mass` has them for density 1, so that the mass is the
    volume."""

    volume: float
    area: float
    #: The centre of mass, or None for a body without a volume.
    centroid: Vec3 | None
    #: Three rows, about the centroid and along the world axes.
    inertia: tuple[tuple[float, ...], ...]
    #: Estimated error of the volume.
    error: float
    mass: float

    def of_density(self, density: float) -> Mass:
        """The same for a material with this many kilograms per cubic metre, such as
        7850 for steel. `mass` is then in kilograms, and `inertia` in kilograms
        times square millimetres. This takes lengths to be millimetres.

        >>> round(hw.block(100, 100, 10).mass.of_density(7850).mass, 6)
        0.785
        """
        if not 0 < density < math.inf:
            raise ArgumentError(f"the density is {density}, but must be larger than 0")
        mass = self.volume * density * 1e-9
        factor = mass / self.mass if self.mass else 0.0
        inertia = tuple(tuple(x * factor for x in row) for row in self.inertia)
        return self._replace(inertia=inertia, mass=mass)


class Place(NamedTuple):
    """Where a point is: "inside", "outside" or "boundary"."""

    side: str
    #: The number of the face that a point on the boundary is on, or None.
    face: int | None


class Closest(NamedTuple):
    """The place of a body that is closest to a point."""

    point: Vec3
    distance: float
    #: "face", "edge" or "vertex", and its number.
    kind: str | None
    id: int | None


class Hit(NamedTuple):
    """A place where a ray goes through the boundary of a body."""

    #: The hit is at origin + t * direction.
    t: float
    point: Vec3
    #: The number of the face.
    face: int
    #: Whether the ray goes into the body here.
    enters: bool


class Surface(NamedTuple):
    """The surface of a face. Numbers that its kind does not have are None.

    The z axis of the frame is the normal of a plane, and the axis of the other
    kinds. The origin is the centre of a sphere or torus.
    """

    #: "plane", "cylinder", "cone", "sphere", "torus", or "nurbs" for a free-form
    #: surface, which has no numbers.
    kind: str
    frame: Frame | None = None
    #: Of a cylinder or sphere, of a cone at the origin of its frame, or of the
    #: circle in the middle of a torus.
    radius: float | None = None
    #: Of the tube of a torus.
    minor_radius: float | None = None
    #: Between the axis of a cone and its wall. The cone opens towards z.
    half_angle: float | None = None


class Curve(NamedTuple):
    """The curve of an edge. Numbers that its kind does not have are None.

    The z axis of the frame is the direction of a line. For the other kinds it is
    square to the plane of the curve, and x is the main axis.
    """

    #: "line", "circle", "ellipse", "parabola", "hyperbola", or without numbers
    #: "intersection" for a curve in which two surfaces meet, and "nurbs".
    kind: str
    frame: Frame | None = None
    #: Of a circle, or the half axis along x.
    radius: float | None = None
    #: The half axis along y.
    minor_radius: float | None = None
    #: From the vertex of a parabola, at the origin, to its focus.
    focal: float | None = None


def number(id: int) -> int | None:
    """The number of a face, edge or vertex, or None."""
    return None if id == NONE else id


def vec3(v: Any) -> Vec3:
    return Vec3(v.x, v.y, v.z)


def frame_of(f: Any) -> Frame:
    return Frame(vec3(f.origin), vec3(f.z), vec3(f.x))


def box_of(b: Any) -> Box | None:
    """None for the empty box."""
    return Box(vec3(b.min), vec3(b.max)) if b.min.x <= b.max.x else None


def struct(v: Any, what: str) -> HwVec3:
    return HwVec3(*numbers(v, 3, what))


def maybe(v: Any, what: str) -> Any:
    """A point or direction that may be left out, for a pointer that may be null."""
    return None if v is None else byref(struct(v, what))


def axis(origin: Any, direction: Any, what: str = "direction") -> HwAxis:
    return HwAxis(struct(origin, "about"), struct(direction, what))


def frame_struct(at: Frame) -> HwFrame:
    return HwFrame(HwVec3(*at.origin), HwVec3(*at.z), HwVec3(*at.x))


def placement(at: Any) -> HwFrame | None:
    """A frame, or a point for a frame along the world axes, or None."""
    if at is None:
        return None
    if isinstance(at, Frame):
        return frame_struct(at)
    return HwFrame(HwVec3(*numbers(at, 3, "at")), HwVec3(0.0, 0.0, 1.0), HwVec3(1.0, 0.0, 0.0))


def plane(at: Any, more: tuple[Any, ...] = ()) -> HwAxis:
    """The plane of a frame, or the level plane through a point."""
    if isinstance(at, Frame):
        return HwAxis(HwVec3(*at.origin), HwVec3(*at.z))
    return HwAxis(HwVec3(*loose(at, more, 3, "at")), HwVec3(0.0, 0.0, 1.0))


def mesh_options(chord: Any, angle: Any) -> HwMeshOptions:
    try:
        return HwMeshOptions(chord, angle)
    except TypeError:
        return HwMeshOptions(real(chord, "the chord"), real(angle, "the angle"))


def rows(values: Any, kind: Any, width: int, what: str) -> Any:
    """Rows of numbers as an array of a structure. A buffer of doubles, such as a
    numpy array, is copied as a whole."""
    try:
        view = memoryview(values)
    except TypeError:
        pass
    else:
        shape = view.shape or ()
        if not shape or math.prod(shape[1:]) != width:
            raise ArgumentError(f"`{what}` must have {width} numbers in every row")
        if view.format in ("d", "<d", "=d") and view.c_contiguous:
            return (kind * shape[0]).from_buffer_copy(view)
        values = view.tolist()
    out: list[Any]
    if width == 3:
        out = [numbers(row, 3, what) for row in values]
    else:
        try:
            out = [(numbers(a, 3, what), numbers(b, 3, what)) for a, b in values]
        except (TypeError, ValueError):
            raise ArgumentError(f"`{what}` must be pairs of an origin and a direction") from None
    return (kind * len(out))(*out)
