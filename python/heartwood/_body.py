"""Bodies, their faces, edges and vertices, and everything that can be done with
them."""

from __future__ import annotations

import math
import os
from ctypes import byref, c_double, c_int32, c_size_t, c_uint32, c_uint64, pointer
from typing import TYPE_CHECKING, Any, Callable, Iterable, Sequence, TypeVar, Union, overload

from ._library import (
    NONE,
    ArgumentError,
    Handle,
    HeartwoodError,
    HwAxis,
    HwBox,
    HwClosest,
    HwCounts,
    HwEdge,
    HwEdgeFilter,
    HwFace,
    HwFaceFilter,
    HwFin,
    HwFrame,
    HwHit,
    HwHole,
    HwMass,
    HwImageOptions,
    HwPlace,
    HwTransform,
    HwVec2,
    HwVec3,
    HwVertex,
    InvalidBodyError,
    KindError,
    Object,
    contents,
    handles,
    library,
    listed,
    warn,
)
from ._mesh import Mesh, edge_line, mesh, mesh_face
from ._values import (
    ORIGIN,
    At,
    Box,
    Closest,
    Curve,
    Frame,
    Hit,
    Mass,
    Place,
    Point,
    Surface,
    Vec3,
    Z,
    axis,
    box_of,
    frame_of,
    frame_struct,
    half,
    loose,
    maybe,
    missing,
    number,
    numbers,
    placement,
    real,
    rows,
    short,
    struct,
    text,
    vec3,
    whole,
)

if TYPE_CHECKING:
    from ._picture import Picture
    from typing import Literal

    from ._relate import Distance, Report, Section

_SIDES = ("outside", "inside", "boundary")
KINDS = ("nothing", "face", "edge", "vertex")
_SURFACES = ("plane", "cylinder", "cone", "sphere", "torus", "nurbs")
_CURVES = ("line", "circle", "ellipse", "parabola", "hyperbola", "intersection", "nurbs")
_BENDS = ("concave", "convex", "smooth")
_UNION, _SUBTRACT, _INTERSECT = range(3)
_OPERATIONS = {"union": _UNION, "subtract": _SUBTRACT, "intersect": _INTERSECT}

#: A body, or bodies in lists, which may hold lists themselves.
Bodies = Union["Body", Iterable["Bodies"]]


def made(function: Callable[..., None], *arguments: Any, name: str = "", rest: Any = ()) -> Body:
    """The body that a function makes. `rest` are the arguments after its place."""
    out = Handle()
    function(*arguments, byref(out), *rest)
    return Body(out, name)


def _reported(*arguments: Any, **options: Any) -> Any:
    from ._relate import reported

    return reported(*arguments, **options)


def bodies_of(things: Iterable[Any], done: str) -> list[Body]:
    """A list of bodies that are given one by one, in lists, or both."""
    out: list[Body] = []
    for thing in things:
        if isinstance(thing, Body):
            out.append(thing)
        elif isinstance(thing, (str, bytes)) or not hasattr(thing, "__iter__"):
            raise KindError(f"only bodies can be {done}, not {type(thing).__name__}")
        else:
            out += bodies_of(thing, done)
    return out


def _is_list(thing: Any) -> bool:
    return hasattr(thing, "__iter__") and not isinstance(thing, (str, bytes))


def body_of(thing: Any, what: str) -> Body:
    """The argument that has to be a body. ctypes would take a text for an object."""
    if not isinstance(thing, Body):
        raise KindError(f"{what} must be a Body, not {short(thing)}")
    return thing


def _hit(h: Any) -> Hit:
    return Hit(h.t, vec3(h.point), h.face, bool(h.enters))


def _chosen(value: Any, choices: Sequence[str], what: str) -> int:
    """The number of a word, or -1 for any."""
    if value is None:
        return -1
    if value not in choices:
        raise ArgumentError(f"{what} must be one of {', '.join(choices)}, not {short(value)}")
    return choices.index(value)


def _points(at: Any, what: str) -> list[Any]:
    """Places as frames, or as tuples of two or three numbers."""
    if isinstance(at, Frame):
        return [at]
    if not hasattr(at, "__iter__"):
        raise KindError(f"`{what}` must be a point, a frame, or a list of them, not {short(at)}")
    at = list(at)
    if at and all(hasattr(x, "__float__") for x in at):
        at = [at]
    out: list[Any] = []
    for one in at:
        if isinstance(one, Frame):
            out.append(one)
            continue
        try:
            size = len(one)
        except TypeError:
            size = 0
        if size not in (2, 3):
            raise ArgumentError(f"`{what}` needs points of two or three numbers, not {short(one)}")
        out.append(numbers(one, size, what))
    return out


def _pair(value: Any, what: str, names: str) -> tuple[float, float]:
    try:
        a, b = value
        return real(a, what), real(b, what)
    except (TypeError, ValueError):
        raise ArgumentError(f"`{what}` needs two numbers, {names}, not {short(value)}") from None


