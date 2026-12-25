# Drawings: outlines and hidden lines

Research note 19, December 2026. It says which lines a drawing of a solid has, where on a line the visibility can change, what other kernels promise, and how the module `view` decides all of it from signs. The end has the times against OpenCASCADE and what is missing.

A result with a source beside it comes from that source. "Ours" means worked out for Heartwood; much of that is surely known. No publisher could be reached from the machine this was written on, so of the papers and manuals only abstracts and the excerpts in search results were read, and no source code of any kernel. The list at the end says so once more.

## What a drawing is

The viewer is infinitely far away in the direction w, a unit vector from the body to the viewer. The picture of a point is its projection along w. A drawing has three kinds of lines:

- **Sharp edges**, where two faces meet at an angle.
- **Outlines**, where a curved face turns away from the viewer. With the outward normal n of the face, they are the points with n·w = 0. Papers call them contour generators, and their pictures apparent contours or silhouettes.
- **Smooth edges**, where two faces meet with one tangent plane. They have no picture of their own on the real body, so a drawing may leave them out.

A point p of the body is **visible** if the open ray from p along w misses the body. Appel ([1967][appel]) counts instead: the *quantitative invisibility* of a point is the number of faces turned to the viewer that the ray passes. A point is visible exactly if the count is zero. The count is worth more than the answer yes or no, because it can be carried along a line.

## Outlines

**Fact 1.** Where n·w = 0 and the derivative of n·w on the surface is not zero, the outline is a smooth curve. That derivative along a tangent vector u is II(u, w), up to sign, with the second fundamental form II. So the outline is regular wherever w is no direction in which II vanishes altogether, that is, everywhere except at points where the Gauss curvature is zero and w is the flat direction. *Condition:* the surface is twice differentiable there.

**Fact 2** (Whitney 1955, by way of the papers below). For almost every direction the projection of a smooth surface has only folds and cusps, and their pictures cross each other at an angle. *Condition:* almost every. The directions a designer picks, along an axis or a wall, are the ones left out. Every kernel has to answer for them, so theorems about general position do not help as they stand.

**Fact 3** (Koenderink [1984][koen]). The sign of the curvature of the apparent contour is the sign of the Gauss curvature at the point. *Condition:* a regular point of the contour that is no cusp.

**Formulas.** Write a for the length of the part of w square to the axis and b for the part along it, so a² + b² = 1.

| Surface | Outline | Exists if |
|---|---|---|
| Plane | none | |
| Cylinder | two lines along the axis | a ≠ 0 |
| Cone with half angle α | two lines through the tip | sin α · abs(b) < a cos α |
| Ball | a great circle | always |
| Ring with radii R > r | two closed curves, below | always |
| Free-form | the zeros of a polynomial | |

**Ring** (ours). Let t be the angle around the axis, measured from the direction of w, and v the angle around the tube. The normal gives n·w = a cos t cos v + b sin v. For each t there are two values v, a half turn apart, with N² = a² cos² t + b² and cos v = ±abs(b)/N. So with b ≠ 0 there are two closed outlines, each a graph over t, one on the outside of the tube and one on the inside. With b = 0 they fall apart into circles that cross.

**Cusps.** The picture of an outline has a cusp where the outline runs along w, and that is where II(w, w) = 0. *Condition:* a regular point of the outline at which II(w, w) changes sign.

**Theorem 1, cusps of a ring (ours).** For 0 < abs(b) < 1 the outer outline has no cusp. The inner one has exactly four if abs(b) < √(r/R), and none if abs(b) > √(r/R). They are at N³ = abs(b) · r/R.

*Proof.* On an outline w is tangent. Its part around the tube is ±N, its part around the axis has the square 1 − N². The curvatures are 1/r and cos v / (R + r cos v). So II(w, w) = N²/r + (1 − N²) cos v / (R + r cos v). Outside cos v ≥ 0, and the sum is positive. Inside cos v = −abs(b)/N. Multiply with r (R + r cos v) > 0: the sum is zero exactly if N²(R − r abs(b)/N) = r (1 − N²) abs(b)/N, which is N³ R = r abs(b). N² runs over [b², 1], and takes each value strictly between at four angles t. N = 1 would need abs(b) = R/r > 1. N > abs(b) means r/R > b². ∎

The test `a_ring_has_cusps_when_it_is_seen_from_low_enough` checks both sides of the limit.

**Free-form surfaces.** With homogeneous coordinates P(u, v) in space of four dimensions, n·w = 0 is det(P, P_u, P_v, w) = 0. This is a polynomial on each patch, so its Bernstein coefficients bound it. A cell of the parameters

1. holds nothing if the coefficients have one sign,
2. holds a graph over u or v if those of one derivative have one sign, so the ends on the border tell all of it,
3. is split otherwise.

