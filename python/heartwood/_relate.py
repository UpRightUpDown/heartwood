"""How bodies lie relative to each other, what a plane cuts out of one, and what an
operation did to the faces of its bodies."""

from __future__ import annotations

from ctypes import byref, c_double, c_size_t, c_uint32
from typing import Any, Callable, NamedTuple, Sequence, overload

from ._body import KINDS, Bodies, Body, Edge, Face, Part, bodies_of, body_of, curve_of, made
from ._library import (
    NONE,
    ArgumentError,
    Handle,
    HwClosest,
    HwDistance,
    HwFrame,
    HwOrigin,
    HwPair,
    HwSectionCurve,
    HwVec3,
    KindError,
    NotFoundError,
    Object,
    handles,
    library,
    listed,
)
from ._sweep import Profile
from ._values import (
    At,
    Closest,
    Curve,
    Frame,
    Point,
    Vec3,
    frame_of,
    loose,
    mesh_options,
    plane,
    vec3,
    whole,
)

#: How two bodies meet. "unclear" is only among the pairs of a group.
CLASHES: tuple[str | None, ...] = (None, "touch", "overlap", "unclear")


class Distance(float):
    """The least distance between two bodies, as a number that knows more.

    It is 0 when the bodies touch or overlap.

    >>> gap = hw.block(1, 1, 1).distance(hw.sphere(1, at=(5, 0.5, 0.5)))
    >>> gap == 3, gap.on
    (True, (<Face 5: plane>, <Face 0: sphere>))
    """

    __slots__ = ("clash", "on", "points")

    #: None when the bodies are apart, or "touch" or "overlap".
    clash: str | None
    #: A point of each body at this distance from the other one.
    points: tuple[Vec3, Vec3]
    #: The face, edge or vertex that each point is on. None for a point inside of an
    #: overlapping body.
    on: tuple[Part | None, Part | None]

    def __repr__(self) -> str:
        a, b = (tuple(p) for p in self.points)
        return f"<Distance {float(self)}: {self.clash or 'apart'}, from {a} to {b}>"

    # In a text it is only the number.
    __str__ = float.__repr__


def _distance(d: Any, bodies: Sequence[Body]) -> Distance:
    out = Distance(d.distance)
    out.clash = CLASHES[d.clash]
    out.points = (vec3(d.points[0]), vec3(d.points[1]))
    first, second = (_part(b, KINDS[k], i) for b, k, i in zip(bodies, d.kinds, d.ids))
    out.on = (first, second)
    return out


def _part(body: Body, kind: str, id: int) -> Part | None:
    """A face, edge or vertex of a body by its kind and number."""
    if kind == "vertex":
        return body.vertex(id)
    if id == NONE:
        return None
    return Face(body, id) if kind == "face" else Edge(body, id)


def distance(a: Body, b: Body) -> Distance:
    out = HwDistance()
    library.hw_distance(a, b, byref(out))
    return _distance(out, (a, b))


class Pair(NamedTuple):
    """Two bodies of a `Group` that touch, overlap or come close."""

    #: Their places in `Group.bodies`. The first one is lower.
    a: int
    b: int
    #: "touch", "overlap" or "unclear", or None when they are only close. There is no
    #: answer for an unclear pair, which is rare.
    clash: str | None
    #: None for an unclear pair.
    distance: Distance | None


