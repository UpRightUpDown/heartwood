# Faults on purpose in bodies, checks and measures

December 2026. This note says which mistakes in the tables, the checks, the masses, the queries, the meshes, the maths, the primitives and the sweeps no test noticed, and what has been done about each. It also lists the inputs that go wrong in the kernel as it is.

339 faults were put in, one at a time. The tests noticed 166 of them before, 159 in the kernel and 7 in the crates for STEP, files and the command line. With the new tests 287 are noticed. Of the 52 that are left, 34 have a reason why no test can or need notice them, and 18 are not settled. 16 tests are marked `#[ignore]`, each for something that goes wrong without any fault.

The new tests are `crates/heartwood/tests/bodies*.rs`, seven files with 74 tests that take one second together, and a helper in `tests/common/lists.rs`. The helper takes a body apart into plain lists. Change one entry, and the body breaks one promise and keeps the others.

**Merge `queries-preview` before these tests.** They start from that branch, as asked, and use what it added: `Body::is_closed`, meshes that can be refused, and the reasons of the audit. On `origin/kernel` as of 25 December (4a1e8c5) they do not compile. Nothing here was run with the new mesher. The line numbers are those of this branch.

## Inputs that fail without any fault

These came up while looking for inputs that show a fault. Each one is a test with `#[ignore]`, reduced to a few plain numbers. The worst come first. None of them is repaired here.

### Wrong solids without an error

**A ring that is turned to almost a whole one is empty.** Turn a circle of radius 1 at the distance 3 by 2π − 1e-6. The gap is 3e-6 mm wide in the middle of the tube, 30 times the tolerance. `revolve` returns a body, its volume is −9.4e-6 instead of 59.2, and `contains` and `winding` both say that nothing is inside. `check` and `audit_body` refuse the body, but nobody has to call them. With a gap of 5e-6 radians the volume is right, `check` accepts the body, and `contains` still says out in its middle.

The cause is in `Chart::first_above`, `topo/chart.rs:931`. It takes two boundaries that are closer than 1e-6 · (1 + |b|) for one that is only grazed, and here b is an angle. With both ends of the ring taken away, `side_by_row`, `topo/chart.rs:965`, has nothing left to decide from. `copies` in `mass.rs` asks the chart and so gets the wrong answer too. Tests: `a_ring_that_is_almost_whole_is_full` and `the_middle_of_a_ring_that_is_almost_whole_is_inside` in `bodies_sweeps.rs`.

**A circle that touches the axis gives half of the volume.** Turn a circle of radius 1 at the distance 1 by π. The volume should be π² = 9.87 and comes out as 4.93. For a whole turn the volume is right, but `check` refuses the surface. `carrier::revolved`, `sweep/carrier.rs:81`, means to refuse such arcs. The second half of its condition asks whether both ends of the arc are away from the axis, and a whole circle passes, because its one end lies on the far side. Test: `a_circle_that_touches_the_axis`.

**Ends of a circle that touch.** Turned by 2π − 1e-9, the two ends of the same ring are 3e-9 mm apart, which is one place for the kernel. A square is refused with `TooThin` then. `partial`, `sweep/revolve.rs:122`, leaves out segments without ends, so the circle passes and the body is as wrong as the first one. Test: `a_circle_whose_ends_would_touch_is_refused`.

**A union with edges shorter than the tolerance.** Put the block from (0, 0, 2 + 9e-8) to (2 + 9e-8, 2, 3) on the cube from 0 to 2. The union has two edges that are 9e-8 mm long. Points closer than 1e-7 mm are the same point, so `check` refuses the body, and `union` returns it without an error. The shift of 6e-8 gives a sound body here, and an unsound one for the block from (0, 2 + 6e-8, 6e-8) to (2 + 6e-8, 2.5, 1.5). The edges come out of `boolean/arrange.rs` and `boolean/sew.rs`, which are not among the files of this note, and I did not look for the line. Test: `a_block_that_is_almost_flush_with_the_one_below` in `bodies.rs`.

### Judges that accept what is no solid

**A ring with one wall across its tube passes both judges.** The round face has one loop, the circle around the tube, and a flat disc closes it. Whoever walks through the ring comes from one side of the disc to the other, so the disc parts nothing, and the two faces bound no solid. `check` returns `Ok`, and `audit_body` returns `Ok(0)`. The body then winds once around one half of the points in the ring and not at all around the other half, while `contains` says in for all of them. `check_face`, `topo/check.rs:332`, asks for the regions of a face only when it has more than one loop, and `Chart::torus_links`, `topo/chart.rs:1149`, returns early in the same case. The audit derives the solid angle of a face from its edges, which is only allowed when the loops do bound a region, and that is what it does not check. The same body with a flat lid on top of the tube passes both as well. With two or three walls that all look the same way `check` refuses the body, and the audit still passes it. Test: `a_ring_with_one_wall_is_no_solid` in `bodies_audit.rs`.

