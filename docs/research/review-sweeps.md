# Review of the sweeps

December 2026. This is a review of the branch `sweeps-preview` at commit 6af19b7: everything in `crates/heartwood/src/sweep`, and what the branch changed in `audit.rs` and `mass.rs`. Nothing in the kernel was changed. The tests are in [`review_sweeps.rs`](../../crates/heartwood/tests/review_sweeps.rs), one ignored test for each finding, and the names in brackets below are the names of these tests.

**In short.** For ordinary sizes the sweeps gave right bodies. About 7,300 random sweeps and lofts were made and judged with `check`, the audit and mostly a volume from a closed form, and none was wrong apart from the cases below. The wrong bodies are at the border. Seven checks are missing or look in the wrong place, and each lets a body through that has no thickness or runs into itself. One of these needs only a forgotten `close()`. Four faults of the kernel outside of the sweeps are now easy to reach, because sweeps make surfaces with poles, long walls and small free-form bodies.

**Repaired since.** Findings 1 to 8, the spring of 120 turns, and the first two refusals of the table below are repaired, and their tests run. A corner between a line and an arc, or between two arcs, is made if both lie in one plane. A helix now promises 3,000 turns, which take 865 MB. Two faults of the kernel are open, with four ignored tests: rays and points next to a pole, and the time for the volume of a small body far from the origin. The rest of this text describes the commit that was reviewed.

Three things known before are left out, as asked: drafted profiles with curves, the bound in `shrunk`, and the tolerance of free-form paths.

## Wrong bodies without an error

In the order of the damage. `check` passes all of them unless the text says otherwise.

### 1. A ring path that was not closed gives a body of volume zero

`a_ring_that_was_not_closed`, `a_ring_with_a_gap_below_the_tolerance`

- **Input:** a path from (10, 0, 0) with two half circles of radius 10 back to (10, 0, 0), without `close()`, and a circle of radius 1. The result has 3 faces and the volume -1.6e-30, where 197.39 is right. `check` passes it and the audit does not. One whole circle given to `curve_to` does the same. `Path::along` closes the path and gives the right body.
- **The same with a gap:** an arc of radius 10 that stops 3e-7 before its start, with a circle of radius 9. The two caps are 3e-8 apart on the inside. Here the audit passes as well.
- **Cause:** `find` in `overlap.rs:43` cuts a bend of more than half a turn into two parts. Line 63 then compares only parts with at least one other between them. The two halves are neighbours, and nobody asks whether the end of the second is at the start of the first. A path of free-form pieces does not have this fault, because `prove` compares its walls with both caps.
- **Repair:** when a bend turns by more than half a turn, compare the planes at its two ends: the way between the caps at the inner side, (2π - angle) times the least distance from the axis, has to be more than `TOL`. For a path that ends within `TOL` of its start, either refuse it with a message that names `close()`, or close it as `Path::along` does.

### 2. `extrude_surface` pushes a surface through itself

`a_spiral_ramp_pushed_into_its_next_turn`

- **Input:** a ruled ramp between two helices of radius 1 and 3, pitch 2 and 1.6 turns, pushed up by 3. The solid winds twice around the points where the slab of one turn reaches the next. The audit finds it, `check` does not.
- **Cause:** `patch.rs:29` asks `faces_one_way`, which shows that no point of the surface folds over. It says nothing about two places of the surface that lie above each other. The comment promises only that "the motion leaves it everywhere on one side", but no caller will read this as a warning.
- **Repair:** the proof in `apart` fits here. The slab is a patch with the degree 1 in the direction of the motion. Until then, a refusal when the surface seen along `by` covers itself is enough, and that is a question about pairs of cells whose boxes overlap when they are pressed flat.

### 3. A turn asks for thickness only at corners

`a_ring_turned_by_next_to_nothing`, `a_belly_next_to_the_axis`

- **Input:** a circle at (3, 0) with radius 1, turned by 1e-9, by 1e-8, or by 2π - 1e-8. All are made. The second case is an arc from (10, 3) over (1, 0) to (10, -3), turned by 2π - 5e-8. Its corners have a gap of 5e-7 and its belly one of 5e-8. The audit passes all of them.
- **Cause:** `partial` in `revolve.rs:146` looks at `s.a.x` only, and line 147 leaves out rings.
- **Repair:** two numbers from `farthest` replace the corners. For a small turn the thickness of a segment is its largest distance from the axis times the angle. For a turn that is almost whole, the gap is its smallest distance times what is missing, except for a segment that ends on the axis.

