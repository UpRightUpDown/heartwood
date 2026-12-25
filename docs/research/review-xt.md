# Review of the reader for Parasolid files

25 December 2026. This is a review of `crates/heartwood-xt` at commit 3e52f69 of `kernel`, with the parts of `heartwood-step` that sew its faces, and of what the command line, C and Python show of it, which all behave alike. Nothing in these crates was changed. The tests are in [`review_xt.rs`](../../crates/heartwood-xt/tests/review_xt.rs). Each finding names its test, which fails today and is ignored. `cargo test --release -p heartwood-xt --test review_xt -- --ignored` runs them.

**In short.** The base is good. 1.2 million damaged files were read without a panic, memory and time of ordinary parts grow in step with the file, and random solids with exact surfaces come back as they were. But the reader is not ready for the files that programs write. A trimmed curve whose basis has a negative sense runs the wrong way round, and a third of the trimmed curves in the public files are like that. The intersection of two balls then comes back as their union, without a warning. The last repair refuses every file with user fields, and the files that Altium writes are refused as well: together 280 of 1,232. Tolerances in the file are never read, which loses sound bodies and lets damaged ones pass. One file of a few kilobytes keeps the reader busy for longer than anyone has waited.

## What was tried

| Attack | Amount | Result |
|---|---|---|
| Random solids of up to four primitives with exact surfaces, sizes 0.1 to 1000 times 1 to 12 mm, up to 1e5 mm away, all mixtures of senses, text and binary | 2,000 | 1,992 right, 5 refused, 2 with edges up to 0.01 mm off, 1 unsound before it was written |
| The same with offsets, sweeps, spun curves, blends, B-splines and trimmed curves in the place of simple shapes | 1,000 | 39 wrong in volume, 17 of them without a word; 164 refused |
| The same with edges that have curves in their two surfaces only | 1,000 | 13 wrong in volume, 4 of them without a word; 89 refused |
| The last two again, with a trial copy of the reader in which findings 1, 6, 7 and 8 are repaired | 4,000 | none wrong in volume, 13 refused, 15 with edges off that are said, and 20 that only the audit doubts, which is its own fault (see the faults of the kernel) |
| Two branches of a curve that almost meet: equal cylinders, a ring at its saddle, a ball that a can touches | 432 | finding 5 |
| Public files without copies, from 16 repositories | 1,232 | below |
| Damaged files with overflow checks, 172,000 on the reader and 680,000 on the trial copy | 852,000 | no panic, no overflow, one cause of a hang, which came up six times |
| Damaged files with the address sanitizer, on the reader | 361,000 | no panic, no fault of memory, the same hang once |

The writer for the random solids is new ([`review_writer`](../../crates/heartwood-xt/tests/review_writer/mod.rs)). It takes any body of the kernel, so the volume to compare with is known. Two facts in it come from counting in the real files, because the reference could not be opened from this machine: a trimmed curve runs with the sense of its basis (5,956 of 5,956 with a negative sense have falling parameters, and all others rising ones), and the curve of a fin runs along the fin (1,604 of 1,604 with a negative sense).

### The public files

Each repository was cloned into a folder of its own, and nothing from them is in this one. They are the two largest that the note names, and `scorec/pumi-meshes`, `AmboVent`, `psas/sw-cad-airframe-rollcontrol`, `tscircuit/probe-stage01`, `animevietsub/MY_ALTIUM_LIBRARY`, `MASA-Dearborn/2020-21-PCBs`, `deGravity/brepmatching`, `lkraider/vwx-rosetta`, `py0330/aris`, `openspim-parts`, `theatrus/ledbrick`, `hawaiirobotics/mechanical`, `StrathSEDS/Mach24` and `kentonbell/Pavilion-3D-Blueprints`. Two more hold only pointers to a store of large files that this machine cannot read.

| | reader | trial copy |
|---|---|---|
| files refused | 303 | 27 |
| bodies in the others | 2,309 | 7,849 |
| solids | 1,761 | 4,116 |
| sheets and wires, left out as said | 472 | about 3,570 |
| solid bodies left out | 76 | about 170 |

The STEP twins were read by OpenCASCADE, which shares no code with Heartwood. The reader gives 343 solids in 117 files with such a twin. 223 agree in volume, area and centre to 1e-5. The others were looked into:

- 71 are one board whose STEP file holds one solid for all of it.
- 33 are copies of two capacitors in one part library, which are 3.2% and 2.1% too small. This is finding 2.
- 4 are nuts with a thread, off by 5e-5. Their edges are up to 3e-3 mm off, which is said (finding 9).
- `SIM868` has engraved letters in the STEP file only, `cover` has another part of the same name beside it, and the STEP file of `solid.shell.surface` is itself 0.016 mm off.
- The other 9 differ by 1e-5 to 1e-4 on balls, cones and small parts. Those that were looked at are errors of OpenCASCADE. The ball in `solid.sphere.offset` has the volume of the formula in Heartwood.

In the trial copy, which reads more files, `chamber`, `fork`, `cover` and `example_part1` of the NIST collection differ by 4e-4 to 8e-3. The first three have edges in the STEP file that are 0.014 to 0.019 mm off. The last was checked face by face: 90 of 95 agree, and the STEP file has a hole more.

No difference came from cones, tori, units, motions, regions or the order of the bytes. The four binary files are all in the neutral form, with the high byte first. The form of one machine is refused, and none of the public files has it.

## Findings

In the order of the damage they do. The first five give wrong solids without an error.

### 1. A trimmed curve ignores the sense of its basis

`what_two_balls_share_is_not_their_union`, `a_rounded_edge_with_trimmed_arcs`, `a_cube_without_a_corner_with_trimmed_arcs`

- **Input:** two spherical faces of radius 5 with centres 6 mm apart, and between them a `TRIMMED_CURVE` on a `CIRCLE` with the sense `-`. The common part has 108.9 mm3. The reader returns the union with 938.3 mm3, with no warning, and `check` and `audit` pass. A block with a rounded edge comes back with 75.9 mm3 instead of 94.7 and the note that a normal has been turned.
- **How often:** 5,956 of 18,005 trimmed curves in the public files are on such a basis, 324 of them on circles. 30 bodies of capacitors, cameras and modules are lost with the message that loops and normal contradict each other, and the trial repair brings 29 of them back.
- **Cause:** `Geometry::curve` returns the basis for type 133 (`curve.rs:269`), and `Reader::fin` then asks the trimmed curve for its sense (`body.rs:238`), which is always `+`. The note says so too: "the positive sense of every trimmed curve". Lines and open splines are saved by their vertices. Arcs and closed curves are not.
- **Repair:** `edge_curve` returns the direction with the curve: the senses of the trimmed curve and of its basis multiplied. Six lines did it in the trial.
- **The same fault in another place:** `the_curve_of_a_second_fin_runs_along_that_fin`. If the first fin of a tolerant edge has no curve or a bad one, `edge_curve` takes that of the second fin and treats it as running along the edge. It runs along its own fin, so against the edge. 12 edges in the files have no curve in their first fin, and 10 of these have one in the second.

### 2. Tolerances in the file are never read, and gaps at corners are not said

`an_arc_inside_a_wide_vertex_is_not_lost_silently`, `a_corner_that_is_off_is_said`, `the_tolerance_of_an_edge_counts`

- **Input:** `OV7670_Reverse.x_t` of the Altium library has a capacitor with roundings of 0.012 mm. Their ends lie in vertices with a tolerance of 0.0098 mm, so that the short arcs are gone and each round face has two edges. The solid comes out with 20 faces whose area is zero, 1.0243 mm3 instead of 1.0579, no warning, and `Solid::tolerance` is 0. `heartwood info` prints `valid yes`. `heartwood check` finds it, because it also audits.
- **The other side:** in the trial copy, 120 bodies are left out because a line or circle lies 1e-5 to 7e-4 mm off its face, while the file gives an edge of each of them a tolerance that allows it.
- **Cause:** `EDGE`, `VERTEX` and `FACE` have a field `tolerance`, which no line of the crate reads. 7,359 edges and 16,398 vertices in the files have one, up to 0.1 mm. `Solid::body` gives a vertex a tolerance of its own when an end is up to `MAX_GAP` = 0.01 mm off (`solid.rs:1697`) and tells nobody. `settle_edges` measures how far edges are off only if a spline is involved (`solid.rs:1585`), so for lines and circles `off` stays 0 and the check refuses them.
- **Repair:** measure `off` for all edges and compare it with the tolerance of the file. Let `Solid::tolerance` include the gaps at vertices, with a warning. Refuse a face whose loops enclose no area.

