"""The C interface: its structures, functions and errors, and where the shared
library is.

To add a function, copy its line from `heartwood.h` to `FUNCTIONS`, and its
structures to the top. A test compares both with the header.
"""

import ctypes
import os
import sys
from ctypes import (
    POINTER,
    c_char_p,
    c_double,
    c_int32,
    c_size_t,
    c_uint32,
    c_uint64,
    c_void_p,
)
from pathlib import Path
from types import SimpleNamespace

ABI_VERSION = 3
NONE = 0xFFFFFFFF


class HwVec2(ctypes.Structure):
    _fields_ = [("x", c_double), ("y", c_double)]


class HwVec3(ctypes.Structure):
    _fields_ = [("x", c_double), ("y", c_double), ("z", c_double)]


class HwBox(ctypes.Structure):
    _fields_ = [("min", HwVec3), ("max", HwVec3)]


class HwFrame(ctypes.Structure):
    _fields_ = [("origin", HwVec3), ("z", HwVec3), ("x", HwVec3)]


class HwAxis(ctypes.Structure):
    _fields_ = [("origin", HwVec3), ("direction", HwVec3)]


class HwTransform(ctypes.Structure):
    _fields_ = [("m", c_double * 4 * 3)]


class HwDraw(ctypes.Structure):
    _fields_ = [("kind", c_int32), ("turn", c_int32), ("v", c_double * 7)]


class HwStep(ctypes.Structure):
    _fields_ = [("kind", c_int32), ("unused", c_int32), ("v", c_double * 6)]


class HwMass(ctypes.Structure):
    _fields_ = [
        ("volume", c_double),
        ("area", c_double),
        ("centroid", HwVec3),
        ("inertia", c_double * 3 * 3),
        ("error", c_double),
    ]


class HwPlace(ctypes.Structure):
    _fields_ = [("side", c_int32), ("face", c_uint32)]


class HwClosest(ctypes.Structure):
    _fields_ = [("point", HwVec3), ("distance", c_double), ("kind", c_int32), ("id", c_uint32)]


class HwHit(ctypes.Structure):
    _fields_ = [("t", c_double), ("point", HwVec3), ("face", c_uint32), ("enters", c_int32)]


class HwDistance(ctypes.Structure):
    _fields_ = [
        ("distance", c_double),
        ("clash", c_int32),
        ("points", HwVec3 * 2),
        ("kinds", c_int32 * 2),
        ("ids", c_uint32 * 2),
    ]


class HwPair(ctypes.Structure):
    _fields_ = [("a", c_size_t), ("b", c_size_t), ("distance", HwDistance)]


class HwRun(ctypes.Structure):
    _fields_ = [
        ("input", c_uint32),
        ("before", c_uint32),
        ("after", c_uint32),
        ("count", c_uint32),
    ]


class HwOrigin(ctypes.Structure):
    _fields_ = [("input", c_uint32), ("id", c_uint32)]


class HwCounts(ctypes.Structure):
    _fields_ = [("faces", c_uint32), ("edges", c_uint32), ("vertices", c_uint32)]


class HwVertex(ctypes.Structure):
    _fields_ = [("id", c_uint32), ("point", HwVec3), ("tolerance", c_double)]


class HwSurface(ctypes.Structure):
    _fields_ = [
        ("kind", c_int32),
        ("frame", HwFrame),
        ("radius", c_double),
        ("minor_radius", c_double),
        ("half_angle", c_double),
    ]


class HwFace(ctypes.Structure):
    _fields_ = [
        ("surface", HwSurface),
        ("outward", c_int32),
        ("loops", c_uint32),
        ("tag", c_uint64),
        ("bounds", HwBox),
    ]


class HwFin(ctypes.Structure):
    _fields_ = [("edge", c_uint32), ("loop", c_uint32), ("forward", c_int32)]


class HwCurve(ctypes.Structure):
    _fields_ = [
        ("kind", c_int32),
        ("frame", HwFrame),
        ("radius", c_double),
        ("minor_radius", c_double),
        ("focal", c_double),
    ]


class HwEdge(ctypes.Structure):
    _fields_ = [
        ("curve", HwCurve),
        ("start", HwVec3),
        ("end", HwVec3),
        ("vertices", c_uint32 * 2),
        ("faces", c_uint32 * 2),
        ("bounds", HwBox),
    ]


class HwSectionCurve(ctypes.Structure):
    _fields_ = [
        ("curve", HwCurve),
        ("start", HwVec3),
        ("end", HwVec3),
        ("face", c_uint32),
        ("outline", c_uint32),
        ("hole", c_int32),
    ]


