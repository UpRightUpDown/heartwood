"""Points, frames and the results of measurements, and how they turn into the
structures of the C interface."""

import math
import operator
from dataclasses import dataclass
from reprlib import repr as short
from typing import ClassVar, NamedTuple

from ._library import (
    NONE,
    ArgumentError,
    HwAxis,
    HwFrame,
    HwMeshOptions,
    HwVec3,
    KindError,
)


def whole(value, bits, what):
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


def text(value, what):
    """Text for the C interface, where a zero character would end it."""
    if not isinstance(value, str):
        raise KindError(f"{what} must be text, not {short(value)}")
    if "\0" in value:
        raise ArgumentError(f"{what} has a zero character in it")
    try:
        return value.encode()
    except UnicodeEncodeError:
        raise ArgumentError(f"{what} cannot be written as UTF-8") from None


def numbers(values, count, what):
    """The two or three numbers of the argument that is called `what`."""
    try:
        out = tuple(math.ldexp(v, 0) for v in values)
    except (TypeError, OverflowError):
        out = ()
    if len(out) != count:
        words = {2: "two", 3: "three"}[count]
        raise ArgumentError(f"`{what}` needs {words} numbers, not {short(values)}")
    return out


class Vec3(NamedTuple):
    """A point or a direction. It is a tuple that can calculate: `a + b`, `a - b`,
    `2 * a`, `a / 2`, `-a`. Every function takes any three numbers instead."""

    x: float
    y: float
    z: float

    def __add__(self, other):
        x, y, z = other
        return Vec3(self.x + x, self.y + y, self.z + z)

    __radd__ = __add__

    def __sub__(self, other):
        x, y, z = other
        return Vec3(self.x - x, self.y - y, self.z - z)

    def __rsub__(self, other):
        return -self + other

    def __mul__(self, factor):
        return Vec3(self.x * factor, self.y * factor, self.z * factor)

    __rmul__ = __mul__

    def __truediv__(self, factor):
        return Vec3(self.x / factor, self.y / factor, self.z / factor)

    def __neg__(self):
        return Vec3(-self.x, -self.y, -self.z)

    def dot(self, other):
        x, y, z = other
        return self.x * x + self.y * y + self.z * z

    def cross(self, other):
        x, y, z = other
        return Vec3(self.y * z - self.z * y, self.z * x - self.x * z, self.x * y - self.y * x)

    @property
    def length(self):
        return math.hypot(*self)

    def unit(self):
        """The same direction with length 1."""
        length = self.length
        if not 0 < length < math.inf:
            raise ArgumentError(f"{self} has no direction")
        return self / length


ORIGIN = Vec3(0.0, 0.0, 0.0)
Z = Vec3(0.0, 0.0, 1.0)


@dataclass(frozen=True)
class Frame:
    """A place with directions. `z` and `x` may have any length, and `x` is made
    square to `z`. Without `x` the frame picks one.

    `Frame.XY`, `Frame.XZ` and `Frame.YZ` lie at the origin, with their x and y
    along the two world axes of their name. So z is up for XY, to the front (the
    direction of -y) for XZ, and to the right (+x) for YZ.
    """

    origin: Vec3 = ORIGIN
    z: Vec3 = Z
    x: Vec3 | None = None

    XY: ClassVar["Frame"]
    XZ: ClassVar["Frame"]
    YZ: ClassVar["Frame"]

    def __post_init__(self):
        z = Vec3(*numbers(self.z, 3, "z")).unit()
        if self.x is None:
            x = Vec3(1.0, 0.0, 0.0) if abs(z.x) < 0.9 else Vec3(0.0, 1.0, 0.0)
        else:
            x = Vec3(*numbers(self.x, 3, "x")).unit()
        x = x - z * x.dot(z)
        if x.length < 1e-9:
            raise ArgumentError("z and x of a frame point the same way")
        object.__setattr__(self, "origin", Vec3(*numbers(self.origin, 3, "origin")))
        object.__setattr__(self, "z", z)
        object.__setattr__(self, "x", x.unit())

    @property
    def y(self):
        return self.z.cross(self.x)

    def point(self, x, y, z=0.0):
        """The point with these coordinates in the frame."""
        return self.origin + self.x * x + self.y * y + self.z * z

    def at(self, origin):
        """The same directions at another point."""
        return Frame(origin, self.z, self.x)


Frame.XY = Frame(x=(1, 0, 0))
Frame.XZ = Frame(z=(0, -1, 0), x=(1, 0, 0))
Frame.YZ = Frame(z=(1, 0, 0), x=(0, 1, 0))


class Box(NamedTuple):
    """The smallest box along the world axes around something."""

    min: Vec3
    max: Vec3

    @property
    def size(self):
        return self.max - self.min

    @property
    def center(self):
        return (self.min + self.max) / 2


class Mass(NamedTuple):
    """Mass properties. `Body.mass` has them for density 1, so that the mass is the
    volume."""

    volume: float
    area: float
    centroid: Vec3
    #: Three rows, about the centroid and along the world axes.
    inertia: tuple
    #: Estimated error of the volume.
    error: float
    #: Estimated error of the area.
    area_error: float
    mass: float

    def of_density(self, density):
        """The same for a material with this many kilograms per cubic metre, such as
        7850 for steel. `mass` is then in kilograms, and `inertia` in kilograms
        times square millimetres. This takes lengths to be millimetres."""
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


def number(id):
    """The number of a face, edge or vertex, or None."""
    return None if id == NONE else id


def vec3(v):
    return Vec3(v.x, v.y, v.z)


def frame_of(f):
    return Frame(vec3(f.origin), vec3(f.z), vec3(f.x))


def box_of(b):
    """None for the empty box."""
    return Box(vec3(b.min), vec3(b.max)) if b.min.x <= b.max.x else None


def struct(v, what):
    return HwVec3(*numbers(v, 3, what))


def axis(origin, direction, what="direction"):
    return HwAxis(struct(origin, "about"), struct(direction, what))


def placement(at):
    """A frame, or a point for a frame along the world axes, or None."""
    if at is None:
        return None
    if not isinstance(at, Frame):
        at = Frame(numbers(at, 3, "at"))
    return HwFrame(HwVec3(*at.origin), HwVec3(*at.z), HwVec3(*at.x))


def plane(at):
    """The plane of a frame, or the level plane through a point."""
    if not isinstance(at, Frame):
        at = Frame(numbers(at, 3, "at"))
    return HwAxis(HwVec3(*at.origin), HwVec3(*at.z))


def mesh_options(chord, angle):
    return HwMeshOptions(chord, angle)


def rows(values, kind, width, what):
    """Rows of numbers as an array of a structure. A buffer of doubles, such as a
    numpy array, is copied as a whole."""
    try:
        view = memoryview(values)
    except TypeError:
        pass
    else:
        if view.ndim == 0 or math.prod(view.shape[1:]) != width:
            raise ArgumentError(f"`{what}` must have {width} numbers in every row")
        if view.format in ("d", "<d", "=d") and view.c_contiguous:
            return (kind * view.shape[0]).from_buffer_copy(view)
        values = view.tolist()
    if width == 3:
        out = [numbers(row, 3, what) for row in values]
    else:
        try:
            out = [(numbers(a, 3, what), numbers(b, 3, what)) for a, b in values]
        except (TypeError, ValueError):
            raise ArgumentError(f"`{what}` must be pairs of an origin and a direction") from None
    return (kind * len(out))(*out)
