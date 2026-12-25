"""The C interface: its structures, functions and errors, and where the shared
library is.

To add a function, copy its line from `heartwood.h` to `FUNCTIONS`, and its
structures to the top. A test compares both with the header. When a caller of the
package passes numbers straight to it, say in `WORDS` what they are called.
"""

from __future__ import annotations

import ctypes
import os
import sys
import warnings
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
from reprlib import repr as short
from types import SimpleNamespace
from typing import TYPE_CHECKING, Any, Callable, Iterator, NoReturn, Sequence

ABI_VERSION = 4
NONE = 0xFFFFFFFF


class Structure(ctypes.Structure):
    """A structure of the header."""

    if TYPE_CHECKING:
        # The fields follow from `_fields_`, which a type checker does not read.
        def __getattr__(self, name: str) -> Any: ...


class HwVec2(Structure):
    _fields_ = [("x", c_double), ("y", c_double)]


class HwVec3(Structure):
    _fields_ = [("x", c_double), ("y", c_double), ("z", c_double)]


class HwBox(Structure):
    _fields_ = [("min", HwVec3), ("max", HwVec3)]


class HwFrame(Structure):
    _fields_ = [("origin", HwVec3), ("z", HwVec3), ("x", HwVec3)]


class HwAxis(Structure):
    _fields_ = [("origin", HwVec3), ("direction", HwVec3)]


class HwTransform(Structure):
    _fields_ = [("m", c_double * 4 * 3)]


class HwDraw(Structure):
    _fields_ = [("kind", c_int32), ("turn", c_int32), ("v", c_double * 7)]


class HwStep(Structure):
    _fields_ = [("kind", c_int32), ("unused", c_int32), ("v", c_double * 6)]


class HwMass(Structure):
    _fields_ = [
        ("volume", c_double),
        ("area", c_double),
        ("centroid", HwVec3),
        ("inertia", c_double * 3 * 3),
        ("error", c_double),
    ]


class HwPlace(Structure):
    _fields_ = [("side", c_int32), ("face", c_uint32)]


class HwClosest(Structure):
    _fields_ = [("point", HwVec3), ("distance", c_double), ("kind", c_int32), ("id", c_uint32)]


class HwHit(Structure):
    _fields_ = [("t", c_double), ("point", HwVec3), ("face", c_uint32), ("enters", c_int32)]


class HwDistance(Structure):
    _fields_ = [
        ("distance", c_double),
        ("clash", c_int32),
        ("points", HwVec3 * 2),
        ("kinds", c_int32 * 2),
        ("ids", c_uint32 * 2),
    ]


class HwPair(Structure):
    _fields_ = [("a", c_size_t), ("b", c_size_t), ("distance", HwDistance)]


class HwRun(Structure):
    _fields_ = [
        ("input", c_uint32),
        ("before", c_uint32),
        ("after", c_uint32),
        ("count", c_uint32),
    ]


class HwOrigin(Structure):
    _fields_ = [("input", c_uint32), ("id", c_uint32)]


class HwCounts(Structure):
    _fields_ = [("faces", c_uint32), ("edges", c_uint32), ("vertices", c_uint32)]


class HwVertex(Structure):
    _fields_ = [("id", c_uint32), ("point", HwVec3), ("tolerance", c_double)]


class HwSurface(Structure):
    _fields_ = [
        ("kind", c_int32),
        ("frame", HwFrame),
        ("radius", c_double),
        ("minor_radius", c_double),
        ("half_angle", c_double),
    ]


class HwFace(Structure):
    _fields_ = [
        ("surface", HwSurface),
        ("outward", c_int32),
        ("loops", c_uint32),
        ("tag", c_uint64),
        ("bounds", HwBox),
    ]


class HwFin(Structure):
    _fields_ = [("edge", c_uint32), ("loop", c_uint32), ("forward", c_int32)]


