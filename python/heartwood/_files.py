"""Reading and writing files."""

from __future__ import annotations

import os
from ctypes import byref, c_char_p, c_double, c_size_t
from pathlib import Path
from threading import Lock
from typing import Any, Iterable, Iterator, Sequence, Union, overload
from weakref import WeakValueDictionary

from ._body import Body, picture
from ._library import (
    ArgumentError,
    Handle,
    HeartwoodError,
    HwStepOptions,
    KindError,
    Object,
    contents,
    handles,
    library,
    warn,
)
from ._mesh import Mesh, mesh
from ._values import short, text

#: Mesh formats, and the endings of file names that stand for them.
_MESHES = {"stl": 0, "stl-text": 1, "obj": 2, "ply": 3, "glb": 4}
_ENDINGS = {".hw": "heartwood", ".step": "step", ".stp": "step", ".p21": "step"}
_ENDINGS.update({f".{name}": name for name in ("stl", "obj", "ply", "glb")})
_SCHEMAS = {"AP214": 0, "AP242": 1}
_UNITS = {"mm": 0, "cm": 1, "m": 2, "in": 3}

#: A place in the file system.
_PathLike = Union[str, "os.PathLike[str]"]


class Import(Object, Sequence[Body]):
    """What a STEP file holds, or one version in a file of Heartwood.

    It is a sequence of the bodies, and `body` is the only one of a file with one part. A
    part that the file places many times is in memory once. A body is made when you ask for
    it, and forgotten when you no longer use it. `heartwood.save` takes the import itself and
    then keeps the parts of an assembly, their names and their places.

    >>> hw.save("pair.step", [hw.sphere(5).named("Ball"), hw.block(1, 2, 3).named("Box")])
    >>> pair = hw.load("pair.step")
    >>> pair.names, round(pair[1].volume, 6)
    (['Ball', 'Box'], 6.0)
    """

    __slots__ = ("_kept", "_lock", "names", "tolerances", "warnings")

    def __init__(self, handle: Handle) -> None:
        super().__init__(handle)
        bodies, notes = c_size_t(), c_size_t()
        library.hw_import_counts(self, byref(bodies), byref(notes))
        line, off = c_char_p(), c_double()
        #: The name of each body, which may be empty.
        self.names: list[str] = []
        #: How far an edge of each body is from its faces at most, close to 0 for
        #: most files. `body.check(max(1e-6, tolerance))` allows for it.
        self.tolerances: list[float] = []
        for i in range(bodies.value):
            library.hw_import_body(self, i, None, byref(line))
            self.names.append((line.value or b"").decode())
            library.hw_import_tolerance(self, i, byref(off))
            self.tolerances.append(off.value)
        #: A sentence for everything that was left out or looks wrong.
        self.warnings: list[str] = []
        for i in range(notes.value):
            library.hw_import_warning(self, i, byref(line))
            self.warnings.append((line.value or b"").decode())
        self._kept: WeakValueDictionary[int, Body] = WeakValueDictionary()
        self._lock = Lock()

    @property
    def bodies(self) -> Sequence[Body]:
        """The solids in all their places, as a sequence of bodies with names. The import
        itself is the same sequence."""
        return self

    @property
    def body(self) -> Body:
        """The body of a file that holds exactly one."""
        if len(self.names) != 1:
            raise ArgumentError(
                f"the file holds {len(self.names)} bodies, and `body` is for files with one. "
                "Take one of them with [0], or all of them with a loop"
            )
        return self[0]

    def __len__(self) -> int:
        return len(self.names)

    @overload
    def __getitem__(self, index: int) -> Body: ...
    @overload
    def __getitem__(self, index: slice) -> list[Body]: ...
    def __getitem__(self, index: Any) -> Any:
        """The same place gives the same body for as long as somebody uses it."""
        try:
            places = range(len(self.names))[index]
        except IndexError:
            count = len(self.names)
            raise IndexError(f"the file has {count} bodies, and there is no number {index}") from None
        if isinstance(places, range):
            return [self[i] for i in places]
        # Two threads that ask for one place at once get one body.
        with self._lock:
            body = self._kept.get(places)
            if body is None:
                out = Handle()
                library.hw_import_body(self, places, byref(out), None)
                body = self._kept[places] = Body(out, self.names[places])
            return body

    def __iter__(self) -> Iterator[Body]:
        return (self[i] for i in range(len(self.names)))

    def __getattr__(self, name: str) -> Any:
        # Only for names that are not there.
        what = f"an Import has no {name!r}"
        if not name.startswith("_") and hasattr(Body, name):
            what += f", but each of its bodies has: use `load(...).body.{name}` for a file "
            what += "with one body, or go through all of them with a loop"
        raise AttributeError(what)

    def __repr__(self) -> str:
        return f"<Import with {len(self.names)} bodies, {len(self.warnings)} warnings>"

    def _repr_png_(self) -> bytes | None:
        """What a notebook shows."""
        try:
            return picture(self) if self.names else None
        except HeartwoodError:
            return None


