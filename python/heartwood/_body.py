"""Bodies, their faces, edges and vertices, and everything that can be done with
them."""

import math
from collections.abc import Iterable
from ctypes import byref, c_double, c_int32, c_size_t, c_uint32, c_void_p

from ._library import (
    NONE,
    ArgumentError,
    HwAxis,
    HwBox,
    HwClosest,
    HwCounts,
    HwEdge,
    HwFace,
    HwFin,
    HwHit,
    HwMass,
    HwPlace,
    HwTransform,
    HwVec2,
    HwVec3,
    HwVertex,
    InvalidBodyError,
    KindError,
    Object,
    handles,
    library,
    listed,
)
from ._mesh import edge_line, mesh, mesh_face
from ._values import (
    ORIGIN,
    Z,
    Closest,
    Curve,
    Hit,
    Mass,
    Place,
    Surface,
    axis,
    box_of,
    frame_of,
    number,
    numbers,
    placement,
    rows,
    struct,
    text,
    vec3,
    whole,
)

_SIDES = ("outside", "inside", "boundary")
KINDS = ("nothing", "face", "edge", "vertex")
_SURFACES = ("plane", "cylinder", "cone", "sphere", "torus", "nurbs")
_CURVES = ("line", "circle", "ellipse", "parabola", "hyperbola", "intersection", "nurbs")
_OPERATIONS = {"union": 0, "subtract": 1, "intersect": 2}


def made(function, *arguments, name="", rest=()):
    """The body that a function makes. `rest` are the arguments after its place."""
    out = c_void_p()
    function(*arguments, byref(out), *rest)
    return Body(out.value, name)


def _reported(*arguments, **options):
    from ._relate import reported

    return reported(*arguments, **options)


def bodies_of(things, done):
    """A list of bodies that are given one by one, in lists, or both."""
    out = []
    for thing in things:
        out += thing if isinstance(thing, Iterable) else [thing]
    for body in out:
        if not isinstance(body, Body):
            raise KindError(f"only bodies can be {done}, not {type(body).__name__}")
    return out


def _maybe(v, what):
    return None if v is None else byref(struct(v, what))


def _hit(h):
    return Hit(h.t, vec3(h.point), h.face, bool(h.enters))


