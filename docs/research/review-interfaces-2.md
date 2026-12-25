# Second review of the interfaces

December 2026. This is a review of the branch `kernel`, in which three branches had met: holes, choosing, patterns and images, then drawings, then repairs and fuzzing. Under review were `heartwood-capi`, `heartwood-io`, `heartwood-cli` and the Python package. Nothing in them was changed. It began at commit d8e0c5c. All findings were then tried again at 3b491c4, which has the new mesher and one test for faulty solids in all interfaces, and the text says what that changed. The tests are in [`review_two.rs`](../../crates/heartwood-capi/tests/review_two.rs) and [`test_review_two.py`](../../python/tests/test_review_two.py). A name in brackets is a test there that fails today, unless the text says otherwise. It is ignored in Rust and an expected failure in Python.

**In short.** What the interface works out is right: 143,000 random holes and 65,000 random cuts of boxes gave the volume of the formula, 30,000 meshes kept the new bound on their deviation, and eight of the ten parts have the same volume in OpenCASCADE. The faults are where the branches meet. The first merge let `heartwood convert` write a solid with a face 3 mm beside its edges. The second one repaired that, and since then `heartwood check` accepts four times the gap that it prints. A structure of the C interface grew without a new version. No boolean gives the report that its header and help promise. Some holes are not as deep as asked, without a word. Both merges left tests that fail.

## What was tried

| Attack | Amount | Result |
|---|---|---|
| Ten parts from the readme alone, with a wheel in a fresh environment | 10 | all built, below |
| Three of them in C, and three with the command line | 6 | built, but the command line cannot make the blanks |
| Holes with every head, through and blind, sizes over six decades, turned, up to 1e6 mm away, judged by formulas | 143,000 | all volumes right, no false note, no hole missed by `find_faces`, `find_face` or `find_edges` |
| Cuts of up to five boxes from up to three, some shifted by 1e-4 to 1e-1 of their size, judged by a grid of cells | 65,000 | volumes, lengths of convex and concave edges, and `find_face(facing=...)` right. About 1 in 90 left out a tool in its note (finding 4). No tool was named wrongly |
| STEP files of 40 kB that place a solid 2^30 times | 12 commands | the reader stops at 262,144 places and says so. Ten commands ended within 10 s, below |
| Spheres, cylinders, cones, rings and drilled balls as meshes, also scaled, sizes over six decades, chords from 1e-4 to 0.5 of the size, judged by formulas at five points of each triangle | 30,000 | `deviation` was always a bound, never above the chord, and every mesh was closed |
| Names with line ends, escape sequences and zeros, broken files, links, folders, private files | 20 | findings 8 and 9 |
| 14 places broken on purpose | 14 | 7 noticed, below |

## Findings

In the order of the damage they do.

### 1. A gap is accepted up to four times the limit, and `check` prints the limit

The existing test `check_has_exit_codes` in `heartwood-cli/tests/cli.rs` fails at 3b491c4.

- **Input:** a cube of 5 as a STEP file, with one plane moved by 0.02 mm. `heartwood check` says "valid within 0.01 mm" and ends with 0, and so do `info`, `convert`, `hole` and `boolean`. The limit for files is a hundredth of a millimetre, `MAX_GAP`. At d8e0c5c, `check` ended with 1.
- **Cause:** `fault_in` in `heartwood-io/src/effect.rs` compares the gap of an edge with four times the tolerance. The command line gives it `MAX_GAP`, so the limit is 0.04, and it prints the number without the factor.
- **Repair:** divide the limit by four where it is given, or drop the factor for gaps that an edge knows about. Print the number that was used.
- **What it was before:** at d8e0c5c, `convert` had no limit at all. With the plane 3 mm off it wrote STL, STEP and .hw and ended with 0. The volume was 50 and not 125, and the test `what_the_checker_refuses_is_not_written` failed. This is repaired.
- **Still open** (`a_picture_of_a_faulty_solid_ends_with_1`): `image` and `draw` never check a solid. They end with 0 and draw what the others refuse. `save` in Python and `hw_step_save` do not check either, and say nothing about a body that fails `check`.

### 2. A hole is not as deep as asked

`test_a_blind_hole_is_as_deep_as_asked`, `test_a_counterbore_in_the_air_is_noticed`, `a_counterbore_in_the_air_is_noticed`

A place of two numbers starts at the top of the box around the body. That goes wrong in two ways, both without a word.

