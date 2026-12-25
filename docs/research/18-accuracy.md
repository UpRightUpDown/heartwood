# How accurate the numerical functions are

Research note 18, December 2026. It compares the functions of the kernel that return a number, a set of numbers, a sign or a bound with arithmetic of 77 digits, and lists where they are wrong.

[Note 09](09-theory-tolerances.md) shows that the topology is right if positions are right to TOL, which is 1e-7 mm, and if every bound holds. This note asks whether that is so. The answer is: for the plain formulas yes, with room to spare. The faults were in searches for roots, in the sides of loops on a ring, in cases between "the same" and "clearly different", and in curves of two surfaces next to a place where these touch.

**Three faults gave a wrong solid that `check` passes** (faults 1 to 3). They are repaired on the branch of this note, as are ten others, each in commits of its own. Of the open ones, five matter: curves next to a near touch and next to a crossing (faults 9 and 10), refused cuts of almost parallel rods (fault 11), slender cones (fault 17), and the claimed error of a volume far from the origin (fault 22).

## How it was measured

The tool is in [`tools/accuracy`](../../tools/accuracy/README.md). It takes the 64 bit numbers as they are and works out the right answer with 256 bits and formulas of its own. For each function it draws hard inputs, keeps the worst ones, and changes them a little to make them worse. So a number in the table is the end of a search and not an average. It is still a search: a clean function is not proved right.

"All sizes" means 1e-6 to 1e7 mm, angles from 1e-7 and weights from 1e-3 to 1e3 or beyond. "Ordinary parts" means sizes from 0.01 to 1000 mm, at most 10 m from the origin, angles from 1e-3 and weights from 0.1 to 10. A step is 2.2e-16 times the largest number that goes in. "Broken" counts the inputs of the search that break the promise, which mostly are neighbours of one bad place. The inputs of the worst cases are in [`worst.txt`](../../tools/accuracy/worst.txt) as hexadecimal numbers.

The table shows the kernel at commit 7e14cb7 together with the repairs of this branch. The errors before the repairs are in the text of each fault.

## Every function