class Body(Object):
    """A solid. It never changes: every operation gives a new body, which shares
    memory with the old one.

    `a + b` is the union, `a - b` cuts b from a, and `a & b` is what they have in
    common. `b` may be a list of bodies, which all go to the kernel at once. The new
    body has the name of `a`, and so has the result of every method of `a`.

    A cut or an intersection that changes nothing, or leaves nothing, gives a
    `HeartwoodWarning`.

    >>> plate = hw.block(40, 20, 5) - hw.cylinder(3, 5, at=(10, 10, 0))
    >>> plate
    <Body with 7 faces, 14 edges, 8 vertices>
    """

    __slots__ = ("_mass", "_name")

    def __init__(self, handle: Handle, name: str = "") -> None:
        # The same as in `Object`, without a call for every body.
        self._handle = handle
        self._as_parameter_ = handle.value
        self._mass: Mass | None = None
        self._name = name

    def __repr__(self) -> str:
        c, name = self._counts(), f" {self._name!r}" if self._name else ""
        return f"<Body{name} with {c.faces} faces, {c.edges} edges, {c.vertices} vertices>"

    def __reduce_ex__(self, protocol: Any) -> Any:
        # Heartwood's own format keeps every bit, and the numbers and tags of the faces.
        out, one = Handle(), handles([self])
        library.hw_native_bytes(*one, None, byref(out))
        return _unpickled, (contents(out), self._name)

    def _repr_png_(self) -> bytes | None:
        """What a notebook shows."""
        try:
            return None if self.is_empty else self.image()
        except HeartwoodError:
            return None

    @property
    def name(self) -> str:
        """The name that `named` or a STEP file gave, or an empty text."""
        return self._name

    def named(self, name: str) -> Body:
        """The same body with a name, which STEP files keep.

        >>> hw.sphere(5).named("Ball").name
        'Ball'
        """
        text(name, "the name")
        return made(library.hw_copy, self, name=name)

    def _made(self, function: Callable[..., None], *arguments: Any) -> Body:
        """The body that a function makes of this one. It keeps the name."""
        out = Handle()
        function(self, *arguments, byref(out))
        return Body(out, self._name)

    def _ids(self, parts: Any, kind: type[Part]) -> tuple[Any, int]:
        """An array with the numbers of some of the body's faces or edges, and how many there
        are. They are given as such, as numbers, or in lists. A face stands for its edges
        where edges are needed."""
        ids: list[int] = []

        def add(part: Any) -> None:
            if isinstance(part, Part):
                if part.body is not self:
                    raise ArgumentError(
                        f"{part!r} belongs to another body. Every operation makes a new body, so "
                        "find the part again there"
                    )
                if isinstance(part, Face) and kind is Edge:
                    ids.extend(edge.id for edge in part.edges)
                    return
                if not isinstance(part, kind):
                    raise KindError(f"a {kind.__name__.lower()} is needed here, not {part!r}")
                ids.append(part.id)
            elif _is_list(part):
                for one in part:
                    add(one)
            else:
                ids.append(whole(part, 32, f"the number of the {kind.__name__.lower()}"))

        add(parts)
        ids = list(dict.fromkeys(ids))
        return (c_uint32 * len(ids))(*ids), len(ids)

    # Booleans

    def _combine(self, others: Any, count: int, operation: int) -> Body:
        out, notes = Handle(), Handle()
        library.hw_boolean_all(
            self, others, count, operation, byref(out), None, byref(notes)
        )
        if notes.value:
            warn(contents(notes).decode())
        return Body(out, self._name)

    def __add__(self, other: Bodies) -> Body:
        if isinstance(other, Body):
            return self._made(library.hw_union, other)
        if not _is_list(other):
            return NotImplemented
        return self._combine(*handles(bodies_of(other, "united")), _UNION)

    def __radd__(self, other: Any) -> Body:
        # `sum(bodies)` starts with 0.
        return self if isinstance(other, int) and other == 0 else NotImplemented

    def __sub__(self, other: Bodies) -> Body:
        if isinstance(other, Body):
            return self._combine(byref(other._handle), 1, _SUBTRACT)
        if not _is_list(other):
            return NotImplemented
        return self._combine(*handles(bodies_of(other, "cut from a body")), _SUBTRACT)

    def __and__(self, other: Bodies) -> Body:
        if isinstance(other, Body):
            return self._combine(byref(other._handle), 1, _INTERSECT)
        if not _is_list(other):
            return NotImplemented
        return self._combine(*handles(bodies_of(other, "intersected")), _INTERSECT)

    __or__ = __add__

    # With `report=True` these give a pair of the body and a `Report`, which says what
    # became of each face, edge and vertex.

    @overload
    def union(self, *others: Bodies, report: Literal[False] = False) -> Body: ...
    @overload
    def union(self, *others: Bodies, report: Literal[True]) -> tuple[Body, Report]: ...
    def union(self, *others: Any, report: bool = False) -> Any:
        """Joins this body with others, given one by one or in a list. Bodies that only touch
        become one as well, where they share a part of a face.

        >>> tower = hw.block(4, 4, 4).union(hw.block(2, 2, 2, at=(1, 1, 4)))
        >>> round(tower.volume, 9)
        72.0
        """
        inputs = bodies_of((self, *others), "united")
        if not report:
            return self._combine(*handles(inputs[1:]), _UNION)
        call = library.hw_union_all, *handles(inputs)
        return _reported(*call, inputs=inputs, name=self._name)

    @overload
    def intersect(self, *others: Bodies, report: Literal[False] = False) -> Body: ...
    @overload
    def intersect(self, *others: Bodies, report: Literal[True]) -> tuple[Body, Report]: ...
    def intersect(self, *others: Any, report: bool = False) -> Any:
        """What this body and all of the others have in common.

        >>> hw.block(4, 4, 4).intersect(hw.block(4, 4, 4, at=(1, 1, 1))).volume
        27.0
        """
        inputs = bodies_of((self, *others), "intersected")
        if not report:
            return self._combine(*handles(inputs[1:]), _INTERSECT)
        if len(inputs) != 2:
            raise ArgumentError("a report about an intersection needs one other body")
        return _reported(library.hw_boolean, *inputs, _INTERSECT, inputs=inputs, name=self._name)

    @overload
    def subtract(self, *tools: Bodies, report: Literal[False] = False) -> Body: ...
    @overload
    def subtract(self, *tools: Bodies, report: Literal[True]) -> tuple[Body, Report]: ...
    def subtract(self, *tools: Any, report: bool = False) -> Any:
        """Cuts bodies from this one, given one by one or in a list. Tools that are
        clear of each other are cut together, which is much faster than one by
        one. A tool may end in a face of the body: it need not stick out.

        >>> drills = hw.cylinder(2, 5, at=(5, 5, 0)).linear_pattern(4, (10, 0, 0))
        >>> len(hw.block(40, 10, 5).subtract(drills).faces)
        10
        """
        cut = bodies_of(tools, "cut from a body")
        if not report:
            return self._combine(*handles(cut), _SUBTRACT)
        call = library.hw_subtract_all, self, *handles(cut)
        return _reported(*call, inputs=(self, *cut), name=self._name)

    def hole(
        self,
        at: At | Iterable[At],
        diameter: float | None = None,
        depth: float | None = None,
        *,
        radius: float | None = None,
        counterbore: tuple[float, float] | None = None,
        countersink: float | tuple[float, float] | None = None,
    ) -> Body:
        """Drills a round hole at a place, or at each of a list of places.

        A place is the point where the hole starts, on the face that is drilled. From a point
        the hole goes down, against z. From a `Frame` it goes against the z axis of the frame,
        as if that stood on the face and looked out of it. A point of two numbers, x and y,
        starts at the top of the body.

        Without a `depth` the hole goes through everything below. `counterbore=(diameter,
        depth)` makes room for a cylindrical head, and `countersink=(diameter, angle)` for a
        flat one, where the angle in radians is that of the whole cone and 90 degrees when it is
        left out.

        >>> plate = hw.block(60, 40, 10)
        >>> screws = hw.grid_points((2, 2), (40, 20), first=(10, 10))
        >>> part = plate.hole(screws, 5.5, counterbore=(10, 5.4))
        >>> round(plate.volume - part.volume, 3)
        2133.613
        >>> side = plate.hole(hw.Frame.XZ.at(30, 0, 5), diameter=4, depth=12)
        >>> round(plate.volume - side.volume, 3)
        150.796
        """
        places = _points(at, "at")
        if any(len(p) == 2 for p in places if not isinstance(p, Frame)):
            around = self.bounds
            top = around.max.z if around else 0.0
            places = [p if isinstance(p, Frame) or len(p) == 3 else (*p, top) for p in places]
        frames: list[Any] = [placement(p) for p in places]
        array = (HwFrame * len(frames))(*frames)
        if radius is None and diameter is None:
            missing("diameter of the hole")
        wide = 2 * real(half(radius, diameter), "the radius")
        form = HwHole(wide, 0.0 if depth is None else real(depth, "the depth"))
        if depth is not None and form.depth == 0:
            raise ArgumentError("the depth of the hole is 0. Leave it out for a hole through all")
        if counterbore is not None:
            form.counterbore_diameter, form.counterbore_depth = _pair(
                counterbore, "counterbore", "the diameter and the depth"
            )
        if countersink is not None:
            if hasattr(countersink, "__float__"):
                countersink = (real(countersink, "countersink"), math.pi / 2)
            form.countersink_diameter, form.countersink_angle = _pair(
                countersink, "countersink", "the diameter and the angle"
            )
        out, notes = Handle(), Handle()
        library.hw_hole(self, array, len(places), byref(form), byref(out), None, byref(notes))
        if notes.value:
            warn(contents(notes).decode())
        return Body(out, self._name)

    # Edits of faces

    def offset(self, distance: float, faces: Any = None) -> Body:
        """Moves faces outwards by a distance, or inwards when it is negative, and lets the
        ones around them follow. Without `faces`, all of them move. Edges stay sharp.

        >>> cube = hw.block(10, 10, 10)
        >>> round(cube.offset(1).volume, 6)
        1728.0
        >>> round(cube.offset(-2, cube.find_faces(normal=(0, 0, 1))).volume, 6)
        800.0
        """
        if faces is None:
            return self._made(library.hw_offset_body, distance)
        return self._made(library.hw_offset_faces, *self._ids(faces, Face), distance)

    def shell(self, thickness: float, open: Any = ()) -> Body:
        """Hollows the body out and leaves a wall along its faces. The faces in `open` get no
        wall. Without any, the hollow is closed. The wall lies inside of the faces, or outside
        of them when the thickness is negative.

        >>> cube = hw.block(10, 10, 10)
        >>> cup = cube.shell(1, open=cube.find_face(facing=(0, 0, 1)))
        >>> round(cup.volume, 6)
        424.0
        """
        return self._made(library.hw_shell, *self._ids(open, Face), thickness)

    def draft(self, faces: Any, angle: float, pull: Point = Z, about: Point = ORIGIN) -> Body:
        """Tilts faces by an angle, so that the part comes out of its mould in the direction
        `pull`. With a positive angle it gets narrower that way. The faces stay where they are
        in the plane through `about` square to `pull`.

        >>> cube = hw.block(10, 10, 10)
        >>> walls = [f for f in cube.faces if abs(f.normal.z) < 0.5]
        >>> round(cube.draft(walls, math.atan(0.1)).volume, 6)
        813.333333
        """
        plane = byref(axis(about, pull, "pull"))
        return self._made(library.hw_draft, *self._ids(faces, Face), plane, angle)

    def move_faces(self, faces: Any, by: Point) -> Body:
        """Moves some faces by a vector and lets the ones around them follow.

        >>> plate = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(5, 5, 0))
        >>> moved = plate.move_faces(plate.find_faces("cylinder"), (8, 0, 0))
        >>> moved.locate((13, 5, 2)).side
        'outside'
        """
        m = HwTransform()
        for i, x in enumerate(numbers(by, 3, "by")):
            m.m[i][i], m.m[i][3] = 1.0, x
        return self._made(library.hw_move_faces, *self._ids(faces, Face), byref(m))

    def delete_faces(self, faces: Any) -> Body:
        """Takes faces away and lets the ones around them grow until they close the gap. This
        removes a hole, a pocket, a boss or a chamfer when all of its faces are named.

        >>> plate = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(5, 5, 0))
        >>> round(plate.delete_faces(plate.find_faces("cylinder")).volume, 6)
        1000.0
        """
        return self._made(library.hw_delete_faces, *self._ids(faces, Face))

    def fillet(self, edges: Any, radius: float) -> Body:
        """Rounds edges with a radius.

        `edges` holds edges, their numbers, or faces, which stand for the edges around them.
        Edges that go on smoothly from these are rounded too, because a round cannot stop
        there. An edge that sticks out loses material, and an inner one gets some. A
        `BlendError` names the edge where the round does not fit or cannot be exact.

        >>> block = hw.block(20, 10, 5)
        >>> part = block.fillet(block.find_edges(parallel=(0, 0, 1)), 2)
        >>> round(part.volume, 3)
        982.832
        """
        return self._blended(library.hw_fillet, edges, radius)

    def chamfer(self, edges: Any, distance: float) -> Body:
        """Cuts edges off, at the same distance from the edge on both faces.

        It takes the same `edges` as `fillet`.

        >>> pin = hw.cylinder(5, 20)
        >>> part = pin.chamfer(pin.find_face(facing=(0, 0, 1)), 1)
        >>> round(pin.volume - part.volume, 3)
        14.661
        """
        return self._blended(library.hw_chamfer, edges, distance)

    def _blended(self, function: Callable[..., None], edges: Any, size: float) -> Body:
        out = Handle()
        function(self, *self._ids(edges, Edge), size, byref(out), None)
        return Body(out, self._name)

    # Transforms

    @overload
    def translate(self, by: Point, /) -> Body: ...
    @overload
    def translate(self, x: float, y: float, z: float) -> Body: ...
    def translate(self, x: Any, y: Any = None, z: Any = None) -> Body:
        """Moves the body by a vector.

        >>> hw.block(1, 1, 1).translate(5, 0, 0).bounds.min
        Vec3(x=5.0, y=0.0, z=0.0)
        """
        if z is None:
            x, y, z = numbers(x if y is None else (x, y), 3, "by")
        return self._made(library.hw_translate, x, y, z)

    def rotate(self, angle: float, direction: Point = Z, about: Point = ORIGIN) -> Body:
        """Turns by an angle in radians, right-handed about the line through `about`
        in this direction. `math.radians(90)` is a quarter turn.

        >>> import math
        >>> hw.block(5, 1, 1).rotate(math.radians(90)).bounds.max.y
        5.0
        """
        return self._made(library.hw_rotate, byref(axis(about, direction)), angle)

    def scale(self, factor: float, about: Point = ORIGIN) -> Body:
        """Makes the body larger or smaller by one factor in all directions.

        >>> hw.block(1, 2, 3).scale(2).volume
        48.0
        """
        return self._made(library.hw_scale, byref(struct(about, "about")), factor)

    def mirror(self, normal: Point, about: Point = ORIGIN) -> Body:
        """Mirrors in the plane through `about` with this normal.

        >>> hw.block(1, 2, 3).mirror((1, 0, 0)).bounds.min.x
        -1.0
        """
        return self._made(library.hw_mirror, byref(axis(about, normal, "normal")))

    def place(self, at: At) -> Body:
        """Moves the body so that the world frame lands on a frame or point.

        >>> hw.cylinder(2, 10).place(hw.Frame.YZ).bounds.max.x
        10.0
        """
        return self._made(library.hw_place, placement(at))

    def transform(self, matrix: Iterable[Iterable[float]]) -> Body:
        """Applies a matrix of three or four rows and four columns, with the shift
        in the last column. It must scale all directions alike and must not
        shear.

        >>> moved = hw.block(1, 1, 1).transform([[1, 0, 0, 7], [0, 1, 0, 0], [0, 0, 1, 0]])
        >>> moved.bounds.min.x
        7.0
        """
        table = [tuple(row) for row in matrix]
        last = table[3:]
        if len(table) < 3 or last not in ([], [(0, 0, 0, 1)]) or {*map(len, table)} != {4}:
            raise ArgumentError("the matrix must have rows of 4, and 0 0 0 1 as its fourth row")
        m = HwTransform()
        for i, row in enumerate(table[:3]):
            m.m[i][:] = numbers(row, 4, f"row {i} of the matrix")
        return self._made(library.hw_transform, byref(m))

    # Copies

    def linear_pattern(self, count: int, step: Point) -> list[Body]:
        """A list with this body and copies of it, each moved by the vector `step`
        from the one before.

        >>> [b.bounds.min.x for b in hw.block(1, 1, 1).linear_pattern(3, (5, 0, 0))]
        [0.0, 5.0, 10.0]
        """
        x, y, z = numbers(step, 3, "step")
        count = whole(count, 32, "the count")
        return [self.translate(i * x, i * y, i * z) if i else self for i in range(count)]

    def grid_pattern(self, counts: Iterable[int], steps: Point) -> list[Body]:
        """A list with this body and copies of it in rows and columns, and in layers when
        there are three numbers. The steps go along x, y and z.

        >>> plate = hw.block(50, 30, 4)
        >>> hole = hw.cylinder(2, 4, at=(5, 5, 0))
        >>> len((plate - hole.grid_pattern((5, 3), (10, 10))).faces)
        21
        """
        return self.at_points(grid_points(counts, steps))

    def round_pattern(
        self, count: int, direction: Point = Z, about: Point = ORIGIN, angle: float | None = None
    ) -> list[Body]:
        """A list with this body and copies of it, each turned by `angle` from the
        one before, as in `rotate`. Without an angle they share a full turn.

        >>> disc = hw.cylinder(30, 5) - hw.cylinder(3, 5, at=(20, 0, 0)).round_pattern(6)
        >>> len(disc.faces)
        9
        """
        count = whole(count, 32, "the count")
        if angle is None:
            angle = math.tau / max(count, 1)
        elif abs(real(angle, "the angle")) > math.tau + 1e-9:
            raise ArgumentError(
                f"the angle is {angle} radians, but a full turn is 6.28. Angles are in radians, "
                "not in degrees"
            )
        turns = (math.fmod(i * angle, math.tau) for i in range(1, count))
        return [self, *(self.rotate(turn, direction, about) for turn in turns)][:count]

    def at_points(self, points: Iterable[At]) -> list[Body]:
        """A copy of this body at each point, as a list. The origin of the world lands on the
        point. A point may have two numbers, for z = 0, or be a `Frame`, which turns the copy
        as well.

        >>> feet = hw.cylinder(3, 8).at_points([(5, 5, -8), (35, 5, -8), (20, 25, -8)])
        >>> table = hw.block(40, 30, 2) + feet
        >>> len(table.faces)
        12
        """
        out = []
        for p in _points(points, "points"):
            if isinstance(p, Frame):
                out.append(self.place(p))
            else:
                out.append(self._made(library.hw_translate, *p, *([0.0] * (3 - len(p)))))
        return out

    # Measurements

    @property
    def mass(self) -> Mass:
        """Volume, area, centroid and inertia with density 1. For a material use
        `body.mass.of_density(7850)`, in kilograms per cubic metre."""
        if self._mass is None:
            m = HwMass()
            library.hw_mass(self, byref(m))
            inertia = tuple(tuple(row) for row in m.inertia)
            centroid = vec3(m.centroid) if m.volume else None
            self._mass = Mass(m.volume, m.area, centroid, inertia, m.error, m.volume)
        return self._mass

    @property
    def volume(self) -> float:
        """The volume, in cubic millimetres."""
        return self.mass.volume

    @property
    def area(self) -> float:
        """The area of all faces, in square millimetres."""
        return self.mass.area

    @property
    def centroid(self) -> Vec3 | None:
        """The centre of mass, or None for an empty body."""
        return self.mass.centroid

    @property
    def bounds(self) -> Box | None:
        """A box along the axes around the body, or None when it is empty. It is the smallest
        one for bodies of planes, cylinders and cones. A piece of a ring or of a free-form
        surface can make it larger."""
        out = HwBox()
        library.hw_bounds(self, byref(out))
        return box_of(out)

    # Questions

    def locate(self, point: Point, tolerance: float = 1e-7) -> Place:
        """Whether a point is inside, outside, or within `tolerance` of a face.

        >>> hw.block(2, 2, 2).locate((1, 1, 1)).side
        'inside'
        """
        return self._locate([point], tolerance, "point")[0]

    def locate_many(self, points: Any, tolerance: float = 1e-7) -> list[Place]:
        """`locate` for many points: a list, or a buffer of doubles with three
        columns such as a numpy array.

        >>> [p.side for p in hw.sphere(5).locate_many([(0, 0, 0), (5, 0, 0), (9, 0, 0)])]
        ['inside', 'boundary', 'outside']
        """
        return self._locate(points, tolerance, "points")

    def _locate(self, points: Any, tolerance: float, what: str) -> list[Place]:
        points = rows(points, HwVec3, 3, what)
        out = (HwPlace * len(points))()
        library.hw_locate(self, points, len(points), tolerance, out)
        return [Place(_SIDES[p.side], number(p.face)) for p in out]

    def contains(self, point: Point, tolerance: float = 1e-7) -> bool:
        """Whether a point is inside the body or on its boundary.

        >>> hw.sphere(5).contains((3, 0, 0)), hw.sphere(5).contains((6, 0, 0))
        (True, False)
        """
        return self.locate(point, tolerance).side != "outside"

    def closest(self, point: Point) -> Closest | None:
        """The place of the boundary that is closest to a point, or None when the
        body is empty.

        >>> hw.block(2, 2, 2).closest((1, 1, 5)).distance
        3.0
        """
        return self.closest_many([numbers(point, 3, "point")])[0]

    def closest_many(self, points: Any) -> list[Closest | None]:
        """`closest` for many points, given as in `locate_many`.

        >>> [c.kind for c in hw.block(2, 2, 2).closest_many([(1, 1, 5), (3, 3, 3)])]
        ['face', 'vertex']
        """
        points = rows(points, HwVec3, 3, "points")
        out = (HwClosest * len(points))()
        library.hw_closest(self, points, len(points), out)
        return [
            Closest(vec3(c.point), c.distance, KINDS[c.kind], c.id) if c.kind else None
            for c in out
        ]

    def raycast(self, origin: Point, direction: Point) -> list[Hit]:
        """All places where a ray goes into or out of the body, in order.

        >>> [hit.point.z for hit in hw.sphere(5).raycast((0, 0, 9), (0, 0, -1))]
        [5.0, -5.0]
        """
        return self.raycast_many([(origin, direction)])[0]

    def raycast_many(self, rays: Any) -> list[list[Hit]]:
        """The hits of each ray. Rays are pairs of an origin and a direction, or a
        buffer of doubles with six numbers in every row.

        >>> rays = [((0, 0, 9), (0, 0, -1)), ((7, 0, 9), (0, 0, -1))]
        >>> [len(hits) for hits in hw.sphere(5).raycast_many(rays)]
        [2, 0]
        """
        rays = rows(rays, HwAxis, 6, "rays")
        starts = (c_size_t * (len(rays) + 1))()
        hits = listed(
            library.hw_ray_hits, HwHit, self, rays, len(rays), starts, room=4 * len(rays) + 8
        )
        return [[_hit(h) for h in hits[starts[i] : starts[i + 1]]] for i in range(len(rays))]

    def first_hits(self, rays: Any) -> list[Hit | None]:
        """The first hit of each ray, or None. Faster than `raycast_many`.

        >>> hw.sphere(5).first_hits([((0, 0, 9), (0, 0, -1))])[0].t
        4.0
        """
        rays = rows(rays, HwAxis, 6, "rays")
        out = (HwHit * len(rays))()
        library.hw_first_hits(self, rays, len(rays), out)
        return [_hit(h) if h.face != NONE else None for h in out]

    # Other bodies and planes

    def distance(self, other: Body) -> Distance:
        """The least distance to another body, or 0 when they touch or overlap.

        It is a number, and has `clash`, the `points` it is measured between, and the
        faces, edges or vertices that these are `on`. To ask about many bodies, use a
        `Group`.

        >>> float(hw.sphere(5).distance(hw.sphere(5, at=(12, 0, 0))))
        2.0
        """
        from ._relate import distance

        return distance(self, body_of(other, "the other body"))

    def closer_than(self, other: Body, clearance: float) -> bool:
        """Whether another body is less than `clearance` away. Quicker than
        `distance`.

        >>> hw.sphere(5).closer_than(hw.sphere(5, at=(12, 0, 0)), 3)
        True
        """
        out = c_int32()
        library.hw_closer_than(self, body_of(other, "the other body"), clearance, byref(out))
        return bool(out.value)

    def clash(self, other: Body) -> str | None:
        """None when two bodies are apart, "touch" when they meet without any space in
        common, and "overlap" when some space is in both.

        >>> hw.block(1, 1, 1).clash(hw.block(1, 1, 1, at=(1, 0, 0)))
        'touch'
        """
        from ._relate import CLASHES

        out = c_int32()
        library.hw_clash(self, body_of(other, "the other body"), byref(out))
        return CLASHES[out.value]

    @overload
    def section(self, at: At, /) -> Section: ...
    @overload
    def section(self, x: float, y: float, z: float, /) -> Section: ...
    def section(self, at: Any, *more: float) -> Section:
        """What a plane cuts out of the body, as a `Section`. `at` is a frame, for its
        x-y plane, or a point, for the level plane through it.

        The section lies right below the plane, on the side against its normal.

        >>> round(hw.sphere(5).section(0, 0, 3).area, 4)
        50.2655
        """
        from ._relate import Section

        return Section(self, at, *more)

    @overload
    def split(self, at: At, /) -> tuple[Body, Body]: ...
    @overload
    def split(self, x: float, y: float, z: float, /) -> tuple[Body, Body]: ...
    def split(self, at: Any, *more: float) -> tuple[Body, Body]:
        """The parts below and above a plane, given as for `section`. Either can be
        empty or have several lumps.

        >>> below, above = hw.block(1, 1, 5).split(0, 0, 2)
        >>> round(below.volume, 9), round(above.volume, 9)
        (2.0, 3.0)
        """
        from ._relate import split

        return split(self, at, more)

    def draw(self, view: str | Point = "iso", **options: Any) -> Picture:
        """The body as visible and hidden lines, as a `Picture`. The options are those of
        `heartwood.draw`.

        >>> hw.block(20, 10, 5).draw()
        <Picture with 12 lines, 3 of them hidden>
        """
        from ._picture import draw

        return draw(self, view=view, **options)

    # Checks

    def check(self, tolerance: float = 1e-6) -> None:
        """Raises `InvalidBodyError` when the topology or geometry has a fault. Gaps
        up to the tolerance are accepted.

        >>> hw.block(1, 1, 1).check()
        """
        library.hw_check(self, tolerance)

    def audit(self) -> None:
        """Checks by solid angles, independently of how the kernel tells inside from
        outside, that the body is closed and nowhere inside out. Much slower than
        `check`. Raises `InvalidBodyError`.

        >>> hw.torus(10, 3).audit()
        """
        library.hw_audit(self)

    @property
    def is_valid(self) -> bool:
        """Whether `check` finds nothing."""
        try:
            self.check()
        except InvalidBodyError:
            return False
        return True

    # Topology

    def _counts(self) -> HwCounts:
        out = HwCounts()
        library.hw_counts(self, byref(out))
        return out

    @property
    def is_empty(self) -> bool:
        """Whether the body has no faces."""
        return bool(self._counts().faces == 0)

    @property
    def faces(self) -> list[Face]:
        """All faces, in the order of their numbers. `find_faces` picks some of them."""
        return [Face(self, i) for i in listed(library.hw_faces, c_uint32, self)]

    @property
    def edges(self) -> list[Edge]:
        """All edges, in the order of their numbers. `find_edges` picks some of them."""
        return [Edge(self, i) for i in listed(library.hw_edges, c_uint32, self)]

    @property
    def vertices(self) -> list[Vertex]:
        """All corners, in the order of their numbers."""
        return [Vertex(self, v) for v in listed(library.hw_vertices, HwVertex, self)]

    @property
    def shells(self) -> list[list[Face]]:
        """The faces of each connected shell. A body with a hollow inside has one
        for the outside and one for the hollow."""
        faces, places = self.faces, listed(library.hw_shells, c_uint32, self)
        out: list[list[Face]] = [[] for _ in range(max(places, default=-1) + 1)]
        for face, i in zip(faces, places):
            out[i].append(face)
        return out

    def face(self, id: int) -> Face:
        """The face with this number.

        >>> hw.cylinder(2, 5).face(0)
        <Face 0: cylinder>
        """
        face = Face(self, id)
        face._read()
        return face

    def edge(self, id: int) -> Edge:
        """The edge with this number.

        >>> hw.cylinder(2, 5).edge(0)
        <Edge 0: circle>
        """
        edge = Edge(self, id)
        edge._read()
        return edge

    def vertex(self, id: int) -> Vertex:
        """The vertex with this number.

        >>> hw.block(1, 1, 1).vertex(0)
        <Vertex 0 at (0.0, 0.0, 0.0)>
        """
        out = HwVertex()
        library.hw_vertex(self, whole(id, 32, "the number of the vertex"), byref(out))
        return Vertex(self, out)

    def find_face(self, near: Point | None = None, facing: Point | None = None) -> Face:
        """The face that you would point at.

        It is the face closest to the point `near`. With a direction `facing`, only
        faces count whose outward normal there is less than 45 degrees away from
        it. With a direction alone it is the face that reaches farthest that way,
        so `find_face(facing=(0, 0, 1))` is the top. Raises `NotFoundError` when no
        face points that way.

        >>> part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
        >>> part.find_face(facing=(0, 0, 1)).normal
        Vec3(x=0.0, y=0.0, z=1.0)
        >>> part.find_face((10, 5, 2)).surface.radius
        2.0
        """
        out = c_uint32()
        library.hw_find_face(self, maybe(near, "near"), maybe(facing, "facing"), byref(out))
        return Face(self, out.value)

    def find_edge(self, near: Point, along: Point | None = None) -> Edge:
        """The edge closest to a point. With a direction `along`, only edges count
        that run less than 45 degrees away from it there, either way around.

        >>> hw.block(20, 10, 5).find_edge((0, 0, 0), along=(1, 0, 0)).length
        20.0
        """
        out = c_uint32()
        near_ = byref(struct(near, "near"))
        library.hw_find_edge(self, near_, maybe(along, "along"), byref(out))
        return Edge(self, out.value)

    def find_faces(
        self,
        kind: str | None = None,
        *,
        normal: Point | None = None,
        axis: Point | None = None,
        radius: float | None = None,
        diameter: float | None = None,
        outward: bool | None = None,
        touching: Point | None = None,
        tag: int | None = None,
    ) -> list[Face]:
        """All faces that fit each condition that is given.

        - `kind`: "plane", "cylinder", "cone", "sphere", "torus" or "nurbs"
        - `normal`: flat faces that look exactly this way
        - `axis`: cylinders, cones and tori around an axis that runs this way
        - `radius` or `diameter`: of a cylinder or a ball, or of the tube of a torus
        - `outward`: False for the walls of holes, True for those of pins
        - `touching`: faces that go through this point
        - `tag`: faces with this number from `tag`, which cuts leave on them

        >>> part = hw.block(20, 10, 5).hole([(5, 5), (15, 5)], 4)
        >>> len(part.find_faces("cylinder", radius=2, outward=False))
        2
        >>> part.find_faces(normal=(0, 0, 1))
        [<Face 1: plane>]
        """
        f = HwFaceFilter(_chosen(kind, _SURFACES, "the kind"))
        f.outward = -1 if outward is None else bool(outward)
        if normal is not None:
            f.normal = _way(normal, "normal")
        if axis is not None:
            f.axis = _way(axis, "axis")
        if radius is not None or diameter is not None:
            f.radius = _size(radius, diameter)
        if touching is not None:
            f.touching = pointer(struct(touching, "touching"))
        if tag is not None:
            f.tag = pointer(c_uint64(whole(tag, 64, "the tag")))
        return [Face(self, i) for i in listed(library.hw_find_faces, c_uint32, self, byref(f))]

    def find_edges(
        self,
        kind: str | None = None,
        *,
        parallel: Point | None = None,
        axis: Point | None = None,
        radius: float | None = None,
        diameter: float | None = None,
        bend: str | None = None,
        of: Any = None,
        between: Any = None,
        touching: Point | None = None,
    ) -> list[Edge]:
        """All edges that fit each condition that is given.

        - `kind`: "line", "circle", "ellipse", "parabola", "hyperbola", "intersection" or
          "nurbs"
        - `parallel`: straight edges that run this way, either way around
        - `axis`: circles and ellipses around an axis that runs this way
        - `radius` or `diameter`: of a circle
        - `bend`: "convex" where the body sticks out, as at the rim of a box, "concave" as at
          the foot of a wall, and "smooth" where two faces go on without a bend
        - `of`: the edges around a face, or around any of a list of faces
        - `between`: edges that have one of these faces on both sides
        - `touching`: edges that go through this point

        >>> part = hw.block(20, 10, 5) + hw.cylinder(3, 9, at=(10, 5, 0))
        >>> top = part.find_face((1, 1, 5))
        >>> len(part.find_edges(parallel=(0, 0, 1))), len(part.find_edges(of=top))
        (4, 5)
        >>> part.find_edges(bend="concave")[0].curve.radius
        3.0
        """
        f = HwEdgeFilter(_chosen(kind, _CURVES, "the kind"), _chosen(bend, _BENDS, "the bend"))
        if parallel is not None:
            f.parallel = _way(parallel, "parallel")
        if axis is not None:
            f.axis = _way(axis, "axis")
        if radius is not None or diameter is not None:
            f.radius = _size(radius, diameter)
        if of is not None and between is not None:
            raise ArgumentError("`find_edges` takes `of` or `between`, and not both")
        faces = of if between is None else between
        if faces is not None:
            ids, count = self._ids(faces, Face)
            # An empty list has no edges. A pointer to nothing would stand for all of them.
            f.faces = ids if count else (c_uint32 * 1)()
            f.face_count, f.both = count, between is not None
        if touching is not None:
            f.touching = pointer(struct(touching, "touching"))
        return [Edge(self, i) for i in listed(library.hw_find_edges, c_uint32, self, byref(f))]

    def tag(self, number: int, faces: Any = None) -> Body:
        """A body whose faces, or some of them, have a number of your own. Faces
        that are cut from them later inherit it, so it tells where a face came
        from. `faces` holds faces or their numbers.

        >>> plate = hw.block(20, 10, 5)
        >>> plate = plate.tag(7, plate.find_face(facing=(0, 0, 1)))
        >>> part = plate - hw.block(4, 10, 2, at=(8, 0, 3))
        >>> len(part.find_faces(tag=7))
        2
        """
        number = whole(number, 64, "the tag")
        ids = (None, 0) if faces is None else self._ids(faces, Face)
        return self._made(library.hw_tag_faces, *ids, number)

    # Meshes, images and files

    def mesh(self, chord: float = 0.01, angle: float = 0.5) -> Mesh:
        """Triangulates the body.

        `chord` is the largest distance between a triangle and the true surface, and
        `angle` the largest turn from one point of an edge to the next, in radians.

        >>> hw.sphere(10).mesh(chord=0.1).is_closed
        True
        """
        return mesh(self, chord, angle)

    def image(
        self, width: int = 640, height: int = 480, eye: Point | None = None, up: Point | None = None
    ) -> bytes:
        """An image of the body in the format PNG. `eye` is the direction from the body to
        whoever looks at it, by default from the front, the right and above. A notebook shows
        a body with this.

        >>> hw.torus(10, 3).image()[:4]
        b'\\x89PNG'
        """
        return image([self], width, height, eye, up)

    def save(self, path: str | os.PathLike[str], **options: Any) -> None:
        """Writes a STEP or mesh file, by the ending of its name. See
        `heartwood.save`.

        >>> hw.block(1, 2, 3).save("block.step")
        >>> hw.sphere(5).save("ball.stl", chord=0.1)
        """
        from ._files import save

        save(path, self, **options)

    def to_bytes(self, format: str, **options: Any) -> bytes:
        """The contents of the file that `save` would write.

        >>> hw.block(1, 2, 3).to_bytes("step")[:13]
        b'ISO-10303-21;'
        """
        from ._files import to_bytes

        return to_bytes(self, format, **options)