def _path(path: Any) -> bytes:
    try:
        return text(os.fsdecode(path), "the path")
    except TypeError:
        raise KindError(f"the path must be text or a Path, not {short(path)}") from None


def _imported(handle: Handle) -> Import:
    file = Import(handle)
    for line in file.warnings:
        warn(line)
    return file


def load(path: _PathLike) -> Import:
    """Reads all solids of a STEP file or a Parasolid file (.x_t, .x_b), or the last
    version in a file of Heartwood. The first bytes tell which it is, whatever the name.

    The result is a sequence of bodies, and `body` is the only one of a file with one. A
    solid that cannot be read is left out with a `HeartwoodWarning`, and the others are
    still there.

    >>> hw.block(1, 2, 3).save("block.step")
    >>> round(hw.load("block.step").body.volume, 6)
    6.0
    """
    out = Handle()
    library.hw_import_load(_path(path), byref(out))
    return _imported(out)


def from_bytes(data: Any) -> Import:
    """Reads the contents of a file. See `load`.

    >>> round(hw.from_bytes(hw.block(1, 2, 3).to_bytes("step")).body.volume, 6)
    6.0
    """
    if isinstance(data, str):
        data = data.encode()
    try:
        # A number would become that many zeros.
        data = bytes(memoryview(data))
    except TypeError:
        raise KindError(f"the data must be bytes, not {short(data)}") from None
    out = Handle()
    library.hw_import_read(data, len(data), byref(out))
    return _imported(out)


def _word(value: Any, choices: dict[str, int], what: str) -> int:
    if value not in choices:
        raise ArgumentError(f"{what} must be one of {', '.join(choices)}, not {value!r}")
    return choices[value]


def _names(names: Any, own: list[str] | None) -> Any:
    """An array with the name of each body. `own` are the names that the bodies have
    themselves."""
    names = own if names is None else list(names)
    if own is not None and len(names) != len(own):
        raise ArgumentError(f"there are {len(names)} names for {len(own)} bodies")
    lines = [text(n, f"name {i}") for i, n in enumerate(names)]
    return (c_char_p * len(lines))(*lines)


def _step_options(options: dict[str, Any], own: list[str] | None = None) -> Any:
    """The options as the C interface takes them. `own` are the names that the
    bodies have themselves."""
    name, names, time = (options.pop(k, None) for k in ("name", "names", "time"))
    if hasattr(time, "isoformat"):
        time = time.isoformat(timespec="seconds")
    if names is None and own and any(own) and (len(own) > 1 or name is None):
        names = own
    tolerance = options.pop("tolerance", 0.0)
    if not hasattr(tolerance, "__float__"):
        raise KindError(f"the tolerance must be a number, not {short(tolerance)}")
    settings = HwStepOptions(
        None if name is None else text(name, "the name"),
        None if time is None else text(time, "the time"),
        tolerance,
        _word(options.pop("schema", "AP214"), _SCHEMAS, "the schema"),
        _word(options.pop("unit", "mm"), _UNITS, "the unit"),
    )
    if names is not None:
        settings.names = _names(names, own)
    return byref(settings)


def _exact(objects: Any, format: str) -> list[Body]:
    """A list of bodies for a format that holds nothing else."""
    if isinstance(objects, Body):
        return [objects]
    if isinstance(objects, Object) and not isinstance(objects, Import):
        objects = [objects]
    try:
        objects = list(objects)
    except TypeError:
        raise KindError(f"{format} holds bodies, not {short(objects)}") from None
    for i, o in enumerate(objects):
        if not isinstance(o, Body):
            kind = type(o).__name__.lower()
            raise KindError(f"object {i} is a {kind}, and {format} holds bodies")
    return list(objects)


# A function that writes to a path, one that writes to memory, their first arguments, and
# whether anything is in the file.
_Job = tuple[Any, Any, list[Any], bool]


def _native(objects: Any, options: dict[str, Any]) -> _Job:
    bodies = _exact(objects, "a file of Heartwood")
    names = _names(options.pop("names", None), [o.name for o in bodies])
    some = any(not b.is_empty for b in bodies)
    return library.hw_native_save, library.hw_native_bytes, [*handles(bodies), names], some


def _step(objects: Any, options: dict[str, Any]) -> _Job:
    if isinstance(objects, Import):
        out = [objects, _step_options(options)]
        return library.hw_import_save, library.hw_import_bytes, out, bool(objects.names)
    bodies = _exact(objects, "STEP")
    out = [*handles(bodies), _step_options(options, [o.name for o in bodies])]
    some = any(not b.is_empty for b in bodies)
    return library.hw_step_save, library.hw_step_bytes, out, some