| Function | What it promises | Worst error, all sizes | Worst error, ordinary parts | Holds | What the callers stand |
|---|---|---|---|---|---|
| **Module `math`** | | | | | |
| `sin_cos` | a value, to rounding | 0.78 steps | 0.78 steps | yes | anything below 1e-14 |
| `atan2`, `asin`, `acos` | a value, to rounding | 1.5 steps | 1.5 steps | yes | the same |
| `sinh`, `cosh`, `asinh`, `ln` | a value, to rounding | 1.8 steps | 1.8 steps | yes | the same |
| `hypot` | a value, to rounding | 1 steps | 1 steps | yes | the same |
| `wrap_angle` | an angle in `[lo, lo + 2π)` | leaves the range by rounding for angles above 1e11 | right | yes, for angles that occur | angles stay below 1e4 |
| `angle_diff`, `unwrap_near` | a value, to rounding | 1.2 steps | 1.2 steps | yes, `unwrap_near` by reading only | 1e-14 |
| `Vec3::dist`, `norm`, `unit`, `angle` | a value, to rounding, for lengths above 1e-154 | 3.3 steps | 3.3 steps | yes | 1e-12 |
| `Vec3::reject` | a vector square to `n` | not square when less than 1e-15 of the length is left | the same | no, the callers that need it are repaired | fault 15 |
| `Frame::from_z`, `from_zx` | axes square to each other to rounding | 6.7e-16, 3 steps | 6.5e-16, 2.9 steps | yes | 1e-14 |
| `Transform` | a value, to rounding | 1.4e-4, 15 steps | 1.4e-4, 15 steps | yes | 1e-9 mm |
| `Aabb::clip_line` | a bound: the whole part of the line in the box | 2.5e-8, 0 of 159,354 broken | 2.5e-8, 0 of 247,773 broken | yes, up to rounding | 1e-7 mm |
| `quadratic` | both roots, to the error of the discriminant | 0.95 steps | 0.95 steps | yes | touches are decided elsewhere |
| `bernstein_roots`, `roots_from_values` | all roots where the sign changes by more than rounding | 8.0e-15, 36 steps | 8.0e-15, 36 steps | yes, since the repair (fault 6) | a lost root is a lost curve |
| `turning_points`, `turning_points_of` | all turning points that matter by more than rounding | 1.9e-15, 8.7 steps | 1.9e-15, 8.8 steps | yes, since the repair (fault 6) | the same |
| Nodes to Bernstein form, degree 8 | coefficients to rounding | 3.1e-14, 142 steps | 3.4e-14, 153 steps | yes | 1e-13 |
| The same, degree 16 | coefficients to rounding | 2.2e-11, 96,820 steps | 2.2e-11, 96,820 steps | no, 2e-11 (fault 20) | 1e-10, so harmless |
| `zeros` | the pattern of signs, right beyond `tol` | 4.8e-14, 215 steps | 4.8e-14, 215 steps | yes | a wrong pattern is a wrong solid |
| `find_root`, `find_root_to`, `find_root_near` | a root to rounding, always | 8 steps | 8 steps | yes, since the repair (fault 6) | 1e-9 mm |
| **Surfaces with a formula, `geom/surface.rs`** | | | | | |
| `near`, `dist` | the distance, to rounding | 6.3e-9, 3.8 steps | 7.4e-12, 3.1 steps | yes | 1e-8 mm |
| `near` from the axis of a ring | the same | 5.4e-9, 3 steps | 4.8e-12, 2.9 steps | yes, since the repair (fault 15) | the same |
| `near` beyond the tip of a cone | silent. It measures to the cone beyond the tip | relative 1.0e0 | relative 1.0e0 | no as a distance, always too short (fault 19) | all callers treat the tip apart |
| `near`, a ring that crosses its axis | silent. It measures to the part of the ring inside itself | relative 1.0e0 | relative 1.0e0 | no as a distance, always too short | the same |
| `normal` | a unit normal, to rounding over the distance from the axis | 2.1 steps | 1.8 steps | yes | 1e-9 |
| `closest` | the closest point, to rounding | 8.7e-9, 4.9 steps | 1.4e-11, 5.1 steps | yes | 1e-8 mm |
| `invert`, `eval` | there and back, to rounding | 1.2e-8, 5.5 steps | 1.5e-9, 6.2 steps | yes | 1e-8 mm |
| `d1`, `d2`, `normal_curvature` | to rounding | 6.4 steps | 5.7 steps | yes | 1e-3 |
| `max_curvature` | a bound | never broken, but on a ring it is global, up to 1e12 too large | the same, median 40 and at the worst 1e6 too large | yes, loose (improvement 1) | only time |
| `apex` | a value, to rounding | 5.5e-9, 3.1 steps | 2.2e-10, 3.1 steps | yes, but see slender cones in fault 17 | 1e-8 mm |
| `coincides` | yes only if the surfaces are within `tol` in the region | 1 tol, 0 of 587,014 broken | 1 tol, 0 of 620,350 broken | yes. It says no from about 0.3 `tol` on | it was used beyond the region (fault 5) |
| `extreme_points` | a value, to rounding | 4.7e-9, 2.2 steps | 1.8e-12, 2.2 steps | yes | 1e-8 mm |
| **Curves, `geom/curve.rs` and `geom/section.rs`** | | | | | |
| `eval`, `d1` | a value, to rounding | 5.0e-9, 2.5 steps | 3.5e-12, 2.5 steps | yes | 1e-9 mm |
| `bbox` of lines and conics | a bound | 3.6e-9, 1,496 of 424,849 broken | 1.5e-12, 0 of 446,299 broken | yes, up to rounding | 1e-8 mm |
| `project`: circle | the closest place | 2.8e-9, 1.4 steps | 2.4e-13, 1.4 steps | yes | 1e-8 mm |
| `project`: ellipse | the closest place | 9.9e6, 6,088 of 12,264 broken | 1.7e-10, 0 of 14,382 broken | for axes with a ratio below 1e4 | a wrong edge parameter |
| `project`: parabola, hyperbola | the closest place | 4.9e17, 59,947 of 67,380 broken | 2.3e6, 50,915 of 68,512 broken | no (fault 13) | the same |
| `arc_step` | a chord height, a bound | 7.0e2, 2,945,756 of 3,267,144 broken | 7.0e2, 3,358,451 of 3,724,897 broken | no, below a height of 1e-9 of the radius, where the step has a floor | meshes never ask for that |
| `SectionCurve::bbox` | a bound for `eval` | 3.1e5, 39,040 of 804,118 broken | 9.3e2, 20,738 of 840,301 broken | where `eval` is right. All failures are those of fault 9. Median 1.003 times the tight box | 1e-7 mm |
| `SectionCurve::eval`, `d1`, `noise` | a point on both surfaces to `noise()` | metres off next to a near touch | 7e-3 mm off next to a near touch, 5e-3 mm next to a crossing | no (faults 9 and 10) | 1e-7 mm |
| **Module `intersect`** | | | | | |
| `curve_surface`: lines | all crossings, both signs right beyond `tol` | 1 tol, 0 of 725,962 broken | 1 tol, 0 of 828,954 broken | yes, since the repairs (faults 6, 8) | a lost crossing is a wrong solid |
| `curve_surface`: circles, ellipses, parabolas, hyperbolas | the same | 1 tol, 0 of 711,403 broken | 1 tol, 0 of 601,038 broken | yes | the same |
| `curve_surface`: cones, any curve | the same | 1.5 tol, 5,392 of 395,292 broken | 1.5 tol, 10,788 of 335,145 broken | up to 1.5 `tol` next to the tip, as note 10 says | 2 `tol` |
| `curve_surface`: conics against rings | the same | 1e+07 tol, 2,475 of 67,934 broken | 1.9e+02 tol, 703 of 70,757 broken | not for a parabola much longer than the ring (fault 12) | the same |
| `line_quadric`: plane, cylinder, ball | both crossings, to rounding over the angle | 7.3e-2, 88,441 of 1,765,797 broken | 4.9e-7, 3,278 of 1,725,298 broken | since the repair (fault 14) at ordinary sizes to 5e-7 | 1e-7 mm |
| `line_quadric`: cone | the same | 3.8e4, 145,868 of 167,548 broken | 1.2e-7, 399 of 146,790 broken | no for slender cones (fault 17) | 1e-7 mm |
| `intersect_surfaces`: plane and plane or cylinder or sphere | every curve in the region, within `tol` of both | 8.4e-9, 0 of 40,951 broken | 3.8e-9, 0 of 36,499 broken | yes, since the repairs (faults 16, 18) | 1e-7 mm |
| `intersect_surfaces`: plane and cone | every curve in the region, within `tol` of both | 1.6e-4, 5,725 of 9,099 broken | 2.1e-8, 1 of 7,794 broken | yes, but for a plane almost along a ruling and slender cones (faults 11, 17) | 1e-7 mm |
| `intersect_surfaces`: plane and torus | every curve in the region, within `tol` of both | 9.9e-8, 0 of 1,187 broken | 1.0e-7, 0 of 1,208 broken | yes, since the repair (fault 1) | 1e-7 mm |
| `intersect_surfaces`: cylinder and cylinder or cone, cone and cone | every curve in the region, within `tol` of both | 4.3e-1, 1,265 of 3,356 broken | 1.1e-1, 1,600 of 3,909 broken | no (faults 9, 10, 11) | 1e-7 mm |
| `intersect_surfaces`: cylinder or cone and sphere | every curve in the region, within `tol` of both | 5.1e-3, 832 of 2,539 broken | 5.1e-3, 472 of 2,476 broken | no next to a touch (faults 9, 10) | 1e-7 mm |
| `intersect_surfaces`: cylinder or cone or sphere and torus, torus and torus | every curve in the region, within `tol` of both | 2.9e-2, 618 of 2,345 broken | 7.2e-3, 309 of 3,192 broken | no next to a touch (fault 9) | 1e-7 mm |
| `intersect_surfaces`: sphere and sphere | every curve in the region, within `tol` of both | 9.2e-7, 224 of 1,250 broken | 1.5e-8, 0 of 1,231 broken | yes below 1e6 mm | 1e-7 mm |
| `intersect_surfaces` with free-form surfaces | the same | 4.8e-2, 201 of 2,294 broken | 7.0e-1, 605 of 8,108 broken | mostly. No lost curve was confirmed above 1e-4 mm, but the curves suffer from fault 9 | 1e-7 mm |
| `Side::cell` and its bounds | bounds on a patch in a cell | 0 of 196,971 wrong | 0 of 180,758 wrong | yes, since the repair (fault 21). Median 7 times too large at ordinary sizes, 400 at all sizes | a broken bound can lose a loop |
| **Splines, `geom/nurbs`** | | | | | |
| `NurbsCurve::eval` | a value, to rounding | 5.4e-9, 25 steps | 2.1e-11, 36 steps | yes, 36 steps at degree 9 | 1e-9 mm |
| `NurbsCurve::d1`, `d2` | derivatives to rounding over the smallest knot gap | 4.3e-3, 78,646 of 249,080 broken | 4.8e-9, 0 of 191,881 broken | for weights within 1e3 of each other | 1e-6 |
| `NurbsCurve::bbox` | a bound | 2.5e-5, 37,240 of 185,363 broken | 2.3e-10, 0 of 200,537 broken | for weights within 1e3 of each other. Median 1.05 times the tight box | 1e-8 mm |
| Knots put in, degree raised, trimmed, reversed | the same curve | 1.0e-5, 7,364 of 197,521 broken | 5.1e-10, 0 of 203,855 broken | the same | 1e-8 mm |
| `NurbsCurve::project` | the closest place | 7.6e-9, 414 of 285,503 broken | 5.1e-10, 0 of 316,228 broken | yes at ordinary sizes | 1e-7 mm |
| `NurbsSurface::eval`, `d1`, `d2` | a value, to rounding | 9.6e-10, 0 of 40,136 broken | 2.1e-12, 0 of 42,515 broken | yes | 1e-9 mm |
| `NurbsSurface::bbox` | a bound | 2.0e-8, 1,699 of 100,801 broken | 2.3e-11, 0 of 133,829 broken | yes, up to rounding | 1e-8 mm |
| `BezierPatch::normal_cone` | a cone with all normals, or nothing | 0 of 26,034 wrong | 0 of 30,340 wrong | yes, on the kernel of today. For most of the wild nets we draw it says nothing | only time |
| `NurbsSurface::project` | the closest point, a global search | 5.2e-9, 0 of 40,899 broken | 4.1e-8, 234 of 80,137 broken | yes, on the kernel of today | 1e-7 mm |
| Tree of a free-form surface: boxes and spreads | bounds | 4.3e-8, 478 of 56,831 broken | 5.5e-12, 0 of 56,431 broken | yes, up to rounding | a broken bound can lose a loop |
| `Free::bbox_of`, standard form | a bound, and the same surface | 5.2e-10, 6.1 steps | 6.5e-12, 7.3 steps | yes | 1e-8 mm |
| **Faces, queries, trees** | | | | | |
| `Chart::locate`, `column` | in, out or on, right beyond `tol` | 585 of 47,786 wrong | 415 of 52,164 wrong | for all random pairs of ordinary parts, since the repairs (faults 2, 4, 7). The search still finds fault 9 | a wrong answer is a wrong solid |
| `contains`, `contains_many`, `by_ray`, cells | the same | 0 of 38,655 wrong | 0 of 42,264 wrong | yes, since the repairs | the same |
| `ray`, `first_hit` | all hits in order, to `tol` | 4.9e-10, 0 of 36,514 broken | 4.8e-11, 0 of 38,963 broken | yes | 1e-7 mm |
| `closest_point` | the closest point of the boundary | 9.7e-8, 0 of 3,238 broken | 1.4e-11, 0 of 6,969 broken | yes, since the repair. Longer searches found 4e-7 mm, from fault 9 | 1e-6 mm |
| `orient2d` | the exact sign | 0 of 1,438,199 wrong | 0 of 1,558,817 wrong | yes | exact |
| `Ray::enter`, `Tree`, `Bvh` | bounds: every box that is met | 0 of 192,413 wrong | 0 of 199,977 wrong | yes, 1.0 times the tight one | exact |
| **Masses and meshes** | | | | | |
| `mass`: volume | the volume within `Mass::error` | relative 2.0e-8 | relative 3.7e-9 | yes near the origin, no far away (fault 22). Median 30 to 60 times the real error | 1e-9 of the volume |
| `mesh`: distance from the surface | at most `chord` | 1.2 times `chord` | 1.000 times `chord`, 0 of 46,807 broken | yes, since the repair (fault 23), but for the rounding of the coordinates. Usually 0.96. Every mesh was closed | a promise to the user |