def _way(direction: Any, what: str) -> HwVec3:
    """A direction for a filter, where zero would stand for any."""
    v = numbers(direction, 3, what)
    if not any(v):
        raise ArgumentError(f"`{what}` has no direction, because it is {short(direction)}")
    return HwVec3(*v)


def _size(radius: Any, diameter: Any) -> float:
    r = real(half(radius, diameter), "the radius")
    if r == 0:
        raise ArgumentError("the radius is 0, and nothing is that small")
    return r


def _unpickled(data: bytes, name: str) -> Body:
    """A body from what `Body.__reduce_ex__` wrote."""
    out, file = Handle(), Handle()
    library.hw_import_read(data, len(data), byref(file))
    library.hw_import_body(file, 0, byref(out), None)
    return Body(out, name)


class Part:
    """A face or edge: a body and a number."""

    __slots__ = ("_info", "body", "id")

    #: Such as "plane" or "circle".
    kind: str

    def __init__(self, body: Body, id: int) -> None:
        self.id = whole(id, 32, f"the number of the {type(self).__name__.lower()}")
        self.body = body
        self._info: Any = None

    def __eq__(self, other: object) -> bool:
        return (
            isinstance(other, Part)
            and type(self) is type(other)
            and self.body is other.body
            and self.id == other.id
        )

    def __hash__(self) -> int:
        return hash((id(self.body), self.id))

    def __repr__(self) -> str:
        return f"<{type(self).__name__} {self.id}: {self.kind}>"

    def __reduce__(self) -> Any:
        return type(self), (self.body, self.id)