### 3. A solid may have no volume, and a face no area

`a_solid_has_a_volume`, `a_control_point_that_overflows`, `a_hollow_that_sticks_out`

- **Two discs back to back** pass as a solid of 0 mm3 without a warning. `judge` asks for a volume below zero, not for one above it (`solid.rs:926`). For bodies with free-form faces it does not ask at all, and one random solid came back with -0.95 mm3.
- **A control point at 1e300** in a flat B-spline gives a plane whose normal is (0, 0, 0). The face adds nothing, and a block of 24 mm3 has 20. All other points are held against `HUGE`. `patch` and `spline` do not do this.
- **A hollow that sticks out of its solid** passes, because `has_material` looks at one point of it (`shells.rs:203`).
- **Repair:** ask for a volume above the error of the sum, for an area above zero in each face, and for control points below `HUGE`. For hollows, a crossing of two shells is an error of the file.

### 4. A chart is believed as it is

`a_chart_that_goes_round_twice`

- **Input:** the rim of a hole of radius 1 in a can, whose chart lists its points twice. The curve goes round twice, and the solid has 228.2 mm3 instead of 234.5. There is no warning, and `check` and `audit` pass.
- **Cause:** `chart` (`curve.rs`) drops equal neighbours and closes the ring, and asks nothing else. Whether the start and the end agree with the `LIMIT` nodes is not looked at either.
- **Repair:** the nodes of a ring must go round once. The turning of the directions is known, and a curve that comes back to a point that it had before is refused. In all these files `chart_count` is the number of points, which can be compared.

### 5. Near a saddle the curve leaves its points

`a_plane_close_to_the_saddle_of_a_ring`

- **Input:** a ring with radii 10 and 3, cut by the plane x = 7.00003. The two branches of the curve almost meet at the saddle. The 45 points in the file lie on the right one. The volume is 440.739 mm3 instead of 441.112. There is no warning, and the audit fails. It happens for distances from 1e-5 to about 1e-4 mm, with charts of any step between 0.15 and 0.4. At exactly 7 the solid is refused.
- **Cause:** between two nodes, `section` in `heartwood-step/src/edges.rs:261` compares the new curve with the old one at two places and allows `MAX_GAP`. Near the saddle both surfaces have almost the same normal, so a step across is small and the curve may pass over. That is a decision from samples. The STEP reader uses the same function.
- **Repair:** where the angle between the normals falls between two nodes, add nodes until a bound keeps the curve on one side, or refuse.

Equal cylinders and touching balls gave no wrong branch. Curves on a very large part (metres) or close to a touch may stay 1e-2 mm off and are then said to be, with `is_well` still true. For a part of 3 mm that was 0.1% of the volume.

### 6. Every file with user fields is refused since commit 8c2837a

`user_fields_stand_behind_every_node`

- **Input:** any file whose size of user fields is not 0. That is 12 of 12 in the public files, among them nearly all of `scorec/pumi-meshes`, which the builder had read before.
- **Cause:** `shown` (`file.rs:251`) says that charts, limits, values of attributes and others have no user fields. In all 12 files each of these nodes has one, and with one behind every node each file parses to its last byte. The reader then takes the extra 0 for the type of the next node, and the errors speak of a string that is longer than the file.
- **Repair:** expect them behind every node, as before the commit. If the reference really says otherwise, it does not describe what Parasolid 19 to 31 write. Its sentence and the bytes of `sph_full_nat.x_t` should be looked at side by side.

### 7. Versions 11004 to 12103 are refused, which is all that Altium writes

`the_lists_of_version_12`

- **Input:** 268 of the 1,232 files: 205 of version 12103, 41 of 12006 and 22 of 11004. The first two are the models of electronic parts that Altium puts beside its boards.
- **Cause:** the table has no layout between 10004 and 13006, and `LIST` and `ATTRIB_DEF` changed there.
- **Repair:** these were worked out from the files, and with them all 246 files of version 12 parse to the last byte: `LIST` has the fields of 9008 up to 12103. `ATTRIB_DEF` has those of 13006 without `field_names` in 11004 and 12006, and with it in 12103. `FIN` has those of 13006 from 11004 on. The types that the table knows from 13006 on (B-splines, sweeps, offsets, trimmed curves, groups) are the same in 12006 and 12103. In 11004 some of them differ: 15 of 22 files parse, and `SP_CURVE`, `TRIMMED_CURVE` and the types around them need a closer look.
- Still refused with these: 7007, 9003, `GROUP` and splines in 9008 and 10004, and types 40, 103 and 104 of the oldest files.