class Group(Object):
    """Many bodies that are asked about together, such as the parts of a machine.

    A question looks only at the few bodies that matter to it, so this is much faster
    than asking about each pair. Bodies without faces are left out of all answers.

    >>> hw.Group(hw.sphere(5).linear_pattern(4, (9, 0, 0)))
    <Group of 4 bodies>
    """

    __slots__ = ("bodies",)

    def __init__(self, *bodies: Bodies) -> None:
        #: The bodies, in order.
        self.bodies, out = bodies_of(bodies, "grouped"), Handle()
        library.hw_group(*handles(self.bodies), byref(out))
        super().__init__(out)

    def __repr__(self) -> str:
        return f"<Group of {len(self.bodies)} bodies>"

    def clashes(self, clearance: float = 0.0) -> list[Pair]:
        """Every `Pair` of bodies that touch, overlap or are less than `clearance`
        apart, in order.

        >>> balls = hw.Group(hw.sphere(5).linear_pattern(3, (9, 0, 0)))
        >>> [(pair.a, pair.b, pair.clash) for pair in balls.clashes()]
        [(0, 1, 'overlap'), (1, 2, 'overlap')]
        """
        out = []
        for p in listed(library.hw_group_clashes, HwPair, self, clearance):
            pair, clash = (self.bodies[p.a], self.bodies[p.b]), CLASHES[p.distance.clash]
            off = None if clash == "unclear" else _distance(p.distance, pair)
            out.append(Pair(p.a, p.b, clash, off))
        return out

    def nearest(self, body: Body) -> tuple[int, Distance] | None:
        """The place in `bodies` of the body that is closest to another one, which need
        not be in the group, and the `Distance` between them. None for a group without
        faces.

        >>> hw.Group(hw.sphere(1).linear_pattern(3, (9, 0, 0))).nearest(hw.sphere(1, at=(20, 0, 0)))[0]
        2
        """
        index, out = c_size_t(), HwDistance()
        try:
            library.hw_group_nearest(self, body_of(body, "the body"), byref(index), byref(out))
        except NotFoundError:
            return None
        return index.value, _distance(out, (self.bodies[index.value], body))

    @overload
    def closest(self, point: Point, /) -> tuple[int, Closest] | None: ...
    @overload
    def closest(self, x: float, y: float, z: float, /) -> tuple[int, Closest] | None: ...
    def closest(self, point: Any, *more: float) -> tuple[int, Closest] | None:
        """The place in `bodies` of the body that is closest to a point, and the
        `Closest` place of it. For a point inside of a body the distance is 0, and the
        kind and number are None.

        >>> hw.Group(hw.sphere(1).linear_pattern(3, (9, 0, 0))).closest(9, 0, 5)[0]
        1
        """
        index, out = c_size_t(), HwClosest()
        at = HwVec3(*loose(point, more, 3, "point"))
        try:
            library.hw_group_closest(self, byref(at), byref(index), byref(out))
        except NotFoundError:
            return None
        if out.id == NONE:
            return index.value, Closest(vec3(out.point), out.distance, None, None)
        return index.value, Closest(vec3(out.point), out.distance, KINDS[out.kind], out.id)


# ------------------------------------------------------------------ sections


class SectionCurve:
    """A curve of the outline of a section, from `start` to `end`."""

    __slots__ = ("_index", "_section", "curve", "end", "face", "kind", "start")

    def __init__(self, section: Section, index: int, info: Any, face: Face) -> None:
        self._section, self._index = section, index
        #: The curve with its numbers. A line runs along z of its frame. The other curves
        #: run towards y where they cross the axis x of the frame.
        self.curve: Curve = curve_of(info.curve)
        #: As in `Edge.kind`.
        self.kind = self.curve.kind
        self.start, self.end = vec3(info.start), vec3(info.end)
        #: The face of the body that the plane cuts here.
        self.face = face

    def __repr__(self) -> str:
        return f"<SectionCurve: {self.kind} from {tuple(self.start)} to {tuple(self.end)}>"

    def line(self, chord: float = 0.01, angle: float = 0.5) -> list[Vec3]:
        """A chain of points along the curve for drawing it, ends included.

        >>> outline = hw.block(4, 1, 1).section(0, 0, 0.5).outlines[0]
        >>> [len(curve.line()) for curve in outline.curves]
        [2, 2, 2, 2]
        """
        options = byref(mesh_options(chord, angle))
        points = listed(library.hw_section_line, HwVec3, self._section, self._index, options)
        return [vec3(p) for p in points]


class Outline(NamedTuple):
    """A closed chain of curves, with the body on its left."""

    curves: list[SectionCurve]
    #: An outline comes before its holes.
    is_hole: bool


