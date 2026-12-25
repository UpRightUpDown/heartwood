# Heartwood for Python

Solid modelling with exact boundaries, from Python 3.10 on. The package uses only
the standard library and the shared library of Heartwood.

```python
import heartwood as hw

outline = hw.Profile().rectangle((-40, -25), (40, 25), radius=8)
for x in (-30, 30):
    for y in (-15, 15):
        outline.circle((x, y), 3)
plate = hw.extrude(outline, 6)

pin = hw.cylinder(8, 20)
part = plate + pin - hw.sphere(5, at=(0, 0, 20))
print(f"{part.volume:.1f} mm3")

part.save("part.step")
part.save("part.stl", chord=0.05)
```

It prints `25544.9 mm3`.

## Get started

1. Build the shared library: `cargo build --release -p heartwood-capi`.
2. Add this directory to `PYTHONPATH`, or run `pip install -e python`.

The package looks for the library in the variable `HEARTWOOD_LIBRARY`, next to its
own files, and then in `target/release` and `target/debug` of the project.

## Units

Lengths are millimetres and angles are radians: write `math.radians(30)` for 30
degrees. On the command line, angles are degrees.

## Bodies

`block`, `cylinder`, `cone`, `sphere`, `torus` and `prism` take a place `at`, which
is a point or a `Frame`. `Frame.XY`, `Frame.XZ` and `Frame.YZ` are the planes at the
origin, and `Frame.XZ.at((0, 5, 0))` is the same plane at another point.

A `Body` never changes. `a + b`, `a - b` and `a & b` give new bodies, as do
`translate`, `rotate`, `scale`, `mirror`, `place` and `transform`. Python releases
the memory of a body when nothing uses it any more.

`subtract` and `union` take many bodies at once, one by one or in a list, which is
much faster than one after the other. The patterns make such lists:

```python
import heartwood as hw

flange = hw.cylinder(40, 8) - hw.cylinder(12, 8)
bolts = hw.cylinder(3.3, 8, at=(30, 0, 0)).round_pattern(6)
ribs = hw.block(2, 60, 5, at=(-21, -30, 8)).linear_pattern(4, (13.3, 0, 0))
part = flange.subtract(bolts).union(ribs)
part.check()
```

When the kernel refuses something, you get an exception with its reason, such as
`BooleanError` or `ProfileError`. All of them are a `HeartwoodError`.

## Draw and sweep

A `Profile` is a flat drawing on a frame. `move_to` starts a wire, `line_to` and the
arcs go on from there, and `close` ends it. `circle`, `ellipse`, `rectangle`, `slot`
and `polygon` add a whole wire. A wire inside another one is a hole.

```python
import math

import heartwood as hw

# A plate with a round end and a notch, seen from above.
plate = (
    hw.Profile()
    .move_to(0, 0)
    .line_to(60, 0)
    .arc_through((75, 15), (60, 30))
    .line_to(40, 30)
    .arc_to((30, 30), (20, 30), clockwise=True)
    .line_to(5, 30)
    .tangent_arc_to(0, 25)
    .close()
    .circle((60, 15), 6)
    .slot((12, 10), (32, 10), 3)
)
part = hw.extrude(plate, 5)

# A block whose walls lean inwards by 3 degrees, as for casting.
foot = hw.Profile(hw.Frame((25, 5, 5))).rectangle((0, 0), (20, 12), radius=2)
part += hw.extrude(foot, 10, draft=math.radians(3))

# A knob, turned about the z axis from its half section.
section = hw.Profile(hw.Frame.XZ).move_to(0, 0).line_to(8, 0).line_to(8, 4)
section.arc_to((8, 8), (8, 12)).line_to(0, 12).close()
knob = hw.revolve(section, (0, 0, 1))
half = hw.revolve(section, (0, 0, 1), angle=math.pi)

# A bent tube: draw its section at the start of the path.
path = hw.Path((0, 0, 0)).line_to(0, 0, 40).tangent_arc_to(20, 0, 60).line_to(50, 0, 60)
ring = hw.Profile(path.start_frame).circle((0, 0), 5).circle((0, 0), 4)
tube = hw.pipe(ring, path)
print(f"{part.volume:.0f} {knob.volume:.0f} {half.volume:.0f} {tube.volume:.0f} mm3")
```

It prints `10858 3944 1972 2867 mm3`.

`arc_to` goes around a centre, against the clock unless you say otherwise.
`Path.through(points, radius)` makes a path from its corners, each rounded by the
same radius.

## Sketches

A `Sketch` takes loose curves that cross, overlap and share ends in any way.
`regions` cuts them wherever they meet and finds every region that they enclose.

