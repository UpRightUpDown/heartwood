# The Python package, used by a stranger

An engineer who had read only `python/README.md` and the help texts modelled 50 real parts with the package on 24 December 2026, on the commit 7e14cb7 of the branch `kernel`. Each part was built a second time with OpenCASCADE 7.9.3 through cadquery 2.8.0. The parts are in [python/examples/parts](../../python/examples/parts), the second versions and the comparison in [bench/stranger](../../bench/stranger).

## The result in short

- All 50 parts could be built. Two of them have a thread of rings, and a spring follows arcs, because there is no helix.
- No part has a wrong volume. The largest relative error against the exact volume is 4e-14. The spring is left out of this, because its arcs stand for a helix, and its volume is 4e-7 off that of the helix.
- Area, centre and number of faces agree with OpenCASCADE for all parts: the area to 4e-9 and the centre to 2e-6 mm. Only the spring differs. Its area is 6e-7 off, and it has 194 faces on arcs instead of 3 on a helix.
- Every body passes `check` and `audit`. Every mesh with a chord of 0.05 mm is closed, and its volume is off by less than the chord times the area.
- The same booleans, turned, up to 1 km from the origin and with the tools in reverse order, gave 200 right parts out of 200.
- **Files are where it goes wrong.** A turned part with a bulging side cannot be opened again from Heartwood's own format. Neither that part nor one with a hollow shoulder comes back from STEP. Both are saved without any complaint.
- With one thread, the median part takes 112 times less time than in OpenCASCADE, and half as many lines.

## Faults

They are in the order of the harm that they do. None is repaired here.

### 1. A barrel is saved in Heartwood's own format and cannot be read again

```python
import heartwood as hw

side = hw.Profile(hw.Frame.XZ).move_to(0, -3).line_to(1, -3).arc_through((2, 0), (1, 3))
barrel = hw.revolve(side.line_to(0, 3).close(), (0, 0, 1))
barrel.check()
barrel.save("barrel.hw")
hw.load("barrel.hw")  # DamagedError: the part of the file that starts at byte 10 is damaged
```

The body is right: `check`, `audit`, booleans, sections, meshes and the volume all are. The arc has the radius 5 and its centre at r = -3, and `sweep/carrier.rs:84` makes a `Surface::Torus` with a major radius of -3 from it, on purpose. `save.rs:272` writes that number. `save.rs:885` reads it with `size()`, which accepts only numbers larger than zero (`save.rs:762`). The user loses the model, and the message blames the file. Expected: the reader accepts what the writer writes.

The same line is on the branches `claude/fuzz`, `claude/accuracy`, `claude/review-sweeps` and `claude/xt`, so no repair was under way there.

### 2. The STEP reader leaves out parts that Heartwood wrote itself

The barrel again, and a flare whose arc has its centre between the axis and its own radius:

```python
flare = hw.Profile(hw.Frame.XZ).move_to(0, -3).line_to(6, -3)
flare = hw.revolve(flare.arc_through((3 + 18**0.5, 0), (6, 3)).line_to(0, 3).close(), (0, 0, 1))
print(hw.from_bytes(barrel.to_bytes("step")).warnings)
# solid #48 was left out: a size of -3 mm is out of range
print(hw.from_bytes(flare.to_bytes("step")).warnings)
# solid #48 was left out: a torus that meets itself is not supported
```

Of the 50 parts, the bottle and the pipe reducer are lost in this way. They are ordinary turned shapes: a round shoulder whose radius is larger than the distance of its centre from the axis. OpenCASCADE reads both files with the right volume.

- The reader: `heartwood-step/src/geometry.rs:438` refuses the negative size, and line 442 refuses `major < minor`, although `revolve` makes both surfaces.
- The writer: `heartwood-step/src/write.rs:503` writes `TOROIDAL_SURFACE` with a negative major radius. STEP asks for a positive length there. For a torus that meets itself it has `DEGENERATE_TOROIDAL_SURFACE`, with a flag that says which part is meant. OpenCASCADE is lenient, other programs may not be.

### 3. Elbows from OpenCASCADE are left out

```python
import cadquery as cq
import heartwood as hw

elbow = cq.Workplane().circle(3).revolve(90, (10, 0, 0), (10, 1, 0))
cq.exporters.export(elbow, "elbow.step")
print(hw.load("elbow.step").warnings)
# solid #15 was left out: the faces at this edge do not agree about which side is outside
```