Helpers that only serve one of these functions are measured through it. The section on what was not measured names the rest.

## The faults, in order of the damage they do

"Repaired" gives the commit that can be picked. Every repair has a test in `crates/heartwood/tests/accuracy.rs` that fails without it, unless the text says otherwise.

### 1. A cut through a ring by a tool with almost the same axis does nothing. Repaired in 30ae4e8 and c9f324b

- **Damage.** A ring of 10 and 3 mm, cut at the height 1 by a plane that is tilted by 1e-9 to 1e-8 rad, comes back whole. The common part is empty. Both volume laws hold, and `check` passes. The same happens with a ball that is 1e-8 to 1e-7 mm off the axis of the ring. Angles like these are what a turned part or a file with nine digits has.
- **Cause.** `coaxial` accepts a distance of 0.1 TOL. Beyond that `tube` sweeps the circles of latitude and asks for places where they reach the plane. Along such a circle the distance changes by `amp · rho`. While that is below TOL, the whole circle counts as one touch, and touches are dropped.
- **Repair.** Where the change along the smallest circle, of radius |R − r| or more, is below 2 TOL, a circle could be lost. There `tube` sorts out real touches by the depth, as `coaxial` does, and then sweeps with the tolerance `0.01 · amp · |R − r|`, which no circle stays below. For a ball, `amp` is the offset and the change is at most `amp · rho / R_ball`. The second commit is needed for rings whose hole is almost closed.
- **Left over.** This holds up to a change of 1000 TOL along the widest circle. Beyond that a circle can still be lost whose radius is below 0.001 of the widest.

