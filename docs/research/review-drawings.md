# Review of drawings

December 2026. This is a review of the branch `claude/drawings`: the module `view`, its functions in C, Python and on the command line, and [note 19](19-drawings.md). Nothing in the kernel was changed. The tests are in `crates/heartwood/tests/review_drawings.rs`, each finding is one test marked `#[ignore]`, and the names in brackets below are those tests.

## In short

- **Drawings are wrong without an error, and by far more than the note says.** The note knows two in 4,638, off by millionths of a millimetre. A judge that shares no code with the kernel found 32 in 95,297 random drawings, about one in 3,000. In 30 of them whole lines are missing, false, or visible where they are hidden. Among simple bodies on a grid it is more common: a ball above the rim of a round disc, seen from above, comes out wrong or refused at three of four places on the rim.
- **Nearly all of them have a named cause**, eight in `view` and two functions in the layout of faces, `topo/chart.rs`. Small repairs of these places were tried in a copy. They bring the 32 down to 5, and the tests of the kernel that were run with them still pass.
- **A second count does not catch these faults**, because both counts ask the same functions, and a line without crossings is counted only once.
- **Plain bodies are refused near an axis.** One block in twelve is refused when the view is 5e-8 off its front, which is what a direction in single precision gives.
- **Theorem 3 holds in a stronger form, but it does not say what the note uses it for.** The proof and a counterexample are below.
- **One of the two known wrong drawings is right.** The other one has its cause in `Look::new`.

Grade: **5 of 10**. The reasons are at the end.

## How it was judged

The judge knows bodies as formulas. A line of sight meets a block, a rod, a cone, a ball or a ring in stretches, and unions and cuts of bodies are unions and cuts of stretches. What the viewer sees is the top of the first stretch. The judge asks:

1. Is each line visible or hidden as it says? It looks beside the line at three distances, to tell a sheet of the line itself from one in front.
2. Is there a visible line wherever the first height jumps, and a line of any kind wherever the number of sheets changes? It halves the distance between two places until the jump is found.
3. Is the shape where the exact curve is, and is no line drawn twice?

The judge of the builder asks `heartwood::query` for rays. Those use the same layout of faces as the drawing, so where the layout is wrong, both can be wrong together. In 46 drawings it did notice that rays and solid angles differ. The note says that these drawings were not blamed for that. They should be looked at again, because section A below shows what such a difference can mean.

The bodies have one to three parts, 60% of them with sizes and places in steps of 0.5, so that they touch and line up. A third of the views are any, a third are special, and a third are 1e-12 to 1e-3 beside a special one. The bodies are moved up to 1e6 mm, turned, mirrored and scaled by 0.03 to 300.

| Code | Cases | Drawn | Refused | Flagged by the judge |
|---|---:|---:|---:|---:|
| The branch | 105,000 | 95,297 | 308 | 36 |
| The branch with the trial repairs | 105,000 | 95,401 | 237 | 9 |

Four of the flags in both rows are not wrong drawings. In seeds 13457 and 58591 the matter in front is thinner than the tolerance, and the judge leaves it out. Seed 60520 is a panic of a boolean and 68436 a wrong body from a boolean, and both are listed below. That leaves 32 and 5.

The 5 are: the short line that becomes a circle (64440), which the trial repair does not catch, two lines that are drawn twice (97762 and 99345), 67205, for which no cause was found, and 68447. The last one is right on the branch and wrong with the repair of finding 3, so that repair is not finished: the exact search finds two changes of sign that are nothing but rounding, 2e-6 of the parameter before the end of a piece that lies on the other one, and counts them as crossings.

`HEARTWOOD_FROM=0 HEARTWOOD_COUNT=105000 cargo test --release -p heartwood --test review_drawings random -- --nocapture` repeats the first row in about ten minutes.

## Wrong drawings without an error

In the order of the damage they do. "Tried" means that the repair is in the patch at the end and that the test passes with it.

### 1. A circle through the middle of another circle, and a crossing where a circle begins

*Input:* `cylinder(WORLD, 2.5, 1)` and `sphere` with radius 1 at (0, -2.5, 3), `View::TOP`. The rim is drawn visible over 4.310 radian instead of 5.478, which is 13.694 mm. At (0, 2.5, 3) and (-2.5, 0, 3) the drawing is refused. OpenCASCADE gives 13.694384 at all four places. [`a_ball_hides_a_part_of_the_rim_below_it`, `a_ball_over_the_base_of_a_cone`]

*Causes*, both in `view/arc.rs`:

- `Arc::off`, line 615, divides by the length of a slope that is zero in the middle of a circle. The distance there is 1e15 instead of the radius. `find_root_to` then takes a first step that is so small that it believes to be done, and returns the end where it began.
- `general`, lines 992 and 1039. A whole circle has its start at 0 and its end at 2π, and the distance there is worked out twice. When a crossing lies exactly there, one value is 2.7e-16 and the other -2.7e-16, so no sign changes in between. In the other direction, a crossing at the parameter -6.7e-18 is outside of `t0..t1` and is thrown away.