**A forgotten hole.** Take a plate of 10 by 10 by 1, a drill of radius 0.1 that is 3 long and sticks out by 1 on both sides, and the plate itself as the result of the cut. With 1,000 samples, `audit_boolean` finds the mistake for 8 of 200 seeds. With a radius of 0.5 it finds it for 177 of 200. The points beside a face are at most 0.3 of the face's size away from one of its edges (`NearFaces::pick`, `audit.rs:828`). A drill that sticks out by a third of its length has no such point inside the plate. Points beside the middle of the pieces that the result should have would help, and so would steps of up to the whole size of the face. This matters because random tests rely on this audit. Test: `a_forgotten_hole_is_found`.

**Two circles on a ball that contradict each other.** One face on a ball of radius 1 lies below the circle at z = −0.5 and also below the circle at z = 0.3. `check` returns `Ok`, although both cannot bound one region. With both directions turned around it refuses. `Chart::groups`, `topo/chart.rs:1134`, joins a loop with the next one below it and does not ask whether the face lies above that one. The audit does find this body. Test: `circles_on_a_ball_that_contradict_each_other`.

**A wall beside its edges.** `closure`, `audit.rs:757`, says that an edge off one of its faces counts as a gap. For a face that is moved along its normal, or a cylinder that is wider than its rings, the gaps around the loop add up to nothing. `audit_body` returns `Ok(0)` for a rod of radius 1 whose wall has the radius 1.1, with a volume that is 14% too large. `check` finds this. Test: `a_wall_beside_its_edges_is_a_gap`.

**A narrow face that was never looked at.** `audit_body` returns how many faces have no room for a point beside them. When no point on a known side is found, it takes any point that is clear of all faces, `audit.rs:1051`, and that one can lie beyond the end of the narrow face. For a step of 1e-6 in the top of a block the answer is 0 and should be 1. Test: `a_step_too_low_to_be_seen_is_counted`.

### Judges that refuse, or accept, against their own words

**Two false alarms of the audit.** Turn a slot with the middles (5.5, 0) and (5.5, 1) and the radius 0.5 by π. At (5.001, 1, −0.001) the winding is 0.5 instead of 1, so `audit_body` can refuse a sound solid. The point is level with the edge where the inner wall goes over into the round top. `clearest`, `audit.rs:602`, looks for the half line that leaves the surface farthest from the edges, but measures to 25 points of each edge. So it can take a half line that leaves right through an edge, between two of these points. `EdgeGeom::nearest`, which `way_out` uses for the same question, would measure to the edge itself. Test: `a_point_level_with_a_smooth_edge` in `bodies_sweeps.rs`.

With the middles (0.51, 0) and (0.51, 1) and a turn by 1.2, the winding at (0.01001, 1.0001, −5e-5) is 2 instead of 1. Within 1e-4 of the tube's radius from its wall, `solid_angle`, `audit.rs:390`, takes the tube for a straight one. That holds for a wide ring, and here the hole has a radius of 0.01. Test: `a_point_next_to_a_tube_with_a_narrow_hole`.

Of 100 random slots, each turned by seven angles, the audit refused about 80 of the 700 sound solids, 65 of them with a winding of 0.5 or 1.5.

**A ring whose hole has closed to a point.** A solid may touch itself at a point, says [how it works](../how-it-works.md), and `check` refuses a torus with equal radii, `topo/check.rs:240`. Its volume and winding are right. This is why five tests of `heartwood-step` fail on this branch: the kernel branch tests such a ring, and the stricter check came with the repairs of the queries. One of the two has to give way. Test: `a_ring_whose_hole_is_a_point` in `bodies.rs`.

**Four times the tolerance.** `check` promises to accept gaps up to `tol`, and accepts an edge up to 4 · `tol` off its face, `topo/check.rs:319`. Either the comment or the number is wrong. Test: `an_edge_farther_from_its_face_than_the_tolerance`.

**A ray along a face.** On its way over the lower step of a stair and into the upper one a ray goes in and out at the upper step, and is inside for 1 mm. Sent back the same way, it goes in at the upper step and out at the far end of the lower one, and is inside for 3 mm. While a ray runs along a face, `settle`, `query.rs:330`, keeps the side that it had before. Test: `a_ray_along_a_step_is_the_same_both_ways` in `bodies_queries.rs`.

