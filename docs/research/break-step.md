# Faults put into the STEP reader, the files and the C interface on purpose

December 2026. I put 410 faults into the code, one at a time, and looked which of them the tests notice. The files were `crates/heartwood-step/src`, `crates/heartwood-io/src`, `crates/heartwood-capi/src` and `crates/heartwood/src/save.rs`. The code of the kernel is as it was. New are the test files with names that start with `break_`, and this report.

The tests noticed 146 of the 410 faults before, and they notice 397 now. Of the 264 faults that no test noticed, a test was missing for 251. For 8 the rest of the code gives answers that are as good, 3 cannot be reached, and 2 are not settled.

| Files | Faults | Noticed before | Noticed now |
|---|---|---|---|
| `heartwood-step/src` | 279 | 100 | 269 |
| `heartwood-io/src` | 33 | 13 | 33 |
| `heartwood-capi/src` | 60 | 27 | 58 |
| `heartwood/src/save.rs` | 38 | 6 | 37 |
| Together | 410 | 146 | 397 |

Eleven kinds of input fail without any fault. The worst one is common: **a STEP file with spline surfaces that have a pole, written with six to eight decimals, can come back with a wrong volume and no warning.** They are at the end of this report, in the order of the damage they do.

## How the faults were made

A list holds for each fault the file, the text to replace, the new text and a line that says what it means. The faults are those that people make: a wrong sign, `<` for `<=`, a bound ten times too large or too small, a forgotten case, swapped arguments, a check that never refuses, a cache with half of its key, the first solution in place of the nearer one.

A script takes one fault after the other. It writes the new text into a worktree of its own, builds with the quick profile, runs the tests that could notice the fault with a limit of 100 seconds, and puts the old text back. Four of these ran at once. For the first count it ran all tests that were there: those of the crate, then those of the crates that use it, the C program `api.c` and the Python tests. A change that changes nothing passed all of these, once for each kind of crate, so "not noticed" is not an accident of the setup. For the second count it ran only the `break_` tests on the faults that had been left over. The script and the list are not in the repository.

## What the new tests judge with

The tests that were there mostly write a body and read it again. A fault that the writer and the reader share, or that the reader forgives, passes such a test. So the new ones have judges of their own:

- `by_hand` writes STEP files as text, from corners, curves and surfaces with plain numbers. The volume of each solid comes from a closed form.
- `euler` counts vertices, edges, faces and loops in the text of a file. The reader takes seams away again, so it does not miss one. Euler's formula does.
- `off_faces` works out from the text how far each edge is from the surfaces of its faces.
- `break_save.rs` writes the bytes of the own format itself, with the wrong numbers where they matter.
- The audit of the kernel runs on every solid that is read. It sees a face that is inside out, and `check` does not.

| File | What is in it | Seconds |
|---|---|---|
| `heartwood-capi/tests/break_capi.rs` | The C interface: arguments, tags, tolerances, panics | 0.0 |
| `heartwood-io/tests/break_files.rs` | Formats, limits of meshes, versions in a file | 0.0 |
| `heartwood-step/tests/break_creases.rs` | Faces on surfaces with creases | 4.8 |
| `heartwood-step/tests/break_places.rs` | Units, assemblies, placements, the date | 0.1 |
| `heartwood-step/tests/break_seams.rs` | Seams that the writer adds | 1.4 |
| `heartwood-step/tests/break_shapes.rs` | Exact surfaces, offsets, swept conics | 0.2 |
| `heartwood-step/tests/break_smooth.rs` | Faces without a corner between them, closed splines | 1.6 |
| `heartwood-step/tests/break_solids.rs` | Edges, vertices, shells, hollows | 3.4 |
| `heartwood-step/tests/break_splines.rs` | Splines that are lines, circles or planes, knots | 0.0 |
| `heartwood-step/tests/break_text.rs` | The syntax of a file | 0.0 |
| `heartwood-step/tests/break_writer.rs` | What the writer puts into a file, apart from seams | 0.8 |
| `heartwood/tests/break_save.rs` | The own format, byte by byte | 0.0 |

All of them together take about 12 seconds with the quick profile on 4 cores. The limit is 20.

## The faults that no test noticed

In the first 251 rows a test was missing. The last column names the first of the new tests that notices the fault. A test of `break_x.rs` fails with the fault and passes without it, and I ran both. In three rows the program runs out of stack or memory with the fault, so no test gets to its end.