### 2. The sides of a thin loop on a ring. Repaired in f895fff and 6ced2af

- **Damage, first part.** When a column and a row through a point of a ring's face meet no boundary, `Chart::side_by_gap` had to decide and could be wrong for the whole face. Example: the rim of a flat cone cuts a slit 1e-3 mm deep into a ring of 10 and 3 mm. Then a ball of radius 1 is cut out of the tube on the other side. The volume is wrong by 4.18879, the whole ball, and `check` passes. In a series of 400 such slits 3 went wrong, and about 1 of 1500 random pairs with a ring.
- **Damage, second part.** 63 of the same 400 cuts were refused with "contradictory evidence about face 0".
- **Cause.** Both decisions compared slopes of whole pieces of the boundary. At the sharp ends of a crescent one curved piece can be longer than the other, and then the slope of its chord says nothing about which is above.
- **Repair.** The first decision now takes a row through the middle of the widest piece. Where that row crosses the column is a place that `side_on` can decide. The second, in `torus_links`, compares the heights of both pieces in one column that both meet. Now 0 of the 400 are wrong and 0 are refused.

### 3. Two branches that leave a touch take the same way. Repaired in 9efe90e

- **Damage.** A plane cuts a crescent off a ring of 10 and 3 mm, 1e-4 mm deep and tilted by 1e-5, so that it touches the ring in the one point where the ends of the crescent meet. The common part had the volume −0.42 mm³ where 0.000246 is right, and the ring grew by 0.42 mm³ when it was cut. `check` passed both. `audit_body` found only the first. In the same way curves of two crossed rods were up to 15 mm off.
- **Cause.** Where surfaces touch, the curve has two possible directions. `SectionCurve::refine_end` takes the one closer to the way to the next node. On a ring that way is 0.08 rad off the curve, while the two directions are 0.002 rad apart. So both branches left in almost the same direction, and points of one branch slid onto the other.
- **Repair.** On an arc the way between two places halves the angle between the directions there. The direction c of that way and the known direction d of the next node predict `2 (c · d) c − d`, exactly for an arc, and off by the change of the curvature times a sixth of the squared distance else. The nearest of the two directions to this is the right one.
- **Left over.** At a depth of 1e-5 and a tilt of 1e-6 the boolean is now refused, where it was wrong before.

