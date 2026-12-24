"""Reading and writing files."""

import os
import warnings
from collections.abc import Sequence
from ctypes import byref, c_char_p, c_double, c_size_t, c_void_p
from pathlib import Path
from weakref import WeakValueDictionary

from ._body import Body
from ._library import (
    ArgumentError,
    HwStepOptions,
    KindError,
    Object,
    handles,
    library,
    text_of,
)
from ._mesh import Mesh, mesh
from ._values import text

#: Mesh formats, and the endings of file names that stand for them.
_MESHES = {"stl": 0, "stl-text": 1, "obj": 2, "ply": 3, "glb": 4}
_ENDINGS = {".hw": "heartwood", ".step": "step", ".stp": "step", ".p21": "step"} | {
    f".{name}": name for name in ("stl", "obj", "ply", "glb")
}
_SCHEMAS = {"AP214": 0, "AP242": 1}
_UNITS = {"mm": 0, "cm": 1, "m": 2, "in": 3}


class HeartwoodWarning(UserWarning):
    """Something in a file was left out, or other programs may reject it."""


class Import(Object):
    """What a STEP file holds, or one version in a file of Heartwood.

    A part that the file places many times is in memory once. `bodies` makes a body
    when you ask for it, and forgets it when you no longer use it. `heartwood.save`
    takes the import itself and then keeps the parts of an assembly, their names
    and their places.
    """

    __slots__ = ("_kept", "names", "tolerances", "warnings")

    def __init__(self, handle):
        super().__init__(handle)
        bodies, notes = c_size_t(), c_size_t()
        library.hw_import_counts(self, byref(bodies), byref(notes))
        line, off = c_char_p(), c_double()
        #: The name of each body, which may be empty.
        self.names = []
        #: How far an edge of each body is from its faces at most, close to 0 for
        #: most files. `body.check(max(1e-6, tolerance))` allows for it.
        self.tolerances = []
        for i in range(bodies.value):
            library.hw_import_body(self, i, None, byref(line))
            self.names.append(line.value.decode())
            library.hw_import_tolerance(self, i, byref(off))
            self.tolerances.append(off.value)
        #: A sentence for everything that was left out or looks wrong.
        self.warnings = []
        for i in range(notes.value):
            library.hw_import_warning(self, i, byref(line))
            self.warnings.append(line.value.decode())
        self._kept = WeakValueDictionary()

    @property
    def bodies(self):
        """The solids in all their places, as a sequence of bodies with names."""
        return _Bodies(self)

    def __repr__(self):
        return f"<Import with {len(self.names)} bodies, {len(self.warnings)} warnings>"


class _Bodies(Sequence):
    """The bodies of an import. The same place gives the same body for as long as
    somebody uses it."""

    __slots__ = ("_file",)

    def __init__(self, file):
        self._file = file

    def __len__(self):
        return len(self._file.names)

    def __getitem__(self, index):
        places = range(len(self))[index]
        if isinstance(index, slice):
            return [self[i] for i in places]
        kept = self._file._kept
        body = kept.get(places)
        if body is None:
            out = c_void_p()
            library.hw_import_body(self._file, places, byref(out), None)
            body = kept[places] = Body(out.value, self._file.names[places])
        return body

    def __repr__(self):
        return f"<{len(self)} bodies>"


def _path(path):
    return text(os.fsdecode(path), "the path")


def _imported(handle):
    file = Import(handle)
    for line in file.warnings:
        warnings.warn(line, HeartwoodWarning, stacklevel=3)
    return file


def load(path) -> Import:
    """Reads all solids of a STEP file or a Parasolid file (.x_t, .x_b), or the last
    version in a file of Heartwood. The first bytes tell which it is, whatever the name.

    A solid that cannot be read is left out with a `HeartwoodWarning`, and the
    others are still there.
    """
    out = c_void_p()
    library.hw_import_load(_path(path), byref(out))
    return _imported(out.value)


def from_bytes(data) -> Import:
    """Reads the contents of a file. See `load`."""
    data, out = bytes(data), c_void_p()
    library.hw_import_read(data, len(data), byref(out))
    return _imported(out.value)


def _chosen(value, choices, what):
    if value not in choices:
        raise ArgumentError(f"{what} must be one of {', '.join(choices)}, not {value!r}")
    return choices[value]


def _names(names, own):
    """An array with the name of each body. `own` are the names that the bodies have
    themselves."""
    names = own if names is None else list(names)
    if own is not None and len(names) != len(own):
        raise ArgumentError(f"there are {len(names)} names for {len(own)} bodies")
    lines = [text(n, f"name {i}") for i, n in enumerate(names)]
    return (c_char_p * len(lines))(*lines)


def _step_options(options, own=None):
    """The options as the C interface takes them. `own` are the names that the
    bodies have themselves."""
    name, names, time = (options.pop(k, None) for k in ("name", "names", "time"))
    if hasattr(time, "isoformat"):
        time = time.isoformat(timespec="seconds")
    if names is None and own and any(own) and (len(own) > 1 or name is None):
        names = own
    settings = HwStepOptions(
        None if name is None else text(name, "the name"),
        None if time is None else text(time, "the time"),
        options.pop("tolerance", 0.0),
        _chosen(options.pop("schema", "AP214"), _SCHEMAS, "the schema"),
        _chosen(options.pop("unit", "mm"), _UNITS, "the unit"),
    )
    if names is not None:
        settings.names = _names(names, own)
    return byref(settings)


