# Heartwood for Python

Solid modelling with exact boundaries, from Python 3.9 on. The package uses only
the standard library and the shared library of Heartwood.

```python
import heartwood as hw

outline = hw.Profile().rectangle((-40, -25), (40, 25), radius=8)
plate = hw.extrude(outline, 6)
part = plate.hole([(-30, -15), (30, -15), (30, 15), (-30, 15)], diameter=6)

part = part + hw.cylinder(diameter=16, height=20) - hw.sphere(5, at=(0, 0, 20))
print(f"{part.volume:.1f} mm3")

part.save("part.step")
part.save("part.stl", chord=0.05)
```

It prints `25544.9 mm3`.

## Get started

Run `pip install ./python` in the project. It builds the shared library, which
needs Rust and takes some minutes.

To work on the package itself, build the library with `cargo build --release -p
heartwood-capi` and run `pip install -e ./python`, or add this directory to `PYTHONPATH`.
The package looks for the library in the variable `HEARTWOOD_LIBRARY`, next to its own
files, and then in `target/release` and `target/debug` of the project.

`python python/build_wheel/heartwood_wheel.py dist` writes a wheel into the directory
`dist`. One wheel works for every Python from 3.9 on, on one system and processor.

`help(hw)` lists everything with one line each, and `help(hw.Body.hole)` tells about one
function, with an example. The package has types for `mypy` and `pyright`.

## Units

Lengths are millimetres and angles are radians: write `math.radians(30)` for 30
degrees. On the command line, angles are degrees. An angle of more than a full turn is
refused, because it is nearly always one in degrees.

What is round takes a radius or a diameter: `cylinder(4, 10)`, `cylinder(radius=4,
height=10)` and `cylinder(diameter=8, height=10)` are the same.

## Bodies

`block`, `cylinder`, `tube`, `cone`, `sphere`, `torus` and `prism` take a place `at`,
which is a point or a `Frame`. Any three numbers are a point. `Frame.XY`, `Frame.XZ` and `Frame.YZ` are the planes at the
origin, and `Frame.XZ.at((0, 5, 0))` is the same plane at another point. A cylinder, a
cone or an extrusion goes along the third axis of its frame: that is z for `Frame.XY`,
x for `Frame.YZ`, and against y for `Frame.XZ`. So a profile on `Frame.XZ` that is
extruded by 5 reaches from y = 0 to y = -5.

A `Body` never changes. `a + b`, `a - b` and `a & b` give new bodies, as do
`translate`, `rotate`, `scale`, `mirror`, `place` and `transform`. Python releases
the memory of a body when nothing uses it any more.

`+`, `-` and `&` also take a list of bodies, which is much faster than one after the
other. `union` joins a list without a first body. The patterns make such lists:

```python
import heartwood as hw

flange = hw.tube(outer_diameter=80, inner_diameter=24, height=8)
bolts = hw.cylinder(3.3, 8, at=(30, 0, 0)).round_pattern(6)
ribs = hw.block(2, 60, 5, at=(-21, -30, 8)).linear_pattern(4, (13.3, 0, 0))
part = flange - bolts + ribs
part.check()
```

A cutting tool may end exactly where the body ends, as the bolts do here. It need not
stick out. Bodies that touch in a face become one when they are joined.

Some results are allowed and still hardly what you meant: a cut that removes nothing, or
one that leaves nothing. They come with a `HeartwoodWarning`, which names the tools that
did nothing. `warnings.simplefilter("error", hw.HeartwoodWarning)` turns it into an
exception.

## Holes and copies

```python
import heartwood as hw

plate = hw.block(80, 50, 12)
corners = hw.grid_points((2, 2), (60, 30), first=(10, 10))
part = plate.hole(corners, 5.5, counterbore=(10, 5.4))
part = part.hole((40, 25), diameter=6, countersink=12)
part = part.hole(hw.Frame.YZ.at(80, 25, 6), diameter=4, depth=15)

feet = hw.cylinder(diameter=8, height=3).at_points([(8, 25, -3), (72, 25, -3)])
part += feet
print(f"{part.volume:.1f} mm3")
```

It prints `45337.0 mm3`.

- `hole` drills at one place or at a list of places. A place with two numbers starts at
  the top of the body. A `Frame` says where the hole starts and what it looks out of: the
  hole goes against its z axis. Without a `depth` it goes through.
