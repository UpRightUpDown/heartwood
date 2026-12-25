"""Triangle meshes and their numbers as buffers."""

from __future__ import annotations

import os
from ctypes import byref, c_double, c_float, c_size_t, c_uint32
from typing import Any, NamedTuple

from ._library import (
    Handle,
    HwDrawing,
    HwMeshMeasure,
    HwMeshView,
    HwVec3,
    Object,
    library,
    listed,
)
from ._values import Vec3, mesh_options, vec3, whole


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


def _view(
    owner: Mesh, address: Any, count: int, kind: Any, code: Any, width: int
) -> memoryview:
    """Memory of the library as a read-only buffer that keeps its owner alive."""
    if not count:
        row = kind if width == 1 else kind * width
        return memoryview((row * 0)()).toreadonly()
    array: Any = (kind * (count * width)).from_address(address)
    array.owner = owner
    shape = [count] if width == 1 else [count, width]
    return memoryview(array).cast("B").cast(code, shape).toreadonly()


class Mesh(Object):
    """Triangles with their corners anticlockwise when seen from outside.

    The buffers are read-only `memoryview` objects into the memory of the kernel,
    without a copy. `numpy.asarray(mesh.positions)` makes an array of one. They
    stay valid when the mesh itself goes away. `hw.Body.mesh` makes a mesh.

    >>> mesh = hw.block(1, 2, 3).mesh()
    >>> mesh.positions.shape, len(mesh.triangles)
    ((8, 3), 12)
    """

    __slots__ = ("_view",)

    def __init__(self, handle: Handle) -> None:
        super().__init__(handle)
        self._view = HwMeshView()
        library.hw_mesh_view(self, byref(self._view))

    def __repr__(self) -> str:
        return f"<Mesh with {len(self)} triangles, {self._view.position_count} points>"

    def __len__(self) -> int:
        """The number of triangles."""
        return int(self._view.triangle_count)

    @property
    def positions(self) -> memoryview:
        """x, y, z of every point. All triangles that meet at a point share it."""
        v = self._view
        return _view(self, v.positions, v.position_count, c_double, "d", 3)

    @property
    def normals(self) -> memoryview:
        """Outward unit normals of the true surface."""
        v = self._view
        return _view(self, v.normals, v.normal_count, c_float, "f", 3)

    @property
    def triangles(self) -> memoryview:
        """Three indices into `positions` for every triangle."""
        v = self._view
        return _view(self, v.triangles, v.triangle_count, c_uint32, "I", 3)

    @property
    def triangle_normals(self) -> memoryview:
        """Three indices into `normals` for every triangle."""
        v = self._view
        return _view(self, v.triangle_normals, v.triangle_count, c_uint32, "I", 3)

    @property
    def triangle_faces(self) -> memoryview:
        """The number of the face of every triangle."""
        v = self._view
        return _view(self, v.triangle_faces, v.triangle_count, c_uint32, "I", 1)

    @property
    def bad_faces(self) -> list[int]:
        """Numbers of faces that could not be meshed properly. Their triangles may
        overlap."""
        v = self._view
        count = v.bad_face_count
        return list(_view(self, v.bad_faces, count, c_uint32, "I", 1)) if count else []

    @property
    def deviation(self) -> float:
        """No triangle is further from the true surface than this, bad faces aside. It
        is at most the chord that was asked for, except next to an edge that is
        itself off its surface, as imported ones can be."""
        return float(self._view.deviation)

    @property
    def drawing(self) -> Drawing:
        """The mesh as vertex and index buffers for a graphics card."""
        d = HwDrawing()
        library.hw_mesh_drawing(self, byref(d))
        return Drawing(
            _view(self, d.positions, d.vertex_count, c_float, "f", 3),
            _view(self, d.normals, d.vertex_count, c_float, "f", 3),
            _view(self, d.faces, d.vertex_count, c_uint32, "I", 1),
            _view(self, d.indices, d.index_count, c_uint32, "I", 1),
        )

    def triangles_of(self, face: int) -> range:
        """The `range` of the triangles of a face, given by its number.

        >>> hw.block(1, 1, 1).mesh().triangles_of(1)
        range(2, 4)
        """
        first, count = c_size_t(), c_size_t()
        face = whole(face, 32, "the number of the face")
        library.hw_mesh_range(self, face, byref(first), byref(count))
        return range(first.value, first.value + count.value)

    def _measure(self) -> HwMeshMeasure:
        out = HwMeshMeasure()
        library.hw_mesh_measure(self, byref(out))
        return out

    @property
    def volume(self) -> float:
        """The volume inside of the triangles, a little less or more than that of the body."""
        return float(self._measure().volume)

    @property
    def area(self) -> float:
        """The area of all triangles together."""
        return float(self._measure().area)

    @property
    def is_closed(self) -> bool:
        """Whether every triangle has a neighbour at each side."""
        return bool(self._measure().closed)

    def save(self, path: str | os.PathLike[str], format: str | None = None) -> None:
        """Writes a mesh file. See `heartwood.save`.

        >>> hw.sphere(5).mesh(chord=0.1).save("ball.stl")
        """
        from ._files import save

        save(path, self, format=format)

    def to_bytes(self, format: str) -> bytes:
        """The contents of a mesh file. See `heartwood.to_bytes`.

        >>> len(hw.block(1, 1, 1).mesh().to_bytes("stl"))
        684
        """
        from ._files import to_bytes

        return to_bytes(self, format)


def mesh(body: Any, chord: float, angle: float) -> Mesh:
    out = Handle()
    library.hw_mesh(body, byref(mesh_options(chord, angle)), byref(out))
    return Mesh(out)


def mesh_face(body: Any, face: int, chord: float, angle: float) -> Mesh:
    out = Handle()
    library.hw_mesh_face(body, face, byref(mesh_options(chord, angle)), byref(out))
    return Mesh(out)


def edge_line(body: Any, edge: int, chord: float, angle: float) -> list[Vec3]:
    options = byref(mesh_options(chord, angle))
    return [vec3(p) for p in listed(library.hw_edge_line, HwVec3, body, edge, options)]