class Section(Object):
    """What a plane cuts out of a body. `Body.section` makes it.

    >>> hw.tube(5, 3, 10).section(0, 0, 5)
    <Section with 2 outlines, area 50.2655>
    """

    __slots__ = ("_outlines", "body")

    def __init__(self, body: Body, at: Any, *more: float) -> None:
        out = Handle()
        library.hw_section(body, byref(plane(at, more)), byref(out))
        super().__init__(out)
        self.body = body
        self._outlines: list[Outline] | None = None

    def __repr__(self) -> str:
        return f"<Section with {len(self.outlines)} outlines, area {self.area:.6g}>"

    @property
    def area(self) -> float:
        """The area of the cut, without its holes."""
        out = c_double()
        library.hw_section_area(self, byref(out))
        return out.value

    @property
    def frame(self) -> Frame:
        """A frame in the plane, with z along its normal."""
        out = HwFrame()
        library.hw_section_frame(self, byref(out))
        return frame_of(out)

    @property
    def outlines(self) -> list[Outline]:
        """Every `Outline`. There is none where the plane misses the body."""
        if self._outlines is None:
            out: list[Outline] = []
            for i, c in enumerate(listed(library.hw_section_curves, HwSectionCurve, self)):
                if c.outline == len(out):
                    out.append(Outline([], bool(c.hole)))
                out[-1].curves.append(SectionCurve(self, i, c, Face(self.body, c.face)))
            self._outlines = out
        return self._outlines

    @property
    def is_empty(self) -> bool:
        """Whether the plane misses the body."""
        return not self.outlines

    def profile(self) -> Profile:
        """The section as a `Profile`, to extrude or turn it. A `RelateError` when it
        has a curve that is no line, circle or ellipse.

        >>> gasket = hw.extrude(hw.tube(5, 3, 10).section(0, 0, 5).profile(), 0.5)
        >>> round(gasket.volume, 4)
        25.1327
        """
        out = Handle()
        library.hw_section_profile(self, byref(out))
        return Profile._of(out)


def split(body: Body, at: Any, more: tuple[float, ...]) -> tuple[Body, Body]:
    below, above = Handle(), Handle()
    library.hw_split(body, byref(plane(at, more)), byref(below), byref(above))
    return Body(below, body.name), Body(above, body.name)


# ------------------------------------------------------------------- reports


class Links:
    """Which faces, edges or vertices of the inputs went on as which of the result.

    >>> cube = hw.block(1, 1, 1)
    >>> report = hw.Report.same(cube, cube.translate(5, 0, 0))
    >>> report.faces.after(cube.face(3))
    [<Face 3: plane>]
    """

    __slots__ = ("_kind", "_report")

    def __init__(self, report: Report, kind: int) -> None:
        self._report, self._kind = report, kind

    def _all(self, body: Body) -> list[Any]:
        parts: list[Any] = getattr(body, ("faces", "edges", "vertices")[self._kind - 1])
        return parts

    def _check(self, part: Any, bodies: Sequence[Body], what: str) -> int:
        """The place of the body that a part belongs to."""
        name = KINDS[self._kind]
        if not isinstance(part, Part) or type(part).__name__.lower() != name:
            raise KindError(f"a {name} is needed here, not {type(part).__name__}")
        for i, body in enumerate(bodies):
            if body is part.body:
                return i
        raise ArgumentError(f"{part!r} does not belong to {what} of the operation")

    def after(self, part: Part) -> list[Any]:
        """What became of a part of an input, as a list of parts of the result. It is
        empty when the part is gone, and longer when it was split.

        >>> cube = hw.block(1, 1, 1)
        >>> hw.Report.same(cube).edges.after(cube.edge(2))
        [<Edge 2: line>]
        """
        report = self._report
        i = self._check(part, report.inputs, "an input")
        ids = listed(library.hw_report_after, c_uint32, report, self._kind, i, part.id, room=8)
        return [_part(report.result, KINDS[self._kind], id) for id in ids]

    def before(self, part: Part) -> list[Any]:
        """What a part of the result was before, as a list of parts of the inputs. It
        is empty when the part is new, and longer when several were joined.

        >>> cube = hw.block(1, 1, 1)
        >>> hw.Report.same(cube).faces.before(cube.face(2))
        [<Face 2: plane>]
        """
        report = self._report
        self._check(part, [report.result], "the result")
        out = listed(library.hw_report_before, HwOrigin, report, self._kind, part.id, room=8)
        return [_part(report.inputs[o.input], KINDS[self._kind], o.id) for o in out]

    @property
    def added(self) -> list[Any]:
        """The parts of the result that are new."""
        return [part for part in self._all(self._report.result) if not self.before(part)]

    @property
    def gone(self) -> list[Any]:
        """The parts of the inputs that are not in the result."""
        inputs = self._report.inputs
        return [part for body in inputs for part in self._all(body) if not self.after(part)]