```python
import heartwood as hw

sketch = hw.Sketch()
sketch.line((-1, 0), (11, 0))
sketch.line((10, -1), (10, 6))
sketch.line((11, 5), (-1, 5))
sketch.line((0, 6), (0, -1))
sketch.spline([(6, -1), (7, 2), (5, 4), (6, 6)])
sketch.circle((3, 2.5), 1)

regions = sketch.regions()
left = regions.profile(regions.at(1, 1))
wall = left - left.offset(-0.5)
part = hw.extrude(left, 1) + hw.extrude(wall, 4)
print(f"{len(regions)} regions, {part.volume:.3f} mm3")
```

It prints `3 regions, 71.924 mm3`.

`regions.gaps` lists ends that nearly reach another curve, and
`sketch.regions(close=0.01)` closes such gaps. `regions.pieces` tells which curves
each piece came from and which regions are beside it, and `regions.segments` has the
shape of each piece. `profile.segments` has those of a profile, also after an offset,
with the number of the curve that each came from. `+`, `-` and `&` combine
profiles in one plane. They and `offset` give `None` when nothing is left.

## Faces, edges and vertices

`body.faces`, `body.edges` and `body.vertices` hold objects with a number `id`. To
pick one, say where it is and which way it points:

```python
import heartwood as hw

part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))

top = part.find_face(facing=(0, 0, 1))
side = part.find_face(near=(20, 5, 2), facing=(1, 0, 0))
hole = part.find_face(near=(10, 5, 2))
rim = part.find_edge(near=(10, 5, 5))
corner = part.find_edge(near=(0, 0, 2), along=(0, 0, 1))
assert hole.surface.radius == 2
assert top.edges.count(rim) == 1
assert (side.area, corner.length) == (50, 5)

# Or go through the list: all holes, and all edges that run along z.
holes = [f for f in part.faces if f.kind == "cylinder" and not f.is_outward]
upright = [e for e in part.edges if e.kind == "line" and abs(e.tangent().z) > 0.999]
assert (len(holes), len(upright)) == (1, 4)
```

- `find_face(near)` is the face closest to a point.
- With `facing`, only faces count whose outward normal there is less than 45
  degrees away from that direction.
- With `facing` alone it is the face that reaches farthest that way.
- `find_edge(near, along)` does the same for edges, with their direction.

When you cut something from a body, the faces that the cut does not touch keep their
numbers, and `body.face(id)` finds them again. An intersection numbers all faces
anew. To follow faces through any operation, give them a number of your own with
`body.tag`.

## Measure

```python
import heartwood as hw

shaft = hw.cylinder(10, 100)
steel = shaft.mass.of_density(7850)  # kilograms per cubic metre
print(f"{steel.mass:.3f} kg, {shaft.area:.1f} mm2, {shaft.edges[0].length:.2f} mm")
```

It prints `0.247 kg, 6911.5 mm2, 62.83 mm`.

`body.mass` also has the centroid and the inertia, `bounds` is the box around a body,
and `closest`, `contains` and `raycast` answer questions about points and rays.

## Files

`load` reads STEP files. `save` writes STEP, STL, OBJ, PLY and GLB, by the ending of
the name.

```python
import heartwood as hw

plate = hw.block(60, 20, 5).named("Plate")
pins = hw.cylinder(3, 12, at=(10, 10, 5)).named("Pin").linear_pattern(3, (20, 0, 0))
hw.save("kit.step", [plate, *pins], name="Kit", unit="in")

kit = hw.load("kit.step")
assert kit.names == ["Plate", "Pin", "Pin", "Pin"]
assert abs(kit.bodies[0].volume - 6000) < 1e-6
for body, tolerance in zip(kit.bodies, kit.tolerances):
    body.check(max(1e-6, tolerance))

hw.save("again.step", kit)
```

- A body with a name becomes a part of its own in the file. `names=[...]` gives names
  to bodies that have none.
- `load` gives an `Import`. Its `warnings` say what was left out, and appear as a
  `HeartwoodWarning` too.
- `save` takes an `Import` as it is. The file then has the same assembly with the same
  names, and a part that is placed many times is in it once.
- `tolerances` say how exact the file is where two free-form faces touch.

## Meshes

The buffers of a `Mesh` are `memoryview` objects into the memory of the kernel.
`numpy.asarray(mesh.positions)` makes an array of one without a copy.

```python
import heartwood as hw

mesh = hw.sphere(10).mesh(chord=0.1)
assert mesh.is_closed
assert mesh.positions.shape[1] == 3
assert len(mesh.triangles) == len(mesh.triangle_faces) == len(mesh)
```

## Test the package

To run the tests, use `python -m unittest discover -s python/tests -t python`.
`cargo test -p heartwood-capi --test python` builds the library and runs them too.