- **Input a:** a ring with the radii 10 and 5 that stands upright and is cut flat at the height 12. Its box ends at 12.0146, so a hole with the depth 1 is 0.985 deep. The header says that the box may be larger over a piece of a ring, and the hole relies on it.
- **Input b:** a plate of 40 x 20 x 5 with a block 20 high at one end, and a hole at (30, 10) with `counterbore=(8, 3)`. The room for the head is cut into the air above the plate, and only the plain hole is left. With a `depth` of 17 the hole is 2 deep. In an assembly the command line takes the top of all solids together, so this happens to every lower part.
- **Cause:** `_body.py:399` and `main.rs:1001`, which do the same work twice.
- **Repair:** start where a ray from above meets the body first at this place. One function in the C interface could do that for both. Say something when the head of a hole removes nothing.

### 3. No boolean gives a report

`a_boolean_gives_the_report_that_the_header_promises`, `test_every_operation_gives_a_report`

- **Input:** `a.union(b, report=True)`, `subtract`, `intersect`, `hw.union(..., report=True)`, and `hw_boolean`, `hw_subtract_all`, `hw_union_all`, `hw_boolean_all` and `hw_hole` with a place for a report. All answer "this operation gives no report yet; pass NULL for it".
- **What is promised:** the start of the header describes reports for every such operation, `hw_boolean` says "ask for a report", and the help of `Report` says "Every operation that makes a body from others takes `report=True`". Only `hw_boolean_all` and `hw_hole` say that there is none. The help of `subtract` has overloads with types for it.
- **Repair:** connect the kernel's reports, or take the option out of the package and the promise out of the header until then. The sentence with `NULL` means nothing in Python.
- **Also:** the header and the help say that the tolerance in a report is "larger than usual when the usual one did not give a sound result". Since decision 5 it is only ever smaller.

### 4. A tool that did nothing is not named

`a_tool_that_misses_is_named_beside_one_with_the_same_origin`

- **Input:** a plate from z = 0 to 5, and two drills from the origin, one up and one down. The lower one misses, and nothing is said. Alone it is named. Among boxes it also happens to neighbours that share a corner or lie in one plane.
- **Cause:** `left` in `effect.rs:65` takes a tool for one that did something when the result has a new face with the same key. `key` holds the origin, the direction without its sign, and the size, so two tools with one origin have the same key. The comment at the top of the file says that there is one rare case, and this is another, common one.
- **Repair:** use the key only to skip the question when it can be told apart from all other tools, or ask `clash` for each tool whose key is not unique.
- **Two gaps beside it:** `a & [b, c]` says nothing about a `c` that contains everything, and a union never says that a body added nothing. `hw_subtract`, `hw_subtract_all` and `hw_boolean` have no notes at all, so a C program with the shorter name hears nothing.

### 5. A structure grew, and the version did not

`a_larger_structure_has_a_new_version`

- **Input:** `HwMeshView` has the new field `deviation` at its end, and `HW_ABI_VERSION` is 4 as before. A program that was built with the header of d8e0c5c gives a place for 80 bytes, and `hw_mesh_view` writes 88. The check for the version passes, and the last eight bytes land on whatever lies behind the structure.
- **Cause:** the comment at the number says that it "grows whenever a function or structure changes in a way that breaks callers", and nothing tests that.
- **Repair:** make it 5, in the header, in `lib.rs` and in `_library.py`. A test with the sizes of all structures beside the version would notice the next time.

### 5a. The check meant two things, and is repaired

`body.check()` passed a body whose edges were 0.02 mm off, and the command line called it faulty. At 3b491c4 both use one function, and `test_a_check_with_a_tolerance_means_it` passes. The readme of the package still says that "`check` and all operations allow for it", and the test `test_a_solid_that_is_less_exact_says_so` in `test_wishes.py` expects that and fails.

### 6. Names of copies are still lost

Known from the first review and still open (`test_copies_of_one_body_keep_their_names` in `test_review.py`). It is listed again because an ordinary assembly hits it: `base.translate(0, 0, 10).named("Top")` beside `base.named("Base")` comes back from STEP as "Base" and "Base". Patterns and named copies are the way that the readme teaches, so this is the usual case now. The cause is `Assembly::of_copies` in `tree.rs:94`, which gives the shared solid its first name. The solid is also in the file twice, once under each name, against the promise that equal parts are there once.

### 7. Degrees are only caught in some places

`degrees_are_refused_wherever_an_angle_is_a_turn`

- **Input:** `round_points(4, 10, start=45)`, `regular_polygon(..., tilt=30)`, `ellipse(..., tilt=30)` and `mesh(1, 30)` take the number for radians. `rotate`, `revolve`, `round_pattern` and `hole` refuse 45.
- **What stays silent anywhere:** small angles. `extrude(p, 5, draft=1)` is the usual draft of one degree and leans the walls by 57 degrees. `rotate(5)` turns by 286 degrees. The command line takes degrees.
- **Repair:** `turn` in `body.rs:317` for every angle that is a turn, and in Python a way to write degrees that cannot be missed, such as `draft_degrees=`. A draft beyond 0.8 deserves a warning.