*Repair, tried:* never divide by less than a quarter of the slope at the curve. Give the last value of a ring that of the first one. Bring a parameter onto the ring before asking whether it is on it. Do that only for whole circles: `near` for a half circle seen from the side gives places beyond its end that look like the end, and a first trial that moved those too made new faults.

### 2. An outline of a free-form surface that lies between two patches

*Input:* `to_nurbs(cone(WORLD, 11.55, 3.3, 8.91))`, `View::FRONT`. One of the two outlines is missing, so the picture is open on one side. Of 1,500 drawings of single free-form cones, rods, rings and balls, most of them at the origin and in special views, 54 miss a line. With bodies beside the origin it is about one in 100 for cones of 10 to 100 mm. [`a_free_form_cone_has_two_outlines`]

*Cause:* `Net::without_pole`, `view/contour.rs` line 168. It divides a factor away when the values along a side of a patch are below 1e-12 of the largest one. That is so at a pole, and also when an outline runs along the side. Dividing turns the sign on one side of the border, and then neither patch has a change of sign.

*Repair, tried:* only divide at the poles that `Free::poles` knows. 54 became 0.

### 3. A rough curve without turning points proves nothing

*Input:* the part of `torus(2, 1)` inside a ball with radius 3.5, seen 1e-7, 1e-6 or 1e-5 off the front. 1.6 mm of the border of the picture are drawn hidden. [`a_ring_inside_a_ball_from_nearly_the_front`]

*Cause:* `turns`, `view/arc.rs` line 1102. It looks for turning points on a cubic first and accepts them if the cubic is far from zero at each of them. When there are none, `all` is true for an empty list. Here the cubic is off by 0.007, the curve crosses twice, and the cubic says that it never turns. The bound `off` is also made from five samples, times two.

*Repair, tried:* ask the same of both ends. Better: accept the cubic only when `off` is smaller than its distance along the whole stretch. `general` then also has to ignore changes of sign where the distance stays below rounding, see seed 68447 above.

### 4. An outline that goes into another body at the end of a piece

*Input:* `torus(WORLD, 3.5, 1.5)` and a block from (-3, -3, 0) to (3, 3, 2), along (0, -1, 1). The part of the outline inside the block is drawn visible. [`a_ring_that_goes_into_a_block`]

*Cause:* `pierce`, `view/pierce.rs` line 62, keeps a place only if it is strictly between the ends of a piece. Pieces of a ring are cut at multiples of 45 degrees, and the outline passes the middle plane at 90 degrees. The next piece goes on with the count of the one before.

*Repair, tried:* keep places at the ends as well.

### 5. An edge that bends to and fro between two guide points

*Input:* seed 82639, a ring cut by a rod and a block. Most of an edge is drawn visible where its own face is in front of it. [`an_edge_that_bends_to_and_fro`]

*Cause:* `Look::turning`, `view/look.rs` line 268. When the directions at both ends of a stretch differ by an angle x, it takes 1.5 x for the most that they differ in between. Guide points of an intersection curve may stand up to 0.13 radian from their chord, in either sense, so a stretch can bend to one side and back with x = 0.02. Here the slope is +0.086, -0.067 and +0.107. This is a decision from samples behind a bound without a reason.

*Repair, tried:* use the middle as well. That is still a sample. A bound would be the 0.13 radian that the intersection promises, so the shortcut may only be taken when the slope is above 0.26 at both ends.

### 6. "Level within ten tolerances" is no order

*Input:* three blocks of one outline with heights of 5, 5.0000008 and 5.0000016, listed from low to high, `View::TOP`. The drawing is empty and there is no error. [`three_blocks_that_are_nearly_equal`]

*Cause:* `drawn`, `view/merge.rs` line 118. Coinciding lines are compared by height, and heights within 1e-6 count as equal and are then compared by number. The first line loses to the third, which is higher. The third loses to the second, which is level with it and has a lower number. The second loses to the first in the same way. This is what several nearly equal copies in an assembly look like.

*Repair, tried:* compare heights rounded to steps of ten tolerances. That is an order.

### 7. A line of 2e-7 mm becomes a whole circle

*Input:* seed 64440. A circle with a radius of 1.5 mm is drawn where nothing is. [`a_short_line_is_no_circle`]

*Cause:* `shape`, `view/mod.rs` line 469. The turn around the circle is brought into the range from 0 to 2π. A piece that runs backwards by rounding gets 2π. The filter in `finish`, line 421, does not take it out, because it measures in space, and the edge runs along the view here.

*Repair, not solved:* measuring the length in the picture is right, but this piece is just above two tolerances. The turn should be taken between -π and π when the ends of a short piece are close together.

### 8. Ends of an outline that only touches an edge

