"""How bodies lie relative to each other, what a plane cuts out of one, and what an
operation did to the faces of its bodies."""

from ctypes import byref, c_double, c_size_t, c_uint32, c_void_p
from typing import NamedTuple

from ._body import KINDS, Body, Edge, Face, Part, bodies_of, curve_of, made
from ._library import (
    NONE,
    ArgumentError,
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
    library,
    listed,
)
from ._sweep import Profile
from ._values import Closest, Vec3, frame_of, mesh_options, plane, struct, vec3, whole

#: How two bodies meet. "unclear" is only among the pairs of a group.
CLASHES = (None, "touch", "overlap", "unclear")


class Distance(float):
    """The least distance between two bodies, as a number that knows more.

    It is 0 when the bodies touch or overlap.
    """

    __slots__ = ("clash", "on", "points")

    #: None when the bodies are apart, or "touch" or "overlap".
    clash: str | None
    #: A point of each body at this distance from the other one.
    points: tuple[Vec3, Vec3]
    #: The face, edge or vertex that each point is on. None for a point inside of an
    #: overlapping body.
    on: tuple

    def __repr__(self):
        a, b = (tuple(p) for p in self.points)
        return f"<Distance {float(self)}: {self.clash or 'apart'}, from {a} to {b}>"

    # In a text it is only the number.
    __str__ = float.__repr__


def _distance(d, bodies):
    out = Distance(d.distance)
    out.clash = CLASHES[d.clash]
    out.points = tuple(map(vec3, d.points))
    out.on = tuple(_part(b, KINDS[k], i) for b, k, i in zip(bodies, d.kinds, d.ids))
    return out


def _part(body, kind, id):
    """A face, edge or vertex of a body by its kind and number."""
    if kind == "vertex":
        return body.vertex(id)
    return {"face": Face, "edge": Edge}[kind](body, id) if id != NONE else None