class Face(Part):
    """A face of a body. `id` is its number, which it keeps when something is cut
    from the body elsewhere."""

    __slots__ = ()

    def _read(self) -> Any:
        if self._info is None:
            info = HwFace()
            library.hw_face(self.body, self.id, byref(info))
            self._info = info
        return self._info

    @property
    def kind(self) -> str:  # type: ignore[override]
        """"plane", "cylinder", "cone", "sphere", "torus" or "nurbs"."""
        return _SURFACES[self._read().surface.kind]

    @property
    def surface(self) -> Surface:
        """The surface that the face lies on, with its numbers."""
        s, kind = self._read().surface, self.kind
        if kind == "nurbs":
            return Surface(kind)
        return Surface(
            kind,
            frame_of(s.frame),
            s.radius if kind != "plane" else None,
            s.minor_radius if kind == "torus" else None,
            s.half_angle if kind == "cone" else None,
        )

    @property
    def is_outward(self) -> bool:
        """Whether the outward normal points along z of a plane, or away from the
        axis or centre. It does not in a hole."""
        return bool(self._read().outward)

    @property
    def tag(self) -> int:
        """The number that `Body.tag` gave, or 0."""
        return int(self._read().tag)

    @property
    def bounds(self) -> Box | None:
        """A box along the axes around the face."""
        return box_of(self._read().bounds)

    @property
    def area(self) -> float:
        """The area of the face."""
        out = c_double()
        library.hw_face_area(self.body, self.id, byref(out))
        return out.value

    def _inside(self) -> tuple[Vec3, Vec3]:
        point, normal = HwVec3(), HwVec3()
        library.hw_face_point(self.body, self.id, byref(point), byref(normal))
        return vec3(point), vec3(normal)

    @property
    def point(self) -> Vec3:
        """A point well inside the face."""
        return self._inside()[0]

    @property
    def normal(self) -> Vec3:
        """The outward unit normal at `point`."""
        return self._inside()[1]

    def normal_at(self, point: Point) -> Vec3:
        """The outward unit normal of the surface at the place closest to a point.

        >>> hw.cylinder(5, 10).find_face((5, 0, 5)).normal_at((0, 9, 5))
        Vec3(x=0.0, y=1.0, z=0.0)
        """
        out = HwVec3()
        library.hw_face_normal(self.body, self.id, byref(struct(point, "point")), byref(out))
        return vec3(out)

    @property
    def loops(self) -> list[list[tuple[Edge, bool]]]:
        """The edges around the face as a list for each boundary, in order and with
        the face on their left when seen from outside the body. Each entry is a pair
        of the edge and whether the boundary runs along it. A whole sphere has no
        boundary."""
        fins = listed(library.hw_face_edges, HwFin, self.body, self.id)
        out: list[list[tuple[Edge, bool]]] = [[] for _ in range(self._read().loops)]
        for f in fins:
            out[f.loop].append((Edge(self.body, f.edge), bool(f.forward)))
        return out

    @property
    def edges(self) -> list[Edge]:
        """The edges of all boundaries."""
        return [edge for loop in self.loops for edge, _ in loop]

    @property
    def neighbors(self) -> list[Face]:
        """The faces on the other side of its edges, each of them once."""
        around = (face for edge in self.edges for face in edge.faces)
        return list(dict.fromkeys(face for face in around if face != self))

    def mesh(self, chord: float = 0.01, angle: float = 0.5) -> Mesh:
        """A mesh of this face alone. Its rim can have other points than in the mesh
        of the body. Use `Mesh.triangles_of` to take a face from that.

        >>> len(hw.block(1, 1, 1).face(0).mesh())
        2
        """
        return mesh_face(self.body, self.id, chord, angle)


