"""Triangle meshes and their numbers as buffers."""

from ctypes import byref, c_double, c_float, c_size_t, c_uint32, c_void_p
from typing import NamedTuple

from ._library import HwDrawing, HwMeshMeasure, HwMeshView, HwVec3, Object, library, listed
from ._values import mesh_options, vec3, whole


class Drawing(NamedTuple):
    """A mesh in the form that graphics cards take: one normal for each vertex and
    single precision. Points on edges are repeated for each face."""

    #: x, y, z of every vertex.
    positions: memoryview
    normals: memoryview
    #: The number of the face of every vertex.
    faces: memoryview
    #: Three for every triangle.
    indices: memoryview


def _view(owner, address, count, kind, code, width):
    """Memory of the library as a read-only buffer that keeps its owner alive."""
    if not count:
        row = kind if width == 1 else kind * width
        return memoryview((row * 0)()).toreadonly()
    array = (kind * (count * width)).from_address(address)
    array.owner = owner
    shape = [count] if width == 1 else [count, width]
    return memoryview(array).cast("B").cast(code, shape).toreadonly()


class Mesh(Object):
    """Triangles with their corners anticlockwise when seen from outside.

    The buffers are read-only `memoryview` objects into the memory of the kernel,
    without a copy. `numpy.asarray(mesh.positions)` makes an array of one. They
    stay valid when the mesh itself goes away.
    """

    __slots__ = ("_view",)

    def __init__(self, handle):
        super().__init__(handle)
        self._view = HwMeshView()
        library.hw_mesh_view(self, byref(self._view))

    def __repr__(self):
        return f"<Mesh with {len(self)} triangles, {self._view.position_count} points>"

    def __len__(self):
        """The number of triangles."""
        return self._view.triangle_count

    @property
    def positions(self):
        """x, y, z of every point. All triangles that meet at a point share it."""
        v = self._view
        return _view(self, v.positions, v.position_count, c_double, "d", 3)

    @property
    def normals(self):
        """Outward unit normals of the true surface."""
        v = self._view
        return _view(self, v.normals, v.normal_count, c_float, "f", 3)

    @property
    def triangles(self):
        """Three indices into `positions` for every triangle."""
        v = self._view
        return _view(self, v.triangles, v.triangle_count, c_uint32, "I", 3)

    @property
    def triangle_normals(self):
        """Three indices into `normals` for every triangle."""
        v = self._view
        return _view(self, v.triangle_normals, v.triangle_count, c_uint32, "I", 3)

    @property
    def triangle_faces(self):
        """The number of the face of every triangle."""
        v = self._view
        return _view(self, v.triangle_faces, v.triangle_count, c_uint32, "I", 1)

    @property
    def bad_faces(self):
        """Numbers of faces that could not be meshed properly. Their triangles may
        overlap."""
        v = self._view
        count = v.bad_face_count
        return list(_view(self, v.bad_faces, count, c_uint32, "I", 1)) if count else []

    @property
    def deviation(self):
        """No triangle is further from the true surface than this, bad faces aside. It
        is at most the chord that was asked for, except next to an edge that is
        itself off its surface, as imported ones can be."""
        return self._view.deviation

    @property
    def drawing(self):
        """The mesh as vertex and index buffers for a graphics card."""
        d = HwDrawing()
        library.hw_mesh_drawing(self, byref(d))
        return Drawing(
            _view(self, d.positions, d.vertex_count, c_float, "f", 3),
            _view(self, d.normals, d.vertex_count, c_float, "f", 3),
            _view(self, d.faces, d.vertex_count, c_uint32, "I", 1),
            _view(self, d.indices, d.index_count, c_uint32, "I", 1),
        )

    def triangles_of(self, face):
        """The `range` of the triangles of a face, given by its number."""
        first, count = c_size_t(), c_size_t()
        face = whole(face, 32, "the number of the face")
        library.hw_mesh_range(self, face, byref(first), byref(count))
        return range(first.value, first.value + count.value)

    def _measure(self):
        out = HwMeshMeasure()
        library.hw_mesh_measure(self, byref(out))
        return out

    @property
    def volume(self):
        return self._measure().volume

    @property
    def area(self):
        return self._measure().area

    @property
    def is_closed(self):
        """Whether every triangle has a neighbour at each side."""
        return bool(self._measure().closed)

    def save(self, path, format=None):
        """Writes a mesh file. See `heartwood.save`."""
        from ._files import save

        save(path, self, format=format)

    def to_bytes(self, format):
        """The contents of a mesh file. See `heartwood.to_bytes`."""
        from ._files import to_bytes

        return to_bytes(self, format)


def mesh(body, chord, angle):
    out = c_void_p()
    library.hw_mesh(body, byref(mesh_options(chord, angle)), byref(out))
    return Mesh(out.value)


def mesh_face(body, face, chord, angle):
    out = c_void_p()
    library.hw_mesh_face(body, face, byref(mesh_options(chord, angle)), byref(out))
    return Mesh(out.value)


def edge_line(body, edge, chord, angle):
    options = byref(mesh_options(chord, angle))
    return [vec3(p) for p in listed(library.hw_edge_line, HwVec3, body, edge, options)]