def _triangles(objects: Any, format: str, options: dict[str, Any]) -> _Job:
    chord, angle = options.pop("chord", 0.01), options.pop("angle", 0.5)
    if isinstance(objects, (Body, Mesh)):
        objects = [objects]
    if not hasattr(objects, "__iter__"):
        raise KindError(f"a mesh file holds bodies and meshes, not {short(objects)}")
    meshes = []
    for i, o in enumerate(objects):
        if not isinstance(o, (Body, Mesh)):
            raise KindError(f"object {i} is a {type(o).__name__.lower()}, not a body or a mesh")
        meshes.append(o if isinstance(o, Mesh) else mesh(o, chord, angle))
    out = [*handles(meshes), _MESHES[format]]
    return library.hw_mesh_save, library.hw_mesh_bytes, out, any(map(len, meshes))


def _job(objects: Any, format: str, options: dict[str, Any]) -> _Job:
    if format in ("heartwood", "hw"):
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


def _tell(notes: Handle, some: bool) -> None:
    if notes.value:
        warn(contents(notes).decode())
    if not some:
        warn("the file holds no solid, because nothing or only empty bodies were given")


def save(path: _PathLike, objects: Any, *, format: str | None = None, **options: Any) -> None:
    """Writes bodies or meshes to a file.

    `objects` is a body, a mesh, a list of them, or an `Import`. `format` is
    "heartwood", "step", "stl", "stl-text", "obj", "ply" or "glb", and follows from the
    ending of the path when it is not given: .hw stands for "heartwood", or "hw". Several meshes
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

    >>> plate, pin = hw.block(20, 20, 5).named("Plate"), hw.cylinder(4, 30).named("Pin")
    >>> hw.save("kit.step", [plate, pin.translate(10, 10, 5)], name="Kit", unit="in")
    >>> hw.save("kit.stl", [plate, pin], chord=0.05)
    """
    if format is None:
        ending = Path(_path(path).decode()).suffix.lower()
        if ending not in _ENDINGS:
            known = ", ".join(_ENDINGS)
            raise ArgumentError(
                f"no file format has the ending {ending!r}. Use one of {known}, or pass `format`"
            )
        format = _ENDINGS[ending]
    write, _, arguments, some = _job(objects, format, options)
    notes = Handle()
    if format == "step":
        write(*arguments, _path(path), byref(notes))
    else:
        write(*arguments, _path(path))
    _tell(notes, some)


class Versions(Object, Sequence[Import]):
    """A file of Heartwood that holds many versions of a model, such as the steps of
    its history.

    Opens the file. Where there is none, a new one starts, and it appears with its first
    version. `versions[i]` is an `Import` with the bodies of a version, and `len` says
    how many there are.

    What versions have in common is in the file once. A version takes little room after a
    small change of a body that came from the one before it.

    >>> model = hw.Versions("model.hw")
    >>> model.append(hw.block(20, 10, 5))
    >>> model.append(model[-1].body.hole((10, 5), 4))
    >>> [len(version.body.faces) for version in model]
    [6, 7]
    """

    __slots__ = ("path",)

    def __init__(self, path: _PathLike) -> None:
        out = Handle()
        library.hw_versions_open(_path(path), byref(out))
        super().__init__(out)
        #: Where the file is.
        self.path = path

    def __copy__(self) -> Versions:
        """The same file opened again would not know what this one adds."""
        raise TypeError("a Versions cannot be copied, because it writes to a file")

    def __deepcopy__(self, memo: Any) -> Versions:
        return self.__copy__()

    def __repr__(self) -> str:
        return f"<Versions: {len(self)} in {os.fsdecode(self.path)!r}>"

    def __len__(self) -> int:
        out = c_size_t()
        library.hw_versions_count(self, byref(out))
        return out.value

    @overload
    def __getitem__(self, index: int) -> Import: ...
    @overload
    def __getitem__(self, index: slice) -> list[Import]: ...
    def __getitem__(self, index: Any) -> Any:
        places = range(len(self))[index]
        if isinstance(places, range):
            return [self[i] for i in places]
        out = Handle()
        library.hw_versions_get(self, places, byref(out))
        return _imported(out)

    def append(
        self, objects: Body | Iterable[Body], names: Iterable[str] | None = None
    ) -> None:
        """Adds a version with a body or a list of bodies at the end of the file. When
        that fails, for example because another program has changed the file, it is as it
        was.

        >>> steps = hw.Versions("steps.hw")
        >>> steps.append([hw.sphere(5), hw.block(1, 1, 1)], names=["Ball", "Cube"])
        >>> steps[0].names
        ['Ball', 'Cube']
        """
        bodies = _exact(objects, "a file of Heartwood")
        array = _names(names, [o.name for o in bodies])
        library.hw_versions_append(self, *handles(bodies), array)


def to_bytes(objects: Any, format: str, **options: Any) -> bytes:
    """The contents of the file that `save` would write.

    >>> len(hw.to_bytes([hw.block(1, 1, 1), hw.block(2, 2, 2)], "stl"))
    1284
    """
    _, write, arguments, some = _job(objects, format, options)
    out, notes = Handle(), Handle()
    write(*arguments, *([byref(out), byref(notes)] if format == "step" else [byref(out)]))
    _tell(notes, some)
    return contents(out)