### 4. Nothing asks whether the last section is still a profile

`a_profile_that_shrinks_to_less_than_the_tolerance`

- **Input:** a square with sides of 2, along a line of length 10 or along a spline, with `scale` 1e-8 or 1e-12. The last face has edges of 2e-8 or 2e-12. Along a line `check` and the audit pass both. Along a spline the audit finds the second one.
- **Cause:** `PipeOptions::check` in `pipe.rs:128` accepts every positive scale, and `Stop::new` scales segments that were checked at size one. Contacts between them, such as a slit of 1e-3 at a scale of 1e-5, are not looked at either.
- **Repair:** run `contact::check` and the test for lengths on the profile at its smallest size. One call is enough, because the size changes evenly.

### 5. Three sweeps do not ask how thick the body is

`slabs_of_no_thickness`

| Sweep | Input that is accepted | Place |
|---|---|---|
| `Loft`, two sections | two squares 5e-8 apart, also 1e-12 | `loft.rs:250` compares with `1e-9` times `TOL` |
| `pipe_with`, `Turning::Fixed` | a line to (1, 0, 5e-8), so 5e-8 high | `pipe.rs:102` and `leads` test the angle and not the height |
| `coil` | 1e-9 turns, 1.9e-8 thick | `coil.rs:71` asks for more than zero turns |

`extrude` refuses the same bodies with `Flat`. A smooth loft with a third section refuses the first input as well.

**Repair:** one function that all sweeps call, which asks that the body leaves the plane of its first section by more than `TOL`. For a coil the way of the slowest point across the plane serves.

### 6. A slanted extrusion can bring walls together

`a_slant_that_brings_walls_together`

- **Input:** a strip of 0.01 by 1, pushed along (1000, 0, 0.001). Its two long walls are 1e-8 apart. `extrude_between`, `extrude_symmetric` and straight extrusions are not affected.
- **Cause:** `between` in `extrude.rs:36` tests the rise only. The profile was checked in its own plane, and across a slanted direction it is narrower by the sine of the angle.
- **Repair:** press the profile flat along `v` and run `contact::check` on that. It is only needed when the sine times the smallest gap can be below `TOL`, which a cheap bound decides.

### 7. Short lines on a curve drift away from the drawing

`joined_lines_drift_away`

- **Input:** 4,000 lines of 1e-6 on a circle of radius 2. They become one line, and a corner in the middle is 1e-6 off, ten times `TOL`. On a path the same join also turns its start by 1e-3, and `pipe` then refuses the profile that `start_frame` was made for.
- **Cause:** `joined` in `profile.rs:615` and in `path.rs:522` tests only the corner that goes away now, against a chord that has already swallowed the others. With n lines the drift is n/4 times the bound of 1e-9.
- **Repair:** remember for each joined line how far the corners in it are off, and add that to the test. A band of directions from the first point does the same without a sum.

### 8. `extrude` and `revolve` go beyond `REACH`

`bodies_beyond_reach`

An extrusion by 1e12 is made, and one by 1e300 has a volume that is not a number. Of 1,500 random extrusions 19 reached beyond 1e7, and none was refused. Paths, helices and lofts test the reach of their input. **Repair:** one test of the finished box for all sweeps, with an error of its own.

## Faults of the kernel that sweeps bring out

These places are not in the sweeps, and the branch did not change them.

### A ray loses a hit next to a pole

`rays_next_to_a_tip`, `points_next_to_a_tip`, `an_audit_of_a_dome`

- **Input:** a spline turned about an axis on which it ends, or a smooth loft from a circle to a point. Both are ordinary shapes, a nose cone and a dome.
- **What goes wrong:**
  - `ray` gives one hit in place of two. Of 2,000 rays that pass 0.1 below the tip of a body 10 high, 1,247 were wrong on the nose and 863 on the dome. At a distance of 0.5 it was 86 and 63.
  - `contains_many` counts points outside as inside: 58 of 1,632 points beside the tip of the nose.
  - `contains` is right on a new body and wrong after some calls. Then it has built its cells, and the cells have the wrong side. So **the answer depends on what was asked before**.
  - The audit calls a sound dome wrong.