def curve_of(c: Any) -> Curve:
    kind = _CURVES[c.kind]
    if kind in ("intersection", "nurbs"):
        return Curve(kind)
    two = kind in ("ellipse", "hyperbola")
    return Curve(
        kind,
        frame_of(c.frame),
        c.radius if two or kind == "circle" else None,
        c.minor_radius if two else None,
        c.focal if kind == "parabola" else None,
    )


class Edge(Part):
    """An edge of a body. `id` is its number."""

    __slots__ = ()

    def _read(self) -> Any:
        if self._info is None:
            info = HwEdge()
            library.hw_edge(self.body, self.id, byref(info))
            self._info = info
        return self._info

    @property
    def kind(self) -> str:  # type: ignore[override]
        """"line", "circle", "ellipse", "parabola", "hyperbola",
        "intersection" or "nurbs"."""
        return _CURVES[self._read().curve.kind]

    @property
    def curve(self) -> Curve:
        """The curve that the edge lies on, with its numbers."""
        return curve_of(self._read().curve)

    @property
    def start(self) -> Vec3:
        """The point where the edge starts."""
        return vec3(self._read().start)

    @property
    def end(self) -> Vec3:
        """The point where the edge ends."""
        return vec3(self._read().end)

    @property
    def vertices(self) -> list[Vertex]:
        """The vertices at the start and the end. None for a closed edge, such as
        the rim of a cylinder."""
        ids = self._read().vertices
        return [] if ids[0] == NONE else [self.body.vertex(i) for i in ids]

    @property
    def faces(self) -> list[Face]:
        """The two faces that meet here. Seen from outside the body and looking
        along the edge, the first one is on the left."""
        return [Face(self.body, i) for i in self._read().faces if i != NONE]

    @property
    def bounds(self) -> Box | None:
        """A box along the axes around the edge."""
        return box_of(self._read().bounds)

    @property
    def length(self) -> float:
        """The length along the edge."""
        out = c_double()
        library.hw_edge_length(self.body, self.id, byref(out))
        return out.value

    def point(self, fraction: float = 0.5) -> Vec3:
        """The point after a fraction from 0 to 1 of the edge's parameter.

        >>> hw.block(4, 1, 1).find_edge((2, 0, 0)).point(0.5)
        Vec3(x=2.0, y=0.0, z=0.0)
        """
        out = HwVec3()
        library.hw_edge_point(self.body, self.id, fraction, byref(out), None)
        return vec3(out)

    def tangent(self, fraction: float = 0.5) -> Vec3:
        """The unit tangent at `point(fraction)`.

        >>> abs(hw.block(4, 1, 1).find_edge((2, 0, 0)).tangent().x)
        1.0
        """
        point, out = HwVec3(), HwVec3()
        library.hw_edge_point(self.body, self.id, fraction, byref(point), byref(out))
        return vec3(out)

    def line(self, chord: float = 0.01, angle: float = 0.5) -> list[Vec3]:
        """A chain of points along the edge for drawing it, ends included.

        >>> len(hw.block(4, 1, 1).edge(0).line())
        2
        """
        return edge_line(self.body, self.id, chord, angle)