| File | Fault | Test that was missing |
|---|---|---|
| `number.rs` | A mantissa that overflowed counts as exact | `numbers_with_twenty_digits_do_not_start_again_at_zero` in `break_text.rs` |
| `part21.rs` | A semicolon inside a binary ends the record | `semicolons_and_quotes_in_comments_and_binaries_end_nothing` in `break_text.rs` |
| `part21.rs` | A semicolon inside a comment ends the record | `semicolons_and_quotes_in_comments_and_binaries_end_nothing` in `break_text.rs` |
| `part21.rs` | The last of two instances with a number counts | `numbers_that_appear_twice_are_mentioned` in `break_places.rs` |
| `part21.rs` | 2.5 is taken for the integer 2 | `values_of_the_wrong_kind_are_refused` in `break_text.rs` |
| `part21.rs` | .U. is taken for .F. | `values_of_the_wrong_kind_are_refused` in `break_text.rs` |
| `part21.rs` | Pairs of surrogates in X2 are not joined | `two_halves_of_a_character_become_one` in `break_text.rs` |
| `part21.rs` | A byte order mark is not skipped | `a_mark_at_the_start_and_print_directives_are_stepped_over` in `break_text.rs` |
| `part21.rs` | A print directive ends one byte early | `a_mark_at_the_start_and_print_directives_are_stepped_over` in `break_text.rs` |
| `part21.rs` | Header entries are told apart by length only | `entries_of_the_header_are_found_by_their_whole_name` in `break_text.rs` |
| `part21.rs` | Only the last DATA section counts for the largest number | `a_file_may_have_two_sections_of_data` in `break_text.rs` |
| `part21.rs` | .5 is taken for the start of an enumeration | `values_of_the_wrong_kind_are_refused` in `break_text.rs` |
| `part21.rs` | Instance numbers wrap around | `numbers_of_instances_are_not_cut_to_fewer_bits` in `break_text.rs` |
| `part21.rs` | Instance numbers lose their upper half | `numbers_of_instances_are_not_cut_to_fewer_bits` in `break_text.rs` |
| `geometry.rs` | Sizes of zero and less are accepted | `surfaces_that_make_no_sense_are_refused_by_name` in `break_shapes.rs` |
| `geometry.rs` | Directions of nearly unit length are not made unit | `directions_of_nearly_unit_length_become_unit_vectors` in `break_shapes.rs` |
| `geometry.rs` | An ellipse with equal axes stays an ellipse | `an_ellipse_with_equal_axes_is_a_circle` in `break_shapes.rs` |
| `geometry.rs` | A trimmed curve against its basis runs along it | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `geometry.rs` | A slightly bent polyline is taken for a line | `a_polyline_keeps_its_bends` in `break_shapes.rs` |
| `geometry.rs` | Repeated points of a polyline stay | `a_polyline_keeps_its_bends` in `break_shapes.rs` |
| `geometry.rs` | A vector of negative length keeps its direction | `a_circle_that_moves_against_its_axis_has_its_normal_inside` in `break_shapes.rs` |
| `geometry.rs` | A cone may have any half angle | `surfaces_that_make_no_sense_are_refused_by_name` in `break_shapes.rs` |
| `geometry.rs` | A torus that meets itself is accepted | `surfaces_that_make_no_sense_are_refused_by_name` in `break_shapes.rs` |
| `geometry.rs` | A tube that nearly reaches the axis is made to reach it | `a_ring_with_a_narrow_hole_keeps_it` in `break_shapes.rs` |
| `geometry.rs` | A flat curve extruded in its own plane is not refused | `surfaces_that_make_no_sense_are_refused_by_name` in `break_shapes.rs` |
| `geometry.rs` | A line turned about itself is not refused | `surfaces_that_make_no_sense_are_refused_by_name` in `break_shapes.rs` |
| `geometry.rs` | The offset of a surface with turned normal goes the wrong way | `an_offset_goes_along_the_normal_that_the_file_means` in `break_shapes.rs` |
| `geometry.rs` | Offset of a plane, wrong sign | `offsets_of_exact_surfaces_are_as_large_as_they_say` in `break_shapes.rs` |
| `geometry.rs` | Offset of a cylinder, wrong sign | `an_offset_goes_along_the_normal_that_the_file_means` in `break_shapes.rs` |
| `geometry.rs` | Offset of a sphere, wrong sign | `offsets_of_exact_surfaces_are_as_large_as_they_say` in `break_shapes.rs` |
| `geometry.rs` | Offset of a cone, wrong sign along the axis | `offsets_of_exact_surfaces_are_as_large_as_they_say` in `break_shapes.rs` |
| `geometry.rs` | Offset of a cone, the slope is forgotten | `offsets_of_exact_surfaces_are_as_large_as_they_say` in `break_shapes.rs` |
| `geometry.rs` | Offset of a torus is forgotten | `offsets_of_exact_surfaces_are_as_large_as_they_say` in `break_shapes.rs` |
| `geometry.rs` | An offset that turns a surface inside out is accepted | `an_offset_goes_along_the_normal_that_the_file_means` in `break_shapes.rs` |
| `geometry.rs` | A profile that is a turned line is not turned | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `geometry.rs` | A profile that is a turned circle is not turned | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `geometry.rs` | A profile that is a turned spline is not turned | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `geometry.rs` | A circle extruded against its axis keeps its normal | `a_circle_that_moves_against_its_axis_has_its_normal_inside` in `break_shapes.rs` |
| `geometry.rs` | The normal of an extruded line has the wrong sign | `a_bezier_curve_may_have_many_pieces` in `break_shapes.rs` |
| `geometry.rs` | A hyperboloid close to a cone is taken for one | `a_line_beside_the_axis_makes_no_cone` in `break_shapes.rs` |
| `geometry.rs` | A circle beside the axis plane makes a torus | `a_circle_beside_the_plane_of_the_axis_makes_no_torus` in `break_shapes.rs` |
| `geometry.rs` | A curve may refer to itself without end | `a_curve_that_refers_to_itself_is_named` in `break_shapes.rs`, where the program ends |
| `nurbs.rs` | Bezier knots are right for one span only | `a_bezier_curve_may_have_many_pieces` in `break_shapes.rs` |
| `nurbs.rs` | Knots may fall | `knots_that_fall_are_refused` in `break_splines.rs` |
| `nurbs.rs` | Slivers of knots stay | `only_pieces_without_length_are_cut_off` in `break_splines.rs` |
| `nurbs.rs` | A curve is taken for a line or circle too readily | `a_straight_edge_is_followed_closely_where_the_surface_bends_it` in `break_creases.rs` |
| `nurbs.rs` | A line that runs back and forth is taken for a line | `a_curve_becomes_a_line_only_if_it_runs_along_one` in `break_splines.rs` |
| `nurbs.rs` | A circle that runs round twice is taken for one turn | `a_curve_becomes_a_circle_only_if_it_runs_around_once` in `break_splines.rs` |
| `nurbs.rs` | An arc that turns back is taken for a circle | `a_curve_becomes_a_circle_only_if_it_runs_around_once` in `break_splines.rs` |
| `nurbs.rs` | A curve on a sphere may be taken for a circle | `a_curve_becomes_a_circle_only_if_it_runs_around_once` in `break_splines.rs` |
| `nurbs.rs` | A slightly bent surface is taken for a plane | `a_patch_becomes_a_plane_only_if_it_is_flat` in `break_splines.rs` |
| `nurbs.rs` | Joints are not straightened | `joints_are_put_right_by_rounding_and_no_more` in `break_splines.rs` |
| `nurbs.rs` | Real corners of a thousandth are straightened | `joints_are_put_right_by_rounding_and_no_more` in `break_splines.rs` |
| `nurbs.rs` | Short sides of a thousandth become a point | `ends_are_joined_by_rounding_and_no_more` in `break_splines.rs` |
| `nurbs.rs` | Two ends that are one point count as a seam | `two_sides_that_are_one_point_are_no_seam` in `break_splines.rs` |
| `edges.rs` | An edge may be any distance from two exact faces | `an_edge_beside_its_faces_is_refused_wherever_it_leaves_them` in `break_solids.rs` |
| `edges.rs` | The new curve may start far from the old one | `an_edge_beside_its_faces_is_refused_wherever_it_leaves_them` in `break_solids.rs` |
| `edges.rs` | The new curve may leave the old one between nodes | `an_edge_beside_its_faces_is_refused_wherever_it_leaves_them` in `break_solids.rs` |
| `edges.rs` | Edges into a pole are not pinned | `a_cone_in_two_halves_closes_at_its_tip` in `break_smooth.rs` |
| `edges.rs` | A line into a pole is not pinned | `a_cone_in_two_halves_closes_at_its_tip` in `break_smooth.rs` |
| `edges.rs` | The weight is forgotten when an end is pinned | `an_egg_in_two_halves_closes_at_its_poles` in `break_smooth.rs` |
| `solid.rs` | MAX_GAP ten times larger | `a_side_that_lies_on_a_crease_is_not_cut_again` in `break_creases.rs` |
| `solid.rs` | MAX_GAP ten times smaller | `a_seam_with_a_small_gap_is_closed` in `break_smooth.rs` |
| `solid.rs` | An ORIENTED_FACE is turned the wrong way | `a_face_may_be_turned_by_the_one_around_it` in `break_solids.rs` |
| `solid.rs` | The direction of an edge on its curve is ignored | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `solid.rs` | The direction of the curve itself is ignored | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `solid.rs` | A short arc becomes a whole turn | `a_very_short_arc_is_no_whole_turn` in `break_solids.rs` |
| `solid.rs` | The vertices of an edge without length are not joined | `an_edge_without_length_joins_its_two_vertices` in `break_solids.rs` |
| `solid.rs` | An edge that starts at the end of a closed spline is lost | `a_vertex_beside_the_corner_of_a_closed_spline_is_its_start` in `break_smooth.rs` |
| `solid.rs` | An edge over the start of a closed spline is cut there | `a_corner_between_two_faces_in_one_plane_is_found` in `break_smooth.rs` |
| `solid.rs` | An edge may run against its spline | `an_edge_against_its_spline_is_refused` in `break_solids.rs` |
| `solid.rs` | Half of the faces may be called the odd ones | `an_egg_with_one_loop_the_wrong_way_round_is_refused_or_right` in `break_smooth.rs` |
| `solid.rs` | A negative volume is accepted | `solids_of_negative_volume_are_refused` in `break_solids.rs` |
| `solid.rs` | A face with a negative area is accepted | `bowls_with_loops_the_wrong_way_round_are_put_right` in `break_smooth.rs` |
| `solid.rs` | A surface model that is inside out is not turned | `a_surface_model_may_be_inside_out` in `break_solids.rs` |
| `solid.rs` | A hollow that is inside out is not turned | `a_hollow_may_be_inside_out` in `break_solids.rs` |
| `solid.rs` | The sense of a face is forgotten when an edge is doubled | `an_edge_with_four_faces_is_divided_whichever_way_the_planes_look` in `break_solids.rs` |
| `solid.rs` | Edges are joined at vertices that no seam had | `a_side_that_lies_on_a_crease_is_not_cut_again` in `break_creases.rs` |
| `solid.rs` | Arcs of two radii are joined | `arcs_become_one_only_on_one_circle` in `break_solids.rs` |
| `solid.rs` | Arcs with two centres are joined | `arcs_around_two_centres_stay_two_arcs` in `break_solids.rs` |
| `solid.rs` | An inexact seam is not closed | `a_seam_with_a_small_gap_is_closed` in `break_smooth.rs` |
| `solid.rs` | The cache of surfaces forgets the seam | `a_seam_with_a_small_gap_is_closed` in `break_smooth.rs` |
| `solid.rs` | Edges are not pinned to poles | `a_cone_in_two_halves_closes_at_its_tip` in `break_smooth.rs` |
| `solid.rs` | Vertices are not moved to poles | `a_cone_in_two_halves_closes_at_its_tip` in `break_smooth.rs` |
| `solid.rs` | An edge used twice in one direction counts as a seam | `an_edge_used_twice_in_one_direction_is_no_seam` in `break_solids.rs` |
| `solid.rs` | A corner at the end of an edge splits it | `a_corner_at_the_end_of_an_edge_is_its_vertex` in `break_solids.rs` |
| `solid.rs` | Corners behind the start of a closed spline are lost | `a_corner_between_two_faces_in_one_plane_is_found` in `break_smooth.rs` |
| `solid.rs` | Two corners of a poly loop may be one place | `a_poly_loop_with_two_corners_in_one_place_is_refused` in `break_solids.rs` |
| `solid.rs` | An edge against its line gets a range that falls | `a_trimmed_curve_may_run_against_its_basis` in `break_shapes.rs` |
| `shells.rs` | A hollow goes to the largest shell around it | `every_hollow_goes_to_the_smallest_solid_around_it` in `break_solids.rs` |
| `shells.rs` | A hollow goes to the first shell around it | `every_hollow_goes_to_the_smallest_solid_around_it` in `break_solids.rs` |
| `shells.rs` | A hollow without a home is left out | `a_hollow_without_a_solid_is_not_lost` in `break_writer.rs` |
| `shells.rs` | A line that touches a face counts as passing it | `a_line_that_only_touches_a_hole_proves_nothing` in `break_writer.rs` |
| `sweep.rs` | An extruded conic is cut too short | `extruded_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | The range of a parabola is twice too long | `extruded_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | The range of a hyperbola lacks asinh | `extruded_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | A turned parabola is too short | `turned_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | The axes of a turned hyperbola are swapped | `turned_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | The axes of an extruded hyperbola are swapped | `extruded_conics_reach_as_far_as_their_face` in `break_shapes.rs` |
| `sweep.rs` | The side of a piece of a profile is ignored | `a_profile_across_the_axis_gives_the_part_where_it_starts` in `break_shapes.rs` |
| `sweep.rs` | Of two pieces that fit, any one is taken | `a_profile_across_the_axis_gives_the_part_where_it_starts` in `break_shapes.rs` |
| `sweep.rs` | Ends near the axis are not put on it | `a_dome_closes_although_its_profile_ends_beside_the_axis` in `break_shapes.rs` |
| `trail.rs` | Places near a pole count as the pole | `free_faces_may_have_edges_near_their_poles` in `break_seams.rs` |
| `trail.rs` | Long steps are not taken in smaller ones | `a_straight_edge_is_followed_closely_where_the_surface_bends_it` in `break_creases.rs` |
| `trail.rs` | Arcs are followed in long steps | `a_cut_goes_on_between_many_rings` in `break_creases.rs` |
| `trail.rs` | Boxes that could matter are skipped | `a_crease_is_not_cut_inside_a_hole_with_many_sides` in `break_creases.rs` |
| `crease.rs` | At a vertex the wrong neighbour follows on a turned face | `a_hole_may_touch_a_crease_with_its_corners` in `break_creases.rs` |
| `crease.rs` | An edge may be any distance from a creased surface | `a_side_that_lies_on_a_crease_is_not_cut_again` in `break_creases.rs` |
| `crease.rs` | The parts of a ring that runs back are in the wrong order | `a_crease_all_the_way_round_is_divided_by_later_cuts` in `break_creases.rs` |
| `crease.rs` | A cut is made where an edge runs already | `a_part_between_creases_may_be_two_faces` in `break_creases.rs` |
| `crease.rs` | A line with a corner at its ends gets no vertex there | `a_crease_all_the_way_round_is_divided_by_later_cuts` in `break_creases.rs` |
| `crease.rs` | Corners of a cut get no vertex | `a_crease_gets_a_vertex_at_its_corner` in `break_creases.rs` |
| `crease.rs` | Later cuts along a line are forgotten | `a_part_between_creases_may_be_two_faces` in `break_creases.rs` |
| `crease.rs` | Every region gets all loops | `a_part_between_creases_may_be_two_faces` in `break_creases.rs` |
| `crease.rs` | A vertex on a line is made twice | `a_corner_at_the_end_of_an_edge_is_its_vertex` in `break_solids.rs` |
| `seams.rs` | Points a thousandth apart are one vertex | `new_vertices_on_an_edge_are_in_order` in `break_seams.rs` |
| `seams.rs` | New vertices on an edge are not in order | `new_vertices_on_an_edge_are_in_order` in `break_seams.rs` |
| `seams.rs` | A boundary through the tip gets a seam | `tiny_parts_keep_their_vertices_apart` in `break_seams.rs` |
| `seams.rs` | An axis through an edge of a ball is used | `a_seam_of_a_ball_does_not_end_next_to_an_edge` in `break_seams.rs` |
| `seams.rs` | A ball is cut along its own axis only | `a_ball_may_have_edges_at_all_poles_but_those_of_its_edges` in `break_seams.rs` |
| `seams.rs` | A torus with a hole gets no seam | `seams_find_their_way_between_holes` in `break_seams.rs` |
| `seams.rs` | A patch of a torus gets two seams | `every_face_is_a_disc_with_holes` in `break_seams.rs` |
| `seams.rs` | A face beyond the low border loses its surface there | `a_surface_that_ends_before_its_face_is_written_longer` in `break_seams.rs` |
| `seams.rs` | A face beyond the high border loses its surface there | `a_surface_that_ends_before_its_face_is_written_longer` in `break_seams.rs` |
| `seams.rs` | A seam is put where there is no room | `a_face_that_overlaps_itself_all_the_way_round_is_refused` in `break_seams.rs` |
| `seams.rs` | A curve that dips across the cut and back is missed | `a_seam_does_not_cut_through_the_side_of_a_hole` in `break_seams.rs` |
| `seams.rs` | A cut may end at a vertex that the boundary passes twice | `a_seam_does_not_go_through_a_corner_that_two_holes_share` in `break_seams.rs` |
| `seams.rs` | Free-form faces are cut along v only | `every_face_is_a_disc_with_holes` in `break_seams.rs` |
| `seams.rs` | The sense of a torus is ignored for its holes | `every_face_is_a_disc_with_holes` in `break_seams.rs` |
| `seams.rs` | The cache of patches forgets the range of v | `a_surface_that_ends_before_its_face_is_written_longer` in `break_seams.rs` |
| `seams.rs` | A surface is not started at a joint | `a_closed_surface_starts_at_a_joint_if_it_can` in `break_seams.rs` |
| `write.rs` | Control points that are close become one | `control_points_next_to_each_other_stay_apart` in `break_writer.rs` |
| `write.rs` | The cache of surfaces is kept from body to body | `a_file_with_many_bodies_has_each_of_them` in `break_writer.rs` |
| `write.rs` | The accuracy of a solid is not written | `a_solid_that_is_placed_larger_is_less_exact` in `break_places.rs` |
| `write.rs` | The accuracy of fitted curves is not written | `splines_for_common_edges_keep_the_tolerance` in `break_writer.rs` |
| `write.rs` | The accuracy is not in the unit of the file | `a_solid_that_is_placed_larger_is_less_exact` in `break_places.rs` |
| `write.rs` | The loops of a hollow are not turned | `every_hollow_goes_to_the_smallest_solid_around_it` in `break_solids.rs` |
| `write.rs` | A hole is called the outer loop | `the_outer_loop_is_named` in `break_writer.rs` |
| `write.rs` | The seams of a turned torus run the wrong way | `the_seams_of_a_ring_have_the_face_on_their_left` in `break_writer.rs` |
| `write.rs` | A part of a spline is written whole | `splines_are_no_longer_than_their_edges` in `break_writer.rs` |
| `write.rs` | The date is wrong at the end of some months | `the_time_in_a_file_is_right_on_every_day` in `break_places.rs` |
| `write.rs` | January and February belong to the year before | `the_time_in_a_file_is_right_on_every_day` in `break_places.rs` |
| `write.rs` | Leap years of centuries are wrong | `the_time_in_a_file_is_right_on_every_day` in `break_places.rs` |
| `write.rs` | Minutes go beyond 60 | `the_time_in_a_file_is_now` in `break_places.rs` |
| `write.rs` | Fitted curves are a thousand times less exact | `splines_for_common_edges_keep_the_tolerance` in `break_writer.rs` |
| `write.rs` | Weights at the ends of a closed surface are made equal | `weights_of_a_closed_surface_may_differ_at_its_ends` in `break_writer.rs` |
| `write.rs` | Two products may have one id | `every_product_has_an_id_of_its_own` in `break_writer.rs` |
| `write.rs` | A chain of seams goes on at one end only | `a_seam_does_not_go_through_a_corner_that_two_holes_share` in `break_seams.rs` |
| `assembly.rs` | Hecto is a thousand | `every_prefix_of_a_metre_has_its_size` in `break_places.rs` |
| `assembly.rs` | Micro is a billionth | `every_prefix_of_a_metre_has_its_size` in `break_places.rs` |
| `assembly.rs` | Deci is ten | `every_prefix_of_a_metre_has_its_size` in `break_places.rs` |
| `assembly.rs` | A unit may have no length | `units_that_make_no_sense_are_named` in `break_places.rs` |
| `assembly.rs` | A unit may refer to itself | `units_that_make_no_sense_are_named` in `break_places.rs`, where the program ends |
| `assembly.rs` | Placements named the wrong way round are not swapped | `a_placement_carries_the_one_of_the_part_onto_that_of_the_assembly` in `break_places.rs` |
| `assembly.rs` | The order that the product structure gives is ignored | `the_product_structure_says_which_shape_is_the_part` in `break_places.rs` |
| `assembly.rs` | An operator against its order is not inverted | `the_product_structure_says_which_shape_is_the_part` in `break_places.rs` |
| `assembly.rs` | The origin of a mapped shape is ignored under an operator | `an_operator_starts_from_the_origin_of_its_map` in `break_places.rs` |
| `assembly.rs` | The first placement is taken for the origin | `a_placement_carries_the_one_of_the_part_onto_that_of_the_assembly` in `break_places.rs` |
| `assembly.rs` | The origin of a mapped shape is read in the units of its parent | `each_placement_is_in_the_units_of_its_own_shape` in `break_places.rs` |
| `assembly.rs` | The placement in a part is read in the units of the assembly | `each_placement_is_in_the_units_of_its_own_shape` in `break_places.rs` |
| `assembly.rs` | Representations that mean the same are not joined | `shapes_that_are_joined_without_a_motion_are_one_part` in `break_places.rs` |
| `assembly.rs` | A solid that two representations list is there twice | `shapes_that_are_joined_without_a_motion_are_one_part` in `break_places.rs` |
| `assembly.rs` | A solid in two units is read once | `a_solid_in_two_units_has_two_sizes` in `break_places.rs` |
| `assembly.rs` | No warning about numbers that appear twice | `numbers_that_appear_twice_are_mentioned` in `break_places.rs` |
| `assembly.rs` | Parts may lie in each other ten times deeper | `parts_may_lie_in_each_other_sixty_four_times` in `break_places.rs` |
| `assembly.rs` | The checker never runs | `the_checker_looks_at_every_solid_if_it_is_asked` in `break_solids.rs` |
| `tree.rs` | The tolerance ignores the scale of the place | `a_solid_that_is_placed_larger_is_less_exact` in `break_places.rs` |
| `fit.rs` | The nodes of an exact curve are ignored | `splines_for_common_edges_keep_the_tolerance` in `break_writer.rs` |
| `fit.rs` | The nodes of the second turn are ignored | `splines_for_common_edges_keep_the_tolerance` in `break_writer.rs` |
| `save.rs` | Frames may be a hundredth off square | `frames_have_to_be_square_and_numbers_finite` in `break_save.rs` |
| `save.rs` | The writer does not hold on to its bodies | `bodies_that_are_gone_are_not_mistaken_for_new_ones` in `break_save.rs` |
| `save.rs` | A writer from a file does not hold on to it | `bodies_that_are_gone_are_not_mistaken_for_new_ones` in `break_save.rs` |
| `save.rs` | Minus zero becomes zero | `a_wrong_number_of_ends_is_put_right` in `break_save.rs` |
| `save.rs` | The patches of a surface are not compared | `every_number_comes_back` in `break_save.rs` |
| `save.rs` | The pieces of a curve are not compared | `every_number_comes_back` in `break_save.rs` |
| `save.rs` | The two ends that touch are swapped | `every_number_comes_back` in `break_save.rs` |
| `save.rs` | A pole forgets that it lies sideways | `every_number_comes_back` in `break_save.rs` |
| `save.rs` | The tolerance of a vertex is lost | `every_number_comes_back` in `break_save.rs` |
| `save.rs` | The next free number of a face is forgotten | `the_next_number_is_kept` in `break_save.rs` |
| `save.rs` | Whole numbers may be too large | `lists_are_as_long_as_they_say` in `break_save.rs` |
| `save.rs` | A use of an edge may come twice | `edges_and_faces_have_to_agree` in `break_save.rs` |
| `save.rs` | An edge may have any number of uses | `edges_and_faces_have_to_agree` in `break_save.rs` |
| `save.rs` | An edge may name a face that does not have it | `edges_and_faces_have_to_agree` in `break_save.rs` |
| `save.rs` | A face may have an edge that does not know it | `edges_and_faces_have_to_agree` in `break_save.rs` |
| `save.rs` | A wrong number of ends at a vertex stays | `a_wrong_number_of_ends_is_put_right` in `break_save.rs` |
| `save.rs` | A wrong number of ends at a vertex becomes 0 | `a_wrong_number_of_ends_is_put_right` in `break_save.rs` |
| `save.rs` | Numbers may be infinite | `frames_have_to_be_square_and_numbers_finite` in `break_save.rs` |
| `save.rs` | X and y of a frame may be at any angle | `frames_have_to_be_square_and_numbers_finite` in `break_save.rs` |
| `save.rs` | A radius of zero is accepted | `sizes_are_larger_than_zero` in `break_save.rs` |
| `save.rs` | Sine and cosine of a cone need not fit | `sizes_are_larger_than_zero` in `break_save.rs` |
| `save.rs` | Weights may be negative | `weights_are_larger_than_zero` in `break_save.rs` |
| `save.rs` | A section curve may start anywhere | `the_range_of_an_edge_rises_and_is_no_longer_than_its_curve` in `break_save.rs` |
| `save.rs` | The nodes of a section curve may be out of order | `the_range_of_an_edge_rises_and_is_no_longer_than_its_curve` in `break_save.rs` |
| `save.rs` | The range of an edge may fall | `the_range_of_an_edge_rises_and_is_no_longer_than_its_curve` in `break_save.rs` |
| `save.rs` | A section curve may have many turns | `the_range_of_an_edge_rises_and_is_no_longer_than_its_curve` in `break_save.rs` |
| `save.rs` | A spline may have many turns | `the_range_of_an_edge_rises_and_is_no_longer_than_its_curve` in `break_save.rs` |
| `save.rs` | Files of the next versions are read | `only_the_format_of_today_is_read` in `break_save.rs` |
| `save.rs` | A loop may have no edges | `lists_are_as_long_as_they_say` in `break_save.rs` |
| `save.rs` | A table may have more chunks than it says | `a_table_has_as_many_chunks_as_it_needs` in `break_save.rs` |
| `save.rs` | A chunk may be empty | `lists_are_as_long_as_they_say` in `break_save.rs` |
| `lib.rs` | The ending p21 is not known | `every_ending_has_its_format` in `break_files.rs` |
| `lib.rs` | A body far out on the negative side gets no warning | `a_body_that_is_far_out_on_any_side_gets_a_warning` in `break_files.rs` |
| `lib.rs` | The place of a far solid is ignored | `the_farthest_place_of_a_solid_is_the_one_to_warn_about` in `break_files.rs` |
| `lib.rs` | The first far place is named and not the farthest | `the_farthest_place_of_a_solid_is_the_one_to_warn_about` in `break_files.rs` |
| `lib.rs` | Many bodies may make a mesh of any size | `many_bodies_share_one_limit` in `break_files.rs`, where the program ends |
| `lib.rs` | A chord ten times too small is allowed | `a_file_that_changed_is_not_written_over` in `break_files.rs` |
| `lib.rs` | The large radius of a torus is ignored | `chords_are_refused_where_the_smallest_step_ends` in `break_files.rs` |
| `lib.rs` | The radius of a cone is ignored | `chords_are_refused_where_the_smallest_step_ends` in `break_files.rs` |
| `lib.rs` | Joined meshes mix up normals and points | `joined_meshes_keep_points_normals_and_faces_apart` in `break_files.rs` |
| `lib.rs` | Joined meshes lose their bad faces | `joined_meshes_keep_points_normals_and_faces_apart` in `break_files.rs` |
| `lib.rs` | Meshes in glTF are joined | `a_file_of_meshes_has_its_own_form` in `break_files.rs` |
| `lib.rs` | The estimate ignores the rim of a small cap | `the_estimate_for_a_small_cap_is_small` in `break_files.rs` |
| `read.rs` | A faulty body leaves a file well | `a_file_is_well_if_nothing_about_it_is_a_guess` in `break_files.rs` |
| `read.rs` | A less exact body gets the largest tolerance | `a_file_is_well_if_nothing_about_it_is_a_guess` in `break_files.rs` |
| `read.rs` | The tolerance of a body in a file of Heartwood is lost | `a_file_is_well_if_nothing_about_it_is_a_guess` in `break_files.rs` |
| `read.rs` | A version that failed half way stays in the file | `a_version_that_does_not_fit_leaves_nothing_behind` in `break_files.rs` |
| `read.rs` | Each version is written whole | `a_version_adds_only_what_is_new` in `break_files.rs` |
| `save.rs` | A link is replaced by a file | `a_link_stays_a_link_and_rights_stay_as_they_are` in `break_files.rs` |
| `save.rs` | The rights of a file are lost | `a_link_stays_a_link_and_rights_stay_as_they_are` in `break_files.rs` |
| `save.rs` | A device or pipe is replaced | `a_pipe_stays_a_pipe` in `break_files.rs` |
| `args.rs` | Numbers may be far below zero | `numbers_out_of_range_are_refused_on_both_sides` in `break_capi.rs` |
| `args.rs` | Sizes below the tolerance are accepted | `numbers_out_of_range_are_refused_on_both_sides` in `break_capi.rs` |
| `args.rs` | The axes of a frame may be parallel | `shapes_that_make_no_sense_are_refused` in `break_capi.rs` |
| `args.rs` | Directions of extreme length are refused | `shapes_that_make_no_sense_are_refused` in `break_capi.rs` |
| `args.rs` | An array may be longer than the memory | `pointers_and_texts_are_checked` in `break_capi.rs` |
| `args.rs` | A text that is not UTF-8 is taken for an empty one | `pointers_and_texts_are_checked` in `break_capi.rs` |
| `body.rs` | A cone may have two radii of zero | `shapes_that_make_no_sense_are_refused` in `break_capi.rs` |
| `body.rs` | A torus may meet itself | `shapes_that_make_no_sense_are_refused` in `break_capi.rs` |
| `body.rs` | A body may be moved out of reach to the negative side | `numbers_out_of_range_are_refused_on_both_sides` in `break_capi.rs` |
| `body.rs` | A body may be scaled to nothing | `numbers_out_of_range_are_refused_on_both_sides` in `break_capi.rs` |
| `body.rs` | A matrix without a shift in x is read by rows | `a_matrix_moves_a_body_as_it_moves_points` in `break_capi.rs` |
| `body.rs` | A matrix that mirrors only turns | `a_matrix_moves_a_body_as_it_moves_points` in `break_capi.rs` |
| `body.rs` | A small scale is dropped | `a_matrix_moves_a_body_as_it_moves_points` in `break_capi.rs` |
| `fail.rs` | Panics after a call are swallowed | `panics_of_the_program_are_still_reported` in `break_capi.rs` |
| `file.rs` | The tolerance of a STEP file is ignored | `step_files_follow_their_options` in `break_capi.rs` |
| `measure.rs` | The error of the mass is lost | `the_error_of_a_mass_is_handed_on` in `break_capi.rs` |
| `measure.rs` | An audit may take any number of samples | `every_kind_of_failure_has_its_status` in `break_capi.rs` |
| `measure.rs` | An audit of a far body is tried | `every_kind_of_failure_has_its_status` in `break_capi.rs` |
| `mesh.rs` | A face without triangles has one | `the_mesh_of_one_face_has_its_number` in `break_capi.rs` |
| `report.rs` | The number of an input loses its upper half | `a_report_knows_its_inputs_and_both_numbers` in `break_capi.rs` |
| `report.rs` | A run names the old numbers twice | `a_report_knows_its_inputs_and_both_numbers` in `break_capi.rs` |
| `sweep.rs` | A draft may be far below zero | `every_kind_of_failure_has_its_status` in `break_capi.rs` |
| `sweep.rs` | A turn may be far below zero | `every_kind_of_failure_has_its_status` in `break_capi.rs` |
| `topology.rs` | The angle of a cone is measured from its base | `shapes_have_all_of_their_sizes` in `break_capi.rs` |
| `topology.rs` | The focal length of a parabola is its radius | `shapes_have_all_of_their_sizes` in `break_capi.rs` |
| `topology.rs` | The tolerance of a vertex is lost | `tags_change_nothing_else` in `break_capi.rs` |
| `topology.rs` | A face may point anywhere up to a right angle | `a_face_or_edge_is_found_by_where_it_looks` in `break_capi.rs` |
| `topology.rs` | A tag gives faces new numbers | `tags_change_nothing_else` in `break_capi.rs` |
| `topology.rs` | A tag drops the tolerance of the vertices | `tags_change_nothing_else` in `break_capi.rs` |
| `topology.rs` | A tag removes the tags of other faces | `tags_change_nothing_else` in `break_capi.rs` |
| `topology.rs` | A face alone has no tolerance at its vertices | `a_face_alone_keeps_the_tolerance_of_its_vertices` in `break_capi.rs` |

For the others no test was missing, or I could not write one.

| File | Fault | What it is | Why |
|---|---|---|---|
| `solid.rs` | A face that folds back does not count against turning | not settled | The check is only there for files that contradict themselves: one neighbour says that a face runs the wrong way, and another one that it does not. Without it more of these files are read. I found none that then gives a wrong solid, and I have no proof that there is none. |
| `solid.rs` | One face turns the loops of a whole shell | another check catches it | The votes can go. See below. |
| `solid.rs` | Joined arcs may be longer than a turn | cannot be reached | Arcs are joined only at a vertex that a seam needed, one after the other along one loop. Their sum is more than a turn only if the loop goes round the same circle twice, and such a loop bounds no face. |
| `shells.rs` | A line along a face is trusted | another check catches it | The check can go. See below. |
| `trail.rs` | A full way round a pole counts as none | cannot be reached | The way in and the way out at a pole have the same angle to 1e-9 only if both edges lie on each other from the pole on. That is a slit, and `remove_seams` has taken slits away before. The angle is taken at the next place on the edge and not at the pole, so two edges that touch at the pole have different angles. |
| `crease.rs` | The way back counts as the next one | cannot be reached | The way back is a candidate only if one part has both directions of a piece. Edges that a face uses twice are gone after `remove_seams`, and the two directions of a cut belong to the parts on its two sides. These are different parts, because `lines` cuts a closed direction at least twice. |
| `seams.rs` | A cut all the way round has no length | another check catches it | The check can go. See below. |
| `seams.rs` | The end of a ring is not its start | another check catches it | The case can go. See below. |
| `ray.rs` | Crossings outside a part count | another check catches it | The check can go. See below. |
| `ray.rs` | Parts behind the start are looked at | another check catches it | It only saves time. See below. |
| `save.rs` | A list may be longer than the file | another check catches it | The new test notices it in a build with overflow checks, which the quick profile does not have. See below. |
| `object.rs` | All objects are in one table | another check catches it | It only saves time. See below. |
| `relate.rs` | Unclear pairs come last | not settled | The order matters only if the kernel cannot decide about a pair. Balls, rods, rings and cones in contact, exact and free-form, turned and not, gave no such pair in a search of 15 minutes, which I stopped before its end. |

## Checks that can go

**The search along the line in `Shell::last`, shells.rs:167, `rise.abs() > 0.01`.** On a free-form face `crossings` reports a place only if the line is at least 0.05 radians away from the face there (ray.rs:77), so `rise` is at least sin 0.05 = 0.0499 and the check never acts. On an exact face `within` returns nothing for a place where the line touches the surface without crossing it. Where it does cross, the sign of `rise` is the side to which it goes, however flat the angle. So the check only discards right answers, and then another line is tried.

**The votes in `Solid::backward`, solid.rs:814 to 818.** If all simple faces of a shell agree about its direction, the majority says what the first one says. If they do not agree, the file contradicts itself: a normal or an edge is flagged the wrong way, and no turn of the whole shell makes the solid right. I flipped each side of a box. With the votes five of the six files came back with that side inside out. With one voice four of them did, and the other two were refused.

**`gap < 1e-9` in the middle of a sleeve, seams.rs:470, and in `OnFree::gap`.** The two ways between two stops add up to a whole turn, and `path` tries both of them. If one is shorter than 1e-9, the other one is not, and it is found under its own name. The check matters only if both stops are one place. Then the two loops share a vertex there, and `stops` has already returned nothing, because the boundary passes that vertex twice.

**The end of a ring in `Plan::place`, seams.rs:990.** A new vertex at the parameter t1 of a closed edge instead of t0 moves the pieces of that edge by one period. The points are the same, `known` compares points and not parameters, and `edge_stops` goes one period on from whatever comes first. The knots of a closed spline are written one period higher.

**`within(a) && within(b)` in `solve`, ray.rs:133.** Newton's method ends beyond the part by no more than a fifth of its size. If that is on the surface, it is a real crossing, which the neighbouring part finds as well, and `known` keeps one of the two. If it is beyond the border of the surface, the place is not in the face, and `within` in shells.rs says so.

Three checks have a twin and should stay:

- `r[4].1 < near || r[4].0 > far` in ray.rs:65 repeats `t > near && t < far` below it. It saves the work on parts behind the start.
- The 16 tables of objects in object.rs instead of one are there for threads that do not wait for each other.
- `n <= self.left.len()` in `Reader::count`, save.rs:717, is repeated in `Reader::list`, which every list goes through. But the degree of a spline is a count without a list, and `p + 1` overflows if the file says 2^64 - 1. With overflow checks that is a panic, and `lists_are_as_long_as_they_say` sees it. The quick profile has no such checks. There the sum becomes 0, and the curve is refused for its number of points.

For six more faults I first had an argument that no input shows them, and all six arguments were wrong. When I tried to write the proof down in full, or to build the solid that it speaks of, it named the input that breaks it: an arc of a parabola on one side of its vertex, a crease that turns a corner on a smooth surface, a Bezier point with a negative weight. So a check in this list deserves a second look before it goes.

## Inputs that fail without any fault

Each has a test marked `#[ignore]`, whose reason names the function and the line. In the order of the damage:

