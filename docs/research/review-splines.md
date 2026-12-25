# Review of the splines and free-form surfaces

December 2026. This is a review of the branch `kernel` at commit 7e14cb7: everything in `crates/heartwood/src/geom/nurbs`, `geom/free.rs` and `math/poly.rs`. Nothing in the kernel was changed. The tests are in [`review_splines.rs`](../../crates/heartwood/tests/review_splines.rs), at least one test for each finding, and the names in brackets below are the names of these tests. The rest of this page describes the code as it was then, with its line numbers.

**In short.** The formulas are right: evaluation, cones, the test of a joint, the margin and the closest point all agreed with 60 digits. The faults are in what surrounds them. Two inputs give a wrong solid without an error: a crease behind a piece with a very short range of parameters, and two sheets that differ only between the nine points that are compared. A crease made with equal control points is not seen, and a mesh of such a solid does not finish. Of 14 changes that break the code on purpose, the tests of the kernel noticed one.

## What became of the findings

All findings are repaired, and each repair was broken on purpose again to see that a test fails. 46 such changes were made. One of them is still not noticed: the rounding of the boxes in the gap of `closest`. No input was found that needs it, and a comment there says so.

| Finding | Before | Now |
|---|---|---|
| 1. Crease behind a short piece | volume 3000 instead of 4000 | refused as a crease. Pieces are passed over by their length in space |
| 2. Borders that differ between nine samples | union of 8106 mm³ | 8125 mm³. Whole nets are compared, with a bound |
| 3. Crease from equal control points | accepted, and `mesh` did not finish | refused as a crease |
| 4. `unify` cuts off a start | the curve starts 1 mm away | the curve stays where it is |
| 5. Closed ends and poles depend on the size | four wrong answers in the table | `TOL` and rounding decide |
| 6. A curve that starts at its second point | accepted | refused as `Discontinuous` |
| 7. An interpolation misses its points | up to 87 mm at degree 15 | refused as `Tolerance` with the distance |
| Panics in `loft`, `with_domain`, `bernstein_roots` | three | none. `with_domain` of a surface returns a `Result` |
| Gap of `closest` 0.01 mm from a surface of 100 m | 0.01 mm | below 1e-7 mm |
| `make_compatible`, 6,400 pieces | 172 ms | 8 ms |

Two borders with the same shape and other parameters count as different, because the nets do not prove that they are the same. That costs a merge of two faces and no wrong solid.

**Why `mesh` did not finish.** `Steps::walk` in `mesh/steps.rs` takes as many steps as the bend divided by the speed asks for, up to a million for each stretch. Where the speed is zero that number is infinite, so four stretches got a million points each. `Free::new` now refuses the surface that showed it, but an edge whose curve stands still for a moment can still get there. A limit that holds for every input is one step more than the length of the stretch divided by the largest distance between chord and curve, since a shorter step cannot be needed.

Left out, as asked: `Free::new` decides folded from one normal, `intersect`, and `turning_points_of`.

## Wrong results without an error

In the order of the damage.

### 1. A crease behind a short piece is passed over

`a_crease_behind_a_short_piece_is_a_crease`

- **Input:** a gable roof of degree 1 with the points (0, 0), (10, 5), (20, 0) and the knots 0, 0, 1e-10, 1, 1, pushed down by 10. `Free::new` accepts it. The volume is 3000 and not 4000. `check` passes, the audit does not. After a cut that takes the ridge off, the volume is right again and the audit still fails.
- **Cause:** `Axis::kinks` in `joint.rs:212` leaves out pieces shorter than 1e-9 of the domain. The comment says that all that happens within such a piece is a kink. That holds only if the piece is also short in space. This one is 11 mm long.
- **Repair:** leave a piece out only if its control net is shorter than `TOL` as well. If it is long in space and short in parameters, refuse the surface or stretch its knots. `corners` has the same fault.

### 2. Two borders count as the same after nine samples

`a_union_keeps_what_only_one_of_two_sheets_has`, `surfaces_with_different_borders_do_not_end_together`