class HwCurve(Structure):
    _fields_ = [
        ("kind", c_int32),
        ("frame", HwFrame),
        ("radius", c_double),
        ("minor_radius", c_double),
        ("focal", c_double),
    ]


class HwEdge(Structure):
    _fields_ = [
        ("curve", HwCurve),
        ("start", HwVec3),
        ("end", HwVec3),
        ("vertices", c_uint32 * 2),
        ("faces", c_uint32 * 2),
        ("bounds", HwBox),
    ]


class HwSectionCurve(Structure):
    _fields_ = [
        ("curve", HwCurve),
        ("start", HwVec3),
        ("end", HwVec3),
        ("face", c_uint32),
        ("outline", c_uint32),
        ("hole", c_int32),
    ]


class HwMeshOptions(Structure):
    _fields_ = [("chord", c_double), ("angle", c_double)]


class HwMeshView(Structure):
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
        ("deviation", c_double),
    ]


class HwDrawing(Structure):
    _fields_ = [
        ("positions", c_void_p),
        ("normals", c_void_p),
        ("faces", c_void_p),
        ("vertex_count", c_size_t),
        ("indices", c_void_p),
        ("index_count", c_size_t),
    ]


class HwMeshMeasure(Structure):
    _fields_ = [("volume", c_double), ("area", c_double), ("closed", c_int32)]


class HwViewOptions(Structure):
    _fields_ = [
        ("direction", HwVec3),
        ("up", HwVec3),
        ("tolerance", c_double),
        ("no_hidden", c_int32),
        ("no_smooth", c_int32),
    ]


class HwPictureLine(Structure):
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


class HwStepOptions(Structure):
    _fields_ = [
        ("name", c_char_p),
        ("time", c_char_p),
        ("tolerance", c_double),
        ("schema", c_int32),
        ("unit", c_int32),
        ("names", POINTER(c_char_p)),
    ]


class HwHole(Structure):
    _fields_ = [
        ("diameter", c_double),
        ("depth", c_double),
        ("counterbore_diameter", c_double),
        ("counterbore_depth", c_double),
        ("countersink_diameter", c_double),
        ("countersink_angle", c_double),
    ]


class HwFaceFilter(Structure):
    _fields_ = [
        ("kind", c_int32),
        ("outward", c_int32),
        ("normal", HwVec3),
        ("axis", HwVec3),
        ("radius", c_double),
        ("touching", POINTER(HwVec3)),
        ("tag", POINTER(c_uint64)),
    ]


class HwEdgeFilter(Structure):
    _fields_ = [
        ("kind", c_int32),
        ("bend", c_int32),
        ("parallel", HwVec3),
        ("axis", HwVec3),
        ("radius", c_double),
        ("touching", POINTER(HwVec3)),
        ("faces", POINTER(c_uint32)),
        ("face_count", c_size_t),
        ("both", c_int32),
    ]