- `grid_points` and `round_points` give places.
- `at_points`, `linear_pattern`, `grid_pattern` and `round_pattern` give a list with copies
  of a body.

A moved body is a copy that shares everything but its place with the old one. So an
assembly may have many equal parts:

```python
import heartwood as hw

bolt = hw.cylinder(9, 6).union(hw.cylinder(5, 45)).named("Bolt")
rack = [bolt.translate(25 * (i % 40), 25 * (i // 40), 0) for i in range(1000)]
steel = sum(b.mass.of_density(7850).mass for b in rack)
hw.save("rack.step", rack, name="Rack")
```

Moving the bolt a thousand times takes a few milliseconds and less than a megabyte, because
faces are moved only when an operation needs them. The file has the bolt once, with a
thousand places, and takes half a megabyte.

## Shells, offsets and drafts

```python
import heartwood as hw

box = hw.block(40, 30, 20)
tray = box.shell(2, open=box.find_face(facing=(0, 0, 1)))
print(f"{tray.volume:.1f} mm3")

walls = [f for f in box.faces if abs(f.normal.z) < 0.5]
form = box.draft(walls, 0.05).offset(1)
```

It prints `7152.0 mm3`.

- `shell` hollows a body out and leaves a wall. The faces in `open` get none.
- `offset` moves all faces or some of them outwards, or inwards with a negative distance.
- `draft` tilts walls, so that a part comes out of its mould.
- `move_faces` and `delete_faces` change a body that has no history, such as one from a STEP
  file. The faces around follow.

Edges stay sharp, and faces keep their numbers. The kernel refuses an edit with a
`DirectError` when no result is clearly right. That happens most often where rounds pass
smoothly into other faces, and where a wall would run into another part of the body.

When the kernel refuses something, you get an exception with its reason, such as
`BooleanError` or `ProfileError`. All of them are a `HeartwoodError`.

Bodies and drawings can be pickled, so `multiprocessing` can send them to other processes.
Several threads can use the same body at once.

In a Jupyter notebook, a body at the end of a cell shows its image. `body.image()` gives
the same image as the bytes of a PNG file.

## Draw and sweep

A `Profile` is a flat drawing on a frame. `move_to` starts a wire, `line_to` and the
arcs go on from there, and `close` ends it. Every wire needs its `close`, also when it is
back at its start. A wire inside another one is a hole. These add a whole wire:

- `circle(center, radius)`
- `ellipse(center, (radius_x, radius_y))`, which cannot be extruded with a draft yet
- `rectangle(corner, opposite, radius=0)`, where the radius rounds the corners
- `slot(start, end, radius)`, where the ends are the centres of the two round ends. The
  slot is longer than their distance by one width.
- `polygon(points, radius=0)`, where a point with a third number has a radius of its own
- `regular_polygon(center, sides, across_flats=...)`, or `across_corners=...`

Points are pairs or loose numbers: `line_to((60, 0))` and `line_to(60, 0)` are the same.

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

`arc_to` goes around a centre, against the clock unless you say otherwise. With `radius`
in place of the centre it is the shorter of the two arcs that fit, and `large=True` takes
the other one. `line_to(x, y, radius=2)` rounds the corner between this line and the next.
`Path.through(points, radius)` makes a path from its corners, each rounded by the
same radius.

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

# All holes, all edges that run along z, and all edges around the top.
holes = part.find_faces("cylinder", outward=False)
upright = part.find_edges(parallel=(0, 0, 1))
around = part.find_edges(of=top)
assert (len(holes), len(upright), len(around)) == (1, 4, 5)
```

- `find_face(near)` is the face closest to a point.
- With `facing`, only faces count whose outward normal there is less than 45
  degrees away from that direction.
- With `facing` alone it is the face that reaches farthest that way.
- `find_edge(near, along)` does the same for edges, with their direction.
- `find_faces` and `find_edges` give all that fit each condition: the kind, a radius or
  diameter, a direction, a point they go through, the tag of a face, and whether an edge is
  "convex", "concave" or "smooth". `part.find_edges(bend="concave")` are the inner corners.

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

## Distances and clashes

```python
import heartwood as hw

shaft = hw.cylinder(10, 80)
wall = hw.block(5, 60, 80, at=(12.5, -30, 0))
gap = shaft.distance(wall)
assert gap == 2.5
assert [p.x for p in gap.points] == [10, 12.5]
assert shaft.closer_than(wall, 3) and not shaft.clash(wall)