This is one of the two wrong drawings that the note knows, number 959 of the bench. The end lies 2.1e-6 mm past the edge, which is twenty tolerances. [`an_outline_that_touches_an_edge`]

*Cause:* two measurements of one thing. For a ring seen from the side within 1e-8, the outline is drawn as circles that belong to the angle zero. `Look::new`, line 107, takes the real angle b to find where edges turn, whenever that is above 1e-11. The outline of the real angle leaves the circle by up to (2R²rb)^(2/3) / 2R, for the radii R and r. That is 2.1e-6 mm for R = 5, r = 2 and b = 1e-9, exactly what was measured. For R = 400, r = 100 and b = 1e-8 it is 6e-4 mm.

*Repair, tried:* always tilt by 1e-11, as the comment beside `TILT` says.

**The other known one is a right drawing**, number 791. It has a half circle on the inner side of a ring, and the judge of the builder says that it is not on the body. It is. `closest_point` is wrong there, for the reason in the next section. The note says that both go "a few millionths of a millimetre past the edge". The points of this one are 0.3 mm and more "away", which should have made someone look.

### 9. Lines that pass each other at a small angle are drawn twice

Beside an axis, a circle and the one behind it cross at a small angle. For some hundredths of a millimetre they are closer than the tolerance, and both are drawn there. The comment on `draw` promises one line. `general` reports a common stretch only between places where the distance turns. The damage is small.

## Faults of the kernel that spoil drawings

They were not repaired. They are worse than those above, because every ray and every `contains` uses them.

**A. `Chart::side_by_gap`, `topo/chart.rs` line 962.** A column of a ring that meets no boundary is decided from the next boundary at a larger angle. Three things go wrong:

- *The boundary is in the column itself.* The columns count it as passed, and this function takes it as the next one, at a distance of zero. Any hole in a ring that touches a plane through the axis does this. For `torus(3, 2)` with a hole of radius 0.5 at (0.5, 3), points on top of the ring at x = 0 are "0.89 mm away" from it, and edges behind it are visible. The same happens for a block that ends in the middle of a ring, from the front. [`a_hole_that_touches_the_middle_plane_of_a_ring`, `a_block_half_way_through_a_ring`]
- *A piece of boundary has no length.* Then the direction is the sum of rounding errors. A quarter of a ring has this after 2 of 30 moves, and then `closest_point` calls half of the points beside it points on it. `audit_body` accepts the body, as it does not use this function. [`a_quarter_of_a_ring_after_a_move`]
- *A face has two edges that lie on each other, and so no area.* Booleans leave such faces (seeds 51380 and 86238). The whole ring is then taken to be in the face.

*Repair, tried:* a distance of zero is a whole turn, pieces without length are left out, and a direction below 1e-9 means "not in the face".

**B. `build`, `topo/chart.rs` line 421.** The layout of a face looks for places where a boundary turns only where the sign differs at two neighbouring guide points. A stretch that bends to and fro has two such places and shows none. One ray in 150 through `torus(2.5, 1.25)` cut by a rod is wrong, and 28 of 300 views of this body are refused. Six are wrong without an error once the faults of `view` are repaired. *Tried:* eight steps for each stretch. Then no ray of 4,000 is wrong and one view is refused. A bound would be better, as in finding 5. [`rays_through_a_ring_in_a_rod`]

**C. A wrong solid.** `torus(2.25, 1.5)` less `torus(2.25, 1.25)`, moved by 1 along the plane, has a volume of 142.7 instead of 42.78. `check` accepts it, and `audit_body` does not. [`a_ring_less_a_ring`]

**D. A panic.** A cone less a ball, cut with a rod, stops at `geom/section.rs` line 67 with "an intersection curve needs two points". [`a_cone_less_a_ball_panics`]

**E.** Another way for a layout to be wrong was seen where two loops of a ring meet in one point (seed 148983). It was not reduced.

## Theorem 3

The note says: follow a surface along a path of length L on which 0 ≤ n·w ≤ eps, in the direction where the view meets it. In the picture it moves by at most eps · L, square to the outline.

**What is true, with a full proof.** Write h = n·w, and let X be the unit vector along the part of w in the tangent plane. That part has the length √(1 - h²), so X·w = √(1 - h²). The picture of X has the length √(1 - (X·w)²) = h. So along X

1. the picture moves with a speed of exactly h, in whatever direction, and
2. the height grows with a speed of √(1 - h²).

Let R be the part of a face where 0 < h ≤ eps, and H the height of the body along the view. By 2 a path along X in R is never closed and has at most the length H / √(1 - eps²). So it leaves R, upwards and downwards. By 1 the picture of the whole path is at most eps · H / √(1 - eps²) long. ∎

So the words "square to the outline" can go, and L is not a wish but a bound that follows. *Condition:* the face is smooth inside, with one normal at each point, and H is finite.