class HwMeshOptions(ctypes.Structure):
    _fields_ = [("chord", c_double), ("angle", c_double)]


class HwMeshView(ctypes.Structure):
    _fields_ = [
        ("positions", c_void_p),
        ("position_count", c_size_t),
        ("normals", c_void_p),
        ("normal_count", c_size_t),
        ("triangles", c_void_p),
        ("triangle_normals", c_void_p),
        ("triangle_faces", c_void_p),
        ("triangle_count", c_size_t),
        ("bad_faces", c_void_p),
        ("bad_face_count", c_size_t),
    ]


class HwDrawing(ctypes.Structure):
    _fields_ = [
        ("positions", c_void_p),
        ("normals", c_void_p),
        ("faces", c_void_p),
        ("vertex_count", c_size_t),
        ("indices", c_void_p),
        ("index_count", c_size_t),
    ]


class HwMeshMeasure(ctypes.Structure):
    _fields_ = [("volume", c_double), ("area", c_double), ("closed", c_int32)]


class HwViewOptions(ctypes.Structure):
    _fields_ = [
        ("direction", HwVec3),
        ("up", HwVec3),
        ("tolerance", c_double),
        ("no_hidden", c_int32),
        ("no_smooth", c_int32),
    ]


class HwPictureLine(ctypes.Structure):
    _fields_ = [
        ("shape", c_int32),
        ("kind", c_int32),
        ("visible", c_int32),
        ("body", c_uint32),
        ("on", c_int32),
        ("id", c_uint32),
        ("start", HwVec2),
        ("end", HwVec2),
        ("center", HwVec2),
        ("radius", c_double),
        ("minor_radius", c_double),
        ("tilt", c_double),
        ("angle", c_double),
        ("turn", c_double),
    ]


class HwStepOptions(ctypes.Structure):
    _fields_ = [
        ("name", c_char_p),
        ("time", c_char_p),
        ("tolerance", c_double),
        ("schema", c_int32),
        ("unit", c_int32),
        ("names", POINTER(c_char_p)),
    ]


# An object of the library, and a list of objects or the place for a new one.
OBJECT = c_void_p
OBJECTS = POINTER(c_void_p)
# The place for a pointer into the library's memory.
ADDRESS = POINTER(c_void_p)
VEC2 = POINTER(HwVec2)
VEC3 = POINTER(HwVec3)
FRAME = POINTER(HwFrame)
AXIS = POINTER(HwAxis)
OPTIONS = POINTER(HwMeshOptions)
STEP_OPTIONS = POINTER(HwStepOptions)
NAMES = POINTER(c_char_p)
NUMBER = POINTER(c_double)
ANSWER = POINTER(c_int32)
SIZE = POINTER(c_size_t)
IDS = POINTER(c_uint32)