*Condition:* zero is a regular value. Then the process ends, as on small cells either the function or a derivative keeps away from zero. By Sard's theorem almost every direction makes zero regular on the patches. Imbach, Moroz and Pouget ([2015][imp1], [later][imp2]) certify nodes and cusps of such curves in the same spirit, with interval arithmetic, and assume a generic projection.

No small loop is missed. On a loop the derivative over u vanishes somewhere, and that over v somewhere else, so no cell that holds the whole loop passes the tests. If a loop runs through several cells, it crosses their borders, and the roots there are found.

**Meshes and other surfaces.** Hertzmann and Zorin ([2000][hz]) draw smooth surfaces from a mesh with interpolated normals, and cut contours at cusps into parts with one visibility. Bénard and Hertzmann ([2019][bh]) review why this is hard: the contour of a mesh and that of the smooth surface differ, and the visibility of one is not consistent on the other. Liu and others ([2023][contesse]) give conditions, necessary and sufficient, for a mesh whose visibility agrees with a sampled contour. Capouellez and others ([2023][asoc]) go the other way and replace the surface by quadratic pieces whose contours have closed forms. All of them change the surface. A kernel with exact surfaces needs none of this, and must not do it, as its lines should lie on the body.

## Where visibility changes

**Theorem 2 (Appel, in the form used here).** Follow a line of the drawing on a closed solid. The number of front sheets above it can only change

1. where its picture crosses that of a line above it at which the front ends: an outline, or an edge with exactly one front face,
2. at a cusp of the line itself,
3. where it meets another line or face in space, which includes its ends.

*Reason.* The sheets above a point are the places where the ray goes out of matter. Such a place moves smoothly with the point, as long as the ray crosses the face at an angle and does not leave the face. So the number changes only where a sheet begins, or where one passes through the line itself. The first is case 1, the others are cases 2 and 3. ∎ *Condition:* finitely many crossings, and an answer for lines that coincide in the picture.

An edge with two front faces changes nothing: one sheet ends where the next begins.

**The aspect graph** collects all views of a body into classes with one topology. Kriegman and Ponce ([1990][kp]) compute it for solids of revolution. For algebraic surfaces Petitjean, Ponce and Kriegman (1992) trace the events between classes: lip, beak to beak and swallowtail for one contour, and three kinds for several. The number of classes grows with a high power of the degree ([Kohn, Sturmfels and Trager][kst] count the event surfaces). It is of no use for making one drawing. It names the special views that a test has to include.

**Free-form visibility.** Elber and Cohen ([1990][ec]) were first to remove hidden curves of free-form surfaces without a mesh: silhouettes, crossings in the picture, and a ray for each piece. Seong, Elber and Cohen (2006) solve for the visible parts for all views on a curve at once.

## What other kernels promise

- **Parasolid** makes hidden line drawings through `PK_TOPOL_render_line`. Edges, silhouettes and hatch lines come as segments, each marked visible or not. An option distinguishes lines that are hidden by the body from lines hidden only by other lines ([manual][ps1], [options][ps2]). Bodies that overlap are a special case in the manual. It states no accuracy and no guarantee of completeness in what was read.
- **ACIS** had PHL as an extra component, for "precise" projections. Spatial now offers the algorithm of CATIA as [CGM HLR][cgm].
- **OpenCASCADE** has two algorithms ([manual][occ]). `HLRBRep_Algo` works on the exact shape. `HLRBRep_PolyAlgo` works on triangles and gives segments. The manual says that points and unbounded faces are not processed. Its tracker has a case of an edge declared hidden by mistake ([31610][occbug]).

None of them promises in public to refuse when it is unsure.

## How `view` does it

**A level instead of zero.** A point is in front if n·w > eps, with eps about a tenth of the tolerance over the size of the picture, and more where rounding is larger. So a wall along the view is not in front, and no rounding can decide that a part of it is. Special views become ordinary ones.

**Theorem 3, the price of the level (ours).** Follow a surface along a path of length L on which 0 ≤ n·w ≤ eps, and which runs in the direction where the view meets the surface. In the picture, square to the outline, it moves by at most eps · L. *Proof.* The path runs along the part of w in the tangent plane. That makes an angle with w whose sine is n·w. So a unit step moves by at most eps in the picture. ∎ With L at most the size of the picture, that is a tenth of the tolerance.

For free-form surfaces the level would spoil the polynomial. There w itself is turned by a small angle in a direction that has nothing to do with any model. If a direction fails, three others are tried, and then the drawing is refused.

**One measurement of each contact.** The ends of an outline are not found by cutting the outline. They are the places on the edges where the face turns, and the sign at a vertex is measured once for all edges that meet there. So a loop turns an even number of times, and in and out alternate along an outline. If they do not, the drawing is refused. An outline that runs along an edge all the way, like that of a round seen along its axis, is in the face exactly if the edge and the face beside it have different signs.