In this file the loop of the torus runs against those of both flat ends, so the file is at fault. OpenCASCADE reads it back as a valid solid. Turned the other way, about the axis from (10, 0, 0) to (10, -1, 0), the same elbow is read well. `turn_odd_faces` in `heartwood-step/src/solid.rs:711` repairs such files, but only when it can prove that the smaller group of faces is the wrong one. The torus alone proves nothing. The two flat ends do, because the area inside their loops shows that they are right, and then the torus has to be the wrong one. Expected: the elbow with the warning that one face was turned, as for the resistor.

### 4. A file with three bars in a ring is read with too little volume

A ring of 90 x 10 with three spokes of radius 6, joined in OpenCASCADE and written to STEP, comes back 78.9 mm3 too small, out of 204,439. Two of the three cylinders have 2945.495 mm2 instead of 2965.221. There is a warning, `the solid does not pass the check: edge 3 is 3.9e-5 off face 0`, so it is not silent.

```python
from cadquery import Solid, Vector, Workplane, exporters
import heartwood as hw

bar = Solid.makeCylinder(6, 90, Vector(0, 0, 0), Vector(1, 0, 0))
bars = [bar.rotate(Vector(0, 0, 0), Vector(0, 0, 1), a) for a in (0, 120, 240)]
wheel = Solid.makeTorus(90, 10).fuse(*bars).Solids()[0]
exporters.export(Workplane(obj=wheel), "wheel.step")
file = hw.load("wheel.step")
print(wheel.Volume() - file.bodies[0].volume, file.tolerances[0])  # about 80, and 0.0
```

The curves in this file lie up to 7e-5 mm off the torus, and OpenCASCADE gives its edges a tolerance of 1.2e-3 mm. That is a poor file, but 7e-5 mm cannot explain 79 mm3. The cause was not found. `tolerances` says 0.0 for this body, although an edge is known to be 3.9e-5 off, so the advice in the README, `body.check(max(1e-6, tolerance))`, does not help here.

### 5. A round bar with a blade from OpenCASCADE fails the check

A cylinder of radius 60 joined with one blade between two arcs (see `turbine_wheel` in `bench/stranger/occ_parts.py`) is read with the right volume, to 5e-13 for the whole wheel. But `check(1e-5)` says `loop 0 of face 12 is not closed`. OpenCASCADE's edges there have a tolerance of 5.5e-7 mm, which is more than the 1e-7 mm of Heartwood. `tolerances` says 0.0 for this body too. Expected: a tolerance that describes the gap, so that `check` can be told about it.

### 6. An arc that meets the axis at an angle is refused

```python
bottom = hw.Profile(hw.Frame.XZ).move_to(0, 4).arc_through((16, 2.5), (26, 0))
hw.revolve(bottom.line_to(26, 20).line_to(0, 20).close(), (0, 0, 1))
# SweepError: segment 0 of wire 0 is not supported: it meets the axis at an angle, where its
# surface would have a point or a dimple
```

The first design of the bottom of the bottle had this. The message says well what is wrong. It could add what to do: put the centre of the arc on the axis. A cone with its tip on the axis is accepted, so a user will not expect this limit.

### Not a fault of Heartwood

`Solid.makeTorus(90, 10).fuse(...)` with the bar above turned by 30 degrees gives an invalid solid in OpenCASCADE, with a volume that is wrong by 355,306 mm3. At 0, 60, 120 and 240 degrees it is right.

Its volumes were off by up to 4e-5 for eight of the parts, for example the bearing housing, the handwheel and the ball bearing. Heartwood agrees with the closed form. The solids of OpenCASCADE are right too: with the finer integration of `VolumeProperties` and a limit of 1e-9, the difference falls to 5e-8 or less. Only the way its volume is measured by default is coarse.

## Messages

About 140 calls were tried, most of them mistakes on purpose. All of them gave an exception or a sound body. Nothing crashed, and a body or a profile can be used again after an error. Most messages name the number that is wrong and the limit. These are models for the others: `the angle is 90 radians, but a full turn is 6.28`, `step 0: the radius is 6, but half of the shorter side is 5`, `wire 0 crosses itself: segment 0 runs into segment 2`, and `the unit must be one of mm, cm, m, in, not 'inch'`.

### Mistakes that nobody hears about