- **Input:** two cubic sheets on one curved surface. The far border of the first is y = 20, that of the second y = 20 (1 + u (1 - u)(1/2 - u)). They are 0.96 mm apart at most. The union of the two slabs has 8106 mm³, or 8107 in the other order, where 8125 is right. `boolean` returns it as a success. `check` finds an edge that is off its face by 0.013 mm, or 0.24 mm in the other order. The audit passes. Common part and difference are right. OpenCASCADE 8 gives 8125.
- **Cause:** `Free::ends_with` in `free.rs:577` compares the corners, the middles of the sides and the centre. `arrange.rs:205` then takes either surface for the other.
- **Repair:** decide from the nets. Clip both border curves to the same pieces and bound their distance by their control points. The answer "not decided" has to count as different, which costs only a merge of faces.

### 3. A crease made with equal control points is not found

`a_corner_from_equal_control_points_is_a_corner`

- **Input:** the same roof as a cubic with simple knots and the ridge point three times in a row, the usual way to draw a corner without a multiple knot. `corners` and `creases` find nothing, and `Free::new` accepts a bend of 0.93 rad.
- **What follows:** the slab has the right volume. A slot over the ridge and one through both sides are refused with "could not work out where two surfaces meet". **`mesh` does not finish.** With the default options it was stopped after 400 seconds, at 2.7 GB. Slabs of 0.02 mm depth with a chord of 1 mm did not finish within a minute either. The time is spent below `mesh_face`. Which loop it is was not traced.
- **Cause:** `kinks` in `joint.rs:219` looks only at joints whose knots allow a kink. That is right for the parametrisation. The direction can still jump where the derivative is zero, for any multiplicity.
- **Repair:** also look at each joint where the first step of the net on either side is shorter than the noise. `into` and `way` already look for the next step that has a direction, so the list of joints is all that has to change. Apart from that, `mesh` needs a limit that holds for every input.

### 4. `unify` cuts off the start of a curve

`making_curves_compatible_does_not_move_them`

- **Input:** two curves of degree 2 with an inner knot at 5e-13. After `make_compatible` they start at their second control point, 1 mm away. The same happens at the end of the domain, and `ruled` returns such a surface when both curves have the knot.
- **Cause:** `Lines::new` keeps inner knots that are more than 5.7e-14 of the domain from an end (`knots.rs:130`). `unify` merges knots within 1e-12 (`knots.rs:520`). The end then has `degree + 2` equal knots. The test for more than `degree` equal knots leaves out both ends.
- **Repair:** never merge an inner knot of one curve with an end. Use one constant for both.

### 5. Closed curves and poles depend on the size of the shape

`ends_meet_when_they_are_closer_than_the_tolerance`, `a_pole_is_a_side_shorter_than_the_tolerance`

| Input | What the code says | By the rule of `TOL` |
|---|---|---|
| circle of radius 1e5 with a gap of 2e-4 mm | closed, and `eval` jumps across the gap | open |
| circle of radius 1 with a gap of 5e-8 mm | open, and the two margins of the surface overlap | closed |
| side of 1e-5 mm on a surface of 1e5 mm | a pole | a side |
| side of 1e-8 mm on a surface of 1 mm | a side | a pole |

- **Cause:** limits relative to the size in `curve.rs:110`, `joint.rs:311` and `free.rs:756`. `NurbsCurve` itself has no unit, but `Free` has.
- **Repair:** let `Free::new` and the callers that make faces compare with `TOL`, plus rounding.

### 6. A curve does not start at its first control point

`a_curve_starts_at_its_first_control_point_or_is_refused`

- **Input:** degree 2, an inner knot at 1e-15 or at 0, first control points (0, 0, 0) and (0, 50, 0). The curve starts at the second one. The same jump between inner knots is refused.
- **Cause:** `Lines::new` cuts the piece off on purpose, and a test of the kernel asks for it. The comment of `NurbsCurve` promises the opposite. It is a silent repair.
- **Repair:** refuse it as `Discontinuous` when the dropped points are apart by more than rounding.