**1. Splines with a pole, and few decimals.** A quarter of a ball of radius 2 as splines, turned by 0.3 about x, moved by (0.1, 0.2, 0.5) and written with eight decimals comes back with the volume 24.91. It is 8.378. There is no warning and `check` accepts it. Only the audit sees it. Of 144 places and numbers of decimals from 6 to 8, this many go wrong:

| Part | Wrong of 144 |
|---|---|
| Quarter of a cone | 85 |
| Cone without a quarter | 70 |
| Eighth of a ball | 23 |
| Ball without an eighth | 22 |
| Quarter of a ball | 17 |
| Ball without a quarter | 16 |

`Solid::settle_edges` (solid.rs:1409) lets `settle` (edges.rs:96) work the edges into a pole out anew from the two surfaces, where these are least certain, and `pinned` (edges.rs:137) leaves such a curve as it is. When I kept the curve of the file for edges that end at a pole, none of the 864 was wrong. That is the place to repair. Tests: `a_quarter_of_a_spline_ball_with_eight_decimals_keeps_its_volume`, `a_vertex_beside_the_tip_of_a_spline_cone_does_not_change_the_solid`.

**2. A free-form solid whose loops all run the wrong way.** An egg in two halves, each of which fills its patch, comes back with the volume 0 and no warning. Files of mirrored parts look like that. `Solid::judge` (solid.rs:865) looks for an area below zero, and a loop around all of a patch gives 0. Test: `an_egg_with_both_loops_the_wrong_way_round_is_put_right`.