Two smaller things have no test. `block` takes a side of 1e-8 mm and returns a body that `check` refuses. And `prism` takes a polygon that runs clockwise, against its comment, and returns a body that is inside out.

`wrap_angle(-30.57196393720164, 0.8439625986962906)` returns 0.8439625986962902, a little less than the start of the range that `math/mod.rs:66` promises. The first correction adds a turn too many and the second one takes it off again. Test: `an_angle_a_whole_number_of_turns_below_the_start` in `bodies_measures.rs`.

A whole torus with an infinite major radius passes the test of its numbers, `topo/check.rs:240`, because the radii are only compared. `check` refuses it later for another reason, since its volume is not a number.

## How it was done

A script put one fault at a time into a second worktree, built with `--profile quick`, ran the tests, stopped at the first that failed, and took the fault out again. Each file of tests had 240 seconds, and later 3 GB of memory. The faults are the ones a person makes: a check that never says no, a bound ten or a thousand times off, a sign, `<` for `<=`, two arguments exchanged, a forgotten case, a cache that is not cleared, the first of several answers instead of the best one.

- **Which tests ran.** At first the script ran all tests of the kernel, except those of the splines, those of the crossings of splines, and the one that reads damaged files, which only looks for panics. That took a minute or two for each fault. From fault 29 on it ran the tests that use the file with the fault. A fault in `check` that lets more pass can only be noticed by a test that expects a refusal, so for those the unit tests of `check` and `audit` were enough. For the tables and the maths it ran everything but the smooth contacts. So a few of the faults called unnoticed may be noticed by a test that did not run.
- **Other crates.** Every fault that no test of the kernel noticed went through the tests of `heartwood-step`, `heartwood-io` and `heartwood-cli` too, without the five that fail on this branch in any case. The C interface and Python were left out.
- **The new tests**, in their final form, were run once more against all 180 faults that no test of the kernel had noticed. They pass without a fault.
- **The merge.** The merge of `kernel` into `queries-preview` had conflicts in four files, not one or two. Where both sides had added something, both were kept, and `work.rs` of the benchmark is gone as on `kernel`. Three callers had to learn that a mesh can be refused.

## What each of the unnoticed faults was

| File | Faults | Noticed before | Noticed now |
|---|---|---|---|
| `audit.rs` | 37 | 18 | 35 |
| `bvh.rs` | 6 | 3 | 4 |
| `cells.rs` | 17 | 6 | 10 |
| `mass.rs` | 28 | 16 | 22 |
| `math/aabb.rs` | 4 | 2 | 4 |
| `math/frame.rs` | 4 | 3 | 4 |
| `math/mod.rs` | 3 | 1 | 3 |
| `math/poly.rs` | 8 | 6 | 6 |
| `math/vec.rs` | 3 | 0 | 3 |
| `mesh/limit.rs` | 3 | 3 | 3 |
| `mesh/mod.rs` | 8 | 4 | 8 |
| `primitives.rs` | 4 | 1 | 4 |
| `query.rs` | 33 | 21 | 32 |
| `relate/decide.rs` | 14 | 7 | 10 |
| `relate/group.rs` | 6 | 3 | 4 |
| `relate/mod.rs` | 3 | 2 | 3 |
| `relate/search.rs` | 10 | 4 | 4 |
| `relate/section.rs` | 7 | 3 | 5 |
| `sweep/carrier.rs` | 2 | 1 | 2 |
| `sweep/contact.rs` | 5 | 2 | 3 |
| `sweep/extrude.rs` | 12 | 7 | 10 |
| `sweep/path.rs` | 3 | 2 | 3 |
| `sweep/profile.rs` | 5 | 3 | 5 |
| `sweep/revolve.rs` | 8 | 7 | 8 |
| `topo/body.rs` | 27 | 15 | 25 |
| `topo/check.rs` | 57 | 15 | 54 |
| `topo/region.rs` | 18 | 7 | 9 |
| `topo/store.rs` | 4 | 4 | 4 |

### A test was missing

Each of these has a test now that fails with the fault and passes without it. The table names the first one that fails.