| Mistake | What happens | What would help |
|---|---|---|
| `body.rotate(90)` | The body turns by 90 radians, which is 116.6 degrees. | `revolve` refuses 90 radians. `rotate` and `round_pattern(angle=...)` could do the same beyond a full turn, or take `degrees=`. |
| The tool misses, or only touches | The body comes back as it was. | A `HeartwoodWarning`, or an option such as `must_cut=True`. |
| The hole is wider than the plate | An empty body, without a word. | The same warning: nothing is left. |
| `(plate - too_wide).save("e.step")` | A STEP file without a solid. Only `load` says `the file holds no solids`. | Refuse, or warn when it is written. |
| `hw.empty().centroid` | `Vec3(0, 0, 0)`, a point like any other. | `None`, as `bounds` gives. |
| Metres for millimetres, `hw.block(0.08, 0.05, 0.006)` | A tiny part. | Nothing. The kernel cannot know. |
| `hw.cylinder(6, 3)` for radius 3, height 6 | A flat disc. | Allow `radius=` and `height=` in the examples of the README. |
| `hw.cylinder(...)` with a diameter from a data sheet | Twice the size. Most standards give diameters. | `diameter=` as an alternative. |

### Messages that are not clear

| Call | Message | What would help |
|---|---|---|
| `circle((0, 0), 0)`, also with -2, and `slot(..., radius=0)` | `no arc fits segment 0 of wire 0` | `the radius of the circle is 0, but must be larger than 1e-7`, as `cylinder` says. |
| `arc_to((3, 0), (0, 3))` from (5, 0) | `no arc fits segment 1 of wire 0` | The two distances: `the start is 2 from the centre, but the end 4.24`. |
| An arc that ends at the start, without `close()` | `wire 0 is not closed` | `wire 0 is not closed: call close() at its end`. It looks closed, and the README does not say that `close` is needed then. |
| `extrude(square, 10, draft=1)` | `the draft uses up segment 0 of wire 0 below the full height` | The height at which it is used up, and that 1 means 57 degrees. |
| `cylinder(5, (0, 0, 0))`, `block("10", 5, 5)`, `scale((1, 2, 3))` | `must be real number, not tuple` | The name of the argument. The kernel names it in all other messages. |
| `circle((0, 0), "a")` | `(c_double_Array_7) TypeError: must be real number, not str` | The words of `ctypes` should not come out. |
| `part - row_of_holes` with a list | `unsupported operand type(s) for -: 'Body' and 'list'` | Accept the list, or name `subtract`. |
| `move_to((0, 0))`, `translate((1, 2, 3))` | `missing 1 required positional argument: 'y'` | Accept a point, as all other functions do. |
| `load("part.stl")` | `line 1: this is not a STEP file` | `this is an STL file, and load reads STEP and .hw`. |
| `load("part.step")[0]`, `.volume` | `'Import' object is not subscriptable` | Name `bodies` in the text, or allow it. |
| `rectangle` with a wrong radius says `step 0`, a crossing says `segment 0 of wire 0` | Two ways to count | One of them. After a `polygon` of 90 points or a gear, the coordinates of the place would help more than a number. |
| Pipe with a kink before an arc | `piece 1 of the path meets the one before at an angle, and one is an arc` | The size of the angle. For a chain of short arcs it decides whether the numbers are rounded or wrong. |

### Where the reader had to guess

- Whether `extrude(profile, 10)` on `Frame.XZ` goes to +y or -y. The README says it, but only in the section on bodies. Eleven parts needed a minus sign, or a frame at the far side.
- What `slot(start, end, radius)` measures. The README says that these are the centres. Data sheets give the length over all.
- Whether a hole may have the same height as the plate. Users of other kernels often make it longer, to be safe. Heartwood does not need that, and the README could say so in one sentence.
- Whether bodies that only touch become one. They do in one `union`, and the crankshaft depends on it.
- How to make a part of several bodies. A list works with `save`, `Group` and `load`, but no example shows a list that is not a pattern.
- `help(hw)` has 4,100 lines, most of them inherited from `tuple` and `Exception`. A list of the functions with one line each would replace it. `sphere`, `translate`, `scale`, `line_to` and `circle` have no text at all.

## Building and installing

Both steps worked the first time, on Linux with Python 3.13: `cargo build --release -p heartwood-capi` (58 seconds with 4 cores), then `pip install -e python` in a virtual environment. Two remarks:

- Step 2 offers `PYTHONPATH` or `pip`. The editable install finds the library through the path of the project. The README does not say that a plain `pip install python` needs `HEARTWOOD_LIBRARY` or a copy of the library.
- `pip` says nothing when the library was not built. The first `import` does.

## Times and lines

One thread (`RAYON_NUM_THREADS=1`, pinned to one core with `taskset`), the median of 9 runs after one run to warm up, on a virtual machine with 4 cores of an Intel Xeon at 2.30 GHz. Nothing else ran. The time is that of building the part, without volume, check or files. The time of OpenCASCADE includes cadquery, which is Python around it, and the joining of faces after each boolean (`clean`), which Heartwood does within the boolean. So the ratio compares two ways to write a part, and not the two kernels alone.

Lines are those that the part needs: its function, and all lists and helpers that this uses, without imports, comments, empty lines and the check. The cadquery versions share the lists of points and a few small helpers, which count for each part that uses them. This makes them look longer by up to 10 lines.

| Part | Heartwood, ms | OpenCASCADE, ms | Ratio | Lines | Lines, cadquery | Faces | Volume against exact | OpenCASCADE against exact |
|---|---|---|---|---|---|---|---|---|
| angle_bracket | 0.30 | 29.7 | 99 | 7 | 13 | 18 | 0e+00 | 2e-15 |
| axial_resistor | 0.39 | 30.7 | 78 | 16 | 24 | 17 | 2e-16 | 2e-16 |
| ball_bearing | 1.39 | 289.7 | 208 | 19 | 29 | 32 | 2e-16 | 9e-6 |
| bearing_housing | 1.15 | 117.3 | 102 | 14 | 20 | 42 | 2e-16 | 4e-5 |
| bottle | 0.23 | 210.1 | 929 | 25 | 33 | 19 | 4e-14 | 4e-14 |
| cam | 0.29 | 22.3 | 77 | 13 | 31 | 12 | 1e-16 | 3e-16 |
| chain_link | 0.03 | 6.0 | 192 | 5 | 6 | 4 | 0e+00 | 2e-16 |
| chip_resistor | 0.11 | 4.9 | 43 | 5 | 11 | 32 | 2e-16 | 2e-16 |
| circuit_board | 11.52 | 3291.1 | 286 | 6 | 7 | 514 | 5e-15 | 3e-14 |
| compression_spring | 3.88 | 158.7 | 41 | 21 | 6 | 194 | 4e-7 | 7e-7 |
| connecting_rod | 1.48 | 166.4 | 112 | 13 | 19 | 24 | 4e-16 | 6e-6 |
| crankshaft | 2.94 | 178.1 | 61 | 19 | 32 | 99 | 0e+00 | 1e-15 |
| enclosure | 4.19 | 217.6 | 52 | 15 | 22 | 116 | 2e-15 | 2e-15 |
| enclosure_lid | 0.97 | 146.4 | 151 | 10 | 20 | 44 | 4e-16 | 6e-16 |
| eye_bolt | 0.48 | 122.4 | 257 | 6 | 12 | 7 | 2e-16 | 3e-7 |
| flange_b165_slip_on | 0.78 | 39.9 | 51 | 4 | 14 | 16 | 3e-16 | 0e+00 |
| flange_b165_weld_neck | 0.66 | 69.1 | 104 | 7 | 26 | 17 | 8e-16 | 6e-16 |
| flange_en1092_blind | 0.46 | 41.0 | 89 | 3 | 5 | 13 | 9e-16 | 2e-16 |
| flange_en1092_weld_neck | 0.24 | 24.0 | 98 | 7 | 26 | 13 | 4e-16 | 4e-16 |
| handwheel | 1.35 | 220.7 | 163 | 6 | 15 | 8 | 1e-16 | 1e-5 |
| heat_sink | 0.33 | 43.4 | 132 | 9 | 15 | 70 | 1e-16 | 6e-16 |
| hexagon_bolt | 0.23 | 35.1 | 154 | 6 | 26 | 14 | 8e-16 | 2e-10 |
| hexagon_bolt_threaded | 0.57 | 84.3 | 147 | 13 | 33 | 108 | 7e-16 | 6e-10 |
| hexagon_nut | 0.58 | 61.9 | 106 | 6 | 28 | 13 | 9e-16 | 1e-9 |
| hexagon_nut_threaded | 0.48 | 72.3 | 151 | 12 | 34 | 29 | 9e-16 | 1e-9 |
| hinge | 1.56 | 64.2 | 41 | 14 | 23 | 52 | 1e-16 | 2e-16 |
| honeycomb_plate | 3.10 | 1258.1 | 405 | 10 | 16 | 966 | 5e-15 | 1e-14 |
| hose_barb | 0.23 | 30.6 | 133 | 10 | 32 | 25 | 4e-16 | 0e+00 |
| manifold_block | 1.23 | 128.1 | 104 | 8 | 17 | 31 | 1e-15 | 6e-8 |
| pin_header | 2.71 | 215.5 | 79 | 13 | 17 | 340 | 4e-16 | 3e-15 |
| pipe_clamp | 0.12 | 17.4 | 147 | 11 | 14 | 20 | 4e-16 | 4e-16 |
| pipe_elbow | 0.03 | 3.2 | 121 | 6 | 5 | 4 | 7e-16 | 8e-15 |
| pipe_lateral | 0.22 | 108.8 | 497 | 5 | 13 | 7 | 9e-16 | 1e-10 |
| pipe_reducer | 0.17 | 112.6 | 650 | 20 | 28 | 12 | 1e-14 | 5e-15 |
| pipe_tee | 0.22 | 98.2 | 446 | 5 | 13 | 7 | 2e-16 | 1e-10 |
| piston | 0.54 | 105.8 | 195 | 10 | 29 | 23 | 2e-16 | 8e-6 |
| rack | 0.40 | 44.4 | 112 | 11 | 20 | 95 | 2e-16 | 2e-15 |
| ring_gear | 2.27 | 693.8 | 305 | 40 | 49 | 393 | 4e-15 | 3e-15 |
| roller_bearing | 1.40 | 61.7 | 44 | 9 | 16 | 93 | 2e-16 | 2e-16 |
| roller_chain_link | 0.74 | 55.3 | 75 | 22 | 24 | 46 | 4e-16 | 7e-16 |
| shaft_with_keyways | 0.46 | 57.5 | 124 | 12 | 26 | 29 | 2e-16 | 2e-7 |
| soic8 | 0.88 | 42.2 | 48 | 11 | 22 | 112 | 0e+00 | 6e-16 |
| spline_shaft | 2.78 | 178.1 | 64 | 4 | 14 | 38 | 2e-16 | 1e-15 |
| spring_washer | 0.15 | 10.9 | 70 | 5 | 11 | 6 | 0e+00 | 1e-14 |
| sprocket | 1.44 | 73.9 | 51 | 5 | 15 | 39 | 3e-15 | 7e-16 |
| spur_gear | 1.25 | 257.6 | 207 | 41 | 52 | 248 | 8e-16 | 6e-16 |
| t_slot_profile | 0.09 | 10.2 | 110 | 10 | 12 | 47 | 2e-16 | 4e-16 |
| turbine_wheel | 6.85 | 783.8 | 114 | 9 | 25 | 120 | 3e-16 | 3e-6 |
| v_belt_pulley | 0.32 | 33.4 | 104 | 11 | 31 | 23 | 2e-16 | 9e-16 |
| washer | 0.03 | 3.1 | 117 | 2 | 4 | 4 | 0e+00 | 1e-16 |
| Sum | 64 | 10132 | 158 | 571 | 1035 | | | |