### 8. Three writers, three ways to write a file

`a_section_goes_to_standard_output`, `an_ending_that_stands_for_another_format_is_refused`, `test_a_picture_is_saved_like_every_other_file`, `test_a_picture_leaves_a_link_and_the_file_behind_it_whole`

- `heartwood section ... -o -` makes a file with the name `-`. `draw ... -o -` is refused, and `convert` and `image` write to standard output, which the readme promises.
- `section -o cut.dxf` writes SVG into a file for DXF, and `image -o part.jpg` writes PNG. Both end with 0. `draw` writes a real DXF.
- `Picture.save` in Python writes over the old file at once, so a failure leaves half a file. Its errors are `FileNotFoundError` and not `FileError`. All others go through `heartwood_io::save`.

### 9. Files that others can read, and links

- `a_private_file_is_private_while_it_is_written`: an old file with the rights 600 is written anew as a file with 644, which gets the old rights only when it is complete. Until then everybody can read it. `beside` in `save.rs:56` should make it with 600 on Unix.
- `a_link_to_a_file_that_is_not_there_yet_stays_a_link`: such a link is replaced by the file. The comment says that a link stays a link, and that is so only when its target exists.
- `no_control_character_of_a_name_reaches_the_terminal`: `heartwood info --json` prints the control character U+009B of a name as it is. Some terminals take it for the start of a command. `quoted` in `report.rs:272` escapes only what lies below the space. All other output escapes names well.

### 10. A small file asks for much time and memory

A STEP file of 40 kB places a block 2^30 times. The reader keeps 262,144 of them, which is 1.6 million faces.

| Command | Time | Memory |
|---|---|---|
| `info`, `clash`, `distance`, `convert` to STEP and STL | below 1 s | up to 480 MB |
| `convert` to .hw, `hole`, `boolean`, `image` | 4 to 9 s | 2.5 to 3 GB |
| `section` | 15 s | 4.4 GB |
| `draw` | stopped after 40 s | 3 GB |

The commands with meshes were run again with the new mesher, and nothing changed.

- `bodies` in `main.rs` has the limit `MAX_FACES`, 4 million, which would be about 7 GB for these solids. `draw` has none.
- An image of 4096 x 4096 takes 1.2 GB for a cube, because each pixel is four pixels of 16 bytes. A strip at a time would do.
- **Repair:** a limit on the work that is given in bytes and is the same for all commands, and one for `draw` in the C interface.

### 11. The place in an error is that of another tool

`a_refusal_names_the_place_of_the_tool_that_was_refused`

- **Input:** a shaft of radius 5, a small notch at its top, and a cylinder with radius 5.0000003 that is askew by 1e-7. The kernel refuses the last one, and the message says "The bodies meet between (-0.5, -0.5, 19.5) and (0.5, 0.5, 20)", which is the notch.
- **Cause:** `tell` in `body.rs:241` takes the first tool whose box meets that of the body. The user goes looking in the wrong place. With several tools the sentence should be left out, or the refused one found by trying each.
- `hw.union` and `hw_union_all` have no place in their messages, and `a + b` has.

### 12. A path that cannot be has the length -0

`a_path_that_cannot_be_has_no_length`: `Path.through([(0, 0, 0), (1, 0, 0), (1, 1, 0)], radius=5).length` is -0.0. The header says that `hw_pipe` reports such a path, so `hw_path_length` knows and could say it. An empty path and an empty section also give -0.

### 13. Both merges left tests that fail

| Commit | Tests that fail |
|---|---|
| d8e0c5c | one of the command line, five of the Python package (`test_help` three times, `test_messages`, `test_mistakes`), and clippy for an unused import |
| 3b491c4 | `check_has_exit_codes` of the command line (finding 1), and `test_a_solid_that_is_less_exact_says_so` of the Python package (finding 5a). The others are repaired |

`tests/python.rs` skips when there is no Python, and mypy is skipped when it is not installed. So such faults can stay unseen.

## One word for two things, and two words for one