| File | Fault | Noticed now by |
|---|---|---|
| `topo/check.rs` | A sheet of no thickness is no longer refused | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | The sheet test compares the senses of the two faces the wrong way round | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | Two sides of a sheet have to look apart by more than is possible | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | A face may lie outside its loops by 1,000 times the tolerance | `bodies`: `loops_that_bound_no_region` |
| `topo/check.rs` | A shell without any volume counts as a solid | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | A void only has to overlap the box of a solid, not lie in it | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | A void may lie anywhere as long as there is one solid | `bodies`: `shells_that_are_no_solid_and_no_void` |
| `topo/check.rs` | A vertex may be as large as a hundredth of the body | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | A vertex may have the size 0.01 in a body of any size | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | A vertex may have a tolerance below zero | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The place of a vertex may be infinite | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | An edge that no face uses is let through to the next step | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | Two uses of an edge in one direction are let through to the next step | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | The vertex at the end of an edge is not looked at | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | A vertex may be ten times farther from its edge | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | The edges of a loop need not follow each other | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | Two rings may be one loop | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | A loop may be empty | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | A vertex that no edge ends at is let through | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | A wrong count of the edges at a vertex is let through | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/check.rs` | The y axis of a frame may be anywhere on its line | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | The x and z axes of a frame need not be square | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The x axis of a frame may have any length | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The axes may be off the length 1 by a thousandth | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | Sine and cosine of a cone need not fit each other | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The sine of a cone may be zero or less | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The cosine of a cone may be zero or less | `bodies`: `numbers_of_vertices_and_surfaces` |
| `topo/check.rs` | The direction of a line may have any length | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | The radius of a circle may be below zero | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | The frame of a circle is not looked at | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | An arc may go round more than once | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | A ring need not end where it starts | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | An edge may run backwards | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | The box of an edge has to hold one point of it, not all | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/check.rs` | One ring may go around a cylinder that has no end | `bodies`: `loops_that_bound_no_region` |
| `topo/check.rs` | Only a plane needs a loop, a cylinder or cone does not | `bodies`: `loops_that_bound_no_region` |
| `topo/check.rs` | Two loops need not bound one region | `bodies`: `loops_that_bound_no_region` |
| `topo/check.rs` | One loop in the region of the first is enough | `bodies`: `loops_that_bound_no_region` |
| `topo/check.rs` | Closed section curves may be run through twice | `bodies`: `numbers_and_ranges_of_curves` |
| `topo/body.rs` | An edge with two uses in one direction counts as closed | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/body.rs` | An edge whose two uses are in different faces counts as closed | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/body.rs` | `mate` returns the use that was asked with | `bodies_tables`: `the_face_beyond_an_edge` |
| `topo/body.rs` | `remove_edge` takes away edges in use | `bodies`: `edges_faces_and_vertices_that_refer_to_each_other` |
| `topo/body.rs` | An edge that moves to another vertex is still counted at the old one | `bodies_tables`: `two_vertices_at_one_place_become_one` |
| `topo/body.rs` | The tolerance of a vertex does not grow with the body | `bodies_tables`: `moving_and_joining_keep_tags_and_tolerances` |
| `topo/body.rs` | A moved body loses its tags | `bodies_tables`: `moving_and_joining_keep_tags_and_tolerances` |
| `topo/body.rs` | A body that is appended loses its tags | `bodies_tables`: `moving_and_joining_keep_tags_and_tolerances` |
| `topo/body.rs` | The far end of a curve is left out when looking for its closest point | `bodies_tables`: `closest_points_of_pieces_of_curves` |
| `topo/body.rs` | A clone of a face keeps the layout of the old loops | `bodies_tables`: `a_clone_of_a_face_forgets_its_layout` |
| `audit.rs` | A winding of 0.5 counts as a whole number | `bodies_audit`: `results_with_one_mistake_are_refused` |
| `audit.rs` | Edges between faces that look different ways cancel | `bodies_audit`: `a_cube_with_one_side_turned_over` |
| `audit.rs` | Gaps in the sum of the normals are not looked at | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | The sum of the normals may be 10,000 times larger | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | The volume is not compared with random points | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | A volume larger than the box of the body is let through | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | The volume may be far less likely | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | The sign of the volume of a shell is not looked at | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | A shell without any volume is let through | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | `audit_boolean` looks at no random points and no corners | `bodies_audit`: `results_with_one_mistake_are_refused` |
| `audit.rs` | `audit_boolean` looks at half as many faces as samples, not at every face | `bodies_audit`: `results_with_one_mistake_are_refused` |
| `audit.rs` | `audit_boolean` looks at no corners | `bodies_audit`: `results_with_one_mistake_are_refused` |
| `audit.rs` | `audit_boolean` accepts inputs that wind by a fraction | `bodies_audit`: `results_with_one_mistake_are_refused` |
| `audit.rs` | No face is ever reported as unseen | `bodies_audit`: `faces_without_room_beside_them_are_counted` |
| `audit.rs` | The audit accepts bodies 100 times farther out | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `audit.rs` | `audit_body` reports no face as unseen | `bodies_audit`: `faces_without_room_beside_them_are_counted` |
| `audit.rs` | The formula for a half line close to an edge loses its digits | `bodies_audit`: `the_winding_close_to_round_walls` |
| `mass.rs` | A share of a closed surface up to a tenth from a whole number asks for a point | `bodies_audit`: `single_bodies_are_refused_for_the_right_reason` |
| `mass.rs` | Kept masses are used for a body of another size | `bodies_measures`: `masses_do_not_tell_what_was_asked_before` |
| `mass.rs` | The mass of an open body is given as if it were closed | `bodies_tables`: `an_edit_clears_what_was_worked_out` |
| `mass.rs` | An arc that lacks 0.001 radians is a full turn | `bodies_sweeps`: `turns_follow_pappus` |
| `mass.rs` | A circle that leans by 1e-5 is taken as square to the axis | `bodies_measures`: `caps_at_small_and_large_angles_to_the_axis` |
| `mass.rs` | The length of an arc is measured from the angle 0 | `bodies_measures`: `lengths_do_not_depend_on_where_an_edge_starts` |
| `query.rs` | A touch inside a face counts as a crossing | `bodies_queries`: `rays_through_round_bodies` |
| `query.rs` | A ray has to be a million times closer to a tangent to count as one | `bodies_queries`: `rays_through_round_bodies` |
| `query.rs` | Hits at one edge are looked at one by one | `bodies_queries`: `a_ray_over_a_gap_that_is_too_narrow` |
| `query.rs` | A ray that starts next to an edge is outside | `bodies_queries`: `rays_through_and_along_the_edges_of_blocks` |
| `query.rs` | At an edge the face that is crossed least gives its name | `bodies_queries`: `rays_through_and_along_the_edges_of_blocks` |
| `query.rs` | `first_hit` does not look behind the first hit | `bodies_queries`: `a_ray_over_a_gap_that_is_too_narrow` |
| `query.rs` | Of two hits at one place the last one found is the first | `bodies_queries`: `rays_from_one_lump_into_the_next` |
| `query.rs` | A tolerance below rounding is not widened for a warm body | `bodies_queries`: `points_on_a_face_far_from_the_origin` |
| `query.rs` | A point in an open body gets an answer from the winding | `bodies_tables`: `an_edit_clears_what_was_worked_out` |
| `query.rs` | The farther end of an arc is the closest point | `bodies_queries`: `closest_points_of_single_edges` |
| `query.rs` | Of equally close places the one with the highest number is named | `bodies_queries`: `the_lowest_face_gives_its_name` |
| `cells.rs` | Cells answer for tolerances larger than they were made for | `bodies_queries`: `many_points_among_round_lumps` |
| `cells.rs` | The same for many points at once | `bodies_queries`: `many_points_among_round_lumps` |
| `cells.rs` | A curved surface that reaches only into the corners of a cell is left out | `bodies_queries`: `points_in_a_cell_around_a_ball` |
| `cells.rs` | Rounding far from the origin counts as zero | `bodies_queries`: `points_on_a_face_far_from_the_origin` |
| `topo/region.rs` | All places at the height of a rim are on the rim | `bodies_queries`: `a_place_near_the_rim_of_a_flat_cone` |
| `topo/region.rs` | The grid leaves out arcs that just reach into a square | `bodies_queries`: `lines_through_a_plate_with_every_kind_of_edge` |
| `relate/decide.rs` | `closer_than` misses a solid that is inside the other one | `bodies_relate`: `distances_of_every_kind` |
| `relate/decide.rs` | Only a shell of the first solid can be inside the other one | `bodies_relate`: `distances_of_every_kind` |
| `relate/decide.rs` | Solids whose boxes share less than 0.001 only touch | `bodies_relate`: `overlaps_that_the_middle_does_not_show` |
| `relate/mod.rs` | Distances accept bodies that are not closed | `bodies_relate`: `questions_without_an_answer` |
| `relate/group.rs` | Of equally close solids any one is named | `bodies_relate`: `the_first_of_many_that_are_equally_close` |
| `relate/section.rs` | `split` returns a solid above the plane as the part below | `bodies_relate`: `sections_and_splits` |
| `relate/section.rs` | Arcs of a section run the wrong way when seen from behind | `bodies_relate`: `outlines_come_in_order_and_run_the_right_way` |
| `mesh/mod.rs` | The angle of a mesh may be more than a right one | `bodies_measures`: `meshes_on_one_and_on_many_threads` |
| `mesh/mod.rs` | A mesh in old memory starts with the old list of bad faces | `bodies_measures`: `meshes_on_one_and_on_many_threads` |
| `mesh/mod.rs` | `mesh_into` accepts an open body | `bodies_measures`: `meshes_that_are_refused` |
| `mesh/mod.rs` | Bad faces are forgotten when threads share the work | `bodies_measures`: `faces_that_cross_themselves_are_named` |
| `math/vec.rs` | A vector shorter than 1e-300 or longer than 1e154 has a direction | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/vec.rs` | The part along the axis is taken out of a vector once and not twice | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/vec.rs` | The angle between two vectors comes from the arc cosine | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/mod.rs` | A wrapped angle may be the end of the range | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/mod.rs` | A wrapped angle may lie below the start of the range | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/frame.rs` | Points within 1e-9 of an axis are taken as on it | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/aabb.rs` | The diagonal of an empty box is infinite and not zero | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `math/aabb.rs` | The reach of a box is taken from its upper corner only | `bodies_measures`: `angles_vectors_boxes_and_motions` |
| `primitives.rs` | A block may have a height of zero | `bodies_sweeps`: `primitives_at_their_limits` |
| `primitives.rs` | A ring may run through itself | `bodies_sweeps`: `primitives_at_their_limits` |
| `primitives.rs` | The corners of a block have to come in order | `bodies_sweeps`: `primitives_at_their_limits` |
| `sweep/extrude.rs` | An extrusion may be lower than the tolerance | `bodies_sweeps`: `extrusions_start_and_end_where_they_should` |
| `sweep/extrude.rs` | A slant of 0.001 is straight | `bodies_sweeps`: `extrusions_start_and_end_where_they_should` |
| `sweep/extrude.rs` | The nesting that a draft leaves is not looked at | `bodies_sweeps`: `a_hole_that_outgrows_its_outside` |
| `sweep/revolve.rs` | When the axis is turned over the angle is not | `bodies_sweeps`: `turns_follow_pappus` |
| `sweep/profile.rs` | The ends of an arc may be 0.1 apart in their distance from its centre | `bodies_sweeps`: `drawings_that_are_no_regions_are_refused` |
| `sweep/profile.rs` | An arc of more than half a turn holds only what a short one would | `bodies_sweeps`: `arcs_of_more_than_half_a_turn_are_seen_all_along` |
| `sweep/contact.rs` | Segments may come close as long as they do not touch | `bodies_sweeps`: `drawings_that_are_no_regions_are_refused` |
| `sweep/carrier.rs` | A circle pushed at a slight slant gives a round cylinder | `bodies_sweeps`: `walls_that_are_not_round_and_walls_that_look_inwards` |
| `sweep/path.rs` | A bend may take ten times the length of the leg after it | `bodies_sweeps`: `a_bend_without_room_after_it` |
| `bvh.rs` | A face that has grown is found twice, with its old and its new box | `bodies_queries`: `rays_through_a_face_that_has_grown` |

