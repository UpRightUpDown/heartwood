"""Points, frames and the results of measurements, and how they turn into the
structures of the C interface."""

import math
from dataclasses import dataclass
from typing import NamedTuple

from ._library import (
    NONE,
    ArgumentError,
    HwAxis,
    HwFrame,
    HwMeshOptions,
    HwVec3,
)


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
    square to `z`. Without `x` the frame picks one."""

    origin: Vec3 = ORIGIN
    z: Vec3 = Z
    x: Vec3 | None = None

    def __post_init__(self):
        z = Vec3(*self.z).unit()
        if self.x is None:
            x = Vec3(1.0, 0.0, 0.0) if abs(z.x) < 0.9 else Vec3(0.0, 1.0, 0.0)
        else:
            x = Vec3(*self.x).unit()
        x = x - z * x.dot(z)
        if x.length < 1e-9:
            raise ArgumentError("z and x of a frame point the same way")
        object.__setattr__(self, "origin", Vec3(*self.origin))
        object.__setattr__(self, "z", z)
        object.__setattr__(self, "x", x.unit())

    @property
    def y(self):
        return self.z.cross(self.x)

    def point(self, x, y, z=0.0):
        """The point with these coordinates in the frame."""
        return self.origin + self.x * x + self.y * y + self.z * z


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
    """Mass properties with density 1."""

    volume: float
    area: float
    centroid: Vec3
    #: Three rows, about the centroid and along the world axes.
    inertia: tuple
    #: Estimated error of the volume.
    error: float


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
    kind: str
    id: int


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


def struct(v):
    x, y, z = v
    return HwVec3(x, y, z)


def axis(origin, direction):
    return HwAxis(struct(origin), struct(direction))


def placement(at):
    """A frame, or a point for a frame along the world axes, or None."""
    if at is None:
        return None
    if not isinstance(at, Frame):
        x, y, z = at
        at = Frame(Vec3(x, y, z))
    return HwFrame(struct(at.origin), struct(at.z), struct(at.x))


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
            raise ArgumentError(f"{what} must have {width} numbers in every row")
        if view.format in ("d", "<d", "=d") and view.c_contiguous:
            return (kind * view.shape[0]).from_buffer_copy(view)
        values = view.tolist()
    if width == 3:
        out = [(x, y, z) for x, y, z in values]
    else:
        out = [(tuple(a), tuple(b)) for a, b in values]
        if any(len(p) != 3 for row in out for p in row):
            raise ArgumentError(f"{what} must be pairs of an origin and a direction")
    return (kind * len(out))(*out)