class Report(Object):
    """What an operation did to the faces, edges and vertices of its bodies.

    Every operation that makes a body from others takes `report=True`, and then gives
    a pair of the body and its report.
    """

    __slots__ = ("inputs", "result")

    def __init__(self, handle: Handle, inputs: Sequence[Body], result: Body) -> None:
        super().__init__(handle)
        #: The bodies that the operation worked on, the tools last.
        self.inputs = tuple(inputs)
        #: The body that it made.
        self.result = result

    @classmethod
    def same(cls, body: Body, result: Body | None = None) -> Report:
        """The report of a step that keeps all numbers: a move, a mirror, a scale or a
        tag, which made `result` from `body`. Without a result nothing was done.

        >>> hw.Report.same(hw.block(1, 1, 1)).changed
        []
        """
        out = Handle()
        library.hw_report_same(body_of(body, "the body"), byref(out))
        return cls(out, (body,), body if result is None else body_of(result, "the result"))

    def __repr__(self) -> str:
        return f"<Report from {len(self.inputs)} bodies to {self.result!r}>"

    @property
    def faces(self) -> Links:
        """What became of the faces."""
        return Links(self, 1)

    @property
    def edges(self) -> Links:
        """What became of the edges."""
        return Links(self, 2)

    @property
    def vertices(self) -> Links:
        """What became of the vertices."""
        return Links(self, 3)

    @property
    def changed(self) -> list[Face]:
        """Faces of the result that were a face of an input, and have another border or
        another surface now. New faces are not among them."""
        ids = listed(library.hw_report_changed, c_uint32, self)
        return [Face(self.result, id) for id in ids]

    @property
    def tolerance(self) -> float:
        """The tolerance that the operation worked with. It is larger than usual when
        the usual one did not give a sound result."""
        out = c_double()
        library.hw_report_tolerance(self, byref(out))
        return out.value

    def then(self, second: Report, input: int | None = None) -> Report:
        """This step and a second one as one step. The second one has to have worked on
        the result of this one. If that was only moved in between, say which of its
        inputs it was with `input`.

        >>> cube = hw.block(1, 1, 1)
        >>> there = cube.translate(5, 0, 0)
        >>> back = there.translate(-5, 0, 0)
        >>> both = hw.Report.same(cube, there).then(hw.Report.same(there, back))
        >>> both.inputs == (cube,), both.result is back
        (True, True)
        """
        if input is None:
            input = next((i for i, b in enumerate(second.inputs) if b is self.result), None)
            if input is None:
                raise ArgumentError("the second step did not work on the result of the first one")
        input, out = whole(input, 32, "the input"), Handle()
        library.hw_report_then(self, second, input, byref(out))
        others = second.inputs[:input] + second.inputs[input + 1 :]
        return Report(out, self.inputs + others, second.result)


def reported(
    function: Callable[..., None], *arguments: Any, inputs: Sequence[Body], name: str = ""
) -> tuple[Body, Report]:
    """The body that an operation makes, and its report."""
    notes = Handle()
    body = made(function, *arguments, name=name, rest=(byref(notes),))
    return body, Report(notes, inputs, body)