**Counting.** The picture is a set of short monotone pieces in a tree of boxes. Crossings with a line above change the count on the left or on the right side of a line. A line is visible if one of its sides is free. The count begins with a ray, at the longest stretch between two events, and is carried from there. A second ray at the far end has to agree. Where it does not, `DrawError::Unclear` says where. Rays that pass within a few tolerances of an edge refuse, and another place is tried.

**Lines on top of each other.** In a view along an axis most lines coincide. One of them is drawn: visible before hidden, sharp before outline before smooth, near before far, and then the lower number.

**Copies.** A placed copy is not moved. The axes of the picture are brought into the shared body, also for mirrored and scaled copies.

**What was not chosen.**

| Choice | Instead of | Because |
|---|---|---|
| Counting sheets along lines | A ray for each piece between two crossings | A ray costs more than a crossing, and two ways to the same number are a check. |
| A level eps | Exact zero with a list of special cases | The list of special cases never ends. |
| Refusing | The more likely answer | It is the rule of the kernel. |
| Parallel views only | Perspective | Outlines of cylinders and cones stay lines in perspective, but ring outlines and most pictures of circles would need new formulas, and the picture of a point would be a quotient. |
| Outlines as points of the body | Curves fitted in the picture | A line keeps its edge or face and its parameter, so sizes can be attached to it. |

## Checks

A judge in `crates/heartwood/tests/drawing_judge` shares no code with the drawing. It sends rays beside each line and says what lies in front. It also takes pairs of near places, and if their rays meet different faces, it halves the distance until it has found the line that must be there. Where the drawing and the judge differ it asks a third way, the solid angle of the whole boundary, whether the rays are right.

| Bodies | Drawings | Lines | Refused | Wrong |
|---|---:|---:|---:|---:|
| Results of random booleans, five rounds with turned and distant ones | 4,638 | 55,373 | 3 | 2 |
| The same as free-form surfaces, and pairs of bodies that reach into each other | 1,992 | 22,368 | 5 | 0 |
| The 88 parts of `bench/parts` in two sizes, eight views each | 1,408 | 148,362 | 0 | 0 |

The two wrong ones are ends of outlines on a ring that touches another face. They reach a few millionths of a millimetre past the edge. `heartwood-bench draw 0 2500 200` and `draw 2500 3500 120` repeat it. The last number is how many rays and how many pairs of rays each drawing gets.

In 46 more drawings the rays of the kernel were wrong somewhere, and the drawing was not blamed for what they said.

**How good is the judge?** A test spoils good drawings on purpose. A line that is turned from visible to hidden, or back, was noticed in 41 of 41 cases. A line that is left out was noticed in 14 of 41 with 80 pairs of rays, because a short line is easily missed by random rays. So the judge is strong on visibility, and on missing lines it needs the thousands of drawings above. The comparison with OpenCASCADE below is a second check on those.

## Times

Against OpenCASCADE 8.0.1 in milliseconds, one thread, on the same STEP files. The clock of each covers everything from the solid to the finished lines. `exact` is `HLRBRep_Algo`, `triangles` is `HLRBRep_PolyAlgo` with the mesh that it needs. Each number is the fastest of several runs. `bench/drawings/occt.py` and `heartwood-bench draw times` repeat it.

| Body | View | Heartwood | OpenCASCADE exact | OpenCASCADE triangles |
|---|---|---:|---:|---:|
| Plate with 100 holes | top | 0.36 | 5.07 | 421 |
| | slanted | 3.05 | 65.6 | 431 |
| Spur gear | top | 0.74 | 7.83 | 39.6 |
| | slanted | 2.56 | 25.5 | 41.4 |
| Gear with a hub | top | 1.77 | 486 | 24.8 |
| | slanted | 2.21 | 17.0 | 24.0 |
| Gearbox housing | top | 0.24 | 5.32 | 17.2 |
| | slanted | 0.51 | 4.18 | 17.1 |
| Plate with 10,000 holes | top | 62.2 | 2,082 | stopped after 300,000 |
| | slanted | 497 | stopped after 900,000 | stopped after 300,000 |

The large plate ran in OpenCASCADE while other programs used the machine. With four threads Heartwood takes 37 and 215 ms for it. A picture of 1,000 placed copies of a small plate takes 0.1 s from above and 0.4 s at a slant.

All 88 parts of `bench/parts` in both views, 176 drawings: Heartwood is at least 2.2 times as fast as the exact algorithm in each, and 12 times in the middle. In 8 of them it is more than 100 times as fast, because OpenCASCADE takes up to 2.3 seconds for them. Why it does was not looked into. The first drawing of a body that was just read takes a little longer, because the kernel then builds what it keeps about each face. With that it is still at least 2.1 times as fast.