## What was missing

In the order of how many of the 50 parts needed it. Fillets, chamfers, shells, lofts, drafts, splines and helices are being built at the moment, so they are listed after the others and are no faults.

| Missing | Parts | What was done instead |
|---|---|---|
| A hole: a place, a diameter, a depth or "through", and a counterbore or a countersink | 16: the four flanges, both sheet metal parts, housing, rack, ring gear, heat sink, hinge, enclosure, lid, manifold, connecting rod, circuit board | Cylinders and cones at places worked out by hand. Five parts have stepped holes. |
| Corners rounded by a radius in a drawing, or an arc from its radius and its two tangents | 9: reducer, bottle, bracket, clamp, SOIC, resistor, crankshaft, chain plates, cam | Points on the arcs worked out with sine and cosine |
| Copies at a list of points, or in a grid | 8: bracket, heat sink, hinge, enclosure, lid, manifold, pin header, circuit board | Loops |
| A regular polygon by its width across flats | 6: two bolts, two nuts, hose barb, honeycomb | The same line of sine and cosine in each file |
| A cut to a depth measured from a face, or up to the next face | 4: housing, piston, manifold, shaft with keyways | Depths worked out by hand |
| A ring from two radii | 4: washer, both bearings, chain | One cylinder minus another |
| A line with a thickness, for sheet metal | 3: bracket, clamp, leads of the SOIC | Both sides drawn |