### 4. A flat face loses its points when its edges are a little off its plane. Repaired in abd03ad

- **Damage.** On a plain disc with three faces, `contains` was wrong for 3 of 100 random points, and `closest_point` was 0.25 mm off. The next boolean trusts these answers.
- **Cause.** For a flat face, `Chart::side` first asked whether the point is in the box of the edges, grown by 1e-9. Edges may be off their plane by TOL. Here a circle square to the rod bounds a face that is tilted by 1.7e-9, so its edge is 2.4e-9 off. Along the axes the box has no thickness, so good points were outside.
- **Repair.** The box grows by 2 TOL. A point of the plane is at most TOL from the box of edges that are at most TOL off, and rounding at 1e7 mm is below the other TOL. A point that gets through needlessly is decided by its column as before.

### 5. A joined face takes the plane of its smallest part. Repaired in 4396a78

- **Damage.** A small body sits flush at the end of a large rod, tilted by 1e-8. The union took the plane of the small body for the whole end. The far side of the rod's edge was then 2e-7 off, the volume wrong by 5e-5 of 45709, and `check` failed.
- **Cause.** `coincides` compares the planes where the faces overlap. `merge_faces` takes the surface of the part with the lowest number, whatever its size.
- **Repair.** The part with the largest box gives the surface. An error of TOL over the overlap then grows by at most the size of the joined face over the size of the largest part, which is 2 for two parts that overlap.
- **Still to do.** A chain of many flush parts can add up. Before joining, the vertices of the smaller parts should be measured against the chosen surface, and the faces should stay apart where one is more than TOL off.

### 6. The search for a root stops next to an end. Repaired in 9d852a1 and bb2c237

- **Damage.** A lost or misplaced root wherever `turning_points`, `bernstein_roots` or `zeros` is used. `bernstein_roots` of `[0x1.d891e851a2a5fp-2, -0x1.1d38a0524e38p+0, -0x1.0f02f73c7574p-53]` gave no root near 0.1716. The turning point 1/3 of a cubic came out as 1. A line of 35 mm that starts on a ring lost a stretch that is 8.4 mm deep, and a parabola was 0.26 mm off a cylinder.
- **Cause.** First, if the value at one end is almost zero, the line between the ends meets zero right next to that end. The search took the small step for a sign that it had arrived. Second, it stopped after 80 steps with only 20 halvings. Third, halving the smallest value there is gives zero, and with it the sign was lost.
- **Repair.** Before it accepts a step that is close to an end, the search looks a little beyond it. If the sign is the same there, it goes on in steps that grow by 32. Every fourth step halves the interval, and up to 300 are allowed, so 75 halvings are certain. The sign is kept apart from the value.
- **Cost.** None that can be measured.

A root exactly on the cut 0.4871, the first example of the audit, was repaired in the kernel at the same time as here (bed5052).

### 7. Two turns of a boundary between the same two nodes. Repaired in dd00010 and 279f2af

- **Damage.** `Chart` misjudged points up to 0.02 mm from the boundary on a body of 2 mm, in about 1 of 1500 random pairs. No boolean that came out wrong was found.
- **Cause.** `build` looks for a change of sign between nodes. Two turns leave the signs as they were.
- **Repair.** Between two nodes the curve is nearly a cubic. Its turning points in the angle are the roots of `(p − o) × p' · z`, of degree 5, whose coefficients in Bernstein form follow from the control points. Descartes' rule says at once that nearly all pieces have fewer than two roots. Otherwise a cut goes between the roots, and the old search finds both. This has no test of its own. The group `solids` of the tool found 3 cases among 4859 random pairs before, and none among 13225 after.
- **Cost.** 5 to 7% on the booleans of two rods.

### 8. A line much longer than a ring. Repaired in 37f26c9

- **Damage.** A line of 828 mm through a ring of 0.002 mm lost two of four crossings. At a ratio of 1e4 losses begin.
- **Cause.** The quartic of the distance is sampled over the whole line. The ring then is a dent below the rounding of the samples.
- **Repair.** `curve_surface` only looks at the part of the line that passes a ball of radius `1.01 (R + r) + 10 TOL` around the centre. Outside the line is clear of the ring, so no sign is lost.

### 9. A curve next to a near touch leaves its surfaces. Open