machine = hw.Group(shaft, wall, hw.block(30, 5, 5, at=(0, 0, 20)))
for a, b, clash, distance in machine.clashes(clearance=3):
    print(a, b, clash or f"{distance} mm apart")
```

It prints this:

```text
0 1 2.5 mm apart
0 2 overlap
1 2 overlap
```

- `a.distance(b)` is a number. It also knows the `points` it is measured between, and
  the faces, edges or vertices that these are `on`.
- `a.clash(b)` is `None` when the bodies are apart, `"touch"` when they meet without any
  space in common, and `"overlap"` when some space is in both.
- `Group.nearest(body)` and `Group.closest(point)` find the nearest one of many bodies.

## Sections

`section` and `split` take a plane: a `Frame` for its x-y plane, or a point for the level
plane through it.

```python
import heartwood as hw

part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
cut = part.section((0, 0, 2))
outer, hole = cut.outlines
assert [c.kind for c in outer.curves] == ["line"] * 4 and hole.is_hole
print(f"{cut.area:.2f} mm2")

gasket = hw.extrude(cut.profile(), 0.5)
below, above = part.split(hw.Frame.YZ.at((10, 0, 0)))
assert abs(below.volume - above.volume) < 1e-9
```

It prints `187.43 mm2`.

## Pictures

`draw` shows bodies as visible and hidden lines, as on a technical drawing.

```python
import heartwood as hw

part = hw.block(20, 10, 5) - hw.cylinder(2, 5, at=(10, 5, 0))
picture = part.draw("top")
assert [line.shape for line in picture.lines].count("circle") == 1
part.draw("iso").save("part.svg")
part.draw((1, 2, -1), hidden=False).save("part.dxf")
```

Each line knows whether it is `visible`, its `kind`, its exact numbers, and the edge or face
that it is `on`. `hw.draw(a, b, c)` draws several bodies, which hide each other.

## Files

`load` reads STEP files, Parasolid files (`.x_t`, `.x_b`) and files of Heartwood. `save`
writes the first and the last of these, and STL, OBJ, PLY and
GLB, by the ending of the name.

```python
import heartwood as hw

plate = hw.block(60, 20, 5).named("Plate")
pins = hw.cylinder(3, 12, at=(10, 10, 5)).named("Pin").linear_pattern(3, (20, 0, 0))
hw.save("kit.step", [plate, *pins], name="Kit", unit="in")

kit = hw.load("kit.step")
assert kit.names == ["Plate", "Pin", "Pin", "Pin"]
assert abs(kit.bodies[0].volume - 6000) < 1e-6
for body, tolerance in zip(kit, kit.tolerances):
    body.check(max(1e-6, tolerance))

hw.save("again.step", kit)
```

- A body with a name becomes a part of its own in the file. `names=[...]` gives names
  to bodies that have none.
- `load` gives an `Import`, which is a list of bodies. `load("part.step").body` is the only
  one, and an error when there are more. The `warnings` say what was left out, and appear as a
  `HeartwoodWarning` too.
- `save` takes an `Import` as it is. The file then has the same assembly with the same
  names, and a part that is placed many times is in it once.
- `tolerances` say how far the edges of each body may be from its faces. That is about the
  last digit of the numbers in the file. Each edge remembers its own distance, so `check`
  and all operations allow for it.

### Heartwood's own files

STEP turns some curves into splines, and forgets the numbers and tags of faces. A file
that ends in `.hw` brings back every bit. It can hold many versions of a model, such as
its history, and stores what they have in common once:

```python
import heartwood as hw

model = hw.Versions("bracket.hw")
model.append(hw.block(60, 20, 5).named("Bracket"))
for x in (10, 30, 50):
    model.append(model[-1].body.hole((x, 10), diameter=6))

assert len(model) == 4
assert len(model[1].body.faces) == 7
bracket = hw.load("bracket.hw").body  # the last version
assert len(bracket.faces) == 9
```

A version takes little room when its bodies come from the version before it, as they do
here. `body.save("part.hw")` writes a file with one version.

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
`cargo test -p heartwood-capi --test python` builds the library and runs them too. The
examples in the help are tests. Two more tests check the types of the package and of the
parts in [`examples/parts`](examples/parts), when `mypy` and `pyright` are installed.
