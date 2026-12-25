"""Solid modelling with exact boundaries.

    >>> import heartwood as hw
    >>> plate = hw.block(80, 50, 6)
    >>> part = plate.hole([(10, 10), (70, 10), (40, 40)], diameter=6.6)
    >>> round(part.volume, 3)
    23384.185
    >>> part.save("plate.step")

Lengths are millimetres by convention, and angles are radians: `math.radians(30)` is 30
degrees. Where a function takes a point or a direction, any three numbers will do. `at` is
such a point, or a `Frame` that is turned.

`help(hw.Body)`, `help(hw.Body.hole)` and the like tell more about each name here.

Solids to start from
    block           a block with one corner at the origin
    cylinder        a cylinder along z
    tube            what is between two cylinders: a washer, a bush, a pipe
    cone            a cone or frustum along z
    sphere          a ball
    torus           a ring with a round section
    prism           a polygon with a height
    empty           a body without faces

Drawings, and solids from them
    Profile         a flat drawing of lines, arcs, circles, slots and polygons
    Path            a chain of lines and arcs in space
    Frame           a place with directions, such as Frame.XZ
    extrude         pushes a profile to a height or along a vector, also with a draft
    extrude_between fills the space between two heights over a profile
    revolve         turns a profile about an axis
    pipe            moves a profile along a path

What a body can do
    + - &           join, cut, and keep what is common, also with a list of bodies
    union           joins many bodies at once
    Body.hole       drills holes, with a counterbore or a countersink
    Body.fillet     rounds edges; also chamfer, which cuts them off
    Body.translate  moves; also rotate, scale, mirror, place and transform
    Body.at_points  copies; also linear_pattern, grid_pattern and round_pattern
    Body.volume     measures; also area, mass, centroid and bounds
    Body.find_face  picks a face; also find_edge, find_faces and find_edges
    Body.section    cuts with a plane; also split
    Body.mesh       triangles; also image, and draw for lines

Places for holes and copies
    grid_points     points in rows and columns
    round_points    points on a circle, such as the bolts of a flange

Files
    load            reads a STEP file or a file of Heartwood
    save            writes STEP, STL, OBJ, PLY, GLB and Heartwood's own format
    from_bytes      reads the contents of a file from memory
    to_bytes        the contents of a file
    Versions        a file with many versions of a model
    image           an image of some bodies, in the format PNG
    draw            a picture made of visible and hidden lines

Many bodies, and checks
    Group           finds clashes and neighbours among many bodies
    audit_boolean   compares the result of a boolean with its inputs
    Report          tells what became of each face, edge and vertex

What the functions above give
    Body Face Edge Vertex Import Mesh Drawing Section Outline SectionCurve Links Pair Distance
    Vec3 Box Mass Place Closest Hit Surface Curve Picture PictureLine

Exceptions, which all are a HeartwoodError
    ArgumentError KindError NotFoundError BooleanError ProfileError SweepError RelateError
    InvalidBodyError StepError FileError DamagedError TooLargeError ViewError DirectError BlendError
    InternalError
    HeartwoodWarning is for what was done and is probably not what was meant.
"""

# There is no `__all__`, because `help` would then print every class in full after the
# list above. The form `x as x` tells type checkers that a name is public.

from ._body import (
    Body as Body,
    Edge as Edge,
    Face as Face,
    Vertex as Vertex,
    audit_boolean as audit_boolean,
    block as block,
    cone as cone,
    cylinder as cylinder,
    empty as empty,
    grid_points as grid_points,
    image as image,
    prism as prism,
    round_points as round_points,
    sphere as sphere,
    torus as torus,
    tube as tube,
    union as union,
)
from ._files import (
    Import as Import,
    Versions as Versions,
    from_bytes as from_bytes,
    load as load,
    save as save,
    to_bytes as to_bytes,
)
from ._library import (
    ArgumentError as ArgumentError,
    BlendError as BlendError,
    BooleanError as BooleanError,
    DamagedError as DamagedError,
    DirectError as DirectError,
    FileError as FileError,
    HeartwoodError as HeartwoodError,
    HeartwoodWarning as HeartwoodWarning,
    InternalError as InternalError,
    InvalidBodyError as InvalidBodyError,
    KindError as KindError,
    NotFoundError as NotFoundError,
    ProfileError as ProfileError,
    RelateError as RelateError,
    StepError as StepError,
    SweepError as SweepError,
    TooLargeError as TooLargeError,
    ViewError as ViewError,
    library as _library_functions,
)
from ._mesh import Drawing as Drawing, Mesh as Mesh
from ._picture import Picture as Picture, PictureLine as PictureLine, draw as draw
from ._relate import (
    Distance as Distance,
    Group as Group,
    Links as Links,
    Outline as Outline,
    Pair as Pair,
    Report as Report,
    Section as Section,
    SectionCurve as SectionCurve,
)
from ._sweep import (
    Path as Path,
    Profile as Profile,
    extrude as extrude,
    extrude_between as extrude_between,
    pipe as pipe,
    revolve as revolve,
)
from ._values import (
    Box as Box,
    Closest as Closest,
    Curve as Curve,
    Frame as Frame,
    Hit as Hit,
    Mass as Mass,
    Place as Place,
    Surface as Surface,
    Vec3 as Vec3,
)

__version__: str = _library_functions.hw_version().decode()