### 7. An interpolation can miss its points

`an_interpolation_passes_through_its_points_or_refuses`

- **Input:** 24 points on a sine with distances between 1e-3 and 1. The worst distance from a data point, over 300 random sets:

| Degree | Distances over 2 decades | Over 3 | Over 4 |
|---|---|---|---|
| 5 | 1e-14 | 5e-15 | 1e-14 |
| 7 | 3e-12 | 6e-12 | 9e-11 |
| 9 | 5e-9 | 8e-9 | 9e-6 |
| 11 | 9e-8 | 2e-6 | 2e-5 |
| 15 | 6e-6 | 87 | 0.03 |

- **Cause:** `interpolate_rows` in `fit.rs:224` solves and does not look at the result. The smallest pivot that is allowed says little about it. Up to degree 7 this does no harm.
- **Repair:** evaluate at the data points and return `Singular` or `Tolerance` when one is missed. This costs less than the solution did.

## Panics

- **`loft`** with a first section that has a knot within 1e-12 of an end reads past the end of a list (`build.rs:310`). The cause is finding 4. [`a_loft_through_a_section_with_a_knot_near_its_start`]
- **`NurbsSurface::with_domain`** with an empty, reversed or undefined range panics in `clamp`, or divides by zero. With an infinite end it returns a surface whose points are not numbers. The same function of a curve returns an error. (`surface.rs:865`) [`a_surface_over_an_empty_domain`]
- **`bernstein_roots`** panics for more than 17 coefficients (`poly.rs:330`). Its comment names no limit. It also asks for signs through products, so 1e-170 and -1e-170 have no root between them. [`roots_of_odd_polynomials`]

## Results that are off

- **`find_root` stops early.** The loop in `poly.rs:130` ends after 80 steps and returns what it has. Only every fourth step is sure to halve the interval, so the last width can be 2⁻²⁰. The cubic with the coefficients -1e-13, 0, 1, 1 has its root at 1.826e-7 and gets 1.180e-7. The largest error seen was 1.8e-7 of the interval, at degree 15. On a curve of 10 mm that is more than `TOL`. *Repair:* halve whenever the interval has not halved in the last three steps, and go on until it is small. [`a_root_is_found_to_the_last_digits`]
- **Boxes miss points when weights are uneven.** Evaluation measures both distances now, but `clip` in `basis.rs:348` still takes one minus the other. `bbox(t, t)` misses `eval(t)` by about 2e-16 times the ratio of the weights: 2e-10 at 1e6 and 2e-7 at 1e9. *Repair:* give `clip` and `split` a `Place`. [`a_box_holds_its_point_with_uneven_weights`]
- **`Free::bbox_of` stops at the seam.** For a tube of radius 10 and u from 6 to 7 the box misses points by 6.9 mm, although the comment allows ranges beyond the domain. For 7 to 8 it is right. The kernel is not hit today, because `face_bbox` always asks for the whole turn. [`a_box_of_a_range_over_the_seam_holds_it`]
- **Normals beside a pole.** With weights from 0.01 to 100 on a patch 1000 times longer than wide, `normal` is 0.27 rad off at v = 1e-6 and right at 1e-4. `surface.rs:495` compares the change with the size of the patch, finds it small, and extrapolates from 1/4096 of the patch away. *Repair:* use `duv x dv` whenever it is clear of its own rounding. [`a_normal_beside_a_pole_is_that_of_the_derivatives`]
- **The gap of `closest` says little on large surfaces.** The comment speaks of rounding of 1e-14 of the distance to the farthest point. The error is one in the square of the distance, so near the surface its root counts. On a surface of 100 m and a point 0.01 mm away, the gap is 0.01 mm. The points themselves were right to 4e-11 mm. Nothing in the kernel reads the gap yet. *Repair:* add the rounding of each settled piece, not that of the farthest point (`surface.rs:575`). [`the_gap_of_a_closest_point_is_near_rounding`]
- **Two limits for one question.** `corners` uses 1e-6 rad and `creases` 1.414e-6. A curve with a bend of 1.2e-6 has a corner, and its wall has no crease (`joint.rs:22` and `26`). [`a_curve_and_its_wall_bend_at_the_same_places`]
- **`approximate` can be blind.** A sine that is zero at all the first samples comes back as a straight line with an error of 5e-14. The comment says that the tolerance is an aim, so this is no broken promise, but `FitReport::max_error` reads like one. There is no test for it here.

