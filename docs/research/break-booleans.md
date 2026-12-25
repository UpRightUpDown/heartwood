# Faults on purpose in the booleans, the intersections and the layout of faces

This is the report on `crates/heartwood/src/boolean`, `crates/heartwood/src/intersect` and `crates/heartwood/src/topo/chart.rs`, at the merge of `booleans-preview` and `kernel` from 24 December 2026. No code of the kernel was changed.

## What came out

- 577 faults were put in, one at a time. The tests of the crate noticed 252 of them. With the new tests 405 are noticed.
- For 153 faults a test was missing, and it is written now. Of the other 172, another check catches 51, the result is the same for 43, only the time changes for 9, and 11 cannot be reached. For 58 there is neither an input nor a proof, and the last table names them.
- The kernel fails on plain inputs without any fault. In the worst case a boolean returns a ring with a block on it, and about three in ten of the points inside count as outside. There are 19 ignored tests for such inputs, in the order of damage [below](#inputs-that-fail-without-a-fault).
- Twelve checks can go, and one of them causes the worst failure.

| Files | Faults | Noticed before | Noticed now | Left |
|---|---|---|---|---|
| boolean | 251 | 90 | 168 | 83 |
| intersect, without free | 151 | 61 | 107 | 44 |
| intersect/free | 88 | 51 | 60 | 28 |
| topo/chart.rs | 87 | 50 | 70 | 17 |
| All | 577 | 252 | 405 | 172 |

"Noticed" means that a test of the crate `heartwood` fails, crashes or runs five times longer than usual. The tests of the other crates were run afterwards on every fault that those of `heartwood` had missed, except those named under [what is missing](#what-is-missing). They noticed two of them, at label.rs:160 and surfaces.rs:212, both in the test `roundtrip` of `heartwood-step`. The new tests notice both as well.

## The new tests

| File | What is in it |
|---|---|
| `booleans.rs` | 68 pairs of small solids, all three operations in both orders. Each result is judged by formulas: which points are inside, the volumes of simple solids, and the laws that tie the results together. |
| `booleans_contract.rs` | Tags and numbers of faces, lists of tools, solids out of reach, rays that aim at edges, and cuts by a plane. |
| `booleans_tolerance.rs` | Solids whose edges lie off their faces, rows of faces that agree with their neighbours only, and lids that leave a plate at a small angle. |
| `booleans_layout.rs` | Where points lie on faces, and which loops go together. |
| `booleans_surfaces.rs` | Pairs of surfaces: all curves, once each, and nothing else. |

They take 3 seconds together on 4 cores, of the 20 that were allowed.

## How the faults were run

Building the kernel for every fault would have taken most of the time. So a script put all faults into one copy of the source, each behind a number that the program reads from its environment. That is one build for all of them. Three things make sure that this measures the same as a change of the source:

- Without a number, the copy gives the same bits as the kernel: `heartwood-bench digest` prints the same lines for both.
- 16 faults were also written into the source for real, built and run. The same tests noticed them, and the same ones did not.
- Every new test passes on the kernel itself.

In a second mode the copy works out the right and the wrong value at every place and writes down where they differ. A test in which they never differ cannot notice the fault, so it was not run for it. The other tests ran alone and with one thread, the quick ones first, until one failed. The limit was five times the usual time and five seconds more. At the end, one test for each noticed fault ran again on a quiet machine, with the fault and without it. That confirmed all 405. It was needed for the other crates: with four test programs at once their tests failed for more than a hundred faults, and alone for two.

For the faults that were left, a program made random pairs of solids, looked for one that fails with the fault and passes without it, and then made its numbers smaller for as long as that stayed true. The last rounds alone were 66,700 pairs of solids and 6,400 pairs of surfaces. Many of the pairs in `booleans.rs` come from there, and a greedy choice left the 68 that are needed. The program found the failing inputs below in the same way.

## Inputs that fail without a fault

Lengths are in millimetres, and the inputs stand at the origin unless something else is said. A cone is given by its foot, its axis, its radius at the foot and at the top, and its height. A ring is given by its centre, its axis, the radius of the circle and that of the tube. The worst come first.

### Wrong, and no error

1. **Points on a ring get the wrong side.** Unite the ring at (1, 1, 1) along y with radii 2 and 1 and the block from (0, 0, 0) to (1, 1, 2). The volume and the mesh are right, but 275 of 4,991 points in the box count as outside although they are inside. That is about three in ten of the points inside: they give a volume of 29.1 where the solid has 41.3. Whatever asks this face on which side a point lies gets the same answer. The planes of the block touch the ring at its inner equator, so a column meets the boundary in pairs at one height. `Chart::side_on_ring` (chart.rs:940 to 947) removes the pairs and then takes the rest for a narrow band. Without these lines the same input comes out right, and no test fails. Tests: `a_block_that_touches_the_inside_of_a_ring` and the one behind it.
2. **Points in a slender cone count as outside.** A cone with the radii 2 and 1.9999998 and the height 4 is enough, without any boolean: `query::contains` is wrong for 596 of 4,992 points. `line_quadric` (intersect/surfaces.rs:1068) measures from the tip, which is 40 km away, and the squares have no digits left. The hits are 0.02 off. For a half angle of 1e-5 they are 2e-6 off. Tests: `a_cone_that_is_almost_a_rod` and `lines_through_slender_cones`.
3. **An edge lies 0.006 off its face.** Unite the rod at the origin along (3, 4, 0) with radius 2 and height 1 and the cone at (0, 0, 2) along y with radii 0 and 1 and height 3. The curve in which they meet passes the tip of the cone closely, and `ruled` (intersect/surfaces.rs:634) moves its end into the tip because that is within a thousandth of the region. `boolean` returns the body, although `check` refuses it. Test: `a_curve_that_only_passes_a_tip`.
4. **A face whose loops do not go together.** The prism along y over the triangle (1, 0), (2, 0), (0, 0) with its foot at 0 and the height 3, less the ring at the origin along x with radii 2 and 1, both turned and 37 m away. The numbers are in `a_wedge_in_a_ring_far_away`. At the origin it comes out right. `Chart::links_at` (chart.rs:1312) links loops that turn at one place: without it this input passes. That shows where to look, and not that the function is the cause.
5. **The point that stands for a face lies on its border.** `Chart::interior_point` (chart.rs:1073) takes the widest gap of all columns. In a turned cube two walls are upright but for rounding, and the column inside such a wall can be the widest by the last bit. In a cube along (1, 2, 2) this happens on five faces of six, and in 7,200 faces of randomly turned blocks 575 times. In a washer with the radii 3 and 2.99 the point is 7e-6 from the hole. `by_point` in label.rs uses this point to tell where whole parts lie, and refuses or answers for the border. Tests: `points_well_inside_the_faces_of_a_turned_cube` and `a_point_well_inside_a_washer`.
6. **Volumes that are wrong for a right solid.** These are faults of `mass.rs` and not of the files of this report. In all of them the points are on the right side.
   - The common part of a block and a free-form ball that is centred on its edge has 0.39 and not 0.13. Test: `the_volume_of_a_quarter_of_a_free_form_ball`.
   - The common part of a ring and a rod through its tube is 3.4e-5 too large. An integral over slices gives 6.6867308. Test: `the_volume_of_a_rod_in_a_ring`.
   - A cone whose tip lies on another surface. That is known for the volume. The mesh of the same body is wrong, too: for the cone at (0, 0, 2) along y with radii 1 and 0 and height 1, and the ball at (0, 1, 0) with radius 2, all three meshes say that they are closed, and their volume is 0.
7. **An edge 1.8 tolerances off its face.** Two posts that are 0.9 tolerances lower and higher than the beam between them. `Sew::unite` (sew.rs:354) keeps the plane of the first of two that serve equally well, and then no plane serves the third face. The plane of the beam would. Test: `a_beam_that_agrees_with_both_posts`.
8. **The number of faces depends on the order.** A block with free-form faces inside another one, flush on five sides: 10 faces or 6. The solid is the same. Test: `a_block_with_free_form_faces_inside_another`.
9. **The tolerance of a corner is forgotten.** `Sew::vert_at` (sew.rs:722) adds the corners of the second body at a cut without the tolerance they had. The first body keeps them. There is no test for this one, as no result was wrong because of it.

### Refused, although the input is plain

In 33,804 random pairs with small whole numbers 80 were refused, and in 32,000 with numbers that miss them by 1e-9 to 1e-5 there were 376. Nearly all have a cone or a ring that touches something. These are the smallest:

| Input | What the kernel says | Test |
|---|---|---|
| Cone at the origin along x, radii 2 and 0, height 1, and one along z, radii 1 and 0, height 2 | could not work out where two surfaces meet. `split_at_poles` (branches.rs:214) is involved: without its cuts the input passes. | `cones_whose_axes_cross` |
| Cone with its tip on the outer equator or on the tube of a ring | could not work out where two surfaces meet | `a_cone_whose_tip_lies_on_a_ring` |
| Block from (0, 0, 0) to (1, 2, 1), and the cone at (0, 1, 0) along (0, 1, 1), radii 0 and 2, height 2 | contradictory evidence about the cone | `a_cone_whose_wall_runs_along_a_corner` |
| Cone and rod, or two cones, that touch along their walls | the cut boundary does not close | `a_cone_that_touches_a_curved_wall` |
| Prism or block that touches the inner equator of a ring | contradictory evidence about the ring | `a_prism_in_the_hole_of_a_ring` |
| Ring with a hole through it, and a ball that touches the inner equator | the result does not close along an edge | `a_ball_that_touches_a_ring_with_a_hole` |
| Rod hollowed by a ball, cut by a plane through its axis | the result does not close along an edge | `a_cut_through_the_axis_of_a_hollowed_rod` |

### Tests that fail already

Two tests fail on this merge without any change. `near::random_pairs_that_agree_almost` finds one wrong pair, number 165, where the union has 1000 or 1000.0003 by the order. `the_smaller_cases_are_right` in `heartwood-bench` expects the case C26/grid7x4x4 to be wrong, and it is right now, so it has to leave the list `KNOWN`.

## Checks that can go

Each is argued from the code. In the runs, no result changed without them.

1. **chart.rs:940 to 947**, the rule for narrow bands in `side_on_ring`. `side_by_gap` behind it answers for them as well, and the rule is wrong for the first input above.
2. **arrange.rs:924 and 949**, whether a piece has the face already. `Piece::cut` asks the same.
3. **split.rs:207**, `olds == 0 || torus || names[0] == rest`. A face is connected, and a cut that divides it gives two groups of loops at least. With one group the face stays one region, with all its old loops.
4. **arrange.rs:794**, `changed |= !whole`. An edge with a single span has the whole edge in it, and `spans.len() != 1` stands above.
5. **arrange.rs:817**, `whole[1]`. Only `whole[0]` is read, so one number is enough, and `dir` always holds for it.
6. **chart.rs:660**, `closed_columns` in `fin_tree`. This tree is only asked for edges near a point, which is right on balls and rings, too. Where columns are followed the question comes again.
7. **surfaces.rs:473**, `nappe` for circles. On the profile of a cone the radius is positive on its own side of the tip only. The test for singular points at the tip has to stay.
8. **sew.rs:325**, `x.side != y.side`. `same` holds a face of the first body and one of the second in this order, so two faces of one body are never found.
9. **split.rs:449 and sew.rs:474**, two guards that cannot fire. The first asks whether a walk through a permutation comes back, the second whether a piece has the node at which its two ends were joined.
10. **net.rs:477**, the wider of two ranges for the same number. The other stands five lines below.
11. **branches.rs:101 or 102**, how near two ends have to be. Each covers for the other.
12. **split.rs:144**, `drop_spurs`. `trace` walks a slit out and back, and `merge_faces` closes it. It may stay for the time it saves.

The factor with the cosine in `slopes` (net.rs:286 and 299) is not needed for the proof either. Without it the numbers are the derivative of the polynomial over the half angle, which has the same zeros.

## Decisions

- **All faults in one build.** The brief asks for one build for each fault. One build with a switch leaves the time for running tests, but it needs a proof that the switch changes nothing else. The section above gives it.
- **Only tests in which the value differs.** The other way was to run all tests for all faults. That costs much more time and cannot find more, since a value that never differs changes nothing.
- **A judge with formulas, used for all pairs.** The other way was an exact volume for every case. The formula says for every point what is right, and the volumes have to add up, so one judge serves every pair and the cases stay one line long.
- **The orders of the operands have to give the same counts.** The kernel promises the same solid and not the same edges. The cases in the file keep the counts, so a change there is worth a look.
- **Free-form surfaces got less.** They need much longer, so only 900 of the pairs of solids and about 2,400 of the pairs of surfaces had one. 18 of the open faults are in `intersect/free`, 9 of them in `contact.rs`.
- **Known faults were left out**, as asked: the ball off centre in the tube of a ring, and the second attempt that removes a small feature.

## What is missing

- The 58 open faults. The last table says for each what it would take. Many need a pole on a boundary, a contact of free-form surfaces or a number that no input came near.
- The tests of the Python package and the C programs. They took longer than 100 seconds here and were left out. The tests inside `heartwood-bench` were left out as well, because one of them [fails already](#tests-that-fail-already).
- Splines in the outline of solids. Only primitives, prisms and rounded plates were used, and their free-form copies.
- A judge for volumes that shares nothing with `mass.rs`. For parts made of several solids, the volumes are only compared with each other.

## The faults that no test noticed

The place is the file and the line. The third column is the code with the fault. "nothing" means that the statement was left out.

### A test was missing

| Place | Code | Fault | Noticed by |
|---|---|---|---|
| boolean/arrange.rs:198 | `tol + 8.0 * crate::TOL` | `tol` | tolerance |
| boolean/arrange.rs:233 | `off > 0.0` | `false` | tolerance |
| boolean/arrange.rs:256 | `s.may_reach(&b.grow(tol))` | `s.may_reach(b)` | pairs |
| boolean/arrange.rs:274 | `own.coincides(s, &f.bbox, crate::TOL).is_none()` | `false` | tolerance |
| boolean/arrange.rs:279 | `if matches!(g.curve, Curve::Line { .. }) { 1 } else { 8 }` | `1` | tolerance |
| boolean/arrange.rs:284 | `if d <= own.dist(p).abs() { 0.0 } else { d }` | `d` | tolerance |
| boolean/arrange.rs:444 | `0.0713 + 0.2 * k as f64` | `0.2 * k as f64` | pairs |
| boolean/arrange.rs:446 | `s.dist(geom.curve.eval(*x)).abs().total_cmp(&s.dist(geom.curve.eval(*y)).abs())` | `s.dist(geom.curve.eval(*y)).abs().total_cmp(&s.dist(geom.curve.eval(*x)).abs())` | pairs |
| boolean/arrange.rs:461 | `tol / sin.clamp(0.05, 1.0)` | `tol` | pairs |
| boolean/arrange.rs:471 | `face.chart.locate(ev.p, tol)` | `face.chart.locate(ev.p, 100.0 * tol)` | pairs, tolerance |
| boolean/arrange.rs:471 | `face.chart.locate(ev.p, tol)` | `face.chart.locate(ev.p, 0.01 * tol)` | pairs |
| boolean/arrange.rs:515 | `n.cross(beyond).norm() > 0.1 && !in_both` | `false` | pairs |
| boolean/arrange.rs:561 | `self.tol.max(vx.tol)` | `self.tol` | tolerance |
| boolean/arrange.rs:575 | `events.iter().map(\|e\| e.tol).fold(0.0, f64::max)` | `self.tol` | pairs |
| boolean/arrange.rs:581 | `a.tol + reach` | `a.tol` | pairs |
| boolean/arrange.rs:584 | `a.tol.max(b.tol)` | `a.tol.min(b.tol)` | pairs, tolerance |
| boolean/arrange.rs:584 | `a.tol.max(b.tol)` | `10.0 * a.tol.max(b.tol)` | contract, pairs |
| boolean/arrange.rs:593 | `(e.vert.map_or(2, \|v\| v.0), e.tol)` | `(e.vert.map_or(2, \|v\| v.0), 0.0)` | pairs |
| boolean/arrange.rs:618 | `node.p.dist(ev.p) + self.tol` | `self.tol` | pairs |
| boolean/arrange.rs:659 | `list.iter().all(\|x\| x.1 != k)` | `true` | pairs |
| boolean/arrange.rs:675 | `node.vert[ed.side as usize].is_some() && !node.shared` | `node.vert[ed.side as usize].is_some()` | pairs |
| boolean/arrange.rs:680 | `(ring \|\| (t > geom.t0 && t < geom.t1))` | `true` | pairs |
| boolean/arrange.rs:803 | `q.geom.curve.d1(u).1.dot(d) > 0.0` | `true` | pairs |
| boolean/arrange.rs:977 | `f.face.surface.dist(p).abs() <= self.tol` | `true` | pairs |
| boolean/arrange.rs:1065 | `node.tol + 2.0 * self.tol` | `self.tol` | pairs |
| boolean/arrange.rs:1065 | `node.tol + 2.0 * self.tol` | `1e4 * self.tol` | pairs |
| boolean/arrange.rs:1079 | `f.bbox.grow(self.slack).contains(m)` | `true` | pairs |
| boolean/arrange.rs:1080 | `g.bbox.grow(self.slack).contains(m)` | `true` | pairs |
| boolean/arrange.rs:1089 | `!c.closed` | `false` | pairs, tolerance |
| boolean/mod.rs:105 | `!near(a) \|\| !near(b)` | `!near(a)` | contract |
| boolean/mod.rs:129 | `[0.1, 10.0, 100.0]` | `[100.0, 10.0, 0.1]` | pairs, tolerance |
| boolean/mod.rs:215 | `!list.iter().all(\|b\| b.0.max_abs() <= crate::REACH)` | `false` | contract |
| boolean/mod.rs:226 | `10.0 * crate::TOL` | `-1e-3` | contract |
| boolean/mod.rs:230 | `!taken[j as usize]` | `true` | contract |
| boolean/inside.rs:62 | `Loc::On { .. } => return None,` | `Loc::On { .. } => { if ON { continue } return None },` | contract |
| boolean/label.rs:56 | `old != s` | `false` | pairs |
| boolean/label.rs:66 | `reaches_out(ar, f, &boxes[f.side as usize])` | `false` | pairs |
| boolean/label.rs:150 | `up[x.max(y) as usize] = x.min(y);` | nothing | pairs |
| boolean/label.rs:160 | `old != s` | `false` | pairs, tolerance |
| boolean/label.rs:190 | `side == 1` | `side == 0` | pairs |
| boolean/label.rs:236 | `o.contains(bb.min) && o.contains(bb.max)` | `o.contains(bb.min) \|\| o.contains(bb.max)` | pairs |
| boolean/label.rs:276 | `if same { State::Same } else { State::Opposite }` | `State::Same` | pairs |
| boolean/label.rs:336 | `sin.abs() < SAME && cos > 0.0` | `sin.abs() < 0.1 && cos > 0.0` | pairs |
| boolean/label.rs:342 | `(x.0 - y.0).abs() < SAME` | `false` | pairs |
| boolean/label.rs:374 | `[1e-3, 3e-3, 0.01, 0.03, 0.1, 0.3]` | `[0.3; 6]` | pairs |
| boolean/label.rs:374 | `[1e-3, 3e-3, 0.01, 0.03, 0.1, 0.3]` | `[1e-3; 6]` | pairs |
| boolean/label.rs:377 | `gap.abs() > 5.0 * tol` | `gap.abs() > 0.0` | pairs |
| boolean/split.rs:161 | `matches!(surface, Surface::Sphere { .. })` | `false` | pairs |
| boolean/split.rs:164 | `work_surface(&face.surface, old.chain(new))` | `work_surface(&face.surface, old)` | pairs |
| boolean/split.rs:226 | `b.grow(ar.slack).overlaps(bb)` | `false` | contract |
| boolean/split.rs:307 | `a.dist(p) < 10.0 * tol` | `false` | pairs |
| boolean/split.rs:307 | `-s.frame().z` | `s.frame().z` | pairs |
| boolean/split.rs:322 | `a.dot(b) > 0.95` | `true` | pairs |
| boolean/split.rs:340 | `[0.02, 0.1, 0.3, 0.6]` | `[0.6; 4]` | pairs |
| boolean/split.rs:343 | `off.abs() > 10.0 * tol` | `off.abs() > 0.0` | pairs |
| boolean/sew.rs:162 | `fr.whole \|\| fr.old.binary_search(&l).is_ok()` | `fr.whole` | pairs |
| boolean/sew.rs:189 | `(self.ar.unlike.is_empty() \|\| self.unite(&mut groups, x, y))` | `true` | tolerance |
| boolean/sew.rs:250 | `groups.get(&r).map_or(r, \|g\| g.like)` | `r` | tolerance |
| boolean/sew.rs:344 | `.fold(g.off, \|off, &k\|` | `.fold(0.0, \|off, &k\|` | tolerance |
| boolean/sew.rs:350 | `first.min(second) > crate::TOL` | `false` | tolerance |
| boolean/sew.rs:354 | `second < first` | `false` | tolerance |
| boolean/sew.rs:357 | `g.off = first.min(second);` | nothing | tolerance |
| boolean/sew.rs:441 | `self.close_ring(p, k)` | `false` | contract |
| boolean/sew.rs:455 | `self.restore(p);` | nothing | contract |
| boolean/sew.rs:511 | `ga.curve.eval(ga.curve.project(x, ga.t0)).dist(x) > 2.0 * tol` | `false` | pairs |
| boolean/sew.rs:633 | `a < -1e-9` | `a < 0.0` | pairs |
| boolean/sew.rs:640 | `list.rotate_left(round_start(&angles));` | nothing | pairs |
| boolean/sew.rs:661 | `of.is_some_and(\|of\| goes_past(of))` | `true` | pairs |
| boolean/sew.rs:664 | `!past && (0..n).any(\|i\| starts(i) == starts(i + 1))` | `false` | pairs |
| boolean/sew.rs:767 | `body.add_vertex_tol(old.p, old.tol)` | `body.add_vertex(old.p)` | tolerance |
| boolean/sew.rs:788 | `outs[*best as usize].old.len() < o.old.len()` | `false` | contract |
| boolean/sew.rs:849 | `face.with_tag(src(o.rep).tag)` | `face` | contract |
| boolean/sew.rs:853 | `held.values_mut().for_each(\|h\| h.sort_unstable());` | nothing | pairs |
| boolean/sew.rs:895 | `o.parts.len() > 1` | `false` | contract |
| boolean/sew.rs:908 | `!new.iter().all(\|&e\| whole(self.body.edge(e)))` | `false` | pairs |
| boolean/sew.rs:952 | `Face::with_loops(face.surface.clone(), face.sense, loops).with_tag(face.tag)` | `Face::with_loops(face.surface.clone(), face.sense, loops)` | contract |
| boolean/plane.rs:34 | `(r - q.z).max(room)` | `r` | contract |
| boolean/plane.rs:89 | `down(i).total_cmp(&down(j))` | `down(j).total_cmp(&down(i))` | contract |
| intersect/branches.rs:111 | `4 * sw.degree() + 3` | `1` | pairs |
| intersect/branches.rs:151 | `p > ua + 1e-12 && p < ub - 1e-12` | `false` | pairs |
| intersect/branches.rs:321 | `Aabb::from_points([p, q]).grow(0.2 * l).overlaps(region)` | `Aabb::from_points([p, q]).overlaps(region)` | pairs |
| intersect/branches.rs:335 | `(0..m).find(\|&i\| !keep[i]).unwrap_or(0)` | `0` | pairs |
| intersect/surfaces.rs:131 | `t1 - t0 <= self.tol` | `false` | pairs |
| intersect/surfaces.rs:190 | `n2 < 1e-28` | `n2 < 1e-8` | contract, pairs |
| intersect/surfaces.rs:201 | `0.1 * out.tol` | `100.0 * out.tol` | pairs |
| intersect/surfaces.rs:212 | `h.abs() >= r - out.tol` | `h.abs() >= *r` | pairs |
| intersect/surfaces.rs:282 | `0.1 * out.tol` | `1e4 * out.tol` | pairs |
| intersect/surfaces.rs:310 | `d1.abs() < 1e-13 \|\| d2.abs() < 1e-13` | `false` | pairs |
| intersect/surfaces.rs:312 | `t <= 0.0` | `false` | surfaces |
| intersect/surfaces.rs:320 | `t1.abs().max(t2.abs()) > 1e4 * reach` | `false` | pairs, surfaces |
| intersect/surfaces.rs:334 | `t1 * t2 < 0.0` | `true` | surfaces |
| intersect/surfaces.rs:383 | `r <= q` | `r > q` | pairs |
| intersect/surfaces.rs:414 | `0.1 * out.tol` | `1e4 * out.tol` | pairs |
| intersect/surfaces.rs:425 | `f.z.dot(axis.z).signum()` | `1.0` | pairs, surfaces |
| intersect/surfaces.rs:438 | `h.abs() < r - out.tol` | `h.abs() < r` | pairs, surfaces |
| intersect/surfaces.rs:460 | `d < r1 + r2 - out.tol && d > (r1 - r2).abs() + out.tol` | `d < r1 + r2 && d > (r1 - r2).abs()` | surfaces |
| intersect/surfaces.rs:478 | `rho.abs() <= out.tol && nappe(a) && nappe(b)` | `false` | surfaces |
| intersect/surfaces.rs:540 | `v.abs() > self.limit` | `false` | pairs |
| intersect/surfaces.rs:558 | `a.abs() < 1e-9` | `false` | pairs |
| intersect/surfaces.rs:593 | `!cone && self.coeffs(0.0).0.abs() < 1e-12` | `false` | pairs |
| intersect/surfaces.rs:609 | `(out.region.center() - f.o).dot(f.z)` | `0.0` | pairs |
| intersect/surfaces.rs:625 | `out.singular.push(x);` | nothing | surfaces |
| intersect/surfaces.rs:634 | `pts[0].dist(x) < near` | `false` | pairs |
| intersect/surfaces.rs:642 | `pts[l - 1].dist(x) < near && l > 2` | `false` | pairs |
| intersect/surfaces.rs:691 | `(v > 0.0 && v < self.limit)` | `(v < self.limit)` | surfaces |
| intersect/surfaces.rs:770 | `parallel(g.z.dot(f.z).abs(), out)` | `false` | pairs, surfaces |
| intersect/surfaces.rs:784 | `out.singular.push(f.o + f.z * (minor * sin_cos(t).0 * s));` | nothing | surfaces |
| intersect/surfaces.rs:859 | `rho(near).max(rho(far))` | `rho(far)` | pairs, surfaces |
| intersect/surfaces.rs:862 | `self.t.max_curvature(p) + self.b.max_curvature(p)` | `self.t.max_curvature(p)` | pairs |
| intersect/surfaces.rs:893 | `crossings.retain(\|p\| shape.real(*p));` | nothing | surfaces |
| intersect/surfaces.rs:911 | `d.dot(f.z).abs() * reach <= eps` | `true` | pairs |
| intersect/surfaces.rs:912 | `d.dot(x.unit()).abs() * reach <= eps` | `true` | pairs |
| intersect/surfaces.rs:1064 | `q.dist(p) < 1e-6 * (1.0 + p.norm())` | `true` | pairs |
| intersect/surfaces.rs:1087 | `(o + d * t - q.o).dot(f.z) >= 0.0` | `true` | pairs |
| intersect/net.rs:213 | `1e-14 * top` | `0.0` | pairs |
| intersect/net.rs:379 | `(ru + rv) * self.shape.curvature(p) < 1.0` | `(ru + rv) * self.shape.curvature(p) < 1e-3` | pairs, surfaces |
| intersect/net.rs:482 | `!(-0.5..=1.5).contains(&s) \|\| !(-0.5..=1.5).contains(&t)` | `false` | pairs, surfaces |
| intersect/net.rs:489 | `<= self.tol` | `<= 1e-3 * self.tol` | pairs |
| intersect/net.rs:490 | `det < 0.0` | `true` | pairs |
| intersect/net.rs:530 | `0.08 / k` | `0.8 / k` | pairs |
| topo/chart.rs:315 | `best.is_none_or(\|b\| d < b.0)` | `best.is_none()` | layout |
| topo/chart.rs:362 | `f.z.cross(fr.z).norm2() > 1e-24` | `f.z.cross(fr.z).norm2() > 1e-3` | layout |
| topo/chart.rs:423 | `4usize.div_ceil(cuts.len() - 1)` | `1` | pairs |
| topo/chart.rs:614 | `da.abs() > 1.7` | `da.abs() > 3.1` | pairs |
| topo/chart.rs:813 | `self.surface.free().is_some()` | `false` | pairs |
| topo/chart.rs:852 | `best.is_none_or(\|b\| new < b)` | `true` | layout |
| topo/chart.rs:888 | `!self.closed_columns()` | `true` | layout |
| topo/chart.rs:944 | `[-1e-3, 1e-3].iter().all(\|d\| !self.column(a + d, false).is_empty())` | `true` | pairs |
| topo/chart.rs:961 | `h.0 - first.0 <= 1e-6` | `false` | pairs |
| topo/chart.rs:961 | `h.0 - first.0 <= 1e-6` | `h.0 - first.0 <= 0.1` | pairs |
| topo/chart.rs:977 | `s.da.abs() < 1e-7` | `false` | pairs |
| topo/chart.rs:1011 | `gaps.fold(s.da.abs(), f64::min)` | `{ drop(gaps); s.da.abs() }` | pairs |
| topo/chart.rs:1056 | `self.top().is_some() && self.top_inside()` | `false` | pairs |
| topo/chart.rs:1105 | `best.is_none_or(\|b\| w > b.0)` | `best.is_none()` | pairs |
| topo/chart.rs:1145 | `(closed \|\| !groups.contains(&rest))` | `true` | layout |
| topo/chart.rs:1302 | `m.is_multiple_of(2) && (0..m).all(\|k\| above(k) != above(k + 1))` | `true` | pairs |
| topo/chart.rs:1350 | `s.da.abs() < 1e-8 && angle_diff(s.a0, u).abs() < 1e-8` | `false` | pairs |
| topo/chart.rs:1360 | `len > CLEAR && (0..16).any(\|k\| !wall(b + len * (k as f64 + 0.5) / 16.0))` | `len > CLEAR` | pairs |
| topo/chart.rs:1396 | `t[1] + way(&l.swapped)` | `t[1]` | pairs |
| topo/chart.rs:1397 | `sum.iter().any(\|t\| t.abs() > PI)` | `false` | pairs |
| intersect/pierce.rs:78 | `tol / slope.abs()` | `0.0` | pairs |
| intersect/pierce.rs:175 | `n.t0 == range.0 && t < n.t0 \|\| n.t1 == range.1 && t > n.t1` | `false` | pairs |
| intersect/pierce.rs:178 | `1e-7 * hu + 2.0 * reach / du.norm()` | `0.0` | pairs |
| intersect/pierce.rs:340 | `near[j].t1 >= near[i].t0` | `near[j].t1 > near[i].t0` | pairs |
| free/mod.rs:231 | `t.thorough = true;` | nothing | pairs |
| free/contact.rs:761 | `major <= minor` | `false` | surfaces |
| free/cells.rs:409 | `!c.crosses && c.axis.is_none() && self.grazes(&c)` | `false` | pairs |
| free/cells.rs:1083 | `line.knots.iter().any(\|&k\| self.knots[k as usize].root.same(&r))` | `false` | pairs, surfaces |
| free/side.rs:89 | `bend[k].min(of(&e.bend)[k] * (from + half[c]))` | `bend[k]` | pairs |
| free/side.rs:759 | `c * up[i] + s * all[i]` | `c * up[i]` | pairs |
| free/curves.rs:264 | `d.cross(e).norm() <= CHORD * d.dot(e).abs()` | `true` | pairs |
| free/curves.rs:302 | `(0..4).all(ok)` | `true` | pairs |
| free/curves.rs:502 | `self.pole(steps, i, 64.0 * (self.shift.norm() + self.noise))` | `None::<Dot>` | pairs, surfaces |

### Another check catches the same

| Place | Code | Fault | Why |
|---|---|---|---|
| boolean/arrange.rs:458 | `z.before == 0 \|\| z.after == 0` | `false` | The vertex has an event of its own at the same place, `make_nodes` joins both, and `close_edges::push` refuses a node that is an end of the edge. |
| boolean/arrange.rs:458 | `z.before == 0 \|\| z.after == 0` | `z.before == 0` | As for the fault before: the vertex event and `close_edges::push`. |
| boolean/arrange.rs:466 | `ev.p = self.bodies[ed.side as usize].vertex(v).p;` | nothing | The place on the curve is within the tolerance of the vertex, and `rank` in `make_nodes` prefers the vertex. |
| boolean/arrange.rs:480 | `gg.curve.eval(u).dist(ev.p) <= etol` | `false` | The event is within `etol` of a vertex, which has an event of its own. `make_nodes` joins them and `close_edges::push` refuses the end. |
| boolean/arrange.rs:481 | `!ends \|\| self.edges[k as usize].edge.is_ring()` | `!ends` | `close_edges` looks for all nodes near every edge, rings included, and adds the one that is missing. |
| boolean/arrange.rs:515 | `n.cross(beyond).norm() > 0.1 && !in_both` | `!in_both` | An edge that leaves the face where the next one goes on smoothly touches that next face there, and `edge_face` counts touches. That gives the same node. |
| boolean/arrange.rs:515 | `n.cross(beyond).norm() > 0.1 && !in_both` | `n.cross(beyond).norm() > 0.1` | An edge that lies in both faces runs along their common edge and crosses nothing there. Its ends come from the vertices. |
| boolean/arrange.rs:544 | `inside = false` | `inside = true` | `cut_section` uses only nodes that are on both faces, so a node that is outside one of them is never asked for. |
| boolean/arrange.rs:623 | `node.vert[0].is_some() && node.vert[1].is_some()` | `false` | `close_edges` sets `shared` for a node with a vertex of the other body (`touched_by`), and events of edges do so in `make_nodes`. |
| boolean/arrange.rs:680 | `d <= node.tol` | `d <= 0.1 * node.tol` | Every event names the edges it lies on, so the search by distance only finds nodes that are there already. It is needed for nodes that were joined, and these are exact in all cases found. |
| boolean/arrange.rs:694 | `self.touched_by(k, side)` | `false` | The union of events in `make_nodes` marks the node as shared as soon as both bodies have an event there. |
| boolean/arrange.rs:924 | `piece.fins.iter().all(\|f\| f.face != g)` | `true` | `Piece::cut` makes the same test. One of the two can go. |
| boolean/arrange.rs:949 | `piece.fins.iter().all(\|x\| x.face != f)` | `true` | `Piece::cut` makes the same test. One of the two can go. |
| boolean/arrange.rs:1193 | `z.crosses()` | `true` | A place where two edges only touch gives one node more on both, and `merge_pieces` takes it out again. |
| boolean/inside.rs:66 | `!z.crosses()` | `false` | A touch has `before == after`, and there the ray runs along the surface, so `c.abs() < 1e-4` refuses the ray too. |
| boolean/label.rs:93 | `sides[s].len() == 1` | `false` | A part without a label gets one from a ray (`by_point`). The link only saves the ray. |
| boolean/label.rs:354 | `before == after` | `true` | The first and the last face around a piece disagree only if the body is open there. Then the other pieces of the part give another label and `note` refuses. |
| boolean/split.rs:144 | `drop_spurs(ar, &mut halves, bounds);` | nothing | `trace` walks a slit out and back in one loop, and `merge_faces` joins the two sides of a piece that lies within one part (`a == b` in `goes_on`). The step only saves time. |
| boolean/split.rs:211 | `olds > 0 && !torus && !names.contains(&rest)` | `false` | The group `rest` gets no loop, and `frags.retain` drops it. `loop_below` finds the region of every old loop. |
| boolean/split.rs:272 | `i < bounds \|\| fwd` | `true` | As for `drop_spurs` itself: a slit is healed in `merge_faces`. |
| boolean/split.rs:287 | `halves.len() == before` | `true` | As for `drop_spurs` itself. |
| boolean/sew.rs:92 | `s.uses.iter().any(\|u\| u.iter().filter(\|u\| u.fwd).count() * 2 != u.len())` | `false` | The check at the end of `Sew::build` asks the same of every new edge: two uses in opposite directions. |
| boolean/sew.rs:506 | `!alike` | `false` | The four samples behind it compare the curves themselves. |
| boolean/sew.rs:530 | `t1 <= t0` | `false` | A line that goes back is refused by the test for folding, and an angle is searched beyond the end of the first part. |
| boolean/sew.rs:556 | `edge.is_ring() == (piece.n[0] == NONE)` | `true` | `moved` refuses a closed edge that starts elsewhere, and the length refuses the others. |
| boolean/sew.rs:585 | `2 * wedges.len() != count` | `false` | A use without an edge gives a fin without one, and `Body::add_use` refuses it at the end of `Sew::build`. |
| boolean/sew.rs:708 | `self.left.extend(old);` | nothing | An edge loses an end only when it is joined with the next one, and that one is removed together with the vertex. |
| boolean/plane.rs:88 | `ar.same.contains_key(&pair_key(piece.fins[*i].face, top))` | `false` | Below the plane the solid is on one side of the curve only, so one of its faces goes down from there, and `min_by` finds that one before any flat face. |
| intersect/branches.rs:101 | `p.dist(q) < 1e-8 * (1.0 + p.abs().max_elem())` | `p.dist(q) < 1e-2 * (1.0 + p.abs().max_elem())` | The next line asks for 0.01 of the step, and the one after it for the direction. |
| intersect/branches.rs:102 | `p.dist(q) < 1e-2 * size` | `true` | The line before asks for 1e-8. |
| intersect/branches.rs:103 | `(p - before).angle(after - q) < 2.0 * TURN` | `true` | Branches that meet at an angle do so at a crossing, and the last line refuses those. |
| intersect/branches.rs:224 | `sw.poles().iter().map(\|&p\| crate::math::wrap_angle(p, ua)).collect()` | `SmallVec::new()` | `sample` cuts a curve where it runs off, by halving the last step until it is 1e-9 long. |
| intersect/surfaces.rs:98 | `self.tol * 10.0 + 1e-3 * self.region.diagonal()` | `0.0` | The region has grown by `slack` already, and `cut_section` accepts a node a few tolerances beyond the end. |
| intersect/surfaces.rs:118 | `self.tol * 10.0 + 1e-3 * self.region.diagonal()` | `0.0` | As for lines. |
| intersect/net.rs:477 | `!(-1.0..=2.0).contains(&s) \|\| !(-1.0..=2.0).contains(&t)` | `false` | The test behind it, at -0.5 and 1.5, is stricter. |
| intersect/net.rs:552 | `fits &= clear;` | nothing | The number of knots on the border shows that two boxes overlap. |
| intersect/net.rs:737 | `z.saddle && self.shape.wanted(z.p, 0.0)` | `z.saddle` | `singular_events` asks both faces whether they hold the point. |
| topo/chart.rs:660 | `self.closed_columns()` | `false` | The tree is only used to find edges near a point, which is right on every surface. `closed_columns` is asked for again where columns are followed. The first test can go, and balls and rings then get the tree as well. |
| topo/chart.rs:944 | `[-1e-3, 1e-3].iter().all(\|d\| !self.column(a + d, false).is_empty())` | `false` | `side_by_gap` answers for narrow bands as well. The lines 940 to 947 can go, and the wrong answers in the list below go with them. |
| intersect/pierce.rs:62 | `self.spread < 1.0` | `true` | `smooth_cuts` hands over pieces that turn by less than a radian or so, and `bend` halves the others first. |
| intersect/pierce.rs:117 | `c.eval(y.t).dist2(p) < 1e-2 * tol * tol && free.eval(*at).dist2(free.eval(uv)) < tol * tol` | `false` | The same place twice gives two events, and `make_nodes` joins them. |
| intersect/pierce.rs:326 | `closed && (a.0 == all.0 && b.1 == all.1 \|\| b.0 == all.0 && a.1 == all.1)` | `false` | The two sides of a seam then make two groups, and a place that both find is dropped as known. |
| free/mod.rs:205 | `BEYOND * tol` | `0.0` | `Side::new` moves open edges outwards already, and `cut_section` accepts an end a few tolerances away. |
| free/contact.rs:216 | `g.bend[0] * g.bend[1] < 0.0` | `true` | No box around a bowl has four knots, so the place is worked out to rounding error instead. |
| free/contact.rs:225 | `self.stays(&at, &g, l)` | `true` | `Touch::Along` and `Touch::No` do the same in `explore`: the pairs are split further. |
| free/contact.rs:403 | `self.zones.iter().any(\|z\| z.p.dist(g.p) <= 10.0 * self.tol)` | `false` | `collide` refuses a second box over the first. |
| free/roots.rs:90 | `0.5 * (hi - lo) + AROUND` | `0.5 * (hi - lo)` | The boxes overlap by `LAP`, and a solution just outside is accepted. |
| free/roots.rs:129 | `count > patience && e_n > 0.5 * slope.abs()` | `false` | The search gives up after `LIMIT` boxes, and the whole is repeated with another shift. |
| free/roots.rs:177 | `(0..3).all(\|k\| (r[k] - m[k]).abs() <= h[k] + LAP)` | `true` | `Tracer::line` drops places outside the patch and those it knows. |
| free/roots.rs:304 | `count > patience && near.bend.is_finite()` | `false` | As for the same shortcut in `on_patch`. |
| free/roots.rs:501 | `out.dedup_by(\|a, b\| a.same(b));` | nothing | `Tracer::line` compares every place with those it knows (`Root::same`). |

### The result is the same

| Place | Code | Fault | Why |
|---|---|---|---|
| boolean/arrange.rs:524 | `tol * 2.0` | `tol` | `make_nodes` takes the larger tolerance of two events, and every other event has at least `tol`. |
| boolean/arrange.rs:538 | `2.0 * self.tol` | `0.1 * self.tol` | As for the fault before: the events that the singular point has to meet bring at least `tol` themselves. |
| boolean/arrange.rs:563 | `ev.shared = false;` | nothing | The edge is cut at one node more, where its own body touches it, and `merge_pieces` joins the two parts again. |
| boolean/arrange.rs:593 | `(e.vert.map_or(2, \|v\| v.0), e.tol)` | `(0, e.tol)` | Vertex and event are within the tolerance of the node, so either place serves. Only the last bits differ. |
| boolean/arrange.rs:593 | `(e.vert.map_or(2, \|v\| v.0), e.tol)` | `(e.vert.map_or(2, \|v\| 1 - v.0), e.tol)` | A vertex of either body within the tolerance of the node serves as its place. |
| boolean/arrange.rs:620 | `node.vert[s as usize].is_none()` | `true` | Two vertices of one body at one node are within the tolerance, and either one can stand for the node. |
| boolean/arrange.rs:675 | `node.vert[ed.side as usize].is_some() && !node.shared` | `false` | The edge is cut where its own body touches it, and `merge_pieces` joins the parts again. |
| boolean/arrange.rs:794 | `changed \|= !whole;` | nothing | `spans.len() != 1` says the same: an edge without a node inside has one span, and that is the whole edge. |
| boolean/arrange.rs:1128 | `t = t.clamp(self.t0, self.t1);` | nothing | Nodes on both faces lie on the curve within `near`, so a clamp moves none of them by more than that. |
| boolean/arrange.rs:1151 | `[0.4831, 0.2017, 0.7613]` | `[0.4831; 3]` | Two pieces of conics between the same two nodes that agree in one more point agree everywhere, unless they are both parts of one closed curve, and those differ in the middle. |
| boolean/label.rs:207 | `ar.bodies[1 - s].bbox().grow(ar.slack)` | `ar.bodies[1 - s].bbox().grow(-1e-3)` | A face whose box is outside the box of the other body is outside, and the rule for faces that take no part (`Sew::far`) says so. |
| boolean/split.rs:207 | `(olds == 0 \|\| torus \|\| names[0] == rest)` | `true` | A face is connected, and each cut curve inside it bounds two groups. With one group the face stays one region, and all old loops belong to it. The condition can go. |
| boolean/split.rs:207 | `(olds == 0 \|\| torus \|\| names[0] == rest)` | `(olds == 0 \|\| torus)` | As for the fault before. |
| boolean/sew.rs:325 | `x.side != y.side` | `true` | `same` has the number of a face of the first body first and one of the second behind it, and the numbers are never used twice. So a pair from one body is not found. |
| boolean/sew.rs:487 | `same_range(&a.geom.curve, &b.geom.curve)` | `true` | Only the length of the second range is used, and that is the same for two descriptions of one line or circle. |
| boolean/sew.rs:490 | `size(a) >= size(b)` | `size(a) < size(b)` | Both curves are within the tolerance of each other. The longer one is only better conditioned. |
| boolean/sew.rs:534 | `if a.src[s] == b.src[s] { a.src[s] } else { EdgeId::NONE }` | `a.src[s]` | `restore` compares the length and the curve with the old edge before it uses the number. |
| boolean/sew.rs:558 | `same_range(&g.curve, &piece.geom.curve)` | `true` | `src` says already that the piece lies on this edge, and the length says that it is all of it. |
| boolean/sew.rs:964 | `a.eval(0.1).dist(b.eval(0.1)) < 1e-12 && a.eval(0.7).dist(b.eval(0.7)) < 1e-12` | `a.eval(0.1).dist(b.eval(0.1)) < 1e-3 && a.eval(0.7).dist(b.eval(0.7)) < 1e-3` | The curves compared come from one edge or lie within the tolerance along all of their length. |
| boolean/plane.rs:31 | `1.0 + 0.1 * bb.diagonal()` | `0.0` | The block then only touches the solid at a corner, and what only touches takes no part. |
| intersect/mod.rs:20 | `tol * 1e-6` | `tol` | A turning point that moves the distance by less than the tolerance does not change which zeros there are. |
| intersect/branches.rs:84 | `*c.points.last_mut().unwrap() = first;` | `let _ = first;` | The ends agree to 1e-8 before, and `SectionCurve::new` solves for every point again. |
| intersect/branches.rs:123 | `z.before > 0 \|\| z.after > 0` | `true` | A touch from the empty side lies between two stretches without roots, and the loop skips a stretch where `after` is not positive. |
| intersect/branches.rs:257 | `closed` | `false` | The function gives the same point at both ends but for rounding, and `SectionCurve::new` closes the curve. |
| intersect/surfaces.rs:220 | `c.abs() < 0.02` | `c.abs() < 0.6` | Both ways describe the same ellipse. |
| intersect/surfaces.rs:473 | `(o - s.apex().unwrap()).dot(f.z) > -out.tol` | `true` | On the profile line of a cone the radius is positive exactly on its own side of the apex, and the line before asks for that. |
| intersect/surfaces.rs:563 | `v.abs() > self.limit` | `false` | The sign is that of the discriminant either way, and only the sign is used that far out. |
| intersect/surfaces.rs:792 | `(r - minor).abs() <= 0.1 * out.tol` | `false` | The two agree along the whole circle, so `zeros` says `Everywhere` and no branch is made. |
| intersect/surfaces.rs:826 | `(major.abs() < *minor)` | `false` | The second sheet only guides the direction along the curve. The points come from the net. |
| intersect/surfaces.rs:841 | `d.abs().min(self.b.dist(x * 2.0 - p).abs())` | `d.abs()` | As for the fault before, and `real` drops the mirror image. |
| intersect/surfaces.rs:847 | `x.dist(p).abs() < self.t.dist(p).abs()` | `false` | As for the fault before. |
| intersect/surfaces.rs:889 | `land(t, b, p)` | `p` | `SectionCurve::new` moves every node onto both surfaces. |
| intersect/net.rs:286 | `(n[i + 1][j] - cu * n[i][j])` | `(n[i + 1][j] - n[i][j])` | Without the cosine the numbers are those of the derivative of the polynomial `f / w`, with a positive weight `w`. It has the same zeros, so one sign of it proves a graph as well. |
| intersect/net.rs:299 | `(n[i][j + 1] - cv * n[i][j])` | `(n[i][j + 1] - n[i][j])` | As for the fault before. |
| intersect/net.rs:623 | `y >= a as f64 && y < b as f64` | `y >= a as f64 && y <= b as f64` | Needs a zero that lies on a line of the grid to the last bit. |
| intersect/net.rs:902 | `a.cross(b).norm() < 0.26 && a.dot(b).abs() > 0.9` | `true` | The turn against the chord is asked for as well, on both sides. |
| topo/chart.rs:195 | `if r.abs() * e.sqrt() < 1e-9 * d.norm() { 0.0 } else { r }` | `r` | A rise of rounding size gives a turning point more, and the segment is cut once more. |
| topo/chart.rs:252 | `(x > 0.0) == (y > 0.0)` | `(x >= 0.0) == (y >= 0.0)` | Any rule that counts a shared end for one side only gives the same answer. |
| topo/chart.rs:332 | `if c.b_periodic() { angle_diff(last, first) } else { last - first }` | `last - first` | Only the first guess for the search. |
| topo/chart.rs:362 | `c.swap` | `false` | In exchanged coordinates such a circle runs along a column and is never met by one. |
| topo/chart.rs:455 | `last.set(start);` | nothing | Only the place where the next search starts. |
| topo/chart.rs:924 | `h.b >= b` | `h.b > b` | A point at the very height of a boundary is on it, and `locate` says so before. |
| topo/chart.rs:1124 | `i >= 8 && best.is_some()` | `best.is_some()` | Any point inside serves. The widest one is only the safest. |

### Only the time changes

| Place | Code | Fault | Why |
|---|---|---|---|
| boolean/arrange.rs:198 | `tol + 8.0 * crate::TOL` | `tol + 800.0 * crate::TOL` | `slack` only widens boxes. Every pair and every edge that passes a box is measured afterwards. |
| boolean/arrange.rs:638 | `f.inner.dedup();` | nothing | `section_pieces` sorts the lists of nodes and drops doubles itself. |
| boolean/mod.rs:247 | `Index::refresh(&mut out);` | nothing | A body finds faces that its tree does not hold one by one (`Index::overlapping`), so the tree only saves time. |
| boolean/inside.rs:13 | `!bb.grow(tol).contains(p)` | `false` | A ray from a point outside the box crosses the boundary an even number of times. |
| boolean/label.rs:236 | `o.contains(bb.min) && o.contains(bb.max)` | `false` | The points on the edges decide afterwards. The boxes only save looking at them. |
| intersect/surfaces.rs:109 | `bb.overlaps(&self.region.grow(self.tol))` | `true` | A circle outside the region meets no face there. |
| intersect/surfaces.rs:867 | `self.b.apex().is_none_or(\|x\| (p - x).dot(self.b.frame().z) >= -r)` | `true` | Curves on the mirror image are dropped by `real`. |
| intersect/pierce.rs:297 | `p.clear_of(cell, tol)` | `false` | A piece that is clear of a cell is halved until its box says so. |
| free/cells.rs:478 | `self.expand(a, b, margin)` | `None::<Expansion>` | The bounds of first order take over, and more pairs are split. |

### Cannot be reached

| Place | Code | Fault | Why |
|---|---|---|---|
| boolean/arrange.rs:790 | `g.bbox.diagonal() <= 4.0 * self.nodes[n0 as usize].tol` | `false` | Both ends at one node and a box of less than four tolerances: `close_edges::push` has kept one entry for each node already, so only an edge that is shorter than a tolerance gets here. |
| boolean/arrange.rs:817 | `whole && dir` | `whole` | Only `whole[0]` is ever read (`make_edges`), and an edge of the first body never finds a piece that runs against it, because those of the first body are cut first. |
| boolean/arrange.rs:1103 | `k == l && n > 1 && c.curve.eval(a).dist(c.curve.eval(0.5 * (a + b))) < 4.0 * self.tol` | `false` | A part of a curve from a node back to it that is shorter than four tolerances: the nodes are farther apart than that, or `make_nodes` had joined them. |
| boolean/split.rs:449 | `k != h` | `false` | `next` gives every half piece to one other at most, so a walk that ends comes back to its start. |
| boolean/sew.rs:474 | `piece.n != [k, k]` | `false` | The two parts were joined at `k`, and both of their other ends are `k` as well, as `p == q`. |
| boolean/plane.rs:139 | `fin.fwd != flip` | `fin.fwd` | The common part of two solids turns no face around: `keeps(false, _)` is false for `Intersect`. |
| intersect/branches.rs:121 | `z.t > start && z.t < start + TAU` | `true` | The search starts where there are no roots, so no zero is at either end. |
| intersect/net.rs:609 | `out.len() % 2 == 1` | `false` | The knots are zeros of one function on a closed line, so their number is even unless one is counted twice. |
| intersect/net.rs:709 | `ids.len() % 2 == 1` | `false` | As for the border of a zone. |
| intersect/net.rs:741 | `self.knots.iter().any(\|k\| k.links.len() > 2)` | `false` | A knot lies on one line, and a line has two sides. |
| topo/chart.rs:568 | `d <= 0.0` | `false` | `s.a1 != r.a0` holds, so the way round is positive on a periodic surface. |

### Open

Neither an input nor a proof was found. The last column says what it would take, or what was seen.

| Place | Code | Fault | Why |
|---|---|---|---|
| boolean/arrange.rs:523 | `d <= tol` | `d <= 1e4 * tol` | `fins_near` already drops edges whose boxes are apart. A slanted edge that passes the end of a border at 1e-6 to 3e-4 reaches the line and still gives the right solid. |
| boolean/arrange.rs:814 | `self.edges[self.edge_ix[side][&q.src[side].0] as usize].changed = true;` | nothing | The first of two edges that run together. In all 137 cases it had changed for another reason. |
| boolean/arrange.rs:950 | `lies(0.2017)` | `true` | Needs an edge that touches another face of its own body in the middle of a piece and nowhere else. |
| boolean/arrange.rs:951 | `lies(0.7613)` | `true` | As for the fault before, at the other sample. |
| boolean/arrange.rs:1165 | `z.cross(n).norm() > 0.1 \|\| !s.is_plane()` | `z.cross(n).norm() > 0.1` | No input reaches a flat curve in a curved face whose plane is the tangent plane. |
| boolean/arrange.rs:1183 | `6` | `1` | Needs an edge without a plane, a wavy spline or section curve, that crosses another one more than twice. |
| boolean/mod.rs:108 | `sound(body) \|\| !(sound(a) && sound(b))` | `true` | A later attempt that succeeds but fails the check. None was seen. |
| boolean/inside.rs:60 | `4.0 * tol` | `0.0` | The two faces at an edge decide in coordinates of their own, so a ray through the edge could count twice or not at all. The rays of the new test that aim at edges come out right all the same. |
| boolean/inside.rs:66 | `z.before == 0 \|\| z.after == 0` | `false` | A point within the tolerance of a surface is refused. Every caller so far asks about points that are clear of it or lie in a face of both. |
| boolean/inside.rs:66 | `c.abs() < 1e-4` | `false` | The sign of a very shallow crossing. No ray was that shallow. |
| boolean/inside.rs:75 | `_ => None,` | `_ => Some(sum % 2 != 0),` | A sum other than 0 and 1 needs a body that overlaps itself. |
| boolean/label.rs:265 | `!fits` | `false` | Seven cases have layouts that do not fit, and in all of them another clue gives the label. |
| boolean/split.rs:397 | `if leaves { r.out == NONE } else { r.into == NONE }` | `true` | Needs one piece twice at one node in the same direction. |
| boolean/split.rs:477 | `gap.abs() < 1e-3` | `gap.abs() < 0.3` | `turns_left` compares at a fiftieth of the length, where curves that leave up to 0.3 radian apart are still in the order of their directions, unless they bend a lot. |
| boolean/sew.rs:309 | `face.sense != self.keep[r as usize].unwrap()` | `face.sense` | The orientation matters only at a node where a turned face touches itself. |
| boolean/sew.rs:473 | `g.curve.period().is_some_and(\|t\| (g.t1 - g.t0 - t).abs() < 1e-6 * t)` | `true` | Needs a closed curve cut at one node whose two ends were joined, but which is not a full turn. |
| boolean/sew.rs:519 | `out(ga, ea).dot(out(gb, eb)) > 0.0` | `false` | Two parts that fold back run together, and `piece_along` should have made one piece of them. |
| boolean/sew.rs:523 | `1e-9 * period` | `0.0` | A curve whose far end falls on its start by rounding. 413 cases differ in the bits and not in the result. |
| boolean/sew.rs:623 | `(e.uses[0].fwd != u.fwd)` | `(e.uses[0].fwd == u.fwd)` | Needs a piece with more than two uses and a face that took no part. |
| boolean/sew.rs:680 | `out.sort_by_key(\|&(i, j)\| [i, j].iter().all(\|&k\| self.uses[p][k].fin != NONE));` | nothing | The order decides which of two edges in one place keeps the old number. |
| boolean/sew.rs:697 | `d > 2.0 * node.tol + 10.0 * self.ar.tol + own(0).max(own(1))` | `false` | No end of a curve was ever farther from its node. |
| boolean/plane.rs:49 | `!careful` | `true` | The second, careful way is taken only when the quick one gives loops that bound nothing. |
| boolean/plane.rs:146 | `(Some(fwd), 1) = (in_plane, count)` | `(Some(fwd), 1) = (in_plane, count.min(1))` | Needs a border between two flat parts in a section that the quick way cannot decide. |
| boolean/plane.rs:171 | `sound(low) && sound(high) \|\| !sound(b)` | `true` | As for `sound` in `boolean`. |
| intersect/net.rs:557 | `n == if saddle { 4 } else { 0 }` | `true` | Three cases reach it, and none differs. |
| intersect/net.rs:783 | `next[0].cell == l.cell` | `next[0].to == at` | Needs a loop with only two knots. |
| intersect/net.rs:923 | `l.closed && keep.len() < 5` | `false` | Needs a closed curve of fewer than five points. |
| topo/chart.rs:191 | `det <= 1e-12 * e * g` | `false` | Needs a pole that a boundary runs through. |
| topo/chart.rs:471 | `a = into_pole(s, g.curve.d1(t).1 * k.signum(), a, b);` | `let _ = into_pole(s, g.curve.d1(t).1 * k.signum(), a, b);` | The angle at a pole is then that of a place 1e-4 along the edge. |
| topo/chart.rs:482 | `c.a_way(next.1.0, prev.1.0).abs() < 1e-10 * next.1.0.abs().max(1.0)` | `false` | A segment of rounding width instead of none. |
| topo/chart.rs:837 | `self.side(p) != Some(false)` | `self.side(p) == Some(true)` | `side` never said that it cannot tell. |
| topo/chart.rs:973 | `s.fin == TURN && Some(s.b0) == top` | `false` | A free-form pole on the boundary. |
| topo/chart.rs:1047 | `2.0 * (b - mid)` | `0.0` | `ranges` serves distances and meshes. |
| topo/chart.rs:1228 | `up.abs() < 0.5` | `false` | Needs a slit along a circle of the tube. |
| intersect/pierce.rs:86 | `t >= t0 - pad && t <= t1 + pad` | `true` | One case reaches it. |
| intersect/pierce.rs:91 | `n.steady = false` | `()` | Newton's method was never undecided. |
| intersect/pierce.rs:102 | `a <= t0 && b >= t1` | `true` | Needs a curve that runs along the surface and leaves it over the border. |
| intersect/pierce.rs:117 | `free.eval(*at).dist2(free.eval(uv)) < tol * tol` | `true` | Needs a curve that crosses two walls of one free-form surface within a tolerance of each other. |
| intersect/pierce.rs:166 | `held > 2` | `held > 0` | Newton's method starts in the middle of a small cell and never left it twice and came back. |
| intersect/pierce.rs:263 | `z.before == 0 && z.t > range.0` | `false` | No stretch ended within the tolerance. |
| free/contact.rs:189 | `2.0 * self.tol / (l * l)` | `0.01 * self.tol / (l * l)` | Where "flat" starts. All contacts in the cases are clearly on one side. |
| free/contact.rs:261 | `s.closed[k]` | `true` | The middle of a cell at the border of an open surface. |
| free/contact.rs:308 | `!look(self, on(hi))?.1` | `true` | Two cases reach it. |
| free/contact.rs:343 | `far > 0.5 * s.abs() * l && far < 2.0 * l` | `true` | Contact next to a pole. |
| free/contact.rs:416 | `n == 4 \|\| (clipped && n > 0 && n < 4)` | `true` | The number of branches at a crossing was always four. |
| free/contact.rs:418 | `n == 0` | `true` | The border of a contact never had a knot. |
| free/contact.rs:543 | `g.most <= self.tol` | `false` | Two surfaces that agree around a pole. |
| free/contact.rs:561 | `dx * dy > 0.0 && (dx - dy).abs() < 0.3 * dx.abs().max(dy.abs())` | `true` | A bowl around a pole that changes its shape. |
| free/contact.rs:568 | `count == if dx < 0.0 { 4 } else { 0 }` | `true` | A contact at a pole with branches. |
| free/cells.rs:274 | `x >= lo && (x < hi \|\| (hi == 1.0 && x <= 1.0))` | `x >= lo && x < hi` | A knot on the last line of the last patch, to the last bit. |
| free/cells.rs:678 | `sides[place as usize] == (true, true)` | `false` | Surfaces that cross within the tolerance at an angle of almost zero. |
| free/cells.rs:1190 | `ends.len() % 2 == 1` | `false` | The number of ends was always even. |
| free/cells.rs:1215 | `k.arcs.len() > want` | `false` | No knot had more than two arcs. |
| free/other.rs:76 | `(1.0 / minor).max(1.0 / (major - minor))` | `1.0 / minor` | The inner side of a ring with a narrow hole. |
| free/roots.rs:84 | `c.length <= noise` | `false` | An edge that is drawn together to a point. |
| free/roots.rs:432 | `c[TERMS - 3..].iter().all(\|x\| x.abs() <= noise)` | `true` | A distance with more detail than 14 terms hold. |
| free/curves.rs:94 | `!closed` | `false` | A closed line shorter than ten tolerances. |
| free/curves.rs:433 | `s.gap > 1e-3 * self.tol + 64.0 * (self.shift.norm() + self.noise)` | `false` | A guard. Every point was closer than that. |