### No test was written

**Another check catches it** (11)

| File | Fault | Why |
|---|---|---|
| `topo/body.rs` | Newton's method for the closest point goes on where the curve bends away | The last line of `nearest_param` keeps the start when the steps have not come closer. The test of the bend can go. |
| `mass.rs` | A ring beside the axis of a bore is taken for one around it | A ring that is square to the axis and lies on the cylinder is around the axis. Point 4 of `check` says that it lies on it. The test can go for bodies that pass `check`. |
| `topo/region.rs` | An arc counts as a ring around a band | A loop of one edge closes only when the edge is a whole turn, which `check` asks for in points 3 and 5. |
| `topo/region.rs` | Rings of a band may be off its axis by a thousandth | As for the bore: a circle that lies on a cylinder or cone and is square to its axis is around it. |
| `relate/decide.rs` | Shells that stick out of the box of the other solid are looked at too | The point of the shell is then tried against the other solid itself, which is a proof on its own. The test saves time. |
| `relate/decide.rs` | Touches count as crossings when looking for an overlap | A point beside the touch that is inside the other solid proves the overlap, whatever the curve does at that place. |
| `relate/section.rs` | A plane within the tolerance of the lowest point is cut and not skipped | Right below such a plane there is nothing of the solid, and `outlines` says so too. |
| `relate/search.rs` | Two tips are not measured against each other | `foot` of a tip on the other cone is the other tip when that one is closest, and `point_face` has tried it just before. |
| `sweep/extrude.rs` | The area that a draft leaves is not looked at | The outline that is left has no crossings, its corners turn as before, and holes lie in their outer wires. So each outer wire still runs counter-clockwise, and the area is above zero. `contact::check` and the comparison of the nesting see to all three. |
| `sweep/contact.rs` | The farther end of a segment counts as its closest point | Both segments are asked for the ends of the other. When the closest point of one is its end, that end is asked against the other one. |
| `bvh.rs` | Lower ends of boxes are rounded to the nearest single number, not down | Every comparison in the tree is between one number that `below` has rounded and one from `above`. The step of `above` is twice the error of rounding to the nearest. One of the two can go. |