class Body(Object):
    """A solid. It never changes: every operation gives a new body, which shares
    memory with the old one.

    `a + b` is the union, `a - b` cuts b from a, and `a & b` is what they have in
    common. The new body has the name of `a`, and so has the result of every method
    of `a`.
    """

    __slots__ = ("_mass", "_name")

    def __init__(self, handle, name=""):
        super().__init__(handle)
        self._mass, self._name = None, name

    def __repr__(self):
        c, name = self._counts(), f" {self._name!r}" if self._name else ""
        return f"<Body{name} with {c.faces} faces, {c.edges} edges, {c.vertices} vertices>"

    @property
    def name(self):
        """The name that `named` or a STEP file gave, or an empty text."""
        return self._name

    def named(self, name):
        """The same body with a name, which STEP files keep."""
        text(name, "the name")
        return made(library.hw_copy, self, name=name)

    def _made(self, function, *arguments):
        """The body that a function makes of this one. It keeps the name."""
        return made(function, self, *arguments, name=self._name)

    def _ids(self, parts, kind):
        """An array with the numbers of some of the body's faces or edges, given as
        such or as numbers, and how many there are."""
        ids = []
        for part in parts:
            if isinstance(part, kind):
                if part.body is not self:
                    raise ArgumentError(f"{part!r} belongs to another body")
                part = part.id
            ids.append(whole(part, 32, f"the number of the {kind.__name__.lower()}"))
        return (c_uint32 * len(ids))(*ids), len(ids)

    def __copy__(self):
        return self

    def __deepcopy__(self, memo):
        return self

    # Booleans

    def __add__(self, other):
        if not isinstance(other, Body):
            return NotImplemented
        return self._made(library.hw_union, other)

    def __radd__(self, other):
        # `sum(bodies)` starts with 0.
        return self if other == 0 else NotImplemented

    def __sub__(self, other):
        if not isinstance(other, Body):
            return NotImplemented
        return self._made(library.hw_subtract, other)

    def __and__(self, other):
        if not isinstance(other, Body):
            return NotImplemented
        return self._made(library.hw_intersect, other)

    __or__ = __add__

    # With `report=True` these give a pair of the body and a `Report`, which says what
    # became of each face, edge and vertex.

    def union(self, *others, report=False):
        """Joins this body with others, given one by one or in a list."""
        inputs = bodies_of((self, *others), "united")
        if len(inputs) == 2:
            call = library.hw_boolean, *inputs, _OPERATIONS["union"]
        else:
            call = library.hw_union_all, *handles(inputs)
        return _reported(*call, inputs=inputs, report=report, name=self._name)

    def intersect(self, other, report=False):
        """What this body and another one have in common."""
        inputs = bodies_of((self, other), "intersected")
        call = library.hw_boolean, *inputs, _OPERATIONS["intersect"]
        return _reported(*call, inputs=inputs, report=report, name=self._name)

    def subtract(self, *tools, report=False):
        """Cuts bodies from this one, given one by one or in a list. Tools that are
        clear of each other are cut together, which is much faster than one by
        one."""
        tools = bodies_of(tools, "cut from a body")
        call = library.hw_subtract_all, self, *handles(tools)
        return _reported(*call, inputs=(self, *tools), report=report, name=self._name)

    # Transforms

    def translate(self, x, y, z):
        return self._made(library.hw_translate, x, y, z)

    def rotate(self, angle, direction=Z, about=ORIGIN):
        """Turns by an angle in radians, right-handed about the line through `about`
        in this direction."""
        return self._made(library.hw_rotate, byref(axis(about, direction)), angle)

    def scale(self, factor, about=ORIGIN):
        return self._made(library.hw_scale, byref(struct(about, "about")), factor)

    def mirror(self, normal, about=ORIGIN):
        """Mirrors in the plane through `about` with this normal."""
        return self._made(library.hw_mirror, byref(axis(about, normal, "normal")))

    def place(self, at):
        """Moves the body so that the world frame lands on a frame or point."""
        return self._made(library.hw_place, placement(at))

    def transform(self, matrix):
        """Applies a matrix of three or four rows and four columns, with the shift
        in the last column. It must scale all directions alike and must not
        shear."""
        matrix = [tuple(row) for row in matrix]
        last = matrix[3:]
        if len(matrix) < 3 or last not in ([], [(0, 0, 0, 1)]) or {*map(len, matrix)} != {4}:
            raise ArgumentError("the matrix must have rows of 4, and 0 0 0 1 as its fourth row")
        m = HwTransform()
        for i, row in enumerate(matrix[:3]):
            m.m[i][:] = row
        return self._made(library.hw_transform, byref(m))

    def linear_pattern(self, count, step):
        """A list with this body and copies of it, each moved by the vector `step`
        from the one before."""
        x, y, z = numbers(step, 3, "step")
        count = whole(count, 32, "the count")
        return [self.translate(i * x, i * y, i * z) if i else self for i in range(count)]

    def round_pattern(self, count, direction=Z, about=ORIGIN, angle=None):
        """A list with this body and copies of it, each turned by `angle` from the
        one before, as in `rotate`. Without an angle they share a full turn."""
        count = whole(count, 32, "the count")
        if angle is None:
            angle = math.tau / max(count, 1)
        turned = (self.rotate(i * angle, direction, about) for i in range(1, count))
        return [self, *turned][:count]

    # Measurements

    @property
    def mass(self):
        """Volume, area, centroid and inertia with density 1. For a material use
        `body.mass.of_density(7850)`, in kilograms per cubic metre."""
        if self._mass is None:
            m = HwMass()
            library.hw_mass(self, byref(m))
            inertia = tuple(tuple(row) for row in m.inertia)
            centroid, errors = vec3(m.centroid), (m.error, m.area_error)
            self._mass = Mass(m.volume, m.area, centroid, inertia, *errors, m.volume)
        return self._mass

    @property
    def volume(self):
        return self.mass.volume

    @property
    def area(self):
        return self.mass.area

    @property
    def centroid(self):
        return self.mass.centroid

    @property
    def bounds(self):
        """The smallest box around the body, or None when it is empty."""
        out = HwBox()
        library.hw_bounds(self, byref(out))
        return box_of(out)

    # Questions

    def locate(self, point, tolerance=1e-7):
        """Whether a point is inside, outside, or within `tolerance` of a face."""
        return self.locate_many([point], tolerance)[0]

    def locate_many(self, points, tolerance=1e-7):
        """`locate` for many points: a list, or a buffer of doubles with three
        columns such as a numpy array."""
        points = rows(points, HwVec3, 3, "points")
        out = (HwPlace * len(points))()
        library.hw_locate(self, points, len(points), tolerance, out)
        return [Place(_SIDES[p.side], number(p.face)) for p in out]

    def contains(self, point, tolerance=1e-7):
        """Whether a point is inside the body or on its boundary."""
        return self.locate(point, tolerance).side != "outside"

    def closest(self, point):
        """The place of the boundary that is closest to a point, or None when the
        body is empty."""
        return self.closest_many([point])[0]

    def closest_many(self, points):
        """`closest` for many points, given as in `locate_many`."""
        points = rows(points, HwVec3, 3, "points")
        out = (HwClosest * len(points))()
        library.hw_closest(self, points, len(points), out)
        return [
            Closest(vec3(c.point), c.distance, KINDS[c.kind], c.id) if c.kind else None
            for c in out
        ]

    def raycast(self, origin, direction):
        """All places where a ray goes into or out of the body, in order."""
        return self.raycast_many([(origin, direction)])[0]

    def raycast_many(self, rays):
        """The hits of each ray. Rays are pairs of an origin and a direction, or a
        buffer of doubles with six numbers in every row."""
        rays = rows(rays, HwAxis, 6, "rays")
        starts = (c_size_t * (len(rays) + 1))()
        hits = listed(
            library.hw_ray_hits, HwHit, self, rays, len(rays), starts, room=4 * len(rays) + 8
        )
        return [[_hit(h) for h in hits[starts[i] : starts[i + 1]]] for i in range(len(rays))]

    def first_hits(self, rays):
        """The first hit of each ray, or None. Faster than `raycast_many`."""
        rays = rows(rays, HwAxis, 6, "rays")
        out = (HwHit * len(rays))()
        library.hw_first_hits(self, rays, len(rays), out)
        return [_hit(h) if h.face != NONE else None for h in out]

    # Other bodies and planes

    def distance(self, other):
        """The least distance to another body, or 0 when they touch or overlap.

        It is a number, and has `clash`, the `points` it is measured between, and the
        faces, edges or vertices that these are `on`. To ask about many bodies, use a
        `Group`.
        """
        from ._relate import distance

        return distance(self, other)

    def closer_than(self, other, clearance):
        """Whether another body is less than `clearance` away. Quicker than
        `distance`."""
        out = c_int32()
        library.hw_closer_than(self, other, clearance, byref(out))
        return bool(out.value)

    def clash(self, other):
        """None when two bodies are apart, "touch" when they meet without any space in
        common, and "overlap" when some space is in both."""
        from ._relate import CLASHES

        out = c_int32()
        library.hw_clash(self, other, byref(out))
        return CLASHES[out.value]

    def section(self, at):
        """What a plane cuts out of the body, as a `Section`. `at` is a frame, for its
        x-y plane, or a point, for the level plane through it.

        The section lies right below the plane, on the side against its normal.
        """
        from ._relate import Section

        return Section(self, at)

    def split(self, at):
        """The parts below and above a plane, given as for `section`. Either can be
        empty or have several lumps."""
        from ._relate import split

        return split(self, at)

    # Checks

    def check(self, tolerance=1e-6):
        """Raises `InvalidBodyError` when the topology or geometry has a fault. Gaps
        up to the tolerance are accepted."""
        library.hw_check(self, tolerance)

    def audit(self):
        """Checks by solid angles, independently of how the kernel tells inside from
        outside, that the body is closed and nowhere inside out. Much slower than
        `check`. Raises `InvalidBodyError`. It looks at points beside every face, and
        returns how many faces are too narrow for that."""
        unseen = c_size_t()
        library.hw_audit(self, byref(unseen))
        return unseen.value

    @property
    def is_valid(self):
        """Whether `check` finds nothing."""
        try:
            self.check()
        except InvalidBodyError:
            return False
        return True

    # Topology

    def _counts(self):
        out = HwCounts()
        library.hw_counts(self, byref(out))
        return out

    @property
    def is_empty(self):
        return self._counts().faces == 0

    @property
    def faces(self):
        return [Face(self, i) for i in listed(library.hw_faces, c_uint32, self)]

    @property
    def edges(self):
        return [Edge(self, i) for i in listed(library.hw_edges, c_uint32, self)]

    @property
    def vertices(self):
        return [Vertex(self, v) for v in listed(library.hw_vertices, HwVertex, self)]

    @property
    def shells(self):
        """The faces of each connected shell. A body with a hollow inside has one
        for the outside and one for the hollow."""
        faces, numbers = self.faces, listed(library.hw_shells, c_uint32, self)
        out = [[] for _ in range(max(numbers, default=-1) + 1)]
        for face, i in zip(faces, numbers):
            out[i].append(face)
        return out

    def face(self, id):
        """The face with this number."""
        face = Face(self, id)
        face._read()
        return face

    def edge(self, id):
        """The edge with this number."""
        edge = Edge(self, id)
        edge._read()
        return edge

    def vertex(self, id):
        """The vertex with this number."""
        out = HwVertex()
        library.hw_vertex(self, whole(id, 32, "the number of the vertex"), byref(out))
        return Vertex(self, out)

    def find_face(self, near=None, facing=None):
        """The face that you would point at.

        It is the face closest to the point `near`. With a direction `facing`, only
        faces count whose outward normal there is less than 45 degrees away from
        it. With a direction alone it is the face that reaches farthest that way,
        so `find_face(facing=(0, 0, 1))` is the top. Raises `NotFoundError` when no
        face points that way.
        """
        out = c_uint32()
        near, facing = _maybe(near, "near"), _maybe(facing, "facing")
        library.hw_find_face(self, near, facing, byref(out))
        return Face(self, out.value)

    def find_edge(self, near, along=None):
        """The edge closest to a point. With a direction `along`, only edges count
        that run less than 45 degrees away from it there, either way around."""
        out = c_uint32()
        near, along = byref(struct(near, "near")), _maybe(along, "along")
        library.hw_find_edge(self, near, along, byref(out))
        return Edge(self, out.value)

    def tag(self, number, faces=None):
        """A body whose faces, or some of them, have a number of your own. Faces
        that are cut from them later inherit it, so it tells where a face came
        from. `faces` holds faces or their numbers."""
        number = whole(number, 64, "the tag")
        ids = (None, 0) if faces is None else self._ids(faces, Face)
        return self._made(library.hw_tag_faces, *ids, number)

    # Meshes and files

    def mesh(self, chord=0.01, angle=0.5):
        """Triangulates the body.

        `chord` is the largest distance between a triangle and the true surface, and
        `angle` the largest turn from one point of an edge to the next.
        """
        return mesh(self, chord, angle)

    def save(self, path, **options):
        """Writes a STEP or mesh file, by the ending of its name. See
        `heartwood.save`."""
        from ._files import save

        save(path, self, **options)

    def to_bytes(self, format, **options):
        """The contents of the file that `save` would write."""
        from ._files import to_bytes

        return to_bytes(self, format, **options)