- **Cause:** `crossing` in `intersect/pierce.rs:167`. After three steps of Newton's method outside of the cell it answers `Meet::Not`. The comment says that such a place "is not going to come back". Near a pole one derivative goes to zero, the steps along it become very long, and the clamped steps do come back. This is a decision from samples.
- **Repair:** answer `Unclear` there. That was tried: at 0.1 below the tip all rays were right, and at 0.01 the errors fell from 1,496 and 1,481 to 7 and 13 of 2,000. At 0.001 there were still 215 and 1,093, so cells at a pole need a proof of their own, or the pole has to be handled as a point.
- **What was not affected:** 300 pairs of cuts by blocks with an edge just below the tips. 299 had the right volumes, and one was refused.

### Long smooth walls count as creased

`a_spring_of_120_turns`

- **Input:** a spring with 120 turns, radius 10, pitch 2, wire 0.5. It is refused with "the surface has a crease". With 110 turns it works. Radius 100 and radius 3 end at the same number of turns. A pipe along a spline with 200 bends is made and one with 400 bends is not. [`Helix::MOST_TURNS`](../../crates/heartwood/src/sweep/coil.rs) promises 10,000 turns.
- **Cause:** `check_smooth` in `geom/free.rs:747` compares the normals 1e-9 of the whole length before and after a joint. When curvature times length is above about 700, the wall bends by more than the bound of 1.4e-6 between these two places. A helix with a small pitch reaches 700 after 111 turns. Note 11 names this fault in general.
- **Repair:** the determinant of note 11, at the joint itself. For now the step can be a fraction of the piece beside the joint and not of the whole wall.

### The volume of a small free-form body far from the origin takes seconds

`a_volume_far_from_the_origin`

| Size of the coil | At the origin | 1e4 away | 1e5 away |
|---|---|---|---|
| 10 | 3 ms | 3 ms | 37 ms |
| 1 | 2 ms | 12 ms | 38 ms |
| 0.1 | 2 ms | 667 ms | 4,460 ms |

The longest was 47 s, in the random coils. The volume is right in all cases. **Cause:** `integrate_edge` in `mass.rs:668` knows the rounding of section curves and takes 0 for `Curve::Nurbs`. So it cuts pieces in half to get below the rounding of the points. **Repair:** for a free-form curve, use a few units of rounding of its largest coordinate.

### In the audit

The change of the branch, `open_way`, picks the best of five directions from 25 samples on each edge. That is a choice of where to look and no decision, so it does no harm as long as the crossings of the string are found.

## Refusals of ordinary inputs

| Input | Answer | OCCT 8.0.1 |
|---|---|---|
| A line, an arc given with six digits after the point, a line (`an_arc_with_six_digits`) | `Kink` | made, right volume |
| `Path::rounded` far from the origin (`rounded_paths_far_from_the_origin`): 8 of 60 at 5e6, and 1 of 60 at 1e6 in another run | `Kink` | not run |
| A path that leaves the profile at a slant | `NotSquare` | made |
| A line that meets an arc at an angle | `Kink` | made, but not valid by its own check |
| A path with a corner, together with a scale or a twist | `Kink` | not run |
| A loft from one circle to another in the same plane, with directions at both ends | `EdgeOn` | cannot be asked for |
| A spring of more than about 110 turns | crease | "valid", with a third of the volume |

- **`Kink` is the one to repair first.** `pipe.rs:253` asks that two directions agree to 1e-9. That is a hundredth of `TOL` at a distance of 1 mm, and no drawing or STEP file with six or seven digits keeps it. `SMOOTH` in `spline.rs` takes directions as equal up to 5e-7, and says that faces do about the same. Between 1e-9 and that value, the walls would have a step of `reach` times the angle, so either the arc has to be moved to be tangent, by less than `TOL`, or the two sections have to share a mitred cut.
- **OCCT and springs.** Its volume for 50 turns was also low, 1,453 for 2,469. The reason was not looked for, so this says little about OCCT and only that it does not refuse.
- **What works:** lofts from rounded rectangles to circles, triangles to hexagons, elbows, tubes, tents, wings, flat spirals, threads of 20 turns, springs that go on in a line, and mitred frames that are not flat were all made and passed `check` and the audit.

## What each function promises

What a user reads, compared with what commercial kernels offer. The right column rests on the public texts in [note 01](01-commercial-kernels.md) and [note 05](05-blends-offsets-sweeps.md) and on general knowledge of these kernels, and was not tried.