class Vertex(Part):
    """A vertex of a body. `id` is its number."""

    __slots__ = ("point", "tolerance")

    kind = "point"

    def __init__(self, body: Body, info: Any) -> None:
        super().__init__(body, info.id)
        self.point = vec3(info.point)
        #: Radius of the ball in which the curves of the vertex meet.
        self.tolerance: float = info.tolerance

    def __repr__(self) -> str:
        return f"<Vertex {self.id} at {tuple(self.point)}>"

    def __reduce__(self) -> Any:
        return Body.vertex, (self.body, self.id)


# Bodies to start from. `at` is a frame, or a point for a frame along the world
# axes.


def empty() -> Body:
    """A body without faces.

    >>> hw.empty().is_empty
    True
    """
    return made(library.hw_empty)


def block(x: float, y: float, z: float, at: At | None = None) -> Body:
    """A block with one corner at the origin of the frame and sides along its
    axes.

    >>> hw.block(80, 50, 6).volume
    24000.0
    """
    return made(library.hw_block, placement(at), x, y, z)


@overload
def cylinder(radius: float, height: float, at: At | None = None) -> Body: ...
@overload
def cylinder(*, diameter: float, height: float, at: At | None = None) -> Body: ...
def cylinder(
    radius: Any = None, height: Any = None, at: Any = None, *, diameter: Any = None
) -> Body:
    """A cylinder that stands on the origin of the frame along its z axis.

    >>> hw.cylinder(diameter=6, height=10, at=(0, 0, 5)).bounds.max
    Vec3(x=3.0, y=3.0, z=15.0)
    """
    if diameter is not None or radius is None:
        radius = half(radius, diameter)
    if height is None:
        missing("height of the cylinder")
    return made(library.hw_cylinder, placement(at), radius, height)