class Part:
    """A face or edge: a body and a number."""

    __slots__ = ("_info", "body", "id")

    def __init__(self, body, id):
        self.id = whole(id, 32, f"the number of the {type(self).__name__.lower()}")
        self.body, self._info = body, None

    def __eq__(self, other):
        return type(self) is type(other) and self.body is other.body and self.id == other.id

    def __hash__(self):
        return hash((id(self.body), self.id))

    def __repr__(self):
        return f"<{type(self).__name__} {self.id}: {self.kind}>"


class Face(Part):
    """A face of a body. `id` is its number, which it keeps when something is cut
    from the body elsewhere."""

    __slots__ = ()

    def _read(self):
        if self._info is None:
            info = HwFace()
            library.hw_face(self.body, self.id, byref(info))
            self._info = info
        return self._info

    @property
    def kind(self):
        """"plane", "cylinder", "cone", "sphere", "torus" or "nurbs"."""
        return _SURFACES[self._read().surface.kind]

    @property
    def surface(self):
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
    def is_outward(self):
        """Whether the outward normal points along z of a plane, or away from the
        axis or centre. It does not in a hole."""
        return bool(self._read().outward)

    @property
    def tag(self):
        """The number that `Body.tag` gave, or 0."""
        return self._read().tag

    @property
    def bounds(self):
        return box_of(self._read().bounds)

    @property
    def area(self):
        out = c_double()
        library.hw_face_area(self.body, self.id, byref(out))
        return out.value

    def _inside(self):
        point, normal = HwVec3(), HwVec3()
        library.hw_face_point(self.body, self.id, byref(point), byref(normal))
        return vec3(point), vec3(normal)

    @property
    def point(self):
        """A point well inside the face."""
        return self._inside()[0]

    @property
    def normal(self):
        """The outward unit normal at `point`."""
        return self._inside()[1]

    def normal_at(self, point):
        """The outward unit normal of the surface at the place closest to a point."""
        out = HwVec3()
        library.hw_face_normal(self.body, self.id, byref(struct(point, "point")), byref(out))
        return vec3(out)

    @property
    def loops(self):
        """The edges around the face as a list for each boundary, in order and with
        the face on their left when seen from outside the body. Each entry is a pair
        of the edge and whether the boundary runs along it. A whole sphere has no
        boundary."""
        fins = listed(library.hw_face_edges, HwFin, self.body, self.id)
        out = [[] for _ in range(self._read().loops)]
        for f in fins:
            out[f.loop].append((Edge(self.body, f.edge), bool(f.forward)))
        return out

    @property
    def edges(self):
        return [edge for loop in self.loops for edge, _ in loop]

    @property
    def neighbors(self):
        """The faces on the other side of its edges, each of them once."""
        around = (face for edge in self.edges for face in edge.faces)
        return list(dict.fromkeys(face for face in around if face != self))

    def mesh(self, chord=0.01, angle=0.5):
        """A mesh of this face alone. Its rim can have other points than in the mesh
        of the body. Use `Mesh.triangles_of` to take a face from that."""
        return mesh_face(self.body, self.id, chord, angle)