- **Damage.** The point that `SectionCurve::eval` returns between two nodes can be off both surfaces without a sign of it: 5e-4 mm for a ball and a ring of ordinary sizes, 7e-3 mm for a cone and a ring, 0.7 mm for a free-form surface and a cone, and hundreds of millimetres for a rod and a ball of 200 mm. `noise()` claims 1e-14. The failures of `SectionCurve::bbox`, the last ones of `Chart` and the 4e-7 mm of `closest_point` come from this. The input is in the ignored test `a_curve_next_to_a_near_touch_lies_on_its_surfaces`.
- **Cause.** Nodes are set by the turn between chords. Where the normals are nearly parallel, with a sine s of about 1e-3, the curve can swing between two nodes, and Newton's method in `slide` runs off from the cubic. `slide` returns its last point whether it arrived or not.
- **Proposed repair, in `SectionCurve::build` and `slide`.** Newton's method on `G(p) = (d_a, d_b, (p − h) · t)` has a Jacobian with three unit rows and the determinant s, if t is the direction of the curve. So its inverse is at most √3/s. With surfaces of curvature at most κ, the Jacobian changes by at most √2 κ per millimetre. If the cubic is off by δ, then |G| is at most √2 δ. By the theorem of Newton and Kantorovich the method converges if `(3/s²) · √2 κ · √2 δ ≤ 1/2`, that is if

```
δ ≤ s² / (12 κ)
```

  When a curve is built, test this at a quarter, a half and three quarters of each interval, with s and δ measured there, and put a node in the middle where it fails. Take κ from the local curvature of improvement 1. If an interval gets shorter than `4 · 2.2e-16 · size / s`, return an error. `slide` should return an `Option`, with nothing when the last distance is above `100 · rounding(h)`.

### 10. Curves that cross each other are refined into noise. Open

- **Damage.** Where rods touch from the inside, or a ball touches a rod, `branches::sample` makes up to 4000 nodes next to the crossing. Since the repair of fault 3 the curves of rods are off by at most 5e-3 mm there. Of the 30 pairs in the study `touching` one, rods of 200 and 120 mm, has volume laws that are wrong by 1.7e-4. The others are right to 9e-8 or better.
- **Cause.** Near the crossing the sine of the normals is about κ x at the distance x, so points are uncertain by `eps · size / (κ x)`. Shorter chords turn at random, and the turn is what decides on more nodes.
- **What was tried.** The limit for a chord in `sample` is 1e-7. The formula gives `4 sqrt(eps · size / κ)`, some 3e-5 mm here, which made no difference to the bad pair. With 1e-6 of the region, 9e-4 mm, its error fell to 1.6e-6. So noise is a part of the cause and not all of it.
- **Proposed repair.** Let `sample` end each branch at a distance of `1e-6 · size` from a crossing, and put the crossing itself there as the last node, with the direction of fault 3. Then no point is taken where it is uncertain. Over so short a way the curve is straight to better than 1e-12 of the size.

### 11. Almost parallel rods are refused. Open

- **Damage.** Rods of 10 and 8 mm at a distance of 12 mm are cut right when parallel up to 1e-8 rad and from 1e-4 rad on. In between, at 1e-7, 1e-6 and 1e-5, every boolean is refused. The same gap loses the curve of a plane that almost holds a ruling of a cone and passes its tip closely. The booleans of cones in the study `nearly` were right.
- **Cause.** `Rulings` returns a point only within 1000 times the region. The window of angles in which the curve is near is narrower than the step of `sample`, so all 12 samples see nothing.
- **Proposed repair, in `stretches`.** Fix the place L along the ruling. On that circle the equation `F(u, L) = a(u) L² + 2 b(u) L + c(u)` is a trigonometric polynomial of degree 2, whose zeros `trig_turning_params` and `zeros` give. Take L at both ends of the region along the axis, or along the ruling from the tip of a cone. Between two neighbouring zeros a root stays inside the region or outside of it as a whole. So add these zeros as stops of `sample`. No window can then fall between two samples. The cost is two small searches for each pair of a rod and another surface.

### 12. A long parabola and a small ring. Open

- **Damage.** A stretch of 1.9e-5 mm is lost on a parabola that is 1e4 times longer than the ring is wide, and 1 mm in the wide range. Booleans meet such a curve only as the edge of a cone cut along a ruling.
- **Cause and repair.** As in fault 8. The distance from the centre of the ring is a polynomial of degree 4 in the parameter of the parabola. Its crossings with the ball of fault 8 bound the pieces to look at.

### 13. The closest point of a parabola or a hyperbola. Open

- **Damage.** From far away `Curve::project` ends anywhere. For a focal length of 0.01 and the point (−10000, 10000) it returns a point at a distance of 153552 where 14142 is right. Ellipses fail when one axis is more than 1e4 times the other. The callers ask close to the curve, where it is right.
- **Cause.** Newton's method without a bracket.
- **Proposed repair, in `project`.** The parabola `(t²/4f, t)` and the point (x, y) with y > 0 give

```
t³ + (8f² − 4fx) t − 8f² y = 0
```

  By Descartes' rule it has exactly one positive root, and the closest place has the sign of y. It lies below `sqrt(2 |8f² − 4fx|) + (16 f² y)^(1/3)`, because there the cube is larger than the other terms together. `find_root` does the rest. For y = 0 the root is 0 or `sqrt(4fx − 8f²)`. For the hyperbola `(a cosh t, b sinh t)` and y > 0 the equation is

