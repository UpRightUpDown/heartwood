# Review of the interfaces

December 2026. This is a review of the branch `interfaces-repair` at commit 9197752, which already holds `kernel`: the crates `heartwood-step`, `heartwood-io`, `heartwood-capi` and `heartwood-cli`, and the Python package. Nothing in them was changed. The tests are in [`review_step.rs`](../../crates/heartwood-step/tests/review_step.rs), [`review_capi.rs`](../../crates/heartwood-capi/tests/review_capi.rs) and [`test_review.py`](../../python/tests/test_review.py). Each finding with a name in brackets has a test there that fails today. It is ignored in Rust and an expected failure in Python.

**In short.** What Heartwood writes, Heartwood reads back: 3,037 random bodies came back with their volume and their number of faces. The C interface held against threads, stale handles and wrong sizes. The weak side is the reading of files that other programs wrote or that contradict themselves. Of 332 public files, 18 came back with parts that are there twice, and one with a negative volume. A face whose normal is wrong comes through without a word. In Python, a pickled body can turn into another body. All of these pass `check`, and most come without a warning.

Left out, as asked: splines taken for lines or circles, edges slightly off their faces, tori that fold over their axis, and the handles of shared solids.

## What was tried

| Attack | Amount | Result |
|---|---|---|
| Random booleans of up to four primitives, sizes 1e-3 to 2e4 mm, three in ten of them moved by up to 1e5 mm, four units, written and read | 3,037 bodies | all face counts right in Heartwood, and all volumes within 1e-9 of their size or 3e-6 mm over the area; two faces got no seam |
| The same files in OpenCASCADE 8.0.1 | 3,037 files | 6 invalid, see findings 7 and 13 |
| Four shapes with a closed form, sizes over eight decades, up to 1e6 mm away | 400 | right |
| Special contacts: common edges and corners, tangent holes, touching balls, thin walls, nested hollows | 25 | right, also in OpenCASCADE |
| Public STEP files from GitHub, at most three for each repository, all below 400 kB because the search finds no larger ones | 332 | below |
| Files with one or two instances changed at random | about 197,000 | no panic, no hang, and about 3 in 100 gave a wrong solid without a warning |
| Calls of the C interface from eight threads that free each other's handles | about 120,000 | only the errors that the header promises |

The public files were compared with OpenCASCADE by number of solids, volume and box. In 245 everything agrees. 15 hold no solid for either. In 19 the volume differs (findings 1 and 3). In 6 Heartwood has fewer solids. In 20 the check or the audit of a solid fails, mostly because of edges off their faces. In 22 the boxes differ, partly because of finding 11. In 5 OpenCASCADE found no shape. No file made either reader panic or took longer than 45 seconds.

## Findings

In the order of the damage they do.

### 1. A solid that a feature of its part lists as well is there twice

`a_solid_listed_for_a_feature_of_its_part_is_there_once`

- **Input:** a cube, and a `SHAPE_REPRESENTATION` with the same solid that belongs to a `SHAPE_ASPECT` of the part. Two cubes come back in one place, without a warning. Creo and CATIA write this. It happened in 18 of the 332 files, and in each of them the number of solids too many is the number that features list. Examples are `dblanding/cadviewer`, `step/as1_pe_203.stp` (23 solids instead of 18) and `BetzDrive/bldc-controller-hardware`, `3d_models/PWP0016G.stp` (21 instead of 18).
- **What follows:** twice the volume and mass, a clash of a part with itself, and in assemblies a second copy at the origin of the part.
- **Cause:** `Reader::run` in `assembly.rs` makes a part of every representation that nothing places. `definition` (line 704) returns the feature behind the property and does not say that it is no product.
- **Repair:** when the property belongs to something that is no `PRODUCT_DEFINITION`, its representation holds no part. Its solids are read only if no other representation has them, and then with a warning.

### 2. A face with its normal against its loops comes back inside out

`a_normal_that_contradicts_the_loops_is_noticed`, `a_ring_against_its_circle_is_noticed`, `test_a_face_that_is_inside_out_is_noticed`

