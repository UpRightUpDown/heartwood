"""Bodies as visible and hidden lines in a plane."""

from __future__ import annotations

from ctypes import byref
from pathlib import Path
from typing import TYPE_CHECKING, Any, NamedTuple

from ._body import Edge, Face, bodies_of
from ._library import (
    ArgumentError,
    Handle,
    HwPictureLine,
    HwVec2,
    HwViewOptions,
    Object,
    contents,
    handles,
    library,
    listed,
)
from ._values import struct

if TYPE_CHECKING:
    from ._body import Bodies, Body
    from ._values import Point

#: Where the viewer looks, and what is upwards.
VIEWS = {
    "front": ((0, 1, 0), (0, 0, 1)),
    "back": ((0, -1, 0), (0, 0, 1)),
    "left": ((1, 0, 0), (0, 0, 1)),
    "right": ((-1, 0, 0), (0, 0, 1)),
    "top": ((0, 0, -1), (0, 1, 0)),
    "bottom": ((0, 0, 1), (0, -1, 0)),
    "iso": ((-1, 1, -1), (0, 0, 1)),
}
KINDS = ("sharp", "outline", "smooth")
SHAPES = {0: "line", 1: "circle", 2: "ellipse", 5: "curve", 6: "nurbs"}
FORMATS = {"svg": 0, "dxf": 1}


class PictureLine(NamedTuple):
    """A line of a `Picture`, visible or hidden as a whole. Points are pairs of x to the
    right and y upwards."""

    #: Whether the viewer sees it.
    visible: bool
    #: "sharp" for an edge, "outline" where a curved face turns away, and "smooth" for an
    #: edge where faces go on smoothly.
    kind: str
    #: "line", "circle", "ellipse", "nurbs" or "curve". The numbers below are for circles
    #: and ellipses.
    shape: str
    #: The edge that it shows, or for an outline the face.
    on: Edge | Face
    start: tuple[float, float]
    end: tuple[float, float]
    center: tuple[float, float]
    radius: float
    minor_radius: float
    #: The angle of the longer axis.
    tilt: float
    #: Where the line begins, from the longer axis against the clock, and how far it
    #: turns. Below 0 it runs with the clock.
    angle: float
    turn: float


class Picture(Object):
    """Bodies as visible and hidden lines. `draw` makes it.

    The lines are exact. Where several fall onto each other, one stands for all.
    """

    __slots__ = ("_lines", "bodies")

    def __init__(self, bodies: list[Body], options: HwViewOptions) -> None:
        out, array = Handle(), handles(bodies)
        library.hw_draw(array[0], None, array[1], byref(options), byref(out))
        super().__init__(out)
        self.bodies = bodies
        self._lines: list[PictureLine] | None = None

    def __repr__(self) -> str:
        hidden = sum(not line.visible for line in self.lines)
        return f"<Picture with {len(self.lines)} lines, {hidden} of them hidden>"

    @property
    def lines(self) -> list[PictureLine]:
        """Every `PictureLine`."""
        if self._lines is None:
            self._lines = [
                self._line(x) for x in listed(library.hw_picture_lines, HwPictureLine, self)
            ]
        return self._lines

    def _line(self, x: Any) -> PictureLine:
        def pair(p: Any) -> tuple[float, float]:
            return p.x, p.y

        return PictureLine(
            bool(x.visible),
            KINDS[x.kind],
            SHAPES[x.shape],
            (Face if x.on == 1 else Edge)(self.bodies[x.body], x.id),
            pair(x.start),
            pair(x.end),
            pair(x.center),
            x.radius,
            x.minor_radius,
            x.tilt,
            x.angle,
            x.turn,
        )

    def points(self, index: int) -> list[tuple[float, float]]:
        """A chain of points along the line with this number, ends included.

        >>> hw.block(20, 10, 5).draw("top", hidden=False).points(0)
        [(0.0, 0.0), (0.0, 10.0)]
        """
        found = listed(library.hw_picture_points, HwVec2, self, index)
        return [(p.x, p.y) for p in found]

    def to_bytes(self, format: str = "svg") -> bytes:
        """The picture as an SVG or a DXF file.

        >>> hw.sphere(5).draw().to_bytes("svg")[:4]
        b'<svg'
        """
        if format not in FORMATS:
            raise ArgumentError(f"a picture can be svg or dxf, not {format!r}")
        out = Handle()
        library.hw_picture_bytes(self, FORMATS[format], byref(out))
        return contents(out)

    def save(self, path: str | Path) -> None:
        """Writes a file whose name ends in .svg or .dxf.

        >>> hw.sphere(5).draw().save("ball.dxf")
        """
        path = Path(path)
        path.write_bytes(self.to_bytes(path.suffix[1:].lower()))


def draw(
    *bodies: Bodies,
    view: str | Point = "iso",
    up: Point | None = None,
    hidden: bool = True,
    smooth: bool = True,
    tolerance: float = 0.01,
) -> Picture:
    """Bodies as visible and hidden lines, as a `Picture`.

    `view` is "front", "back", "left", "right", "top", "bottom" or "iso", or the direction
    in which the viewer looks, and `up` is what is upwards. `hidden=False` leaves hidden
    lines out, and `smooth=False` the edges where faces go on smoothly. Points and files
    are within `tolerance` of curves that are neither lines nor arcs.

    >>> plate = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
    >>> hw.draw(plate, view="top", hidden=False)
    <Picture with 5 lines, 0 of them hidden>
    """
    way: Point
    above: Point
    if isinstance(view, str):
        if view not in VIEWS:
            raise ArgumentError(f"there is no view {view!r}, only {', '.join(VIEWS)}")
        way, above = VIEWS[view]
    else:
        way, above = view, (0, 0, 1)
    options = HwViewOptions(
        struct(way, "view"),
        struct(above if up is None else up, "up"),
        tolerance,
        not hidden,
        not smooth,
    )
    return Picture(bodies_of(bodies, "drawn"), options)