Being built, and where they would have been used:

| Function | Parts |
|---|---|
| Fillets | 19: the neck of both weld neck flanges, slip-on flange, under the heads of both bolts, housing, crankshaft, connecting rod, piston, pulley, sprocket, shaft shoulders, spline shaft, enclosure, lid, turbine blades, handwheel, eye bolt, cam |
| Helices and threads | 7: bolt, nut, spring, hose barb, eye bolt, manifold ports, neck of the bottle |
| Chamfers | 8: ends of the bolts and shafts, spline teeth, pins, manifold, sprocket, heat sink |
| Shells | 4: enclosure, bottle, reducer, piston |
| Splines in a profile | 2: spur gear and ring gear. Three arcs for each flank stand for the involute. |
| Draft of finished faces | 1: SOIC body |

## Ten changes to the interface that would help most

1. **A `hole`.** `part.hole(at, diameter, depth=None, counterbore=(d, depth), countersink=(d, angle))`, where `at` is a point, a frame or a list of them, and no depth means through. A third of the parts need it, and it is the first thing that a stranger looks for.
2. **Say when a cut did nothing, or left nothing.** A `HeartwoodWarning` for a tool that misses or only touches, and for an empty result. These are the only mistakes that end in a wrong part without a word.
3. **Refuse angles beyond a full turn in `rotate` and `round_pattern`,** as `revolve` does. That finds nearly all degrees at once.
4. **Diameters.** `hw.cylinder(diameter=10, height=5)` and `circle(center, diameter=...)`. Most data sheets have diameters, and the parts are full of numbers that were halved by hand.
5. **Corners with a radius.** `polygon(points, radius=...)`, with a radius for single corners, and `arc_to` with a radius and an end.
6. **One rule for points.** `move_to`, `line_to`, `translate` and `Path.line_to` take loose numbers, everything else takes a tuple. Accept both everywhere.
7. **`regular_polygon(center, sides, across_flats=...)`** in `Profile`, for everything with a hexagon.
8. **Copies at points.** `tool.at_points([(x, y, z), ...])` and `grid_pattern((nx, ny), (dx, dy))`, and `part - tools` and `part + tools` with a list.
9. **Name the argument and the place in each message.** The name of the argument for a wrong type, and the coordinates beside `segment 3 of wire 0`.
10. **A help that can be read.** A text for each function, one line for each in `help(hw)`, and an example for a bolt pattern, a turned part and an assembly made of a list.

## Decisions

- **The second versions use cadquery and not the bare classes of OpenCASCADE.** The bare classes need more lines for the same step, and the comparison of lines would say little. The price is that cadquery comes with OpenCASCADE 7.9.3 and not with version 8.
- **The second versions take long lists of points from the file of the part.** Typing them twice would test the typing. The closed form finds a wrong point, and all operations are written again.
- **The exact volumes come from `exact.py`, which does not use Heartwood.** Areas and turned bodies have formulas. Where two round bars cross or a cone cuts a hexagon, it is an integral over one variable to about 14 digits.
- **Threads are rings and the spring follows arcs.** The other way was to leave them out. This way the package was tried with many small faces.
- **Dimensions come from memory of the standards.** They are close to them, but nobody should order parts from these files.
- **The test lets the STEP reader refuse the bottle and the reducer.** It accepts a refusal, but not a wrong part. When the reader is repaired, the test checks them like all others.
- **The comparison is in `bench/stranger` and not in the test,** because it needs cadquery and takes about 20 seconds with four processes.

## What is still missing

- Only Linux was tried. Windows and macOS were not.
- The cause of fault 4 was not found, only the input.
- STEP was read by Heartwood and OpenCASCADE, and by no commercial program.

To repeat all of it:

```sh
python python/examples/parts/run.py
python bench/stranger/moved.py
pip install cadquery
python bench/stranger/compare.py check
taskset -c 3 python bench/stranger/compare.py time
python bench/stranger/compare.py lines
```
