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
origin, and `Frame.XZ.at((0, 5, 0))` is the same plane at another point. A cylinder, a
cone or an extrusion goes along the third axis of its frame: that is z for `Frame.XY`,
x for `Frame.YZ`, and against y for `Frame.XZ`.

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

When the kernel refuses something, you get an exception with its reason, such as
`BooleanError` or `ProfileError`. All of them are a `HeartwoodError`.

## Draw and sweep

A `Profile` is a flat drawing on a frame. `move_to` starts a wire, `line_to` and the
arcs go on from there, and `close` ends it. A wire inside another one is a hole. These
add a whole wire:

- `circle(center, radius)`
- `ellipse(center, (radius_x, radius_y))`, which has an area but cannot be swept yet
- `rectangle(corner, opposite, radius=0)`, where the radius rounds the corners
- `slot(start, end, radius)`, where the ends are the centres of the two round ends
- `polygon(points)`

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
    [bracket] = model[-1].bodies
    model.append(bracket - hw.cylinder(3, 5, at=(x, 10, 0)))

assert len(model) == 4
assert len(model[1].bodies[0].faces) == 7
[bracket] = hw.load("bracket.hw").bodies  # the last version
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
`cargo test -p heartwood-capi --test python` builds the library and runs them too.