@overload
def tube(
    outer_radius: float, inner_radius: float, height: float, at: At | None = None
) -> Body: ...
@overload
def tube(
    *, outer_diameter: float, inner_diameter: float, height: float, at: At | None = None
) -> Body: ...
def tube(
    outer_radius: Any = None,
    inner_radius: Any = None,
    height: Any = None,
    at: Any = None,
    *,
    outer_diameter: Any = None,
    inner_diameter: Any = None,
) -> Body:
    """What is between two cylinders with one axis: a washer, a bush or a straight pipe.

    >>> washer = hw.tube(outer_diameter=24, inner_diameter=13, height=2.5)
    >>> round(washer.volume, 3)
    799.143
    """
    outer = half(outer_radius, outer_diameter, "outer radius")
    inner = half(inner_radius, inner_diameter, "inner radius")
    if height is None:
        missing("height of the tube")
    return made(library.hw_tube, placement(at), outer, inner, height)


@overload
def cone(
    bottom_radius: float, top_radius: float, height: float, at: At | None = None
) -> Body: ...
@overload
def cone(
    *, bottom_diameter: float, top_diameter: float, height: float, at: At | None = None
) -> Body: ...
def cone(
    bottom_radius: Any = None,
    top_radius: Any = None,
    height: Any = None,
    at: Any = None,
    *,
    bottom_diameter: Any = None,
    top_diameter: Any = None,
) -> Body:
    """A cone or frustum along z. One of the radii may be 0.

    >>> round(hw.cone(3, 0, 4).volume, 4)
    37.6991
    """
    bottom = half(bottom_radius, bottom_diameter, "bottom radius")
    top = half(top_radius, top_diameter, "top radius")
    if height is None:
        missing("height of the cone")
    return made(library.hw_cone, placement(at), bottom, top, height)