**Over an edge between two faces.** Go on along X on the next face as long as h stays in the band there. The height goes on growing, so the bound is the same for all of the path, with the larger eps of the two faces. If h jumps out of the band at the edge, the path ends there.

- If the next face is in front, exactly one of the two has a front, so the edge itself hides and is drawn.
- If the next face turns away, the true outline is the edge. The kernel takes neither face for a front there, and the border it does draw is at the lower end of the path, not farther than the bound.

So neither the jump of up to 2e-4 radian at smooth edges nor the different eps of neighbours breaks the bound.

**What does not follow.** The note concludes that the border moves by at most a tenth of the tolerance. The theorem only says that each point of R is close to *some* end of its path. The ends can be two of the same kind, and then a line is added or lost instead of moved:

- *Added.* If the path goes from eps down and back up to eps without reaching 0, the kernel draws an outline and there is none. Example: a stair with a round below its wall and one above it, whose wall leans back by 1e-11. Every normal points to the viewer above. The kernel draws 7 mm of outline. [`the_level_draws_an_outline_where_there_is_none`, which passes, as a proof]
- *Lost.* If the path begins and ends at 0 and stays below eps, there are two true outlines and the kernel draws none. Both are at the foot of an overhang, so they are hidden except within the bound of another line.

Neither does harm. An added or lost pair encloses a strip that is thinner than the bound in the picture. The honest form of the claim is: *the picture is that of a body which differs from the given one by at most the bound.* The distance of the ends of a line along itself has no such bound. Where an outline begins on a smooth surface, the end moves by eps over the change of h along the outline, which can be anything.

**Where the numbers do not keep the promise.** The bound is a tenth of the tolerance only while eps is 0.1 · TOL / H:

- `least` is not below 1e-12. From H = 1e4 mm on the bound grows, to one tolerance at 1e5 mm and to a hundred at 1e7 mm.
- `rough` adds 8 · 2.2e-16 · far / r. For r = 1, far = 1e6 and H = 1e3 this is 18 tolerances.
- For a ring within 1e-8 of the side the angle itself takes the place of eps. That is ten tolerances for a ring of 100 mm.
- For a free-form surface the direction moves by up to 3.1 · `least`, after refusals.

The comment in `look.rs`, "a tenth of the tolerance is the most that a border may move", should name these.

## Refusals of ordinary input

| Input | Refused |
|---|---|
| Blocks of 1 to 5 mm, up to 6e-8 off the front | 162 of 2,000 |
| The same, 1e-7 to 3e-7 off | 98 of 2,000 |
| Rings of 3 to 7 mm, 1e-5 to 3e-5 off the view from the side | 132 of 2,000 |
| Free-form balls from a radius of about 40 mm on, square to the axis | nearly all |
| `torus(2.5, 1.25)` cut by a rod, any view | 28 of 300 |
| All random cases | 308 of 95,605 |

- **Blocks** [`a_block_from_nearly_the_front`]: an edge along the view is one to three tolerances long in the picture. `cut` keeps it (`arc.rs` line 147), and then `see` finds no place on it that is far enough from its ends. This is the first thing to repair, because directions that went through single precision are off by this much. Lines shorter than about ten tolerances in the picture should be left out, or drawn like the line beside them, before anything is counted.
- **Balls** [`a_free_form_ball_from_the_front`]: the outline passes the poles. Below 40 mm it works and takes 1.3 to 2.2 seconds for one ball.
- **Rings**: the inner outline has cusps very close to the end of the picture there, with the same short pieces.

OpenCASCADE draws all 300 blocks that were tried at these angles, the disc and the ball, the cone as a free-form surface and the three blocks. The note says that no line was found where OpenCASCADE is right and Heartwood is wrong. That is no longer so.

## The count that is carried from line to line

- **The second count is no second opinion.** Both use `sheets`, `Body::locate` and the same exact column. All faults of section A give the same wrong number twice. A mistake in `pierce` is not seen either when a chain begins and ends on the same side of the other body.
- **It is often missing.** A chain with one run is not checked, and when no place at the far end can be counted, nothing is said. The note says that a second ray "has to agree".
- **Taking it out is not noticed by any test** of the branch.

*Proposal:* make the second count beside the line, a few hundred tolerances away and not in a plane of the model, also for chains with one run. A few of them could ask the solid angle, which is slow but shares no code. When they differ, refuse. That would have turned most of the wrong drawings above into errors.

## SVG and DXF as a CAD user sees them

Both open without errors in a browser and in `ezdxf` 1.4.5. No commercial CAD program was at hand. Lines are where they should be, visible lines are thick and hidden ones thin and dashed in SVG, and layers have clear names. What would bother a user, in this order:

1. **Hidden lines look like visible ones in a DXF of a small or a large part.** The dashes are 2.5 mm long whatever the size. On a part of 0.6 mm each line is shorter than one dash, and on one of 30 m the gaps are too small to see. All layers have the same colour, so nothing else tells them apart. Set `$LTSCALE` from the size, and give hidden layers a colour of their own. [`dashes_of_a_dxf_file_follow_the_size`]
2. **The view from below is turned around.** `View::BOTTOM` has x to the left, so it does not line up with the front view, on the command line and in Rust. Python has its own table and x to the right. One of them has to go, and Python is right. [`the_view_from_below_lines_up_with_the_front`]
3. **Ellipses and splines are chains of points in DXF.** Every hole in a slanted view is one. It has no centre to snap to and no size to read, and a file from the example part has 44 KB. A full ellipse is not even marked as closed. The version of 1992 has no ellipse. Version 2000 has ellipses and splines, and every CAD program reads it.
4. **`$EXTMIN`, `$EXTMAX` and a view are missing**, so a program may open the file with an empty window until the user zooms. `$INSUNITS` does not belong to this version. Whether a strict reader minds was not tested.
5. **Hidden smooth edges are drawn.** Standards and other programs leave them out. The bottom of a boss shows as a grey ring that nobody wants. They should be off by default, on their own switch.
6. **There are no centre lines or centre marks.** The note lists sections, hatching and sizes as missing, but not these. A drawing of a drilled part needs them first.
7. **In SVG all lines of one kind are one path.** A user cannot pick one line in Inkscape, and a page cannot ask which edge was clicked. One path for each line, with the numbers of body and edge, costs little.
8. **There is no scale.** A part of 30 m makes a page of 35 m.

**Points are not within the tolerance.** The C header promises it for chains and files. `Shape::outline` stops at 64 points for each span of a spline and at 1e-3 radian for arcs. For a free-form part of 5 m and the default tolerance of 0.01 the chain is off by 0.053, and for one of 50 m by 0.53. The tolerance is also raised to 1e-7 of the size without a word. [`chains_of_points_keep_the_tolerance`]

`Drawing::point` runs evenly in the parameter. The outline of a ring seen from nearly the side goes around half of the tube in a ten-thousandth of it, so evenly spread points miss that half. The comment should say so.

## Promises

| Function | What it promises | Is it kept? | Others |
|---|---|---|---|
| `draw` | A right drawing or an error | No, see above | Parasolid, ACIS and OpenCASCADE state no such promise in what note 19 read |
| `draw` | Lines that coincide once | Not beside an axis, and not when nearly equal | OpenCASCADE gives each of them |
| `draw` | The best of coinciding lines stands for all | Yes, except for finding 6 | |
| `draw` | Bodies may reach into each other | Mostly, see findings 1 and 4. The curve where they meet is missing, as the comment says | A special case in the manual of Parasolid |
| `Options::tolerance` | A bound on the distance of points | Not for large free-form parts | |
| `svg`, `dxf` | Every line | Yes | Others also write sizes, hatching and centre lines |
| `hw_draw`, `hw_picture_*` | The same as Rust | Yes | |
| `draw` in Python | The same as Rust | The view from below differs | |
| `heartwood draw` | Files for any size of paper | Yes for shapes, no for dashes | |

## How the time grows

Four threads, release build, in milliseconds.

| Bodies | Lines | From above | Slanted | Front |
|---|---:|---:|---:|---:|
| Plate with 100 holes | 412 | 0.5 | 1.8 | 2.8 |
| 400 holes | 1,612 | 1.4 | 6.0 | 14 |
| 1,600 holes | 6,412 | 4.0 | 22 | 105 |
| Stack of 200 equal plates | 3,599 | 78 | 8 | |
| 800 plates | 14,399 | 2,100 | 38 | |
| 1,600 plates | 28,799 | 14,700 | 74 | |

- Slanted views grow with the number of lines, which is as good as it can be.
- **Coinciding lines grow with the square and more.** Every pair of them is a `Lap`, each line walks through the laps of all others at each cut (`drawn` in `merge.rs`), and each count does so as well (`count` in `see.rs`). A stack of 1,600 plates from above takes 15 seconds for five lines. Lines on one straight line or circle should be put into one group first, and the group walked through once.
- A free-form ball from the front takes 1.3 to 2.2 seconds, 1,000 times as long as from any other side.

## Tests

Mistakes were put into the code on purpose, one at a time, and `cargo test --lib view::` and `--test drawings` were run. Five of 15 were noticed.

| Mistake | Noticed |
|---|---|
| The farther line stands for all | yes |
| No stops where the outline of a ring goes into another body | yes |
| No cusps on free-form surfaces | yes |
| Rough turning points always accepted | yes |
| The side of the sheets ignored for rings | yes |
| **No second count at the far end** | no |
| **`count_beside` always says free** | no |
| Outline before sharp edge when they coincide | no |
| `Look::faces` compares with 0 instead of the level | no |
| No change of height along two coinciding lines | no |
| Bodies beyond 10 km allowed | no |
| **Arcs run the wrong way in DXF** | no |
| **Arcs bend the wrong way in SVG** | no |
| Smooth edges up to 0.1 radian | no |
| Points twenty times as coarse | no |