- **Input:** a block of 10 x 20 x 30 with `.F.` instead of `.T.` in one `ADVANCED_FACE`. For five of the six faces the block comes back without a warning, `check` passes it, and the volume is 6000. The audit says that the area of the face is -200, and a ray that enters there is told that it leaves. For the sixth face the solid is left out, so the answer depends on which face comes first. The same happens when the direction of a plane is turned, and when the `same_sense` of a closed `EDGE_CURVE` is turned: a cone with radii 2 and 1 and height 3 then has the volume 28.3 instead of 22.0.
- **In the wild:** 18 of the 87 faces in `Gtrx0/Medusa`, `3D/TO-253AA.stp`.
- **Cause:** `backward` in `solid.rs:816` asks one face for the whole shell and trusts it when its area is positive. Its reason is that neighbours use an edge in opposite directions. That proves that the loops agree with each other, and says nothing about the normals of the other faces.
- **Repair:** ask `told_area` for every simple face. Where the loops agree with the neighbours and only the normal does not, turn the normal and say so. In `judge`, refuse a solid with a face of negative area. The areas come from the same integrals as the volume, which is worked out there anyway.

### 3. A solid with a free-form face may have a negative volume

`a_free_form_solid_with_a_negative_volume_is_noticed`

- **Input:** the cut torus of the test bodies as NURBS, with the normals of two faces turned. The volume is negative and there is no warning.
- **In the wild:** `tolgaozuygur/omnitrix`, `3d/pipe.STEP`. Its cone with a half angle of 1.8e-7 gets an area of 348,356 mm2 instead of 1,438, and the solid a volume of -2,430,307 mm3 instead of 8,705. The only warning is that an edge is up to 5.5e-3 mm off. The edges of that face leave gaps of about 1e-3 mm at its corners. That these gaps mislead the layout of the face is a guess that was not followed further.
- **Cause:** `judge` in `solid.rs:882` leaves the volume out as soon as one face is free-form, because it "takes longer than reading them".
- **Repair:** the sign of the volume needs few digits. A coarse integral, or the signed area of each face against the area that its box allows, finds both cases.

### 4. A pickled body is another body in another process

`test_a_pickle_is_not_another_body_in_another_process`

- **Input:** `pickle.dumps(hw.block(5, 5, 5))`, read in another process that has made blocks of its own. The volume there was 9 instead of 125. `multiprocessing` and `joblib` pickle their arguments, so this is the usual way to use several cores from Python.
- **Cause:** `Object` in `_library.py:501` has slots and no `__reduce__`, so Python stores the number of the handle.
- **Repair:** give `Body` a `__reduce__` that goes through the format of Heartwood, which keeps every bit, and let all other objects raise a `TypeError`.

### 5. Two threads that use one import lose its bodies

`test_threads_share_an_import`

- **Input:** six threads that call `file.bodies[0].translate(...)`. After some ten calls one of them fails with "the body is null".
- **Cause:** `_Bodies` in `_files.py` keeps bodies in a `WeakValueDictionary`. Python runs `__del__` before it clears weak references, and `hw_free` lets other threads run. Another thread then takes the body out of the dictionary after its handle is gone.
- **Repair:** put a lock around the dictionary and make a new body when the one found has no handle, or release handles with `weakref.finalize`.

`test_a_copy_does_not_take_the_original_with_it` is a relative of both: `copy.copy` of a mesh or an import makes two objects with one handle, and the first one that goes frees it for the other. Only `Body` has a `__copy__`.

### 6. Parts in the wrong place, without a warning

`all_representations_of_a_part_go_where_the_part_goes`, `a_part_without_a_place_is_named`

- **Input:** a part with two representations, each tied to it by a `SHAPE_DEFINITION_REPRESENTATION`. The one with the solid is the second. The assembly moves the part by 100 mm, and the solid stays at the origin. OpenCASCADE moves it.
- **Cause:** `by_product.entry(id).or_insert(i)` in `assembly.rs:336` keeps the first representation of a product and forgets the others.
- **Repair:** join the representations of one product definition, as `run` already does for those with a relationship.
- **Second input:** an assembly whose `NEXT_ASSEMBLY_USAGE_OCCURRENCE` has no `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`. The part is left where it was drawn. `copy` (line 716) checks that the part exists and does not notice that it has no place. The reader has a sentence for this already ("the parts under it are left where they were drawn") and should say it here.