## Ordinary inputs that are refused

- **A loft through circles whose weights have a common factor.** Four rings of radius 5, 8, 5, 8 give a loft. If the weights of the second are all multiplied by 4, which changes no point of it, the answer is `Weight`. With three sections the result is a surface with a different shape between them. *Repair:* divide each section by its first weight in `loft` and `ruled`. [`a_loft_does_not_depend_on_a_common_factor_of_weights`]
- **Slots in the solid of finding 3.** They should be refused much earlier, as a crease.
- `Free::faces_one_way` gave false for 33 of 457 sheets whose normals all stay clear of the plane. Its comment does not say that false can mean "not decided". `extrude_surface` knows this and asks further. It refused no sheet that was sound.

Balls, half balls, octants, tori and cone tips were accepted at sizes from 1e-3 to 1e5 and 1e6 mm from the origin. A horn torus is refused as a crease, which is right.

## Whether each repair gives what its comment promises

| Repair | Judge | Result |
|---|---|---|
| Both distances measured in evaluation | 60 digits, 1,500 curves of degree 1 to 15, weights over 12 decades, knots 1e-8 apart, points down to 1e-16 beside a knot | at most 2e-15 for coordinates up to 1 |
| Inserting, splitting, raising the degree | the same | 2e-15, and 1.4e-12 for raising the degree from 13 to 14 |
| Cones from exact slopes and chords | 60 digits, 5,700 patches with poles, uneven weights, almost flat, 1e6 from the origin | every normal inside, except where a derivative is shorter than rounding next to a pole |
| Smooth joints | 6,000 smooth joints of degree 2 to 15, and 6,000 creases | no false crease, none missed above the noise. Findings 1 and 3 are about joints that are never looked at |
| The margin does not fold | 463 surfaces, 600 places on each side | no fold. The area changed by a factor of 0.18 to 6.5 between the three places that are compared |
| Sides of an extrusion proved from tangents | 700 steep sheets | no wrong side, and no sound sheet refused |
| Margin of the closest point | 60 digits, 420 patches | never closer than promised. The promise is loose, see above |
| Knots that hide a jump | by hand | right inside, silent at the ends (finding 6) |
| Roots on a cut | 60 to 80 digits, 2,317 roots | no root lost, some imprecise (`find_root`) |

Also right: the closest point on 3,000 curves with ranges and seams, grids against single points in every bit for all 225 pairs of degrees, and 2,000 booleans of two parts of one surface with borders 1e-9 to 1e-1 apart, turned and up to 1e5 from the origin, against the volume in closed form.

## What the public functions promise

| Functions | Promise, as a user reads it | Kept |
|---|---|---|
| `new`, `from_homogeneous` | The shape of these points, or an error | Not for a jump at an end |
| `eval`, `d1`, `d2`, grids | Exact to rounding | Yes. A derivative has the rounding of the fastest one on its piece |
| `insert_knot`, `split`, `trimmed`, `reversed`, `elevate_degree` | The same shape | Yes |
| `with_domain` | The same shape | Curve yes, surface panics |
| `make_compatible`, `ruled`, `loft` | Pass through the curves | Not with a knot next to an end |
| `interpolate`, `interpolate_grid` | Pass through the points | Up to degree 7 |
| `fit`, `approximate` | An error that was measured | Yes, at samples |
| `project`, `closest` | The closest point | Yes |
| `bbox` | Holds the part | Up to weights over about 6 decades |
| `corners`, `creases`, `is_closed` | All places where the shape is not smooth | Findings 1, 3 and 5 |
| `normal_cone` | Holds all normals | Yes |
| `Free::new` | A smooth surface | Findings 1 and 3 |