# The arguments of every function that returns a status.
FUNCTIONS = {
    "hw_free": [OBJECT],
    "hw_empty": [OBJECTS],
    "hw_copy": [OBJECT, OBJECTS],
    "hw_block": [FRAME, c_double, c_double, c_double, OBJECTS],
    "hw_cylinder": [FRAME, c_double, c_double, OBJECTS],
    "hw_cone": [FRAME, c_double, c_double, c_double, OBJECTS],
    "hw_sphere": [FRAME, c_double, OBJECTS],
    "hw_torus": [FRAME, c_double, c_double, OBJECTS],
    "hw_prism": [FRAME, VEC2, c_size_t, c_double, OBJECTS],
    "hw_boolean": [OBJECT, OBJECT, c_int32, OBJECTS, OBJECTS],
    "hw_union": [OBJECT, OBJECT, OBJECTS],
    "hw_subtract": [OBJECT, OBJECT, OBJECTS],
    "hw_intersect": [OBJECT, OBJECT, OBJECTS],
    "hw_subtract_all": [OBJECT, OBJECTS, c_size_t, OBJECTS, OBJECTS],
    "hw_union_all": [OBJECTS, c_size_t, OBJECTS, OBJECTS],
    "hw_translate": [OBJECT, c_double, c_double, c_double, OBJECTS],
    "hw_rotate": [OBJECT, AXIS, c_double, OBJECTS],
    "hw_scale": [OBJECT, VEC3, c_double, OBJECTS],
    "hw_mirror": [OBJECT, AXIS, OBJECTS],
    "hw_place": [OBJECT, FRAME, OBJECTS],
    "hw_transform": [OBJECT, POINTER(HwTransform), OBJECTS],
    "hw_profile": [FRAME, POINTER(HwDraw), c_size_t, OBJECTS],
    "hw_profile_place": [OBJECT, FRAME, OBJECTS],
    "hw_profile_area": [OBJECT, NUMBER],
    "hw_path": [VEC3, POINTER(HwStep), c_size_t, OBJECTS],
    "hw_path_rounded": [VEC3, c_size_t, c_double, OBJECTS],
    "hw_path_start_frame": [OBJECT, FRAME],
    "hw_path_length": [OBJECT, NUMBER],
    "hw_extrude": [OBJECT, VEC3, OBJECTS],
    "hw_extrude_between": [OBJECT, c_double, c_double, OBJECTS],
    "hw_extrude_drafted": [OBJECT, c_double, c_double, OBJECTS],
    "hw_revolve": [OBJECT, AXIS, c_double, OBJECTS],
    "hw_pipe": [OBJECT, OBJECT, OBJECTS],
    "hw_mass": [OBJECT, POINTER(HwMass)],
    "hw_bounds": [OBJECT, POINTER(HwBox)],
    "hw_locate": [OBJECT, VEC3, c_size_t, c_double, POINTER(HwPlace)],
    "hw_closest": [OBJECT, VEC3, c_size_t, POINTER(HwClosest)],
    "hw_first_hits": [OBJECT, AXIS, c_size_t, POINTER(HwHit)],
    "hw_ray_hits": [OBJECT, AXIS, c_size_t, SIZE, POINTER(HwHit), c_size_t, SIZE],
    "hw_check": [OBJECT, c_double],
    "hw_audit": [OBJECT],
    "hw_audit_boolean": [OBJECT, OBJECT, OBJECT, c_int32, c_size_t, c_uint64],
    "hw_distance": [OBJECT, OBJECT, POINTER(HwDistance)],
    "hw_closer_than": [OBJECT, OBJECT, c_double, ANSWER],
    "hw_clash": [OBJECT, OBJECT, ANSWER],
    "hw_group": [OBJECTS, c_size_t, OBJECTS],
    "hw_group_clashes": [OBJECT, c_double, POINTER(HwPair), c_size_t, SIZE],
    "hw_group_nearest": [OBJECT, OBJECT, SIZE, POINTER(HwDistance)],
    "hw_group_closest": [OBJECT, VEC3, SIZE, POINTER(HwClosest)],
    "hw_counts": [OBJECT, POINTER(HwCounts)],
    "hw_faces": [OBJECT, IDS, c_size_t, SIZE],
    "hw_edges": [OBJECT, IDS, c_size_t, SIZE],
    "hw_vertices": [OBJECT, POINTER(HwVertex), c_size_t, SIZE],
    "hw_vertex": [OBJECT, c_uint32, POINTER(HwVertex)],
    "hw_shells": [OBJECT, IDS, c_size_t, SIZE],
    "hw_face": [OBJECT, c_uint32, POINTER(HwFace)],
    "hw_face_area": [OBJECT, c_uint32, NUMBER],
    "hw_face_point": [OBJECT, c_uint32, VEC3, VEC3],
    "hw_face_normal": [OBJECT, c_uint32, VEC3, VEC3],
    "hw_find_face": [OBJECT, VEC3, VEC3, IDS],
    "hw_face_edges": [OBJECT, c_uint32, POINTER(HwFin), c_size_t, SIZE],
    "hw_edge": [OBJECT, c_uint32, POINTER(HwEdge)],
    "hw_edge_point": [OBJECT, c_uint32, c_double, VEC3, VEC3],
    "hw_edge_length": [OBJECT, c_uint32, NUMBER],
    "hw_find_edge": [OBJECT, VEC3, VEC3, IDS],
    "hw_report_same": [OBJECT, OBJECTS],
    "hw_report_after": [OBJECT, c_int32, c_size_t, c_uint32, IDS, c_size_t, SIZE],
    "hw_report_before": [OBJECT, c_int32, c_uint32, POINTER(HwOrigin), c_size_t, SIZE],
    "hw_report_changed": [OBJECT, IDS, c_size_t, SIZE],
    "hw_report_runs": [OBJECT, c_int32, POINTER(HwRun), c_size_t, SIZE],
    "hw_report_tolerance": [OBJECT, NUMBER],
    "hw_report_then": [OBJECT, OBJECT, c_size_t, OBJECTS],
    "hw_tag_faces": [OBJECT, IDS, c_size_t, c_uint64, OBJECTS],
    "hw_mesh": [OBJECT, OPTIONS, OBJECTS],
    "hw_mesh_face": [OBJECT, c_uint32, OPTIONS, OBJECTS],
    "hw_edge_line": [OBJECT, c_uint32, OPTIONS, VEC3, c_size_t, SIZE],
    "hw_mesh_view": [OBJECT, POINTER(HwMeshView)],
    "hw_mesh_drawing": [OBJECT, POINTER(HwDrawing)],
    "hw_mesh_range": [OBJECT, c_uint32, SIZE, SIZE],
    "hw_mesh_measure": [OBJECT, POINTER(HwMeshMeasure)],
    "hw_section": [OBJECT, AXIS, OBJECTS],
    "hw_section_area": [OBJECT, NUMBER],
    "hw_section_frame": [OBJECT, FRAME],
    "hw_section_curves": [OBJECT, POINTER(HwSectionCurve), c_size_t, SIZE],
    "hw_section_line": [OBJECT, c_size_t, OPTIONS, VEC3, c_size_t, SIZE],
    "hw_section_profile": [OBJECT, OBJECTS],
    "hw_split": [OBJECT, AXIS, OBJECTS, OBJECTS],
    "hw_draw": [OBJECTS, POINTER(HwTransform), c_size_t, POINTER(HwViewOptions), OBJECTS],
    "hw_picture_lines": [OBJECT, POINTER(HwPictureLine), c_size_t, SIZE],
    "hw_picture_points": [OBJECT, c_size_t, VEC2, c_size_t, SIZE],
    "hw_picture_bytes": [OBJECT, c_int32, OBJECTS],
    "hw_mesh_bytes": [OBJECTS, c_size_t, c_int32, OBJECTS],
    "hw_mesh_save": [OBJECTS, c_size_t, c_int32, c_char_p],
    "hw_step_bytes": [OBJECTS, c_size_t, STEP_OPTIONS, OBJECTS, OBJECTS],
    "hw_step_save": [OBJECTS, c_size_t, STEP_OPTIONS, c_char_p, OBJECTS],
    "hw_bytes_view": [OBJECT, ADDRESS, SIZE],
    "hw_import_read": [c_char_p, c_size_t, OBJECTS],
    "hw_import_load": [c_char_p, OBJECTS],
    "hw_import_counts": [OBJECT, SIZE, SIZE],
    "hw_import_body": [OBJECT, c_size_t, OBJECTS, POINTER(c_char_p)],
    "hw_import_tolerance": [OBJECT, c_size_t, NUMBER],
    "hw_import_warning": [OBJECT, c_size_t, POINTER(c_char_p)],
    "hw_import_bytes": [OBJECT, STEP_OPTIONS, OBJECTS, OBJECTS],
    "hw_import_save": [OBJECT, STEP_OPTIONS, c_char_p, OBJECTS],
    "hw_native_bytes": [OBJECTS, c_size_t, NAMES, OBJECTS],
    "hw_native_save": [OBJECTS, c_size_t, NAMES, c_char_p],
    "hw_versions_open": [c_char_p, OBJECTS],
    "hw_versions_count": [OBJECT, SIZE],
    "hw_versions_get": [OBJECT, c_size_t, OBJECTS],
    "hw_versions_append": [OBJECT, OBJECTS, c_size_t, NAMES],
}