```
(a² + b²) sinh t − a x tanh t − b y = 0
```

  At 0 it is negative. For x ≥ 0 the left side is convex for t > 0, and for x < 0 it rises. So there is exactly one positive root again. For an ellipse, search the root s of `(a x / (s + a²))² + (b y / (s + b²))² = 1` above −b², where the left side falls.

### 14. A line almost along the axis of a cylinder. Repaired in 392847d

- **Damage.** `line_quadric` lost the crossing of a line at an angle below 1e-8 to the axis. Rays use this function. No wrong ray was found, since a ray has to start next to the wall for it.
- **Cause.** `|d|² − (d · z)²` is the difference of two almost equal numbers.
- **Repair.** The parts square to the axis are taken first. With them `a = |d⊥|²` for a cylinder and `cos² |d⊥|² − sin² d_z²` for a cone. No term is then lost. The rest is off by at most 5e-7 mm at ordinary sizes, for a line that starts far from the cylinder. `Rulings::coeffs` has the same formula and should change in the same way.

### 15. The distance from the axis of a ring. Repaired in 279f2af

- **Damage.** From a point on the axis, or within 1e-20 of it, the distance to a ring was up to 2e-3 mm off, and `closest` was off the ring.
- **Cause.** What `reject` leaves of a vector along the axis is rounding, and need not be square to the axis.
- **Repair.** `near` takes any direction square to the axis when the distance from it is below 1e-16 of the coordinates. The first repair, 35e8749, was a third pass in `reject`. It cost up to 18%, so 279f2af takes it back. Pick only the last one.

### 16. Lines of nearly parallel surfaces. Repaired in 9ce0a23 and dcb37dd

- **Damage.** The line of two planes at an angle below 3e-7 was up to 2e-4 mm off its planes. A plane along a rod whose origin is 16 m away gave lines 1.1e-5 mm off.
- **Repair.** The direction of the line is made square to the normal once more. The plane is measured from the point of the axis next to the region.

### 17. Slender cones. Open

- **Damage.** `line_quadric` is 1.2e-7 mm off for a cone of half angle 1e-3 and radius 350, and useless below 1e-6. A plane and a cone of half angle 1e-7 give a curve that is 1.6e-4 mm off.
- **Cause.** All lengths start at the tip, which is `r / sin` away. The error is `eps · r / sin²`.
- **Proposed repair, in `line_quadric` and `quadric`.** Start at the point of the axis next to the region, where the cone has the radius r0. With the place p and the direction d of the line from there:

```
a = cos² |d⊥|² − sin² d_z²
b = cos² (p⊥ · d⊥) − sin d_z (r0 cos + p_z sin)
c = cos² |p⊥|² − (r0 cos + p_z sin)²
```

  Every term is now of the size of the region, so the error is a few steps of rounding of r0 and |p|, over the angle at which the line meets the cone.

### 18. A tiny conic next to the tip of a cone. Repaired in a1ade15

- **Damage.** The slope of a hyperbola of 1e-6 mm was taken from two points with large coordinates. 4 m away it was 1.28 mm off. A boolean at a height of 8964 mm had vertices 2.8e-6 mm off.
- **Repair.** The size and the direction come from the ways from the tip to both vertices of the conic. These ways are exact to rounding whatever the coordinates are.

### 19. `near` beyond a tip and inside a pinched ring. Open, a matter of the comment

Beyond the tip of a cone, `near` measures to the cone that goes on behind it. For a ring that crosses its own axis it measures to the part inside. The value can be zero where the real distance is not. It is never too long, so bounds hold. The comment of `near` should say this.

### 20. The table for degree 16. Open, harmless

The matrix that turns values at 17 nodes into coefficients is off by 2.2e-11, since it comes from an elimination in 64 bits. For degree 8 it is 4e-14. Work it out from exact fractions once and store it as numbers.

### 21. Bounds of a cell that is nearly flat. Repaired in e3dc100

- **Damage.** `off_along`, `off_n` and the bends of `Side::cell` were too small by a factor of up to 4.8, where the value is below 1.5e-8 of the largest part. A bound that fails can lose a loop, but none was found.
- **Cause.** A sine from `1 − cos²`, which is off by a step of rounding under the root.
- **Repair.** `sqrt(|v|² − (v · n)² + 1e-15 |v|²)`. The three squares are off by at most 4 steps together, which is 9e-16. This has no test of its own, since the module is private.

### 22. `Mass::error` far from the origin. Open

- **Damage.** A disc of 0.07 mm at 1 m from the origin has a volume that is 2.9e-15 off. The claim is 4e-19.
- **Cause.** The claim covers the integration but not the rounding of the coordinates.
- **Proposed repair, in `mass`.** Points that move by at most δ change the volume by at most δ times the area. Add `4 · 2.2e-16 · M · area` with M the largest coordinate of the box.

### 23. Meshes are a little farther off than asked. Repaired in 5ff5821 and 51b2ae5