def curve_of(c):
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

    def _read(self):
        if self._info is None:
            info = HwEdge()
            library.hw_edge(self.body, self.id, byref(info))
            self._info = info
        return self._info

    @property
    def kind(self):
        """"line", "circle", "ellipse", "parabola", "hyperbola",
        "intersection" or "nurbs"."""
        return _CURVES[self._read().curve.kind]

    @property
    def curve(self):
        return curve_of(self._read().curve)

    @property
    def start(self):
        return vec3(self._read().start)

    @property
    def end(self):
        return vec3(self._read().end)

    @property
    def vertices(self):
        """The vertices at the start and the end. None for a closed edge, such as
        the rim of a cylinder."""
        ids = self._read().vertices
        return [] if ids[0] == NONE else [self.body.vertex(i) for i in ids]

    @property
    def faces(self):
        """The two faces that meet here. Seen from outside the body and looking
        along the edge, the first one is on the left."""
        return [Face(self.body, i) for i in self._read().faces if i != NONE]

    @property
    def bounds(self):
        return box_of(self._read().bounds)

    @property
    def length(self):
        out = c_double()
        library.hw_edge_length(self.body, self.id, byref(out))
        return out.value

    def point(self, fraction=0.5):
        """The point after a fraction from 0 to 1 of the edge's parameter."""
        out = HwVec3()
        library.hw_edge_point(self.body, self.id, fraction, byref(out), None)
        return vec3(out)

    def tangent(self, fraction=0.5):
        """The unit tangent at `point(fraction)`."""
        point, out = HwVec3(), HwVec3()
        library.hw_edge_point(self.body, self.id, fraction, byref(point), byref(out))
        return vec3(out)

    def line(self, chord=0.01, angle=0.5):
        """A chain of points along the edge for drawing it, ends included."""
        return edge_line(self.body, self.id, chord, angle)