| Words | What they mean |
|---|---|
| `Drawing`, `draw`, `Picture`, `HwDraw` | A profile is a "drawing" of `HwDraw` steps. `hw_draw` makes a `Picture`. `Mesh.drawing` is a `Drawing` for graphics cards. The command line calls the picture a drawing |
| `eye`, `from`, `--from`, `view`, `direction`, `--view` | `image` takes the direction to the eye, and `draw` the direction away from it. (0, 0, 1) is the top in one and the bottom in the other. `image` has no names such as "top" |
| `facing` and `normal` | `find_face(facing=)` allows 45 degrees, `find_faces(normal=)` a hundred-thousandth, and `find_faces(facing=)` does not exist |
| `closest` | For a point inside, `Body.closest` gives the distance to the boundary, and `Group.closest` gives 0 (`test_closest_means_the_same_everywhere`) |
| Points of two numbers | `hole` puts them on the top, `at_points` at z = 0, and `translate` and `at=` refuse what `grid_points` made (`test_points_of_a_grid_fit_every_function_that_moves`) |
| `hw_subtract_all`, `hw_union_all`, `hw_boolean_all` | The same work. One pair has a place for a report, the other for notes |
| `tilt`, `start`, `angle` | All are a turn from the x axis or from the last one |
| An edge off its face | "an edge lies 0.020 mm away from its face" in Python, "an edge of this solid is up to 2.1e-2 mm away from its faces" in the shell |
| A size that is wrong | `hw_hole` says "the diameter of the hole is 0". For 1e-7 the command line says "a size of the hole is 0.00000005", which is half of what was typed |

`distance`, `clash` and `boolean` have no `--version`, and `convert` has no `--tolerance`. `hole` has both a diameter only, and no radius, which Python takes. The C++ header has types for bodies, imports and meshes, but none for groups, reports and pictures, and it lacks 77 functions of the C header, among them `hw_clash` and `hw_section`.

## Ten parts from the readme

A flange, an enclosure with a lid, a bracket, a manifold, a gear, a hinge, a pipe tee with an elbow, a heat sink, a cap and an assembly of nine bodies. All passed `check` at the first run except the assembly, which did not run. The eight that were saved have the same volume in OpenCASCADE, to 4e-10, and are valid there.

Where the readme did not help:

1. `bolt.translate(p)` for the points of `grid_points`: "`by` needs three numbers, not (15.0, 10.0)". The argument that the user wrote has no name `by`.
2. The two plates of the assembly came back with one name (finding 6).
3. The signs on `Frame.XZ`. The readme explains them, and it still takes a drawing on paper for each part. The hinge, the bracket and the manifold needed it.
4. `clashes` lists seven pairs that touch as they should, before the one that matters. There is no way to ask for overlaps alone, and the pairs are numbers without the names of the bodies.
5. The teeth of the gear are arcs through points of the involute, because a profile has no spline.
6. The cap has rings for a thread, and no part has rounded edges. That was to be expected.
7. A lid with a gap to its box needs all four corners and the radius worked out by hand.

In C the flange, the manifold and the box took 30 lines. The one trap was `printf("%s", hw_last_error())` in the same expression as the call that fails. A sentence in the header about it would help.

On the command line `hole` and `subtract` give the right manifold, a flange without a neck, and the lid. There is no command for a blank, a move or a turn, so another program has to make the first file. `hole` and `boolean` turn an assembly into a flat list, and a file with six bolts placed from one body has six bodies afterwards.

## What somebody expects to find

Compared with CadQuery, build123d and the documentation of commercial kernels, all from general knowledge of them. The order is by how often parts need it. The first two are being built.

1. Fillets and chamfers
2. Shells, offsets and draft of finished faces
3. A frame on a face, to draw or drill there: `face.frame`, or `hole` with a place on a face
4. More ways to choose: `facing` for many, longest or largest, sorted along a direction, sets of these
5. Splines, offsets in a drawing, and text
6. The volume of an overlap, or the overlap itself, from `clash`
7. A hole or an extrusion up to a face or the next face, and sizes for threads
8. Colours in bodies, STEP and images
9. Assemblies in assemblies when they are written, and reading 3MF, IGES and DXF
10. Lofts, sweeps along curves, helices
11. A box that is turned to fit, wall thickness, and silhouettes

OpenCASCADE cuts the skin of finding 11 and gives 157.079635 where 157.079633 is right. Heartwood refuses it, which is allowed.

## How the time grows

One run each on a shared machine with four cores, so only the growth counts. Times are in milliseconds, for a plate with a square grid of holes.

| Holes | Cut | Cut with idle tools | with notes | `find_face(facing)` | `tag` one face | `section` | `image` |
|---|---|---|---|---|---|---|---|
| 1,024 | 30 | 61 | 98 | 1.4 | 0.8 | 20 | 427 |
| 4,096 | 221 | 886 | 1,429 | 6.0 | 3.3 | 96 | 1,600 |
| 16,384 | 3,748 | 17,418 | 28,470 | 27 | 14 | 1,084 | 6,192 |