**3. A round edge that is flagged against its circle.** A ball of radius 5 with two flat cuts at the distance 4, where the second `EDGE_CURVE` says `.F.`, comes back as 523.6 instead of 494.3 without a warning. `Solid::backward` (solid.rs:805) asks one face for all of the shell, and `check` accepts a disc with a negative area. Test: `an_edge_against_its_circle_never_gives_a_wrong_solid`.

**4. One side of a box with the wrong `same_sense`.** For five of the six sides the box 1 x 2 x 3 comes back with that side inside out and no warning. The volume is still 6, because the wrong normal and the negative area cancel, but every later operation starts from a wrong face. The cause is in the same two functions. If `check` refused faces with a negative area, 3 and 4 would both be errors. Test: `a_side_with_the_wrong_normal_never_comes_back_inside_out`.

**5. The volume of a ball with an edge at a pole of all eight axes.** This one is in the kernel and needs no file. A ball of radius 5 with eight drilled holes, whose rims pass one pole of each axis that the kernel tries, has the volume 517.4. The kernel says 255.6, and -1212 if the rims miss the poles by 1e-8 radians. `check` accepts the body. `work_surface` (chart.rs:1249) takes the best of eight axes, even if that one has an edge at its pole. The writer has the same problem solved: it also tries the axes of the round edges. The input is unlikely, but nothing warns. Test: `a_ball_with_edges_at_all_poles_keeps_its_volume`.