### 8. Curves on sweeps, spun surfaces and offsets are not refined

`a_slanted_cut_through_a_spun_line`, `a_slanted_cut_through_a_swept_circle`

- **Input:** a can of radius 1000 whose side is a spun line, cut by a slanted plane, with 18 points on the rim. It is refused with an edge 0.227 mm off. The same can with a `CYLINDER` is right.
- **How often:** 117 of 1,000 random solids with such surfaces were refused for it, and 1 of 600 with the trial repair. The public files have 7,357 intersection curves, 2,168 swept, 425 spun and 431 offset surfaces. Ten bodies of one motor driver are refused with edges 0.01 to 0.08 mm off. Those that were looked at lie mostly between two rolling-ball blends, which have the same gap: `sides` knows no blend without a formula.
- **Cause:** `kernel_surface` (`surface.rs:262`) returns nothing for `Swept`, `Spun`, `Folded` and `Offset`, even if they are cylinders, so `intersection` leaves the cubic through the points as it is. In `halfway` (`curve.rs:214`), one point that cannot be moved ends the refinement of the whole curve.
- **Repair:** use `reaching` with the points of the chart instead, and leave out only the pieces that fail.

### 9. A curve in a surface has at most 64 points for each of its own pieces

`a_curve_in_a_wavy_surface`

- **Input:** the thread of a screw is a straight line in the parameters of its surface, so it has one piece and may go round 20 times. A screw in the public files is refused for it with an edge 0.05 mm off. Threads of nuts and other screws come out up to 4e-3 mm off, probably for the same reason.
- **Cause:** `on_surface` (`curve.rs:390`) returns what it has when `each >= 64`, although it knows how far off that is.
- **Repair:** cut the curve where it crosses the knots of the surface, and return an error if it is still off.

### 10. A hang

`a_circle_that_turns_about_its_own_axis`

- **Input:** a few kilobytes: a face on a `SPUN_SURF` whose profile is a circle about the axis. The surface is a circle and no surface. The reader was stopped after 29 minutes and had not ended. It needs 9 MB and one core.
- **Cause:** `revolved` (`given.rs:39`) refuses a line turned about itself, but not this. Every point has the same distance to all patches, so `closest` can leave out none, and `Sheet::track` (`trail.rs`) asks it again and again while it cuts the face at its creases.
- **Repair:** refuse a profile on which height and distance from the axis do not change. Count the calls in `track`.

### 11. Small files that take much time and memory

`an_offset_that_cannot_be_followed_ends_soon`

- **Input:** an offset of an offset of a ball that is a B-spline, 2 kB. Each body on it takes 1.7 s, and 8 bodies in a file of 3 kB take 13.7 s. A file of 1 MB could hold some 7,000 bodies, which is more than three hours. Other offsets took up to 1.1 GB and 10 s for 7 kB.
- **Cause:** `NurbsSurface::approximate` has no limit that the caller can set, and `offset` (`surface.rs:176`) and the splines of blends are made anew for each face. `Geometry::spend` counts nodes and points, but not this work.
- **Repair:** keep the result or the refusal for each surface, set a limit on patches, and let them count in the budget.

### 12. Smaller ones

- **Copies beyond 262,144 are dropped silently** (`copies_beyond_the_limit_are_not_dropped_silently`). The STEP reader has a warning for this, and the XT reader has none.
- **A ball that rolls on an ellipse is refused** (`a_rolling_ball_on_an_ellipse`). That is every rounding between a round hole and a slanted face. The files have 21 such blends. With `Ellipse` beside `Circle` in `Geometry::blend` the test passes.
- **A spun circle that touches its axis is refused** (`a_spun_circle_that_touches_the_axis`), while the `TORUS` with the same radii is read.
- **The outer shell is guessed from the ends of its loops.** `size` (`body.rs:367`) leaves out a ball with a small dent, so a hollow can count as larger. `name_hollows` in the sewing repairs it, with a warning, and `is_well` is then false for a sound file.
- **A message names the first edge that is off, not the worst.** `verify` runs with 1e-6 first and reports that, although the decision was made with 2e-5.
- **Colours stop at the crate.** `Import::colours` is read and tested, but `heartwood-io` drops it, so neither the command line nor C nor Python can see it.
- **`is_well` holds for a body beyond 10 km**, where the kernel cannot work. `heartwood-io` warns, and the crate does not.