### 7. The seam of a ball touches the hole beside it

`a_seam_keeps_away_from_holes`

- **Input:** a ball of radius 10 minus a cylinder of radius 5 whose axis is at (14, 0). The seam from pole to pole touches the rim of the notch, and OpenCASCADE calls the face invalid because its wires cross. Of 2,124 balls cut from the side by a cylinder with round numbers, 103 came out like this. Heartwood reads the file without trouble, because it takes the seam away.
- **Cause:** `candidates` in `seams.rs` proposes the angle at which a ring starts (line 849), and the kernel starts this ring exactly at its outermost point. `stops` (line 902) should then notice the contact. For an intersection curve, `section_hits` looks for changes of sign only, so a line that touches is a line that misses. `free_stops` does return `None` for a line that touches, and its comment says so.
- **Repair:** in `section_hits`, report a turning point closer to the plane than `SAME`, and let `stops` return `None` for it.

### 8. Hollows and shells that do not fit are accepted

`a_hollow_that_sticks_out_is_noticed`, `what_is_listed_twice_counts_once`, `nested_shells_of_a_surface_model_are_noticed`

- **Input a:** a cube of 4 with a round hollow of radius 1, whose centre is moved to a height of 0.5, so that the hollow sticks out. The volume is as if it did not, and nothing is said. `has_material` in `shells.rs:203` looks at one point behind the hollow. This is a decision from one sample.
- **Input b:** the same hollow twice in a `BREP_WITH_VOIDS`. Its volume is taken away twice. A shell with one ball face twice counts the ball twice.
- **Input c:** a cube of 10 with a hollow of radius 3 as a `SHELL_BASED_SURFACE_MODEL`, where both shells point outwards. The volume is 1113 instead of 887. The code says that such a model does not tell which shells are hollows, and then hands it out.
- **Repair:** refuse instances that are listed twice in one list. For hollows, ask whether the two shells meet. The kernel has the distance between bodies for that. For surface models with shells in each other, `lumps` already finds which shell lies in which, so the reader can turn the inner one or refuse.

### 9. The command line converts what the checker refuses, without a word

- **Input:** a cube of 5 with one plane 3 mm away from its edges. `heartwood convert` writes a STEP file and an STL and ends with 0. The volume is 150 instead of 125. `boolean`, `distance`, `clash` and `section` read files with the same function. A cylinder without ends is converted too, to an STL with no triangles. `info` prints a volume and ends with 0, also when it prints `valid no`.
- **Cause:** `Input::read` in `main.rs:322` asks for no check of a STEP file, because "the commands that need it check the solids themselves". Only `check` and `info` do.
- **Also:** the reader itself hands out solids that the documentation says it leaves out: "a solid with an edge that is further off than a hundredth of a millimetre is left out". That is so for free-form faces only, because `settle_edges` in `solid.rs` returns early when there are none (`edges_far_from_a_plane_are_refused`, `a_face_without_an_end_is_no_solid`). With `check` there is a warning, without it there is none.
- **Repair:** let `convert` and the others check, and end with 1. In the reader, leave out what is further off than `MAX_GAP` on every surface.

### 10. Names and tolerances that get lost

- `copies_of_one_body_keep_their_names`: two copies of one body with the names "left" and "right" come back as "left" and "left". `of_copies` in `tree.rs:94` gives the shared solid the first name, and `Assembly::name` prefers that of the solid. A solid that several named parts share should have no name.
- `a_vertex_beside_its_edges_counts_for_the_tolerance`: a corner 0.005 mm beside its three edges is accepted, and `Import::tolerances` says 0. The number covers edges and faces only. The gap of the vertices belongs to it.

### 11. The box of a part of a ring is too wide

`the_box_around_a_part_of_a_ring_is_tight`

