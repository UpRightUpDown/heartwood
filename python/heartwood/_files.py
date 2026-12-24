"""Reading and writing files."""

import os
import warnings
from ctypes import byref, c_char_p, c_size_t, c_void_p
from pathlib import Path
from typing import NamedTuple

from ._body import Body
from ._library import ArgumentError, HwStepOptions, Object, library, text_of
from ._mesh import Mesh, mesh

#: Mesh formats, and the endings of file names that stand for them.
_MESHES = {"stl": 0, "stl-text": 1, "obj": 2, "ply": 3, "glb": 4}
_ENDINGS = {".step": "step", ".stp": "step", ".p21": "step"} | {
    f".{name}": name for name in ("stl", "obj", "ply", "glb")
}
_SCHEMAS = {"AP214": 0, "AP242": 1}


class HeartwoodWarning(UserWarning):
    """Something in a file was left out, or other programs may reject it."""


class Import(NamedTuple):
    """What a STEP file holds."""

    bodies: list
    #: The name of each body, which may be empty.
    names: list
    #: A sentence for everything that was left out or looks wrong.
    warnings: list


def _path(path):
    return os.fsdecode(path).encode()


def _imported(handle):
    file = Object(handle)
    bodies, notes = c_size_t(), c_size_t()
    library.hw_import_counts(file, byref(bodies), byref(notes))
    out = Import([], [], [])
    text = c_char_p()
    for i in range(bodies.value):
        body = c_void_p()
        library.hw_import_body(file, i, byref(body), byref(text))
        out.bodies.append(Body(body.value))
        out.names.append(text.value.decode())
    for i in range(notes.value):
        library.hw_import_warning(file, i, byref(text))
        out.warnings.append(text.value.decode())
        warnings.warn(out.warnings[-1], HeartwoodWarning, stacklevel=3)
    return out


def load(path) -> Import:
    """Reads all solids of a STEP file.

    A solid that cannot be read is left out with a `HeartwoodWarning`, and the
    others are still there.
    """
    out = c_void_p()
    library.hw_step_load(_path(path), byref(out))
    return _imported(out.value)


def from_bytes(data) -> Import:
    """Reads the contents of a STEP file. See `load`."""
    data, out = bytes(data), c_void_p()
    library.hw_step_read(data, len(data), byref(out))
    return _imported(out.value)


def _contents(objects, format, options):
    """The function that writes a format, and its arguments."""
    objects = [objects] if isinstance(objects, Object) else list(objects)
    chord, angle = options.pop("chord", 0.01), options.pop("angle", 0.5)
    if format == "step":
        schema = options.pop("schema", "AP214")
        if schema not in _SCHEMAS:
            raise ArgumentError(f"the schema must be AP214 or AP242, not {schema!r}")
        name, time = (options.pop(k, None) for k in ("name", "time"))
        if hasattr(time, "isoformat"):
            time = time.isoformat(timespec="seconds")
        settings = HwStepOptions(
            name.encode() if name is not None else None,
            time.encode() if time is not None else None,
            options.pop("tolerance", 0.0),
            _SCHEMAS[schema],
        )
        last = [byref(settings)]
    elif format in _MESHES:
        objects = [o if isinstance(o, Mesh) else mesh(o, chord, angle) for o in objects]
        last = [_MESHES[format]]
    else:
        names = ", ".join(["step", *_MESHES])
        raise ArgumentError(f"the format must be one of {names}, not {format!r}")
    if options:
        raise TypeError(f"{format} files have no option {next(iter(options))!r}")
    handles = (c_void_p * len(objects))(*(o._as_parameter_ for o in objects))
    # The objects have to outlive the call, so they go along.
    return objects, [handles, len(objects), *last]


def _notes(out):
    if out.value:
        for line in text_of(out.value).decode().splitlines():
            warnings.warn(line, HeartwoodWarning, stacklevel=3)


def save(path, objects, *, format=None, **options):
    """Writes bodies or meshes to a file.

    `objects` is a body, a mesh or a list of them. `format` is "step", "stl",
    "stl-text", "obj", "ply" or "glb", and follows from the ending of the path when
    it is not given. Several meshes stay apart in GLB, and are joined in the other
    formats.

    Mesh formats take the options `chord` and `angle` of `Body.mesh`. STEP takes:

    - `name`: the name of the product.
    - `time`: a `datetime` or text for the file header, now by default.
    - `tolerance`: how far a B-spline may lie from the exact curve that it stands
      for, 1e-6 by default.
    - `schema`: "AP214" or "AP242".
    """
    if format is None:
        ending = Path(os.fsdecode(path)).suffix.lower()
        if ending not in _ENDINGS:
            raise ArgumentError(f"no file format has the ending {ending!r}; pass `format`")
        format = _ENDINGS[ending]
    _keep, arguments = _contents(objects, format, options)
    if format == "step":
        notes = c_void_p()
        library.hw_step_save(*arguments, _path(path), byref(notes))
        _notes(notes)
    else:
        library.hw_mesh_save(*arguments, _path(path))


def to_bytes(objects, format, **options) -> bytes:
    """The contents of the file that `save` would write."""
    _keep, arguments = _contents(objects, format, options)
    out, notes = c_void_p(), c_void_p()
    if format == "step":
        library.hw_step_bytes(*arguments, byref(out), byref(notes))
    else:
        library.hw_mesh_bytes(*arguments, byref(out))
    contents = text_of(out.value)
    _notes(notes)
    return contents