**6. A free-form ball far from the origin gets no seam.** A ball without an eighth, ten metres away, fails in 28 of 200 poses with "found no seam for face 0", and the file has no seam for this face. Up to one metre none of 200 fails. `Outline::new` (trail.rs:311) drops steps shorter than 1e-12 where two edges meet. At ten metres the rounding is larger, and a step in a random direction decides what is inside. A bound that grows with the coordinates would repair it. Test: `a_free_form_ball_far_away_gets_its_seam`.

**7. A closed crease that is cut at its start.** A vase whose lower half has a crease up from a corner, and whose surface starts opposite to it, is refused with "the boundary of this face does not close on its surface". `split_at_lines` (crease.rs:297) looks for a change of side between the samples of an edge, but not from the last one of a closed edge to its first. The error is honest, but the file is right. Test: `a_crease_all_the_way_round_may_be_divided_where_it_starts`.

**8. The audit calls a sound body wrong.** For a dome it finds the winding 0.954 at (0.6, 0.8, 0.001) and not 1. The integral of the solid angle in audit.rs:135 (`fan`) or 153 (`solid_angle`) misses a narrow peak where the rim passes close to the plane of the point. Test: `the_audit_accepts_a_dome`.

**9. An edge beside its faces, between two samples.** An edge that leaves its faces by 0.02 mm is refused in most places, and accepted if the bump is between the places at which `section` (edges.rs:179) compares: 3/10 and 7/10 between two nodes. The exact edge takes its place, so the solid is right here. Test: `an_edge_beside_its_faces_is_refused_between_two_samples_too`.