class HwImageOptions(Structure):
    _fields_ = [("width", c_uint32), ("height", c_uint32), ("from", HwVec3), ("up", HwVec3)]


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
FUNCTIONS: dict[str, list[Any]] = {
    "hw_free": [OBJECT],
    "hw_empty": [OBJECTS],
    "hw_copy": [OBJECT, OBJECTS],
    "hw_block": [FRAME, c_double, c_double, c_double, OBJECTS],
    "hw_cylinder": [FRAME, c_double, c_double, OBJECTS],
    "hw_tube": [FRAME, c_double, c_double, c_double, OBJECTS],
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
    "hw_boolean_all": [OBJECT, OBJECTS, c_size_t, c_int32, OBJECTS, OBJECTS, OBJECTS],
    "hw_hole": [OBJECT, FRAME, c_size_t, POINTER(HwHole), OBJECTS, OBJECTS, OBJECTS],
    "hw_offset_body": [OBJECT, c_double, OBJECTS],
    "hw_offset_faces": [OBJECT, IDS, c_size_t, c_double, OBJECTS],
    "hw_shell": [OBJECT, IDS, c_size_t, c_double, OBJECTS],
    "hw_draft": [OBJECT, IDS, c_size_t, AXIS, c_double, OBJECTS],
    "hw_move_faces": [OBJECT, IDS, c_size_t, POINTER(HwTransform), OBJECTS],
    "hw_delete_faces": [OBJECT, IDS, c_size_t, OBJECTS],
    "hw_fillet": [OBJECT, IDS, c_size_t, c_double, OBJECTS, OBJECTS],
    "hw_chamfer": [OBJECT, IDS, c_size_t, c_double, OBJECTS, OBJECTS],
    "hw_translate": [OBJECT, c_double, c_double, c_double, OBJECTS],
    "hw_rotate": [OBJECT, AXIS, c_double, OBJECTS],
    "hw_scale": [OBJECT, VEC3, c_double, OBJECTS],
    "hw_mirror": [OBJECT, AXIS, OBJECTS],
    "hw_place": [OBJECT, FRAME, OBJECTS],
    "hw_transform": [OBJECT, POINTER(HwTransform), OBJECTS],
    "hw_round_points": [VEC3, c_double, c_double, c_size_t, VEC3],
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
    "hw_find_faces": [OBJECT, POINTER(HwFaceFilter), IDS, c_size_t, SIZE],
    "hw_find_edges": [OBJECT, POINTER(HwEdgeFilter), IDS, c_size_t, SIZE],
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
    "hw_image": [OBJECTS, c_size_t, POINTER(HwImageOptions), OBJECTS],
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

# What the numbers are called that a caller of this package gives, in the order of the
# arguments. A dash stands for an argument that is made here and cannot be wrong.
WORDS = {
    "hw_block": "- x y z",
    "hw_cylinder": "- radius height",
    "hw_tube": "- outer_radius inner_radius height",
    "hw_cone": "- bottom_radius top_radius height",
    "hw_sphere": "- radius",
    "hw_torus": "- major_radius minor_radius",
    "hw_prism": "- - - height",
    "hw_translate": "- x y z",
    "hw_rotate": "- - angle",
    "hw_scale": "- - factor",
    "hw_round_points": "- radius start",
    "hw_offset_body": "- distance",
    "hw_offset_faces": "- - - distance",
    "hw_shell": "- - - thickness",
    "hw_draft": "- - - - angle",
    "hw_path_rounded": "- - radius",
    "hw_extrude_between": "- start end",
    "hw_extrude_drafted": "- height draft",
    "hw_revolve": "- - angle",
    "hw_locate": "- - - tolerance",
    "hw_check": "- tolerance",
    "hw_closer_than": "- - clearance",
    "hw_group_clashes": "- clearance",
    "hw_edge_point": "- - fraction",
    "hw_fillet": "- - - radius",
    "hw_chamfer": "- - - distance",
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


class DirectError(HeartwoodError):
    """An offset, a shell, a draft, or a move or deletion of faces was refused."""


class BlendError(HeartwoodError):
    """A fillet or a chamfer was refused."""


class HeartwoodWarning(UserWarning):
    """Something was done and is probably not what was meant: a cut that changed nothing,
    a part of a file that was left out, or a file that other programs may reject.

    `warnings.simplefilter("error", heartwood.HeartwoodWarning)` makes an exception of
    each.
    """


# By number, from 1.
ERRORS: list[type[HeartwoodError]] = [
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
    DirectError,
    BlendError,
]


def warn(lines: str) -> None:
    """A warning for each line, at the place outside of this package that called it."""
    level, frame = 1, sys._getframe()
    while frame.f_back and frame.f_globals.get("__package__") == __package__:
        level, frame = level + 1, frame.f_back
    for line in lines.splitlines():
        warnings.warn(line, HeartwoodWarning, stacklevel=level)


def _wrong(name: str, arguments: Sequence[Any], error: ctypes.ArgumentError) -> NoReturn:
    """Says which argument cannot be passed to a function. ctypes says it in its own words,
    such as "argument 2: TypeError: must be real number, not str"."""
    said = str(error)
    start = said.partition(":")[0].split()
    place = int(start[1]) - 1 if len(start) == 2 and start[1].isdigit() else -1
    words = WORDS.get(name, "").split()
    if not 0 <= place < len(words) or words[place] == "-":
        raise KindError(f"an argument has the wrong type: {said.split('Error: ')[-1]}") from None
    word, value = words[place].replace("_", " "), arguments[place]
    word = word if len(word) == 1 else f"the {word}"
    if isinstance(value, int):
        # Every version of ctypes says this in other words.
        raise ArgumentError(f"{word} is too large: {short(value)}") from None
    raise KindError(f"{word} must be a number, not {short(value)}") from None


def _raising(function: Any, last_error: Any) -> Callable[..., None]:
    """The function with an exception in place of a status."""

    def call(*arguments: Any) -> None:
        try:
            status = function(*arguments)
        except ctypes.ArgumentError as error:
            _wrong(function.__name__, arguments, error)
        if status:
            kind = ERRORS[status - 1] if status <= len(ERRORS) else HeartwoodError
            raise kind(last_error().decode())

    return call


def _places() -> Iterator[Path]:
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


def _load() -> Any:
    path = os.environ.get("HEARTWOOD_LIBRARY")
    if not path:
        places = list(_places())
        found = next((p for p in places if p.exists()), None)
        if found is None:
            raise ImportError(
                "the shared library of Heartwood is missing. Build it with "
                "`cargo build --release -p heartwood-capi`, or set HEARTWOOD_LIBRARY to its "
                "path. Looked for " + " and ".join(map(str, places))
            )
        path = str(found)
    try:
        library = ctypes.CDLL(path)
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
    # For releasing objects, where an exception would have nowhere to go.
    functions.free = library.hw_free
    functions.path = path
    return functions


library = _load()


class Handle(c_void_p):
    """The place for an object of the library, which releases the object that is in it.

    A function fills it with `byref(handle)`, so there is no moment when nobody owns the
    object. The Python object around it has no `__del__` of its own. That matters for weak
    references: Python runs `__del__` before it clears them, and another thread could take
    an object from a weak dictionary whose handle is already gone. It clears them before it
    lets go of what the object holds.
    """

    __slots__ = ()

    def __del__(self, free: Any = library.free) -> None:
        if self.value:
            free(self)


class Object:
    """Something that lives in the library. It is released when Python has no more
    use for it."""

    # ctypes passes the number `_as_parameter_` where a function takes an object.
    __slots__ = ("__weakref__", "_as_parameter_", "_handle")

    def __init__(self, handle: Handle) -> None:
        self._handle = handle
        self._as_parameter_ = handle.value

    # Objects never change, so a copy is the object itself.

    def __copy__(self) -> Any:
        return self

    def __deepcopy__(self, memo: Any) -> Any:
        return self

    def __reduce_ex__(self, protocol: Any) -> Any:
        # The number of a handle means something else in another process.
        name = type(self).__name__
        raise TypeError(
            f"a {name} cannot be pickled, because it lives in the memory of this process. "
            "Pickle the bodies that it was made from"
        )


def handles(objects: Sequence[Object]) -> tuple[Any, int]:
    """An array of objects for a function, which keeps them alive, and how many
    there are."""
    array: Any = (c_void_p * len(objects))(*(o._as_parameter_ for o in objects))
    array.owners = objects
    return array, len(objects)


def listed(function: Any, kind: Any, *arguments: Any, room: int = 64) -> Any:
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


def contents(buffer: Handle) -> bytes:
    """What is in a byte buffer."""
    data, size = c_void_p(), c_size_t()
    library.hw_bytes_view(buffer, ctypes.byref(data), ctypes.byref(size))
    return ctypes.string_at(data, size.value)