@overload
def sphere(radius: float, at: At | None = None) -> Body: ...
@overload
def sphere(*, diameter: float, at: At | None = None) -> Body: ...
def sphere(radius: Any = None, at: Any = None, *, diameter: Any = None) -> Body:
    """A ball around the origin of the frame.

    >>> round(hw.sphere(diameter=10).volume, 4)
    523.5988
    """
    if diameter is not None or radius is None:
        radius = half(radius, diameter)
    return made(library.hw_sphere, placement(at), radius)


@overload
def torus(major_radius: float, minor_radius: float, at: At | None = None) -> Body: ...
@overload
def torus(*, major_diameter: float, minor_diameter: float, at: At | None = None) -> Body: ...
def torus(
    major_radius: Any = None,
    minor_radius: Any = None,
    at: Any = None,
    *,
    major_diameter: Any = None,
    minor_diameter: Any = None,
) -> Body:
    """A ring about the z axis. The major radius is that of the circle in the middle
    of the tube, and must be the larger one.

    >>> hw.torus(10, 2).bounds.max
    Vec3(x=12.0, y=12.0, z=2.0)
    """
    major = half(major_radius, major_diameter, "major radius")
    minor = half(minor_radius, minor_diameter, "minor radius")
    return made(library.hw_torus, placement(at), major, minor)


def prism(corners: Iterable[Point], height: float, at: At | None = None) -> Body:
    """A straight prism over a polygon in the x-y plane of the frame, drawn either
    way around. For round corners, use `Profile.polygon` and `extrude`.

    >>> hw.prism([(0, 0), (4, 0), (0, 3)], 2).volume
    12.0
    """
    points: list[Any] = [numbers(corner, 2, "corners") for corner in corners]
    array = (HwVec2 * len(points))(*points)
    return made(library.hw_prism, placement(at), array, len(points), height)


@overload
def union(*bodies: Bodies, report: Literal[False] = False) -> Body: ...
@overload
def union(*bodies: Bodies, report: Literal[True]) -> tuple[Body, Report]: ...
def union(*bodies: Any, report: bool = False) -> Any:
    """Joins any number of bodies, given one by one or in a list. Neighbours are
    joined first, which is much faster than one by one. With `report=True` it gives a
    pair of the body and a `Report`.

    >>> stairs = [hw.block(10, 3, 2 * i + 2, at=(0, 3 * i, 0)) for i in range(4)]
    >>> hw.union(stairs).volume
    600.0
    """
    inputs = bodies_of(bodies, "united")
    if report:
        return _reported(library.hw_union_all, *handles(inputs), inputs=inputs)
    return made(library.hw_union_all, *handles(inputs), rest=(None,))


def audit_boolean(
    a: Body, b: Body, result: Body, operation: str, samples: int = 1000, seed: int = 1
) -> None:
    """Checks a result against its inputs at random points. `operation` is "union",
    "subtract" or "intersect". Raises `InvalidBodyError`.

    >>> a, b = hw.block(4, 4, 4), hw.sphere(3)
    >>> hw.audit_boolean(a, b, a - b, "subtract")
    """
    if operation not in _OPERATIONS:
        raise ArgumentError(
            f"the operation must be one of {', '.join(_OPERATIONS)}, not {short(operation)}"
        )
    samples, seed = whole(samples, 32, "the number of samples"), whole(seed, 64, "the seed")
    a, b = body_of(a, "the first body"), body_of(b, "the second body")
    result = body_of(result, "the result")
    library.hw_audit_boolean(a, b, result, _OPERATIONS[operation], samples, seed)


# Places for holes and copies


def grid_points(
    counts: Iterable[int], steps: Point, first: Point | None = None
) -> list[tuple[float, ...]]:
    """Points in rows and columns, and in layers when there are three numbers. `first` is the
    point with the lowest coordinates, and is the origin when it is left out.

    The points have as many coordinates as `first`, or as `counts`. For `Body.hole`, points of
    two numbers lie on the top of the body.

    >>> hw.grid_points((2, 2), (40, 20), first=(10, 5))
    [(10.0, 5.0), (50.0, 5.0), (10.0, 25.0), (50.0, 25.0)]
    """
    try:
        many = [whole(n, 32, "a count") for n in counts]
    except TypeError:
        raise ArgumentError(f"`counts` needs two or three numbers, not {short(counts)}") from None
    if len(many) not in (2, 3):
        raise ArgumentError(f"`counts` needs two or three numbers, not {short(many)}")
    dx, dy, dz = (*numbers(steps, len(many), "steps"), 0.0)[:3]
    given = [0.0] * len(many) if first is None else [real(v, "first") for v in first]
    if len(given) not in (2, 3) or len(given) < len(many):
        raise ArgumentError(f"`first` needs {len(many)} numbers, not {short(first)}")
    nx, ny, nz = (*many, 1)[:3]
    out = []
    for k in range(nz):
        for j in range(ny):
            for i in range(nx):
                x, y, z = (*given, 0.0)[:3]
                out.append((x + i * dx, y + j * dy, z + k * dz)[: len(given)])
    return out


def round_points(
    count: int,
    radius: float | None = None,
    center: Point = (0.0, 0.0),
    *,
    diameter: float | None = None,
    start: float = 0.0,
) -> list[tuple[float, ...]]:
    """Points that share a circle, such as the bolts of a flange. The first one lies in the
    direction `start`, an angle in radians from the x axis, and the others follow against the
    clock. They have as many coordinates as `center`.

    >>> flange = hw.cylinder(diameter=200, height=20)
    >>> len(flange.hole(hw.round_points(8, diameter=160), 18).faces)
    11
    """
    count = whole(count, 32, "the count")
    r, start = real(half(radius, diameter), "the radius"), real(start, "the start")
    middle = tuple(real(v, "center") for v in center)
    if len(middle) not in (2, 3):
        raise ArgumentError(f"`center` needs two or three numbers, not {short(center)}")
    out = (HwVec3 * count)()
    # The kernel has the same sine on every machine.
    library.hw_round_points(byref(HwVec3(*middle)), r, start, count, out)
    return [(p.x, p.y, p.z)[: len(middle)] for p in out]


def image(
    bodies: Bodies,
    width: int = 640,
    height: int = 480,
    eye: Point | None = None,
    up: Point | None = None,
) -> bytes:
    """An image of one or more bodies in the format PNG, with a transparent background.
    `eye` is the direction from the bodies to whoever looks at them, by default from the
    front, the right and above. `up` is what points up: z, or y for a look along z.

    >>> wheel = [hw.torus(20, 3), hw.cylinder(4, 10, at=(0, 0, -5))]
    >>> from pathlib import Path
    >>> Path("wheel.png").write_bytes(hw.image(wheel, 320, 240)) > 1000
    True
    """
    options = HwImageOptions(whole(width, 32, "the width"), whole(height, 32, "the height"))
    for size, what in ((options.width, "width"), (options.height, "height")):
        if size == 0:
            raise ArgumentError(f"the {what} of an image is 0")
    if eye is not None:
        setattr(options, "from", _way(eye, "eye"))
    if up is not None:
        options.up = _way(up, "up")
    out = Handle()
    array = handles(bodies_of([bodies], "drawn"))
    library.hw_image(*array, byref(options), byref(out))
    return contents(out)