- **Input:** half of the inner side of a torus with radii 11 and 2. The body ends at x = 9.5 and the box at x = 13. In the public file `antevens/boatcontrol`, `1140-220k-rc.stp`, it is 95 mm wide where the part has 38.
- **Cause:** `face_bbox` of the kernel. The header calls `hw_bounds` "the smallest box around a body". Either the box or the sentence has to change.

### 12. Two results in one place

`two_results_in_one_place_are_refused`: `hw_split` with the same place for `below` and `above` returns `HW_OK` and leaves an object that nobody can free. Compare the two pointers in `relate.rs:291`.

### 13. Faces that need a crooked seam

Two of 3,037 random bodies have a face on a torus whose holes together cross every circle round the axis or round the tube. No straight seam is left, the face is written without one, and OpenCASCADE rejects it. The writer says so in a message. Of the four other files that OpenCASCADE rejects, one is finding 7. One has a ball face that reaches round its axis by more than a full turn, so that it crosses its own seam. That one was not reduced, and the last two were not looked at further.

## Ordinary inputs that are refused

| Input | Heartwood | OpenCASCADE |
|---|---|---|
| Short entity names (`MNSLBR`, `ADVFC`), which Part 21 allows. 2 of 332 files | "the file holds no solids", which is misleading (`short_names_are_understood_or_named`) | reads them |
| `COMPOSITE_CURVE` under an edge | leaves the solid out | loses the solid as well, and keeps faces |
| `FACE` with only a `POLY_LOOP`, without a plane | leaves the solid out | reads nothing |
| An edge 0.013 mm off its face on a wing of 1.2 m (`nasa/pyrefine`, onera_m6) | leaves the solid out. `MAX_GAP` is 0.01 mm for a part of any size | reads it |
| `TESSELLATED_SOLID` of AP242 | left out with a warning | reads it |
| Construction geometry (`GEOMETRIC_SET`) beside good solids. 22 of 332 files | all solids are read, but `convert` ends with 1 | not a failure |

The reverse: OpenCASCADE read a cone in feet, where a foot is given as twelve inches, as if it were in millimetres. Heartwood got it right. For balls and rings cut by curved surfaces, the volume that OpenCASCADE integrates was up to 3 in 1,000 off, while its own mesh of the same file agreed with Heartwood, so that is a fault of its integral and not of the file.

## What a round trip keeps

Every ninth of the public files was read and written again, by Heartwood and by OpenCASCADE with its document for names and colours. The counts are sums over the files.

| In the file | Original | Heartwood | OpenCASCADE |
|---|---|---|---|
| Solids | 65 | 68, by finding 1 | 65 |
| Faces | 2010 | 2097, by finding 1 | 2010 |
| Products | 52 | 53 | 66 |
| Placements | 15 | 13 | 29 |
| Styled items (colours) | 486 | 0 | 51 |
| Layers | 30 | 0 | 1 |
| Construction geometry | 1 | 0 | 0 |

OpenCASCADE writes solids that share a part as products of their own, so its counts of products and placements grow. It writes one colour for a body where the original has one for each face, so 51 against 486 does not mean that colours are lost. Heartwood keeps names, the tree of parts and shared solids, and exact surfaces. It drops colours and layers, which 222 of the 332 files have. Neither a warning nor the documentation says so, and it should be said in both. Free-form curves between exact surfaces come back as exact intersections, which OpenCASCADE does not do.

## What the functions promise

| Function | Its promise, as a user reads it | Compared with commercial kernels and what was found |
|---|---|---|
| `read`, `hw_import_load`, `hw.load` | every solid that is right, and a warning for all others | The translators of commercial kernels usually repair what they can and give a list of what they did. Heartwood does not repair edges and says why. The promise is broken by findings 1, 2, 3, 6 and 8 |
| `Import::tolerances` | how exact a body is | Kernels with tolerant edges and vertices keep a number for each. Here one number stands for all, and vertices are missing in it |
| `write`, `write_assembly` | a file that others can read, and a message for each face that they may reject | findings 7 and 13. The first comes without a message |
| `WriteOptions::tolerance` | no spline is further off | It holds. The curves of 160 random bodies, looked at in 20,000 places each, stayed within the tolerance. The proof is missing: `span` in `fit.rs` measures three places, and gives up without a word after ten halvings |
| `hw_free` and handles | a stale handle is an error | It holds, also with threads |
| `hw_versions_append` | all or nothing, one after the other | It holds. 80 versions from eight threads were all there, and a second program was refused |
| `hw_bounds` | the smallest box | finding 11 |
| `Placed` copies | they answer like a body of their own | It holds, apart from the names of finding 10 |