def _exact(objects, format):
    """A list of bodies for a format that holds nothing else."""
    objects = [objects] if isinstance(objects, Object) else list(objects)
    for i, o in enumerate(objects):
        if not isinstance(o, Body):
            kind = type(o).__name__.lower()
            raise KindError(f"object {i} is a {kind}, and {format} holds bodies")
    return objects


def _native(objects, options):
    """The functions that write a file of Heartwood to a path and to memory, and their
    first arguments."""
    if isinstance(objects, Import):
        objects = objects.bodies
    objects = _exact(objects, "a file of Heartwood")
    names = _names(options.pop("names", None), [o.name for o in objects])
    return library.hw_native_save, library.hw_native_bytes, [*handles(objects), names]


def _step(objects, options):
    """The same for STEP."""
    if isinstance(objects, Import):
        out = [objects, _step_options(options)]
        return library.hw_import_save, library.hw_import_bytes, out
    objects = _exact(objects, "STEP")
    out = [*handles(objects), _step_options(options, [o.name for o in objects])]
    return library.hw_step_save, library.hw_step_bytes, out


def _triangles(objects, format, options):
    """The same for a mesh format."""
    chord, angle = options.pop("chord", 0.01), options.pop("angle", 0.5)
    if isinstance(objects, Import):
        objects = objects.bodies
    objects = [objects] if isinstance(objects, Object) else objects
    meshes = [o if isinstance(o, Mesh) else mesh(o, chord, angle) for o in objects]
    out = [*handles(meshes), _MESHES[format]]
    return library.hw_mesh_save, library.hw_mesh_bytes, out


def _contents(objects, format, options):
    if format == "heartwood":
        out = _native(objects, options)
    elif format == "step":
        out = _step(objects, options)
    elif format in _MESHES:
        out = _triangles(objects, format, options)
    else:
        names = ", ".join(["heartwood", "step", *_MESHES])
        raise ArgumentError(f"the format must be one of {names}, not {format!r}")
    if options:
        raise TypeError(f"{format} files have no option {next(iter(options))!r}")
    return out


def _notes(out):
    if out:
        for line in text_of(out.value).decode().splitlines():
            warnings.warn(line, HeartwoodWarning, stacklevel=3)


def save(path, objects, *, format=None, **options):
    """Writes bodies or meshes to a file.

    `objects` is a body, a mesh, a list of them, or an `Import`. `format` is
    "heartwood", "step", "stl", "stl-text", "obj", "ply" or "glb", and follows from the
    ending of the path when it is not given: .hw stands for "heartwood". Several meshes
    stay apart in GLB, and are joined in the other formats.

    Heartwood's own format brings back every bit of a body, with the numbers and tags of
    its faces. It takes the option `names`, for bodies without names of their own. To
    save one version after the other in a file, use `Versions`.

    Mesh formats take the options `chord` and `angle` of `Body.mesh`. STEP takes:

    - `name`: the name of the part, or of the assembly. One body gives its own.
    - `names`: a name for every body. Each is then a part of its own, and several
      make an assembly. Without it the bodies give their own names, and bodies
      without names are solids of one part.
    - `unit`: the unit of length in the file, "mm", "cm", "m" or "in". The numbers
      of the bodies are millimetres.
    - `time`: a `datetime` or text for the file header, now by default.
    - `tolerance`: how far a B-spline may lie from the exact curve that it stands
      for, 1e-6 by default.
    - `schema`: "AP214" or "AP242".

    An old file stays as it was when something goes wrong.
    """
    if format is None:
        ending = Path(os.fsdecode(path)).suffix.lower()
        if ending not in _ENDINGS:
            raise ArgumentError(f"no file format has the ending {ending!r}; pass `format`")
        format = _ENDINGS[ending]
    write, _, arguments = _contents(objects, format, options)
    if format == "step":
        notes = c_void_p()
        write(*arguments, _path(path), byref(notes))
        _notes(notes)
    else:
        write(*arguments, _path(path))


class Versions(Object, Sequence):
    """A file of Heartwood that holds many versions of a model, such as the steps of
    its history.

    Opens the file. Where there is none, a new one starts, and it appears with its first
    version. `versions[i]` is an `Import` with the bodies of a version, and `len` says
    how many there are.

    What versions have in common is in the file once. A version takes little room after a
    small change of a body that came from the one before it.
    """

    __slots__ = ("path",)

    def __init__(self, path):
        out = c_void_p()
        library.hw_versions_open(_path(path), byref(out))
        super().__init__(out.value)
        self.path = path

    def __repr__(self):
        return f"<Versions: {len(self)} in {os.fsdecode(self.path)!r}>"

    def __len__(self):
        out = c_size_t()
        library.hw_versions_count(self, byref(out))
        return out.value

    def __getitem__(self, index):
        places = range(len(self))[index]
        if isinstance(index, slice):
            return [self[i] for i in places]
        out = c_void_p()
        library.hw_versions_get(self, places, byref(out))
        return _imported(out.value)

    def append(self, objects, names=None):
        """Adds a version with a body or a list of bodies at the end of the file. When
        that fails, for example because another program has changed the file, it is as it
        was."""
        objects = _exact(objects, "a file of Heartwood")
        names = _names(names, [o.name for o in objects])
        library.hw_versions_append(self, *handles(objects), names)


def to_bytes(objects, format, **options) -> bytes:
    """The contents of the file that `save` would write."""
    _, write, arguments = _contents(objects, format, options)
    out, notes = c_void_p(), c_void_p()
    write(*arguments, *([byref(out), byref(notes)] if format == "step" else [byref(out)]))
    contents = text_of(out.value)
    _notes(notes)
    return contents