A 16th mistake, no circles for a ring seen from the side, used up all memory before a test could say anything.

Tests that are missing:

- Files by content. A test should read the SVG and the DXF back, follow each entity, and compare it with `Shape::at`. Now they are only counted.
- `DrawError::TooFar` and `DrawError::Outline`.
- Which of several coinciding lines is drawn, for each pair of kinds, and with the bodies in another order.
- The distance of points from the curve, for large and small bodies and free-form curves.
- Views at each power of ten beside an axis, for blocks and not only for random bodies.
- Bodies and lines in one plane with the axis of a ring, and circles that pass through each other's middle.
- A judge that does not ask the kernel for rays.

## Decisions of this review

- **A judge from formulas, not from OpenCASCADE.** OpenCASCADE would also have been independent, but a difference then needs a third opinion, and it cannot make thousands of bodies in a minute. It was asked only for the simplest cases.
- **Trial repairs in a copy.** The brief says not to repair. Without the trial it would not be known whether the named causes explain what was seen. The patch below is meant for reading and is not a finished repair.
- **Unexplained cases are named with their seeds** and not left out.
- **Not reviewed:** how well the free-form search does on surfaces that do not come from simple bodies, and the claims of the patents that the note mentions.

## Grade

**5 of 10.** The design is right: exact curves, one place for each question, a level instead of a list of special cases, and errors that say where. It is fast, the code can be read, and on general views it is very good. What is wrong is nearly always whether a line is visible, and hardly ever where it is.

But the kernel promises that it refuses rather than guesses, and here it guesses, with bodies as simple as a disc and a ball. The check that should prevent this asks the same function twice, and no test notices when it is gone. A plain block should never be refused.

With findings 1 to 6, the three faults in `chart.rs`, the block near an axis and a second count that is independent, this would be an 8.

## The trial repairs

They show that the causes are the right ones. They are not finished repairs: seed 68447 gets worse, and the samples in findings 5 and B should become bounds.