### Faults of the kernel

- **A rim through the pole of a B-spline ball** (`a_rim_through_the_poles_of_a_spline`). A ball of radius 5 less one of radius 3 at (4, 0, 0), both as splines: the poles of the smaller one lie on the rim. Its face has the area 0, the volume is 471.2 mm3 instead of 452.4, and `check` passes. The body can be built without any file, and `examples/review_audit.rs` does it. The reader of STEP files moves vertices into poles (`vertices_in_poles`, `solid.rs:1628`), but a rim without vertices has none. A pole on an edge should split it, and `check` should refuse an edge that runs through one.
- **`audit_body` refuses sound solids with large B-spline balls** (`the_audit_passes_a_large_ball_as_a_spline`). A ball of radius 520 and a can of radius 360 have a common part whose ball is a spline. Volume, area and centre agree with the exact solid, and the audit finds a winding of 2 at a point inside. Of 588 such solids with sizes of hundreds of millimetres 156 fail, and of 588 with sizes of millimetres none. The number is always off by a whole turn, so `solid_angle` (`audit.rs:161`) counts a crossing of its string with the spline that is none, or misses one. The tolerance `TOL` that it gives to `curve_surface` does not grow with the body, which may be the reason. This matters here because the sewing asks the audit when it is in doubt, and because `heartwood check` tells a user that a sound file is broken.

## What the public functions promise

| Function | Promise | Kept |
|---|---|---|
| `read` | fails only if the bytes are no such file, break its rules or follow an unknown schema | yes, except for finding 6 |
| `read` | a body that cannot be read is a warning with its node and line, and the others are there | yes. It held in every file |
| `Import::is_well` | nothing in the file was left out or changed | no: findings 2, 3, 4 and 12 |
| `Solid::tolerance` | the largest distance between an edge and its faces | no for lines and circles, and gaps at vertices are not in it |
| `File::parse` | gives all nodes, also of types that mean nothing to the reader | only if the file describes its schema. Otherwise one unknown type refuses the file |
| `File::get`, `Node::list` and the others | missing fields read as missing | yes |
| `is_xt` | tells such a file by its start | yes, in all public files |

Commercial kernels promise more in three places. Parasolid itself keeps the tolerances of edges and vertices and works with them. The translators in CAD programs bring in sheets and wires, which are 3,200 of the 7,800 bodies in these files. And they read what Altium writes. The open OpenCASCADE has no reader for this format, so there is nothing to compare with on that side.

## Time and memory

Four cores of a cloud machine, release build. All ordinary parts grow in step with the file.

| | size | time | twice as many cost |
|---|---|---|---|
| plate with 4,096 holes | 2.4 MB | 96 ms | 2.3 times |
| the same askew, 2,048 intersection curves twice | 1.1 MB | 88 ms | 2.0 times |
| 1,024 hollows, version 13006 | 3.6 MB | 119 ms | 2.3 times |
| 1,024 hollows, version 5059 | 3.6 MB | 2,787 ms | **3.8 times** |
| 1,024 lumps | 3.7 MB | 105 ms | 2.2 times |
| charts with 16,000 points | 0.75 MB | 116 ms | 1.9 times |
| faces that all ask one list of 1,000 attributes for a colour | 1.1 MB | 855 ms | 2.2 times |
| bodies that share an offset | 3 kB | 13,664 ms | 2.0 times |

Old files with hollows are quadratic. `looks_inwards` (`body.rs:343`) copies all corners and edges of the body for each shell. Only those of the shell are needed. Memory is 20 to 50 times the size of the file. The slowest public file is `FAN775.x_t`, a fan with many general blends: 15.6 s, of which 13 of 16 bodies are then left out.