| Function | Promise | Kept? | Commercial kernels |
|---|---|---|---|
| `Profile::build` | A drawing whose segments keep `TOL` from each other | Yes, but for drift (7) | The same, and most repair small gaps |
| `extrude`, `extrude_between`, `extrude_symmetric` | A prism | Findings 6 and 8 | Also up to a face |
| `extrude_drafted` | A prism with leaning walls, or a refusal before a wall is used up | Straight sides yes, 1,500 of 1,500 | Also with curves, and walls may vanish |
| `extrude_surface` | A slab | Finding 2 | The same, with a check that can be left out |
| `revolve` | A turned body that may touch the axis | Finding 3 | The same |
| `pipe`, `pipe_with` | An exact sweep within the tolerance that does not meet itself | Findings 1, 4 and 5 | Also corners between any two pieces, rails, a law for the scale |
| `coil` | An exact sweep along a helix | Finding 5, 110 turns | The same, often with a changing pitch |
| `Loft` | Walls through all sections that keep `TOL` from each other | Finding 5 | Also rails, and curvature at the ends |

The errors `Contact` of a loft, a pipe and a profile have two meanings. `apart.rs` gives up after `most` cells and `clash.rs` after `PAIRS` pairs, and both then report a contact. The text says "runs into itself". A user cannot tell a real contact from a search that ended, and should be able to.

## How the time grows

Times of the `quick` profile, in milliseconds, on a virtual machine with 4 cores. The exponent is that of the last doubling.

| Case | Small | Large | Exponent |
|---|---|---|---|
| Pipe with sharp corners | 100: 0.20 | 1,600: 37 to 56 | 2.0 to 2.3 |
| Pipe with round corners | 100: 0.9 to 1.3 | 800: 53 to 94 | 2.0 to 2.2 |
| Pipe along a spline, points | 25: 13 | 100: 71 | 1.2 |
| Flat spiral, turns | 6: 2.8 | 100: 304 | 1.7 |
| Spring, turns | 6: 1.0 | 100: 43 | 1.8 |
| Spring with little room, turns | 6: 1.1 | 100: 37 | 1.6 |
| Extrusion, corners | 1,000: 1.2 | 16,000: 93 | 1.1 |
| Closed spline as a profile, points | 100: 0.33 | 1,600: 13 | 1.4 |
| Curved segments in a profile | 50: 0.19 | 400: 3.8 | 1.3 |
| Ruled loft, corners | 50: 0.26 | 800: 6.4 | 1.3 |
| Loft between different numbers of corners | 50: 0.68 | 400: 8.1 | 1.3 |
| Smooth loft, sections | 4: 0.08 | 128: 2.4 | 1.0 |
| Twisted gear, teeth | 10: 0.62 | 80: 4.0 | 1.1 |

Two things grow faster than they have to.

1. **`find` in `overlap.rs:62`** compares every part with every other one. A pipe with 10,000 corners would take about 2 s. The box tree that `contact::check` uses fits here.
2. **`unsettled` in `onward.rs`** sorts the stretches along the longest axis only. In a flat spiral, all turns overlap along that axis, and so do the turns of a spring that is wider than it is high. A box tree helps here as well.

`assign` in `align.rs` tries every start for up to 64 corners, and 16 beyond that. In the sizes above that did not show.

## Tests that are missing

**Sixteen faults put in on purpose.** One line was changed at a time, and then the tests of `sweep::` and the files `sweeps.rs` and `pipes.rs` were run. The tests with "booleans", "cut" or "combined" in their names were left out, because the whole suite takes more than five minutes for each fault on this machine. So "no" means that none of the others noticed. The last column is for the new file.