**The code does nothing** (2)

| File | Fault | Why |
|---|---|---|
| `mass.rs` | The turn that the loops before have made is left out on a torus | Loops of one face on a torus do not cross, so all that wind around it do so in one direction or its opposite. Then `shift` and `round` are parallel, and their cross product is zero. The line can go. |
| `query.rs` | The side after a clean hit is not kept | `now` is read only when the hit before was not clean, and such an event sets it itself. The line can go. |

**Cannot be reached** (3)

| File | Fault | Why |
|---|---|---|
| `topo/check.rs` | A face may use an edge against the direction in the table | `add_face` writes both sides, and `complete` in `save.rs` refuses files where they differ. No public function leaves a use without its fin. |
| `topo/check.rs` | A face may use an edge twice in one direction | As above. With two uses in opposite directions and a fin for each, no fin can come twice. |
| `topo/check.rs` | Uses in the table that no face has are not counted | As above. It would find uses without a fin, which nobody can make. |

**The answer is the same** (6)

| File | Fault | Why |
|---|---|---|
| `topo/body.rs` | `remove_face` takes away any use by that face | `remove_face` goes through all fins of the face, so in the end all uses by this face are gone, whichever goes first. |
| `audit.rs` | The half line in a cylinder goes to the farther end | A half line along the axis never meets the cylinder, so both ways give the same angle. The choice saves time. |
| `relate/group.rs` | A solid whose box is as far as the best distance is skipped | `between` only returns distances below the limit, so an equal one never replaced the first. |
| `relate/search.rs` | An edge belongs to the last of its faces | Every edge still belongs to one of its two faces, and both faces are looked at. |
| `math/poly.rs` | The end of the bracket with the larger value is the root | Both ends are next to the root by then, a few units in the last place apart. |
| `bvh.rs` | A ray along an axis has infinite numbers in it | Zero times infinity is not a number, and `min` and `max` pass over that. It takes a ray that is exactly the tolerance away from the side of a box, where both answers are right. |