# Functions without arguments that return something else.
ANSWERS = {
    "hw_abi_version": c_uint32,
    "hw_version": c_char_p,
    "hw_last_error": c_char_p,
    "hw_live_objects": c_size_t,
}


class HeartwoodError(Exception):
    """The kernel refused to do something. The text is the kernel's own."""


class ArgumentError(HeartwoodError, ValueError):
    """An argument is out of range, not finite, or not one of the choices."""


class KindError(HeartwoodError, TypeError):
    """An object of one kind was given where another is needed."""


class NotFoundError(HeartwoodError, LookupError):
    """The body has no face, edge or vertex with this number."""


class BooleanError(HeartwoodError):
    """A union, cut or intersection was refused."""


class ProfileError(HeartwoodError):
    """A drawing is not a closed region."""


class SweepError(HeartwoodError):
    """An extrusion, turn or pipe was refused."""


class InvalidBodyError(HeartwoodError):
    """A check or audit found a fault in a body."""


class StepError(HeartwoodError):
    """The text is not a STEP file."""


class FileError(HeartwoodError, OSError):
    """A file could not be read or written."""


class TooLargeError(HeartwoodError, ValueError):
    """A mesh would be too large or too fine."""


class RoomError(HeartwoodError):
    """An array was too small. The package tries again with a larger one."""