## Which tests are missing

The code was broken in 14 places, one after the other, and the tests of the builder ran each time.

| Broken | Noticed |
|---|---|
| the sense of a surface is ignored | by one test, for offsets |
| the sense of a curve is ignored | only because `x` is no longer refused as a sense. No test has a curve with `-` |
| fins of old files all run along their edge | no |
| a mirroring motion does not mirror | no |
| a cone with a negative sine is not turned | no |
| a spun surface has the other normal | no |
| a swept surface has the other normal | yes |
| curves in cylinders are read in metres | no. No test has a curve in a surface |
| the first point of a trimmed chart is left out | no |
| the `KEY` of old files is no name | no |
| hollows are the larger shells | yes |
| blends with two different radii pass | no |
| a version between two known ones is guessed | yes |
| the check is off | yes |

The tests of `review_xt.rs` that pass today cover the mirror, old files and all senses of curves and surfaces with exact forms. The writer in `review_writer` can make the other cases: `ODD` and `TOLERANT` should become tests as soon as finding 1 is repaired. Tests that use a real file are missing by design. A small file in which each node type stands once, written by hand from the layouts of a real one, would have caught findings 6 and 7.

## Decisions

- **The reference was not opened.** The site that has it is not among those that this machine may reach. Facts of the format were counted in the files instead.
- **A trial copy of the reader was repaired** in a folder outside the repository, to see whether each cause is the right one and what lies behind it. Nothing of it is on this branch. The other way was to stop at the first failure of each file, which would have hidden findings 2, 5 and 9.
- **The fuzzer damages nodes, not only bytes.** Seven in ten files came from 40 small models whose pointers, numbers, lists and nesting were changed, and three in ten were damaged copies of 187 real files. The other way was a fuzzer guided by coverage, which needs a build of the compiler that is not on this machine.

- **The fuzzers ran for 4.3 hours of processor time in whole runs**, three at a time, and were stopped before their planned end. Runs that a hang ended are not in the counts. About 900 of the 1.2 million files gave a solid that the audit refuses without any warning of the reader. Some 200 of these were looked at, and all belong to findings 1 to 4, to bodies beyond 10 km, or to damage below 0.001 mm.

## State of this review

**What works and was tested.** Everything above that has a number. The 6 tests of `review_xt.rs` that are not ignored pass, and so do all tests of the builder. Of the ignored ones, those for findings 1, 6, 7 and 8 and for the ball on an ellipse pass on the trial copy, so they test the right thing.

**What is unfinished or untested.**

- The other repairs are proposals. Nobody has tried them.
- The published reference was not read, so findings 6 and 7 and the two facts about senses rest on the files alone.
- 7 of the 22 files of version 11004 still do not parse, and nor do 7007 and 9003.
- Differences of 1e-5 to 1e-4 from OpenCASCADE were looked at for some solids, not for all. The threads of nuts and screws have no exact twin to compare with.
- Blends without a formula were compared with STEP twins only, not with a volume from a formula, except for the test of the builder.
- The form of binary files that belongs to one machine, names with special characters in a text, and periodic B-splines were not tested.
- The fuzzer was not guided by coverage.

**The next step** is to repair finding 1, then 6 and 7, and to turn the styles `ODD` and `TOLERANT` of the writer into a random test. After that the public files should be compared again, because the 268 newly read ones bring faults to light that nobody has seen on the original reader.

## How to run it

```sh
cargo run --release -p heartwood-xt --example review_round 1000 7      # STYLE=odd or tolerant for other forms
cargo run --release -p heartwood-xt --example review_growth
cargo run --release -p heartwood-xt --example review_branch
cargo run --release --no-default-features -p heartwood-xt --example review_fuzz 600 1 target
cargo run --release -p heartwood-xt --example review_sizes list.txt    # each line the path of a file
```

`review_senses`, `review_fins` and `review_tolerances` count what real files contain, and `review_look` and `review_face` show one solid or one face.

## Grade

**5 of 10.** The structure is clear, the parser is hard to hurt, the errors name node and line, and what is exact comes back exact. The mark is held down by finding 1, which turns ordinary files into wrong solids without a word, and by findings 6 and 7, which refuse more than one in five of the files that were found. All three need few lines. With these three and finding 2 repaired and tested, it would be an 8.