**Only the time changes** (12)

| File | Fault | Why |
|---|---|---|
| `mass.rs` | Arcs are integrated in one piece | The quadrature splits a piece where it has to. More pieces at the start save the first attempt. |
| `cells.rs` | The test for a way past a convex surface is stricter | The plane is moved away from the point, which is on the safe side. More ways are counted, with the same answer. |
| `topo/region.rs` | No flat face gets a grid | The grid saves time. |
| `topo/region.rs` | No face gets a tree over its edges | The tree saves time. |
| `relate/decide.rs` | Crossings are not looked for, and the boolean has to tell | `intersect` decides the same question, and takes longer. |
| `relate/group.rs` | Boxes that are too far away are looked at all the same | The box is never farther than the solid. The test saves time. |
| `relate/search.rs` | The first guess goes on when it gets no closer | Going on cannot make the best pair worse. |
| `math/poly.rs` | Turning points of a function that is all noise are reported | More turning points in noise add places to look at, and no zeros: `zeros` compares with the tolerance. |
| `sweep/contact.rs` | All pairs of segments are tried, without a tree | The tree saves time. |
| `topo/region.rs` | The ends of a patch of a ring are at a quarter turn from its middle | The check at the end of `Patch::new` refuses such a patch, and the chart answers. |
| `topo/region.rs` | A patch of a ring is on the wrong side of its chord | As for the first of these. |
| `topo/region.rs` | Two rulings may have the cuts on different sides | As for the first of these. |

**Not settled** (18)