| Place | Change | Noticed | By the new tests |
|---|---|---|---|
| `pipe.rs`, `advance` | a bend may reach 0.001 across its axis | yes | |
| `onward.rs`, `unsettled` | hulls may overlap by 0.01 | yes | |
| `overlap.rs`, `find` | bends of more than half a turn stay whole | yes | |
| `revolve.rs`, `thin` | the gap of an almost whole turn is not tested | yes | |
| `tube.rs`, `prove` | walls are not compared with the caps | **no** | yes |
| `overlap.rs`, `enters` | what is too close to tell counts as clear | **no** | yes |
| `grid.rs`, `one_surface` | cylinders beside each other are one face | **no** | yes |
| `path.rs`, `joined` | bends about different axes are one bend | **no** | yes |
| `onward.rs`, `unsettled` | the lean of the normals is left out | **no** | no |
| `apart.rs`, `ahead` | the part for uneven weights is left out | **no** | no |
| `apart.rs`, `beyond` | a cap may be at 0.3 of the needed distance | **no** | no |
| `motion.rs`, `piece` | the turn about the path is not bounded | **no** | no |
| `clash.rs`, `meet` | a search that is given up counts as clear | **no** | no |
| `extrude.rs`, `shrunk` | holes may leave their outline | **no** | no |
| `strip.rs`, `evened` | a ring may have an uneven seam | **no** | no |
| `loft.rs`, `smooth` | weights may become negative | **no** | no |

So 4 of 16 were noticed, and 8 with the new file. Some of the other 8 may be covered by a second test that finds the same fault, and then the line is not needed or a comment should say so. For `ahead`, `beyond`, `unsettled` and `piece` a test on the function itself is the right one: draw random patches, sample both, and compare "clear" with the least distance. The line about the turn needs a pipe whose error is only in the turn, seen in the middle and not at the end.

**Promises without a test:**

- the thickness of anything but a corner (findings 3 to 6)
- a path that ends where it began and is not closed
- the last section of a pipe with a scale, as a profile
- more than 25 turns of a helix, although 10,000 are promised
- the place of the last section of a twisted pipe, which no volume can see. A test for that is in the new file. In 150 pipes, against 20,000 double reflections, the corners agreed to 2e-14.
- rays and points next to a pole

**Tests that pass with a wrong function.** Volumes of pipes are blind to the frame, as note 12 proves. `check` tells nothing about thickness, and the audit takes too few points to meet a thin part. So a random test of thickness or contact needs a judge for distances. The one for mitred pipes in the new file has one, and the one for coils compares points of the walls.

## What was tried without a finding

| Tried | Number | Judge | Wrong |
|---|---|---|---|
| Coils in any plane, widening, left-handed, sizes 0.03 to 1e3 | 133 made, 27 refused | volume from the flow of the centroid, 30 points on the walls of each | 0 |
| Turns, sizes 0.01 to 1e5, gaps to the axis from 1e-6 to 1e3 sizes | 1,435 made, 65 refused | Pappus | 0, see below |
| Extrusions, sizes 1e-3 to 1e5, slanted, up to 1e6 away | 1,500 | area times height | only finding 8 |
| Drafts of polygons, inwards and outwards | 1,500 | the area formula of note 12 | 0 |
| Ruled and smooth lofts, 2 to 4 sections, back and forth | 1,000 | volume of bilinear walls, order of the sections | 0 |
| Pipes with sharp corners | 1,378 made, 122 refused | volume, distances between the lines | 0 wrong, none refused without need |
| Pipes along rounded and free paths, up to 5e6 away | 289 made, 11 refused | area times length | 0 |
| Thin tubes that come back through a cap with an elliptic notch | 625 | the crossing itself | 0, all refused |

In the turns, 37 volumes were off by more than the first bound of the test. The largest difference was 0.11 of `TOL` times the area of the body, so all of them are within the tolerance. The printed ones were corners within `TOL` of the axis, which are put on it, or angles below 1e-4 far from the origin.

**A weak place that could not be reached.** `closest` in `contact.rs:185` gives an end of an ellipse arc when the closest point of the whole ellipse is not on the arc. On the inner side of an ellipse that is not the closest point of the arc: for the lower half of an ellipse of 5 by 1 and the point (0, 0.01), it gives (-5, 0), and (0, -1) is right. The distance is then too large, and `beyond` and `enters` take too large a distance as proof of "clear". The 625 tubes were an attempt to use this. They were refused, because a wall was met as well. A trial inside the module confirmed the answer of `closest`, up to which of the two ends it takes. It should be repaired before something else calls it.

## Grade

**7 of 10.** The core is sound. Bounds decide whether walls meet, the exact cases are exact, and a judge that shares no code found nothing wrong at ordinary sizes. Three things cost points. A forgotten `close()` gives a body without a volume. Whether a body has any thickness is asked in some sweeps, in some places, and in different ways. And parts of the proof against contact have no test that would notice if they were gone. The faults of the kernel are not counted, but the ray near a pole should be repaired before turned splines and lofts to a point are released.
