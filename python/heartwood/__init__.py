"""Heartwood: solid modelling with exact boundaries.

    >>> import heartwood as hw
    >>> plate = hw.block(80, 50, 6) - hw.cylinder(3, 6, at=(10, 10, 0))
    >>> round(plate.volume, 3)
    23830.354
    >>> plate.save("plate.step")  # doctest: +SKIP

Lengths are millimetres by convention, and angles are radians. Where a function
takes a point or direction, any three numbers will do.
"""

from ._body import (
    Body,
    Edge,
    Face,
    Vertex,
    audit_boolean,
    block,
    cone,
    cylinder,
    empty,
    prism,
    sphere,
    torus,
    union,
)
from ._files import HeartwoodWarning, Import, Versions, from_bytes, load, save, to_bytes
from ._library import (
    ArgumentError,
    BooleanError,
    DamagedError,
    FileError,
    HeartwoodError,
    InternalError,
    InvalidBodyError,
    KindError,
    NotFoundError,
    ProfileError,
    RelateError,
    StepError,
    SweepError,
    TooLargeError,
    ViewError,
    library as _library_functions,
)
from ._mesh import Drawing, Mesh
from ._picture import Picture, PictureLine, draw
from ._relate import Distance, Group, Links, Outline, Pair, Report, Section, SectionCurve
from ._sweep import Path, Profile, extrude, extrude_between, pipe, revolve
from ._values import Box, Closest, Curve, Frame, Hit, Mass, Place, Surface, Vec3

__version__ = _library_functions.hw_version().decode()

__all__ = [
    "ArgumentError",
    "Body",
    "BooleanError",
    "Box",
    "Closest",
    "Curve",
    "DamagedError",
    "Distance",
    "Drawing",
    "Edge",
    "Face",
    "FileError",
    "Frame",
    "Group",
    "HeartwoodError",
    "HeartwoodWarning",
    "Hit",
    "Import",
    "InternalError",
    "InvalidBodyError",
    "KindError",
    "Links",
    "Mass",
    "Mesh",
    "NotFoundError",
    "Outline",
    "Pair",
    "Path",
    "Picture",
    "PictureLine",
    "Place",
    "Profile",
    "ProfileError",
    "RelateError",
    "Report",
    "Section",
    "SectionCurve",
    "StepError",
    "Surface",
    "SweepError",
    "TooLargeError",
    "Vec3",
    "Versions",
    "Vertex",
    "ViewError",
    "audit_boolean",
    "block",
    "cone",
    "cylinder",
    "draw",
    "empty",
    "extrude",
    "extrude_between",
    "from_bytes",
    "load",
    "pipe",
    "prism",
    "revolve",
    "save",
    "sphere",
    "to_bytes",
    "torus",
    "union",
]