| File | Fault | Why |
|---|---|---|
| `audit.rs` | Half lines with a wrong count of hits on a torus are used too | It guards against a double root that the solver misses. I found no input where the half line farthest from all edges has one. |
| `mass.rs` | The error of the quadrature is left out of the error of the volume | Only the reported error gets smaller. I did not compare it with the real error on faces that need the quadrature. |
| `mass.rs` | A step of up to half a turn between two samples on a torus is taken as sure | Between two samples of one piece the angle would have to grow by more than half a turn. In 160 cuts next to the axis of rings with holes from 0.1 down to 0.0001 it never did. |
| `mass.rs` | The quadrature gives up after one split that does not help | It costs digits at most. The same 160 cuts lose none. |
| `cells.rs` | Test points of a cell may lie next to a surface | A test point would have to lie in a surface to the last bit. The places are odd numbers so that they do not. |
| `cells.rs` | The way past a torus is taken as clear when it is twice as long | When all signs agree, the way crosses the torus an even number of times. For a wrong answer one of two crossings has to be off the face, and then another surface of the cell lies between them. I have no proof that its sign always shows that. |
| `topo/region.rs` | Vertices may be 5 mm off the ends of their edges in a flat face | It matters for vertices with a tolerance. Points that near to a corner may be on either side of it. |
| `topo/region.rs` | The four edges of a patch are not looked at again | It guards against mistakes in making a patch, and saw the three faults of patches above. No patch from right code was found that it refuses. |
| `relate/decide.rs` | `distance` in a group is silent when a pair cannot be settled | It takes two free-form shapes whose distance cannot be settled. The tests of the kernel do not have such a pair either. |
| `relate/section.rs` | The section is not tried a second time with more care | No section was found that needs the second attempt. |
| `relate/search.rs` | A pair of surfaces that cannot be cut is passed over | It takes two surfaces that `intersect_surfaces` cannot cut. |
| `relate/search.rs` | A search that gave up is passed over | As for `distance` in a group. |
| `relate/search.rs` | Points in which two surfaces touch are left out | `critical::on_surfaces` may find the same points for the kinds with a formula. I did not prove it, and have no input that shows a difference. |
| `sweep/extrude.rs` | A draft is tried at its end only, not on the way | An arc that is gone and comes back leaves an outline that crosses itself in every case tried, and `contact::check` refuses that. |
| `cells.rs` | A count of crossings that no solid gives means outside | It guards against a crossing that was lost or came twice. No input was found that loses one. |
| `cells.rs` | In a cell a crossing at a very small angle counts | The sign of a crossing at 1e-6 radians is still right when the numbers are exact. No input was found where it is not. |
| `cells.rs` | In a cell a lost crossing of a round surface is not noticed | As for the count of crossings, and either of the two guards sees most of what the other one sees. |
| `cells.rs` | The way past a convex surface may cut into it a little | As for the way past a torus: a way that enters a ball and leaves it again crosses it twice, so the signs still tell the side. |

## Checks and lines that can go

Only those with an argument in the tables above, in the order of what they cost.

1. `mass.rs`, `torus_face`: the line `flat += 0.5 * shift.cross(round)` always adds zero.
2. `query.rs`, `settle`: `now` need not be set after a clean event.
3. `mass.rs`, `bore`, and `topo/region.rs`, `Band::new`: whether a ring is around the axis follows from point 4 of `check`, and whether one edge that is a loop is a whole turn follows from points 3 and 5. Both only for bodies that pass `check`.
4. `topo/body.rs`, `nearest_param`: the test whether the curve bends away.
5. `sweep/extrude.rs`, `shrunk`: the test of the area. It is the cheapest of three, so it may as well stay as the first.
6. `bvh.rs`: one of the two roundings, `below` or `above`.
7. `topo/check.rs`, `check_tables`: the three tests of uses and fins that no public function can break. They cost a set of all fins. They are worth keeping while booleans write the tables directly, and a debug assertion would do.
8. `topo/check.rs`, `check`: once two faces share a surface and look opposite ways, `along == (f.sense != g.sense)` follows. Asking whether they share the surface is enough.

## What is still missing

- The faults marked as not settled. Most are guards against a search that failed. To test them one needs an input on which it fails, and that would be a finding of its own.
- `chart.rs` was left out as agreed, and two of the worst findings come from it.
- The triangulation, the refinement and the free-form meshes got no faults of their own. The faults in the meshes are in `mod.rs` and `limit.rs`. The same holds for `pipe.rs`, `patch.rs` and `draw.rs` of the sweeps, and for `free.rs`, `smooth.rs` and `critical.rs` of the distances.
- The C interface and Python were not run against the faults.

## Decisions

- **One fault, one build.** Switching faults on in one build with a variable would have been many times faster. The brief asks for a build for each, and a rebuild takes only a few seconds, so I kept to that.
- **Only through public functions.** The tests build broken bodies with `add_vertex`, `add_edge` and `add_face`. That needed no change to the kernel. The price is that three checks of the tables cannot be reached.
- **Refusals by name.** The tests ask for the reason of a refusal and not only for an error. Otherwise one check can stop working while another one hides it.
- **Findings stay ignored tests.** Nothing in the kernel was repaired, also where the repair would be one line.