class Vertex(Part):
    """A vertex of a body. `id` is its number."""

    __slots__ = ("point", "tolerance")

    def __init__(self, body, info):
        super().__init__(body, info.id)
        self.point = vec3(info.point)
        #: Radius of the ball in which the curves of the vertex meet.
        self.tolerance = info.tolerance

    def __repr__(self):
        return f"<Vertex {self.id} at {tuple(self.point)}>"


# Bodies to start from. `at` is a frame, or a point for a frame along the world
# axes.


def empty():
    """A body without faces."""
    return made(library.hw_empty)


def block(x, y, z, at=None):
    """A block with one corner at the origin of the frame and sides along its
    axes."""
    return made(library.hw_block, placement(at), x, y, z)


def cylinder(radius, height, at=None):
    """A cylinder that stands on the origin of the frame along its z axis."""
    return made(library.hw_cylinder, placement(at), radius, height)


def cone(bottom_radius, top_radius, height, at=None):
    """A cone or frustum along z. One of the radii may be 0."""
    return made(library.hw_cone, placement(at), bottom_radius, top_radius, height)


def sphere(radius, at=None):
    return made(library.hw_sphere, placement(at), radius)


def torus(major_radius, minor_radius, at=None):
    """A ring about the z axis. The major radius is that of the circle in the middle
    of the tube, and must be the larger one."""
    return made(library.hw_torus, placement(at), major_radius, minor_radius)