- **Cutting many holes into one face** takes 17 times as long for four times the holes, and cutting tools that stand inside the holes takes 20 times. That is in the kernel, in two places. In `boolean/arrange.rs`, `piece_along` (line 919) and `piece_on_both` (line 929) look for a piece among those between the same two nodes. A whole circle has no nodes, so all rims of all holes stand in one list, and each looks through all of it. In `boolean/label.rs`, `by_point` (line 321) goes through all pairs of equal faces for each fragment. The first needs a second key for closed pieces, such as their box or centre, and the second a list for each face. A count of the instructions shows 15 to 16 times as many for four times the holes in both.
- **The notes** add two thirds to that. Each question about an idle tool looks at the whole face with its holes.
- **`section`** takes 9 to 11 times as long from 4,096 to 16,384 holes. It is the same `piece_on_both`.
- **`image`** grows with the triangles, but each one costs the pixels of its box. A star with 16,000 thin rays takes 3.4 s, and its mesh 0.05 s. Going through each row from edge to edge would do. The time also grows with the size of the image, and 4096 x 4096 has 55 times as many pixels as the usual size.
- **`tag` of one face** builds the whole body again. For a plate with 1,024 holes the next version in a file then takes 47 kB, where a cut takes 3 kB. `hw_find_face` walks through all faces, also with a point.

Drawings, profiles, meshes, checks, STEP and .hw files grow with the faces.

## Tests

14 places were broken on purpose, one at a time. All tests of `heartwood-capi`, `heartwood-io`, `heartwood-cli` and of the Python package ran against each.

| Broken on purpose | Noticed |
|---|---|
| Flat faces that look the opposite way pass `normal` | yes |
| A tool that only touches is not named | yes |
| The angle of a countersink is 82 degrees when it is left out | yes |
| The rights of an old file are lost | yes |
| `hole` in the shell says nothing about a miss | yes |
| A group gives the last answer for every clearance | yes |
| `rotate` takes 90 radians | yes |
| A radius fits when it is 1 % off | no, `test_a_radius_is_compared_to_a_millionth` |
| `touching` finds faces beyond their border | no, `test_touching_stops_at_the_border` |
| Arcs in a picture turn the wrong way | no, `test_the_numbers_of_an_arc_lead_from_its_start_to_its_end` |
| Images are 20 % too narrow | no, `test_an_image_keeps_the_proportions` |
| An error names the place of any tool | no, finding 11 |
| Faces that lie back to back count as a concave edge | no, `test_faces_that_lie_back_to_back_have_no_bend` |
| The drawing of a section is 300 times too coarse | no, `the_drawing_of_a_section_is_close_to_the_circle` |

The six tests with a name are new and pass. The last one is ignored all the same, because it needs the program. The tests of the shell and of the C programs share a folder, so two runs at once from one build disturb each other. `api.c` and the tests of the package check that a report is refused, and none says that it is missing.

Three of the new tests are random with a fixed seed: 400 holes, 250 cuts of boxes and 60 meshes. The 14 places were broken at d8e0c5c.

## Decisions

- **The first finding has no new test for `check`,** because the existing one fails and shows it. The other way was to copy it.
- **The command line is tested from `heartwood-capi`,** because the brief names two files for tests. These six tests need the program to be built before with the same profile. The other way was to leave them out.
- **Design questions such as `closest` have tests as well.** Whoever decides that both meanings stay can delete the test.
- **The branch holds `kernel` at 3b491c4,** merged after the first round. The other way was to report on an old commit, when three findings had been repaired meanwhile.
- **The wheel was tried on Linux only.** OpenCASCADE was used for volumes and one refusal, and not for a comparison of times.

## Grade

**6 out of 10.** The parts themselves are good: no volume was wrong in 208,000 tries, the bound on meshes holds, the messages about mistakes are the best part of the package, and hostile names and files do little harm. What keeps the grade down is what happens between the parts. Each of the two merges changed what counts as a faulty solid and left a red test that says so. A structure grew under the same version. An option that runs through the whole interface does nothing but refuse, and holes that start at the wrong height are the kind of mistake that is found in the workshop. Findings 1 to 5 are small repairs. With them and a merge that waits for green tests it is an 8.

## What is still missing

- Windows and macOS were not tried, and no commercial kernel was run.
- The limits on memory in finding 10 have no test, because one would need gigabytes itself.
- Commands that need the program are tested only when it was built before: `cargo build --profile quick -p heartwood-cli`.