Two more are decisions of the code and have no ignored test:

**10. A solid that the checker refuses is still returned.** It comes with a warning. A program that does not read the warnings goes on with a wrong solid, for example with crossed bars that have an edge flagged the wrong way.

**11. A free-form face that overlaps itself all the way round cannot be written.** It goes further than once round without closing, so no line of constant u is free of it. The writer says that it found no seam. `a_face_that_overlaps_itself_all_the_way_round_is_refused` holds it to this error.

## Decisions

- **One worktree for each of four workers**, and not one build after the other. Copies cost disk space, but 410 faults with two counts took hours even so.
- **`api.c` is compiled against the quick library.** The test that is there builds a release library for 48 seconds, which would have been most of the time for each fault. The same C program runs, so nothing is noticed less.
- **Files by topic and not one for each source file.** Seams, creases and poles need the same solids for faults in different files.
- **A solid by hand rather than files of other programs.** A file from outside shows that something is wrong, but not which number should be there.
- **The clock.** The date in a file can be tested only on the day itself. I compile a clock of eight lines with `cc` and load it before the library, for Linux with glibc only. The other way was to give `now` the time as an argument, which changes the code.
- **A full disk.** A shell limit on the size of files takes its place, so the test runs on every Unix and needs no rights.

## What is still missing

- The two faults that are not settled, in the table above.
- The faults were chosen by reading. 410 is many for these files, but it is not every decision in them.
- Reading and writing were tested with solids of up to some hundred faces. I did not look at how much time large files take.
- I ran the tests on Linux only.