class InternalError(HeartwoodError):
    """A mistake inside the kernel. Please report it with its text."""


class DamagedError(HeartwoodError):
    """A file of Heartwood or Parasolid is damaged, or its version is not known."""


class RelateError(HeartwoodError):
    """A distance, a clash, a section or a split could not be worked out."""


class ViewError(HeartwoodError):
    """A picture with visible and hidden lines was refused."""


# By number, from 1.
ERRORS = [
    ArgumentError,
    KindError,
    NotFoundError,
    BooleanError,
    ProfileError,
    SweepError,
    InvalidBodyError,
    StepError,
    FileError,
    TooLargeError,
    RoomError,
    InternalError,
    DamagedError,
    RelateError,
    ViewError,
]


def _raising(function, last_error):
    """The function with an exception in place of a status."""

    def call(*arguments):
        try:
            status = function(*arguments)
        except ctypes.ArgumentError as error:
            # Such as "argument 2: TypeError: must be real number, not str", with a
            # number that says nothing to a caller of this package.
            raise KindError(str(error).split("Error: ")[-1]) from None
        if status:
            kind = ERRORS[status - 1] if status <= len(ERRORS) else HeartwoodError
            raise kind(last_error().decode())

    return call


def _places():
    """Where to look for the shared library, the best place first."""
    name = {
        "win32": "heartwood_capi.dll",
        "cygwin": "heartwood_capi.dll",
        "darwin": "libheartwood_capi.dylib",
    }.get(sys.platform, "libheartwood_capi.so")
    here = Path(__file__).resolve().parent
    yield here / name
    project = here.parent.parent
    if (project / "crates" / "heartwood-capi").is_dir():
        yield project / "target" / "release" / name
        yield project / "target" / "debug" / name


def _load():
    path = os.environ.get("HEARTWOOD_LIBRARY")
    if not path:
        places = list(_places())
        path = next((p for p in places if p.exists()), None)
        if path is None:
            raise ImportError(
                "the shared library of Heartwood is missing. Build it with "
                "`cargo build --release -p heartwood-capi`, or set HEARTWOOD_LIBRARY to its "
                "path. Looked for " + " and ".join(map(str, places))
            )
    try:
        library = ctypes.CDLL(str(path))
        version = library.hw_abi_version()
    except (OSError, AttributeError) as error:
        raise ImportError(f"cannot load the shared library {path}: {error}") from error
    if version != ABI_VERSION:
        raise ImportError(
            f"{path} has version {version} of the C interface, but this package needs "
            f"version {ABI_VERSION}. Build the library again"
        )
    functions = SimpleNamespace()
    for name, result in ANSWERS.items():
        function = getattr(library, name)
        function.restype, function.argtypes = result, []
        setattr(functions, name, function)
    for name, arguments in FUNCTIONS.items():
        function = getattr(library, name)
        function.restype, function.argtypes = c_int32, arguments
        setattr(functions, name, _raising(function, functions.hw_last_error))
    return functions


library = _load()


class Object:
    """Something that lives in the library. It is released when Python has no more
    use for it."""

    # ctypes passes this number where a function takes an object.
    __slots__ = ("_as_parameter_", "__weakref__")

    def __init__(self, handle):
        self._as_parameter_ = handle

    def __del__(self, free=library.hw_free):
        # An object whose constructor failed has no number.
        handle = getattr(self, "_as_parameter_", None)
        if handle:
            self._as_parameter_ = None
            free(handle)


def handles(objects):
    """An array of objects for a function, which keeps them alive, and how many
    there are."""
    array = (c_void_p * len(objects))(*(o._as_parameter_ for o in objects))
    array.owners = objects
    return array, len(objects)


def listed(function, kind, *arguments, room=64):
    """The entries of an array that a function fills, with more room when it asks
    for that."""
    count = c_size_t()
    while True:
        out = (kind * room)()
        try:
            function(*arguments, out, room, ctypes.byref(count))
        except RoomError:
            room = count.value
        else:
            return out[: count.value]


def text_of(handle):
    """The bytes of a byte buffer, which is released."""
    buffer = Object(handle)
    data, size = c_void_p(), c_size_t()
    library.hw_bytes_view(buffer, ctypes.byref(data), ctypes.byref(size))
    return ctypes.string_at(data, size.value)