What commercial kernels do is from general knowledge of their documentation. None was run for this review.

## How the time grows

One run on a shared machine with four cores and the `quick` profile, so only the growth counts. Times are in milliseconds.

| Case | Faces | Write | Read | Growth |
|---|---|---|---|---|
| Plate with holes | 262, 1,030, 4,102 | 1.1, 3.3, 15 | 3.2, 9.9, 47 | with the faces |
| Prism like a comb | 1,604, 6,404, 25,604 | 2.8, 12, 61 | 10, 47, 206 | with the faces |
| Balls side by side | 256, 1,024, 4,096 | 1.6, 4.1, 15 | 4.1, 9.7, 37 | with the faces |
| Swept polyline with corners | 204, 804, 3,204 | | 5.0, 23, 127 | a little faster than the faces |
| Hollow balls side by side | 2,048, 8,192, 32,768 | 14, 143, 1,184 | 27, 115, 324 | writing grows with the square |
| Cubes on a plate like a chess board | 3,013, 12,165, 27,461 | 7.6, 31, 103 | 19, 88, 320 | reading grows with the square at the end |

- **Writing many hollows:** `find` in `lumps` (`shells.rs:235`) compares every hollow with every outer shell. A box tree over the shells would do.
- **Reading many edges with four faces:** `split_uses` (`solid.rs:1242`) walks through all faces for every such edge. `pair_uses` goes over all uses just before and could keep the places.

## Tests

16 places in the code were broken on purpose, one at a time. The tests of `heartwood-step`, `heartwood-io` and `heartwood-cli` noticed five. Six of the other eleven, marked with a star, also went through the tests `copies`, `hostile`, `native` and `python` of `heartwood-capi`, which did not notice them either. The remaining five were not tried there.

| Broken on purpose | Noticed |
|---|---|
| A hollow outside its solid is accepted | yes |
| Sections are worked out where surfaces nearly touch | yes |
| Splines are 100 times less exact than asked | yes, by a unit test on an ellipse |
| A mirrored placement by an operator is not mirrored | yes |
| `info` hides that a file is damaged | yes |
| A decimetre is a hundredth of a metre * | no |
| Placements that are named the wrong way round are not exchanged * | no |
| The smallest loop of a face is written as `FACE_OUTER_BOUND` * | no |
| The file does not say how inexact its splines are | no |
| A seam may run through a vertex that the boundary passes twice | no |
| Patches that are flat within 1e-4 of their size become planes * | no |
| Of two sides of a swept surface that crosses its axis, always the first is taken | no |
| Meshes of copies in several sizes use the chord of the first size * | no |
| The tolerance of a scaled solid is not scaled * | no |
| The offset of a cone keeps its place | no |
| An edge may not pass over the start of its closed curve | no |

Promises without a test: what other systems think of the files that are written (the outer bound, the seam, the accuracy), every SI prefix but the common ones, offsets of cones, the sense of faces, and everything that Python does with an object besides calling its methods.

One test sounds stronger than it is. `faces_that_run_against_others_never_give_a_wrong_solid` turns only loops, and never the normal of a face, so finding 2 passes beside it.

## Grade

**6 out of 10.** The code is careful where it was looked at before: hostile files, memory, exact round trips, handles and errors with a line number held against everything here, and the time grows with the size but for two loops. What keeps the grade down is the rule that a wrong solid is the worst result. In a sample of ordinary public files 1 in 18 came back with the wrong set of solids, and the reader trusts one face or one point where a file can contradict itself. Findings 1, 2, 3 and 4 should be repaired before a release. With a check of every area and of the sign of the volume, and with features kept apart from products, the grade would be an 8.