```diff
diff --git a/crates/heartwood/src/topo/chart.rs b/crates/heartwood/src/topo/chart.rs
index 39b8280..564a92b 100644
--- a/crates/heartwood/src/topo/chart.rs
+++ b/crates/heartwood/src/topo/chart.rs
@@ -418,7 +418,8 @@ fn build(c: Coords, sense: bool, fins: &[(Arc<EdgeGeom>, bool)]) -> Segs {
                 let mut cuts: SmallVec<[f64; 32]> = SmallVec::new();
                 g.curve.smooth_cuts(g.t0, g.t1, &mut cuts);
                 let more = match &g.curve {
-                    Curve::Section(_) => 1,
+                    // A stretch may bend to and fro.
+                    Curve::Section(_) => 8,
                     Curve::Nurbs(c) => c.degree(),
                     _ => 4usize.div_ceil(cuts.len() - 1),
                 };
@@ -962,11 +963,19 @@ impl Chart {
     fn side_by_gap(&self, a: f64) -> bool {
         let mut best: Option<(f64, f64)> = None;
         for l in &self.loops {
-            let n = l.segs.len();
+            // A piece without length says nothing about the way.
+            let segs: Vec<&Seg> = l
+                .segs
+                .iter()
+                .filter(|s| s.da.abs() > 1e-12 || angle_diff(s.b1, s.b0).abs() > 1e-9)
+                .collect();
+            let n = segs.len();
             for i in 0..n {
-                let (s, r) = (&l.segs[i], &l.segs[(i + n - 1) % n]);
+                let (s, r) = (segs[i], segs[(i + n - 1) % n]);
                 let d = s.a0 - a;
                 let d = d - (d / TAU).floor() * TAU;
+                // The columns count a boundary in the column itself as passed already.
+                let d = if d == 0.0 { TAU } else { d };
                 if best.is_none_or(|b| d < b.0) {
                     // Direction of travel here: up when the loop climbs.
                     let climb = |s: &Seg| {
@@ -977,7 +986,8 @@ impl Chart {
                 }
             }
         }
-        best.is_some_and(|(_, climb)| (climb > 0.0) == self.sense)
+        // A face whose edges lie on each other has no inside.
+        best.is_some_and(|(_, climb)| climb.abs() > 1e-9 && (climb > 0.0) == self.sense)
     }
 
     /// Where the boundary turns at a pole at the height `b`: start and way.
diff --git a/crates/heartwood/src/view/arc.rs b/crates/heartwood/src/view/arc.rs
index 9e88315..5a61188 100644
--- a/crates/heartwood/src/view/arc.rs
+++ b/crates/heartwood/src/view/arc.rs
@@ -608,11 +608,14 @@ impl Arc {
                 let out = (q - d.c).norm() - d.r;
                 if d.ccw { -out } else { out }
             }
-            Form::Round { c, inv, ccw, .. } => {
+            Form::Round { c, u, v, inv, ccw, .. } => {
                 let w = q - flat(*c);
                 let (x, y) = (inv[0].dot(w), inv[1].dot(w));
                 let g = inv[0] * x + inv[1] * y;
-                let f = 0.5 * (x * x + y * y - 1.0) / g.norm().max(1e-300);
+                // In the middle the slope is zero, and a distance is never that large.
+                let (u, v) = (flat(*u), flat(*v));
+                let least = 0.25 / (u.dot(u) + v.dot(v)).sqrt();
+                let f = 0.5 * (x * x + y * y - 1.0) / g.norm().max(least);
                 if *ccw { -f } else { f }
             }
             Form::Flat { c, dir, back, .. } => {
@@ -989,8 +992,12 @@ fn general(arcs: &[Arc], i: u32, j: u32, hides: bool, out: &mut Found) {
     cuts.extend(turning.iter().copied().filter(|t| *t > a.t0 && *t < a.t1));
     cuts.push(a.t1);
     cuts.sort_unstable_by(f64::total_cmp);
-    let values: SmallVec<[f64; 24]> =
+    let mut values: SmallVec<[f64; 24]> =
         cuts.iter().map(|t| if together { 0.0 } else { g(*t) }).collect();
+    // A ring ends where it begins, and one place has one value.
+    if a.is_round() && a.t1 - a.t0 >= TAU - 1e-9 {
+        values[cuts.len() - 1] = values[0];
+    }
     // A stretch on the other piece, as far as it is known.
     let mut run: Option<(f64, f64)> = None;
     for k in 1..cuts.len() {
@@ -1036,7 +1043,7 @@ fn general(arcs: &[Arc], i: u32, j: u32, hides: bool, out: &mut Found) {
             if a.hides() {
                 out.events.push(Event { arc: j, t: s.clamp(b.t0, b.t1), what: Meet::Stop });
             }
-        } else if s >= b.t0 && s <= b.t1 {
+        } else if let Some(s) = b.clamp(s).filter(|c| *c == s || b.is_round() && b.t1 - b.t0 >= TAU - 1e-9) {
             cross(arcs, i, j, t, s, g0 > 0.0, out);
         }
     }
@@ -1099,7 +1106,7 @@ fn turns(a: &Arc, b: &Arc, (t0, t1): (f64, f64), g: &impl Fn(f64) -> f64, out: &
     };
     let mut quick = Params::new();
     turns_near(&rough, t0, t1, 1e-6 * size, 0, &mut quick);
-    if quick.iter().all(|t| rough(*t).abs() > 4.0 * off + 1e-5 * size + 10.0 * TOL) {
+    if quick.iter().chain([&t0, &t1]).all(|t| rough(*t).abs() > 4.0 * off + 1e-5 * size + 10.0 * TOL) {
         return out.extend(quick);
     }
     turns_near(g, t0, t1, 0.01 * TOL, 0, out);
diff --git a/crates/heartwood/src/view/contour.rs b/crates/heartwood/src/view/contour.rs
index 846ee55..088e782 100644
--- a/crates/heartwood/src/view/contour.rs
+++ b/crates/heartwood/src/view/contour.rs
@@ -165,9 +165,12 @@ impl Net {
     }
     /// Takes out a factor that is zero along one side of the patch, which is there
     /// where the surface closes in a point.
-    fn without_pole(mut self, noise: f64) -> Net {
+    fn without_pole(mut self, noise: f64, pole: impl Fn(usize, bool) -> bool) -> Net {
         for axis in 0..2 {
             for high in [false, true] {
+                if !pole(axis, high) {
+                    continue;
+                }
                 for _ in 0..3 {
                     let (n, m) = (self.n, self.m);
                     let deg = if axis == 0 { n } else { m };
@@ -433,7 +436,14 @@ pub(super) fn trace(f: &Arc<Free>, w: Vec3, region: &Aabb) -> Option<Vec<FreeRim
             let net = product(&p, &frame, rational);
             // Rounding leaves something of a side that is drawn together to a point.
             let noise = 1e-12 * net.top();
-            Some(net.without_pole(noise))
+            let at = |axis: usize, high: bool| {
+                let r = if axis == 0 { p.u } else { p.v };
+                let x = if high { r.1 } else { r.0 };
+                let b = if axis == 0 { bu } else { bv };
+                let wide = b[b.len() - 1] - b[0];
+                f.poles().iter().any(|q| (!q.sideways) as usize == axis && (q.at - x).abs() < 1e-9 * wide)
+            };
+            Some(net.without_pole(noise, at))
         })
         .collect();
     let mut search = Search {
diff --git a/crates/heartwood/src/view/look.rs b/crates/heartwood/src/view/look.rs
index 432bc70..cc9d69a 100644
--- a/crates/heartwood/src/view/look.rs
+++ b/crates/heartwood/src/view/look.rs
@@ -104,7 +104,7 @@ impl Look {
                 let (up, across) = (w.dot(f.z), w.reject(f.z));
                 if up.abs() <= SIDE {
                     eps = 0.0;
-                    w = across.unit() + f.z * if up < 0.0 { up.min(-TILT) } else { up.max(TILT) };
+                    w = across.unit() + f.z * if up < 0.0 { -TILT } else { TILT };
                 } else if across.norm() <= 10.0 * SIDE {
                     w = f.z * up.signum();
                 }
@@ -265,7 +265,9 @@ impl Look {
         for c in cuts.windows(2) {
             if let Some(d) = grows {
                 let [a, b] = [c[0], c[1]].map(|t| e.curve.tangent(t));
-                let turn = 1.5 * a.angle(b) + 1e-6;
+                // The ends alone do not tell of a piece that bends to and fro.
+                let m = e.curve.tangent(0.5 * (c[0] + c[1]));
+                let turn = 1.5 * a.angle(m).max(m.angle(b)).max(a.angle(b)) + 1e-6;
                 let (x, y) = (a.dot(d), b.dot(d));
                 if x * y > 0.0 && x.abs().min(y.abs()) > turn * d.norm() {
                     out.push(c[1]);
diff --git a/crates/heartwood/src/view/merge.rs b/crates/heartwood/src/view/merge.rs
index c9c515c..1cc1f16 100644
--- a/crates/heartwood/src/view/merge.rs
+++ b/crates/heartwood/src/view/merge.rs
@@ -78,6 +78,7 @@ pub(super) fn drawn(
     }
     cuts.sort_unstable_by(f64::total_cmp);
     let mut last: Option<Option<bool>> = None;
+    let step = |z: f64| (z / (10.0 * TOL) + 0.4831).floor();
     let mut from = arc.t0;
     let ends = |t: f64| flat(arc.at(t));
     for &t in &cuts[1..] {
@@ -115,7 +116,10 @@ pub(super) fn drawn(
                     let rank = sees
                         .cmp(&sees_too)
                         .then((theirs as u8).cmp(&(me as u8)))
-                        .then(0.cmp(&l.above))
+                        .then_with(|| {
+                            let here = *here.get_or_insert_with(|| ends(mid));
+                            step(arc.at(mid).z).total_cmp(&step(o.above(here).1.z))
+                        })
                         .then(l.other.cmp(&i));
                     rank == Ordering::Less
                 });
diff --git a/crates/heartwood/src/view/mod.rs b/crates/heartwood/src/view/mod.rs
index 5aa4caa..e905594 100644
--- a/crates/heartwood/src/view/mod.rs
+++ b/crates/heartwood/src/view/mod.rs
@@ -417,8 +417,9 @@ fn finish(
     let part = &scene.parts[source.part as usize];
     // A line shorter than the tolerance is a point.
     let long = |(t0, t1, ..): &(f64, f64, bool, Kind, u32)| {
-        let [a, b, c] = [*t0, 0.5 * (t0 + t1), *t1].map(|t| source.path.eval(t));
-        a.dist(b) + b.dist(c) > TOL
+        // In the picture, not in space.
+        let [a, b, c] = [*t0, 0.5 * (t0 + t1), *t1].map(|t| flat(part.eye.to(source.path.eval(t))));
+        (a - b).norm() + (b - c).norm() > 2.0 * TOL
     };
     parts
         .into_iter()
diff --git a/crates/heartwood/src/view/pierce.rs b/crates/heartwood/src/view/pierce.rs
index e9ad967..adb542a 100644
--- a/crates/heartwood/src/view/pierce.rs
+++ b/crates/heartwood/src/view/pierce.rs
@@ -59,8 +59,9 @@ fn pierce(
     };
     let tol = TOL / other.eye.scale;
     let mut push = |t: f64| {
-        if t > arc.t0 && t < arc.t1 {
-            out.push(Event { arc: a, t, what: Meet::Stop });
+        let pad = 1e-6 * (arc.t1 - arc.t0);
+        if t > arc.t0 - pad && t < arc.t1 + pad {
+            out.push(Event { arc: a, t: t.clamp(arc.t0, arc.t1), what: Meet::Stop });
         }
     };
     match &source.path {
@@ -92,6 +93,11 @@ fn pierce(
                 let g = |t: f64| s.dist(at(t));
                 let mut turning = Params::new();
                 turning_points_of(&g, arc.t0, arc.t1, tol, &mut turning);
+                for t in [arc.t0, arc.t1] {
+                    if g(t).abs() <= tol && body.locate(f, at(t), tol) != Spot::Out {
+                        push(t);
+                    }
+                }
                 for z in zeros(g, arc.t0, arc.t1, &turning, 0.1 * tol).points() {
                     if body.locate(f, at(z.t), tol) != Spot::Out {
                         push(z.t);
```