def distance(a, b):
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
    """

    __slots__ = ("bodies",)

    def __init__(self, *bodies):
        self.bodies, out = bodies_of(bodies, "grouped"), c_void_p()
        array = (c_void_p * len(self.bodies))(*(b._as_parameter_ for b in self.bodies))
        library.hw_group(array, len(array), byref(out))
        super().__init__(out.value)

    def __repr__(self):
        return f"<Group of {len(self.bodies)} bodies>"

    def clashes(self, clearance=0.0):
        """Every `Pair` of bodies that touch, overlap or are less than `clearance`
        apart, in order."""
        out = []
        for p in listed(library.hw_group_clashes, HwPair, self, clearance):
            pair, clash = (self.bodies[p.a], self.bodies[p.b]), CLASHES[p.distance.clash]
            off = None if clash == "unclear" else _distance(p.distance, pair)
            out.append(Pair(p.a, p.b, clash, off))
        return out

    def nearest(self, body):
        """The place in `bodies` of the body that is closest to another one, which need
        not be in the group, and the `Distance` between them. None for a group without
        faces."""
        index, out = c_size_t(), HwDistance()
        try:
            library.hw_group_nearest(self, body, byref(index), byref(out))
        except NotFoundError:
            return None
        return index.value, _distance(out, (self.bodies[index.value], body))

    def closest(self, point):
        """The place in `bodies` of the body that is closest to a point, and the
        `Closest` place of it. For a point inside of a body the distance is 0, and the
        kind and number are None."""
        index, out = c_size_t(), HwClosest()
        try:
            library.hw_group_closest(self, byref(struct(point, "point")), byref(index), byref(out))
        except NotFoundError:
            return None
        inside = out.id == NONE
        on = (None, None) if inside else (KINDS[out.kind], out.id)
        return index.value, Closest(vec3(out.point), out.distance, *on)


# ------------------------------------------------------------------ sections


class SectionCurve:
    """A curve of the outline of a section, from `start` to `end`."""

    __slots__ = ("_index", "_section", "curve", "end", "face", "kind", "start")

    def __init__(self, section, index, info, face):
        self._section, self._index = section, index
        #: The curve with its numbers. A line runs along z of its frame. The other curves
        #: run towards y where they cross the axis x of the frame.
        self.curve = curve_of(info.curve)
        #: As in `Edge.kind`.
        self.kind = self.curve.kind
        self.start, self.end = vec3(info.start), vec3(info.end)
        #: The face of the body that the plane cuts here.
        self.face = face

    def __repr__(self):
        return f"<SectionCurve: {self.kind} from {tuple(self.start)} to {tuple(self.end)}>"

    def line(self, chord=0.01, angle=0.5):
        """A chain of points along the curve for drawing it, ends included."""
        options = byref(mesh_options(chord, angle))
        points = listed(library.hw_section_line, HwVec3, self._section, self._index, options)
        return [vec3(p) for p in points]


class Outline(NamedTuple):
    """A closed chain of curves, with the body on its left."""

    curves: list
    #: An outline comes before its holes.
    is_hole: bool


class Section(Object):
    """What a plane cuts out of a body. `Body.section` makes it."""

    __slots__ = ("_outlines", "body")

    def __init__(self, body, at):
        out = c_void_p()
        library.hw_section(body, byref(plane(at)), byref(out))
        super().__init__(out.value)
        self.body, self._outlines = body, None

    def __repr__(self):
        return f"<Section with {len(self.outlines)} outlines, area {self.area:.6g}>"

    @property
    def area(self):
        out = c_double()
        library.hw_section_area(self, byref(out))
        return out.value

    @property
    def frame(self):
        """A frame in the plane, with z along its normal."""
        out = HwFrame()
        library.hw_section_frame(self, byref(out))
        return frame_of(out)

    @property
    def outlines(self):
        """Every `Outline`. There is none where the plane misses the body."""
        if self._outlines is None:
            out = []
            for i, c in enumerate(listed(library.hw_section_curves, HwSectionCurve, self)):
                if c.outline == len(out):
                    out.append(Outline([], bool(c.hole)))
                out[-1].curves.append(SectionCurve(self, i, c, Face(self.body, c.face)))
            self._outlines = out
        return self._outlines

    @property
    def is_empty(self):
        """Whether the plane misses the body."""
        return not self.outlines

    def profile(self):
        """The section as a `Profile`, to extrude or turn it. A `RelateError` when it
        has a curve that is no line, circle or ellipse."""
        out = c_void_p()
        library.hw_section_profile(self, byref(out))
        return Profile._of(out.value)


def split(body, at):
    below, above = c_void_p(), c_void_p()
    library.hw_split(body, byref(plane(at)), byref(below), byref(above))
    return Body(below.value, body.name), Body(above.value, body.name)


# ------------------------------------------------------------------- reports


class Links:
    """Which faces, edges or vertices of the inputs went on as which of the result."""

    __slots__ = ("_kind", "_report")

    def __init__(self, report, kind):
        self._report, self._kind = report, kind

    def _all(self, body):
        return getattr(body, ("faces", "edges", "vertices")[self._kind - 1])

    def _check(self, part, bodies, what):
        """The place of the body that a part belongs to."""
        name = KINDS[self._kind]
        if not isinstance(part, Part) or type(part).__name__.lower() != name:
            raise KindError(f"a {name} is needed here, not {type(part).__name__}")
        for i, body in enumerate(bodies):
            if body is part.body:
                return i
        raise ArgumentError(f"{part!r} does not belong to {what} of the operation")

    def after(self, part):
        """What became of a part of an input, as a list of parts of the result. It is
        empty when the part is gone, and longer when it was split."""
        report = self._report
        i = self._check(part, report.inputs, "an input")
        ids = listed(library.hw_report_after, c_uint32, report, self._kind, i, part.id, room=8)
        return [_part(report.result, KINDS[self._kind], id) for id in ids]

    def before(self, part):
        """What a part of the result was before, as a list of parts of the inputs. It
        is empty when the part is new, and longer when several were joined."""
        report = self._report
        self._check(part, [report.result], "the result")
        out = listed(library.hw_report_before, HwOrigin, report, self._kind, part.id, room=8)
        return [_part(report.inputs[o.input], KINDS[self._kind], o.id) for o in out]

    @property
    def added(self):
        """The parts of the result that are new."""
        return [part for part in self._all(self._report.result) if not self.before(part)]

    @property
    def gone(self):
        """The parts of the inputs that are not in the result."""
        inputs = self._report.inputs
        return [part for body in inputs for part in self._all(body) if not self.after(part)]


class Report(Object):
    """What an operation did to the faces, edges and vertices of its bodies.

    Every operation that makes a body from others takes `report=True`, and then gives
    a pair of the body and its report.
    """

    __slots__ = ("inputs", "result")

    def __init__(self, handle, inputs, result):
        super().__init__(handle)
        #: The bodies that the operation worked on, the tools last.
        self.inputs = tuple(inputs)
        #: The body that it made.
        self.result = result

    @classmethod
    def same(cls, body, result=None):
        """The report of a step that keeps all numbers: a move, a mirror, a scale or a
        tag, which made `result` from `body`. Without a result nothing was done."""
        out = c_void_p()
        library.hw_report_same(body, byref(out))
        return cls(out.value, (body,), body if result is None else result)

    def __repr__(self):
        return f"<Report from {len(self.inputs)} bodies to {self.result!r}>"

    @property
    def faces(self):
        return Links(self, 1)

    @property
    def edges(self):
        return Links(self, 2)

    @property
    def vertices(self):
        return Links(self, 3)

    @property
    def changed(self):
        """Faces of the result that were a face of an input, and have another border or
        another surface now. New faces are not among them."""
        ids = listed(library.hw_report_changed, c_uint32, self)
        return [Face(self.result, id) for id in ids]

    @property
    def tolerance(self):
        """The tolerance that the operation worked with. It is larger than usual when
        the usual one did not give a sound result."""
        out = c_double()
        library.hw_report_tolerance(self, byref(out))
        return out.value

    def then(self, second, input=None):
        """This step and a second one as one step. The second one has to have worked on
        the result of this one. If that was only moved in between, say which of its
        inputs it was with `input`."""
        if input is None:
            input = next((i for i, b in enumerate(second.inputs) if b is self.result), None)
            if input is None:
                raise ArgumentError("the second step did not work on the result of the first one")
        input, out = whole(input, 32, "the input"), c_void_p()
        library.hw_report_then(self, second, input, byref(out))
        others = second.inputs[:input] + second.inputs[input + 1 :]
        return Report(out.value, self.inputs + others, second.result)


def reported(function, *arguments, inputs, report, name=""):
    """The body that an operation makes, and with `report` a pair of it and its
    report."""
    if not report:
        return made(function, *arguments, name=name, rest=(None,))
    notes = c_void_p()
    body = made(function, *arguments, name=name, rest=(byref(notes),))
    return body, Report(notes.value, inputs, body)