**Other kernels.** OpenCASCADE 8.0.1 was run on the roofs and the sheets. It calls the roof of finding 3 C2, and passes solids as valid with the volumes -3997 and 2667 for 4000. So it is no better there, but its mesh of that roof ends after 0.2 s. Its fused sheets are right. For commercial kernels no public page was found that says what they do with a crease inside a surface, so nothing is claimed here.

## How the time grows

One run on a cloud machine with four cores, so the numbers are rough.

| Operation | Small | Large | Growth |
|---|---|---|---|
| Bicubic surface, 256 to 16,384 patches: `new` | 0.18 ms | 15 ms | even |
| `Free::new` | 1.6 ms | 21 ms | even |
| `closest` | 13 µs | 161 µs | even for many patches, since every box is looked at. A tree would make it logarithmic, and `Free` already has one |
| `bbox` of a small part | 0.4 µs | 0.5 µs | none |
| Curve, 1,600 to 6,400 pieces: `make_compatible` | 16 ms | 248 ms | **square** |
| `elevate_degree` | 1.0 ms | 5.6 ms | even |
| `interpolate` | 0.4 ms | 2.7 ms | even |
| `corners` | 0.05 ms | 0.3 ms | even |

`unify` inserts one knot at a time, and each one copies the net and walks all knots. Inserting all knots in one pass would be even. The slowest of 300 closest points on patches up to degree 15 with weights over 12 decades took 11 ms.

## The tests

Each change was made alone and run against the unit tests of `geom`, `math` and `sweep`, `free_form` and `smooth_contact`. The thirteen that passed were then made all at once, and all tests of the crates `heartwood` and `heartwood-step` still passed. The tests of C, Python and the command line were not run on them. Some of these lines may guard against inputs that nobody has found yet, but then no test shows that they are needed.

| Change | Noticed |
|---|---|
| Joints: pieces up to 1e-3 of the domain are passed over | yes |
| Cone: no padding for rounding in a step | no |
| Cone: no padding for rounding of the axes | no |
| Cone: weights count as a product up to 1e-3 | no |
| `faces`: no margin for rounding | no |
| Creases: the second tangent of a cluster of knots is ignored | no |
| Creases: 1,000 times the rounding is allowed | no, but the new test of creases does |
| Closest point: the margin of settled pieces is not returned | no |
| Closest point: the rounding is not in the gap | no |
| Normal: no extrapolation where the change is small | no |
| Trim over the seam: the factor of the weights is left out | no |
| Closed curves: a gap of 1e-6 of the size is allowed | no |
| Margin: no proof against folds | no |
| Roots: nothing is reported at the deepest level | no |

**Promises without a test:** a joint with several knots close together, a trim over a seam whose ends differ by a factor of the weights, the largest gap that still counts as closed, a fold in the margin between the three places that are compared, a root of high multiplicity, boxes with uneven weights, ranges over the seam in `bbox_of`, `ends_with` for borders that differ between corners, and `faces` where rounding decides.

**Tests that pass for a wrong function:** `the_closest_point_is_as_close_as_promised` passes with either half of the promised gap missing. `a_surface_does_not_fold_beyond_its_border` passes without the proof. The tests for points with distances use random points of one size, so no fault of size can show.

## How far this review went

The files under review and note 11 were read completely. Notes 09, 10 and 12 to 15 were only searched for what they say about splines. No STEP file was used, so whether real files hold the inputs of findings 1 to 4 is open. The place where `mesh` hangs was not traced below `mesh_face`.

## Grade

**6 of 10.** The numerical core is very good. It held against 60 digits over many decades, and the test of a joint and the proof for an extrusion could not be broken where they are asked. Against that stand two wrong solids that `boolean` and `extrude_surface` return as a success, a crease drawn in a common way that is accepted and makes `mesh` run without end, a panic in a public function, and tests that would not notice if most of today's repairs were taken out again. Findings 1 to 4 have small repairs. With them and tests for the repairs, this would be an 8.