**Where the results differ.** The counts differ, because OpenCASCADE gives lines that fall onto each other once each and cuts circles at other places. A plate with 100 holes has 104 visible lines from above in both, and 104 hidden ones below them only in OpenCASCADE. So `bench/drawings/compare.py` follows the visible lines themselves. In 174 of the 176 views of the 88 parts each visible line of one kernel has one of the other beside it. In the last two a ray decides, and to be fair it was one that OpenCASCADE shoots:

- `pipes_flanged_bend` from above: OpenCASCADE shows a part of the circle where the pipe leaves the flange. The pipe bends over it 69 mm higher, and rays on both sides of the circle meet the pipe first. It is hidden, as Heartwood says.
- `heat_sinks_round_pins` at a slant: OpenCASCADE leaves out nine pieces of outlines of pins. A ray on one side of them meets the pin and a ray on the other side meets nothing, so they are the border of the picture. Heartwood draws them.

So no line was found where OpenCASCADE is right and Heartwood is wrong.

## What is missing

- Perspective.
- Where two bodies reach into each other, their lines are cut at the right places, but the curve in which they meet is not drawn. Unite them first.
- Sections, hatching and sizes.
- Free-form surfaces seen exactly along a symmetry can take up to 2.5 seconds.
- Outlines where a cone, given as a free-form surface, goes on beyond its tip are refused.

## Sources

Read in abstracts and excerpts only.

- A. Appel, *The notion of quantitative invisibility and the machine rendering of solids*, 1967. [Copy][appel]
- H. Whitney, *On singularities of mappings of Euclidean spaces I*, 1955. Known from the other papers.
- J. Koenderink, *What does the occluding contour tell us about solid shape?*, 1984. [doi][koen]
- G. Elber and E. Cohen, *Hidden curve removal for free form surfaces*, SIGGRAPH 1990. [Entry][ec]
- J. Seong, G. Elber and E. Cohen, on visibility charts, Geometric Modeling and Processing 2006. No link was found that could be checked.
- D. Kriegman and J. Ponce, *Computing exact aspect graphs of curved objects: solids of revolution*, 1990. [doi][kp]
- S. Petitjean, J. Ponce and D. Kriegman, on aspect graphs of algebraic surfaces, 1992. Known from the search results.
- K. Kohn, B. Sturmfels and M. Trager, on changing views of curves and surfaces. [arXiv][kst]
- A. Hertzmann and D. Zorin, *Illustrating smooth surfaces*, SIGGRAPH 2000. [Paper][hz]
- R. Imbach, G. Moroz and M. Pouget, on nodes and cusps of projected curves, 2015, and *Reliable location with respect to the projection of a smooth space curve*. [First][imp1], [second][imp2]
- P. Bénard and A. Hertzmann, *Line drawings from 3D models: a tutorial*, 2019. [arXiv][bh]
- C. Liu, P. Bénard, A. Hertzmann and S. Hoshyari, *ConTesse: accurate occluding contours for subdivision surfaces*, 2023. [doi][contesse]
- R. Capouellez, J. Dai, A. Hertzmann and D. Zorin, *Algebraic smooth occluding contours*, 2023. [arXiv][asoc]
- Manuals of [Parasolid][ps1], of [its older interface][ps2], of [CGM HLR][cgm] and of [OpenCASCADE][occ].

The search also showed patents on drawing lines: US 11941746, *Accurate smooth occluding contours*, and US 9449118, *Hybrid hidden-line processor and method*. Only their titles were seen. Somebody should read their claims before a release. Heartwood uses neither triangles nor replaced surfaces for a drawing.

[appel]: https://ohiostate.pressbooks.pub/app/uploads/sites/45/2017/09/appel-hidden.pdf
[koen]: https://doi.org/10.1068/p130321
[ec]: https://dblp.dagstuhl.de/rec/conf/siggraph/ElberC90.html
[kp]: https://doi.org/10.1007/BF00054918
[kst]: https://arxiv.org/abs/1707.01877
[hz]: https://cs.nyu.edu/~dzorin/papers/hertzmann2000iss.pdf
[imp1]: https://rimbach.github.io/articles/imbach2015certified.pdf
[imp2]: https://hal.univ-lorraine.fr/hal-01632344v1
[bh]: https://arxiv.org/abs/1810.01175
[contesse]: https://doi.org/10.1145/3544778
[asoc]: https://arxiv.org/abs/2306.01973
[ps1]: http://www.q-solid.com/Parasolid_Docs/chapters/fd_chap.54.html
[ps2]: http://www.q-solid.com/Parasolid_Docs_V35/headers/RRHIDL.html
[cgm]: https://www.spatial.com/products/cgm-hlr
[occ]: https://dev.opencascade.org/doc/overview/html/occt_user_guides__modeling_algos.html
[occbug]: https://tracker.dev.opencascade.org/view.php?id=31610