- **Damage.** `MeshOptions::chord` is "the largest distance between a triangle and the true surface". On cut rings and balls it was exceeded by up to 29%, in 1 of 97 random bodies and more under the search.
- **Cause.** Two causes. The checks looked at a few places of a triangle, and the largest distance could be between them. And a hole in a ring or a ball is joined to the outline by a cut, whose steps were the only ones that nobody compared with the chord height.
- **Repair.** Every triangle on a curved face now has a bound from the second derivatives of its surface, and is divided until the bound is below the chord height. The cuts to the holes follow the same rule. Of 6,000 random pairs of solids 13 were over the chord height before the second commit, by up to 2.57 times, and none after it. `Mesh::deviation` gives the largest bound that was reached.
- **Left over.** The edges of a body are only as close to its surfaces as the coordinates allow. The search found a part of 0.01 mm at 8.6 km from the origin that is 1.16 times the chord height of 1.2e-7 mm off. One step of a coordinate is 1.9e-9 mm there. The deviation of that mesh says 1.15.

### 24. Splines with extreme weights. Open, harmless

With weights that differ by more than 1e3 the box of a curve is up to 2.5e-5 mm too small, and raising the degree moves a curve by 1e-5 mm. The kernel now evaluates such curves well. The rounding of a point is `eps · size · w_max / w`, so a bound for these weights has to grow by that.

### Repaired by others while this was measured

- `normal_cone` held not all normals and gave up on uneven weights (86c0877, 38e8834).
- `NurbsSurface::project` returned 9.3 mm where 2.56 mm is right, because its margin doubled too early (bfd8ff2).
- Values of high degree just before a knot lost digits (25003aa, efe1f2a).

The tool confirms all three.

## Formulas that could be better or cheaper

1. **`max_curvature` of a ring.** It returns `1 / (R − r)`, which the ring only has on its inner equator. The principal curvatures at the tube angle v are `1/r` and `cos v / (R + r cos v)`. For the range of v of the region the second is monotone in cos v, so its values at the largest and the smallest cos v bound it. That is up to 1e6 times smaller for ordinary rings, and saves subdivisions.
2. **`coincides`** adds the angle and the offset, and so says no from about a third of the tolerance on. The largest distance of two planes over a box is exactly the largest of the values at its 8 corners.
3. **`Mass::error`** is 30 to 60 times the real error. That is good enough to stop the integration.

Fused multiply and add would help in `cross` and `quadratic`, but it is slow in software where the machine lacks it, so nothing here uses it.

## What it costs

Least times of several runs, before and after all repairs, on the machine of this work:

| Case | Before, ms | After, ms |
|---|---|---|
| C5 | 0.274 | 0.275 |
| C7, two rods | 0.130 | 0.138 |
| C8, ball and block | 0.0265 | 0.0266 |
| C8, cone and rod | 0.124 | 0.130 |
| C8, ring and block | 0.0172 | 0.0176 |
| C8, ring and rod | 0.238 | 0.263 |

Ring and rod got slower by 11%, which was not followed up. Results are the same bits with 1 and 3 threads. The 500 random pairs of `heartwood-bench fuzz` pass, as they did before.

## Decisions

- **The reference is a Rust program with MPFR, not Python.** It is fast enough to climb: a function gets millions of inputs and not thousands.
- **The tool measures a copy of the kernel in which everything is public.** Private functions can be measured that way without a change of the kernel. The copy has the same bits.
- **The branch starts from the kernel of 7e14cb7.** The kernel moved during the work, and its new splines made one of our repairs needless. It was dropped.
- **More repairs were made than asked for.** The task allows a better formula in a few lines. Faults 2, 3, 6 and 7 took more lines, but were made because they give wrong solids or because the measurement of the next function needed them. Each is a commit of its own and can be left out.
- **Faults 9 to 13 were not repaired.** They need more nodes, new stops or new searches in files that others are changing. For fault 10 the first idea was tried and did not help, which the text says.
- **Refusals count as harmless compared with a wrong solid**, as AGENTS.md says. That is why fault 11 stands behind fault 9.
- **`worst.txt` leaves out lists longer than 1500 letters.** These are the free-form surfaces. The tool finds such inputs again.

## What was not measured

- The searches inside `intersect/free` and `net.rs` one by one. They were measured through the curves that come out. The groups drew only a few thousand free-form cuts, so rare losses can be left.
- `edge_length`, centroid and inertia, `plate`, and the functions of `relate`.
- Meshes of free-form faces, and the shape of triangles.
- The functions that build splines (`fit.rs`, `build.rs`) and the new joints (`joint.rs`).
- `powf`, `powi` and `unwrap_near`, which were only read.

## Sources

- L. V. Kantorovich, *Functional analysis and applied mathematics*, 1948, for the convergence of Newton's method.
- R. T. Farouki and V. T. Rajan, *On the numerical condition of polynomials in Bernstein form*, Computer Aided Geometric Design 4, 1987, for the rounding of roots.
- M. Dowell and P. Jarratt, *A modified regula falsi method for computing the root of an equation*, BIT 11, 1971, for the Illinois method that `find_root` uses.
- J. R. Shewchuk, *Adaptive precision floating-point arithmetic and fast robust geometric predicates*, 1997, for `orient2d`.

They are cited from memory for well known results. They were not read again for this note.