def prism(corners, height, at=None):
    """A straight prism over a polygon in the x-y plane of the frame, drawn either
    way around."""
    corners = [numbers(corner, 2, "corners") for corner in corners]
    array = (HwVec2 * len(corners))(*corners)
    return made(library.hw_prism, placement(at), array, len(corners), height)


def union(*bodies, report=False):
    """Joins any number of bodies, given one by one or in a list. Neighbours are
    joined first, which is much faster than one by one. With `report=True` it gives a
    pair of the body and a `Report`."""
    bodies = bodies_of(bodies, "united")
    return _reported(library.hw_union_all, *handles(bodies), inputs=bodies, report=report)


def audit_boolean(a, b, result, operation, samples=1000, seed=1):
    """Checks a result against its inputs at random points and beside every face of the
    inputs. `operation` is "union", "subtract" or "intersect". Raises
    `InvalidBodyError`. Returns how many faces are too narrow for a point beside them."""
    if operation not in _OPERATIONS:
        raise ArgumentError(f"the operation must be one of {', '.join(_OPERATIONS)}")
    samples, seed = whole(samples, 32, "the number of samples"), whole(seed, 64, "the seed")
    unseen = c_size_t()
    library.hw_audit_boolean(a, b, result, _OPERATIONS[operation], samples, seed, byref(unseen))
    return unseen.value
