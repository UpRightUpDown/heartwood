# From a sketch to profiles, and offsets in the plane

Research note 20, December 2026. It has the theory and the rules behind `crates/heartwood/src/sketch`: how loose curves become regions, what happens where curves nearly meet, and why an offset is complete. "Ours" means worked out for Heartwood. "Not proved" means what it says.

## The question

A person draws lines, arcs and splines that cross, overlap, nearly touch and share ends. Wanted are all bounded regions, as profiles that a sweep can use. This is the *arrangement* of the curves: the plane cut into nodes, pieces and faces.

What is known:

- **Finding crossings.** Bentley and Ottmann move a line over the plane and find the k crossings of n segments in O((n + k) log n). Their method needs the exact order of the segments along the line at every moment.
- **Exact arrangements of curves.** Berberich, Eigenwillig, Hemmer, Hert, Mehlhorn and Schömer do this for arcs of conics, Eigenwillig, Kettner, Schömer and Wolpert for cubics, and Eigenwillig and Kerber for algebraic curves of any degree. All decisions are exact, with algebraic numbers, so tangent curves and many curves through a point come out right.
- **Snap rounding.** Exact crossings have long coordinates. Hobby rounds them to a grid and bends every segment through the grid cells with a node that it passes. After that a node can still be very close to a segment that is not its own. Halperin and Packer repeat the rounding until that is over, and a segment can drift far in the process.

Why none of them is used as it is:

- An exact arrangement answers the question "do they touch" with no for two curves that miss each other by 1e-12. A person who drew them tangent wants yes. [Note 09](09-theory-tolerances.md) explains why exact numbers do not remove the need for a tolerance.
- A sweep line gains little here. The tree of boxes below visits hardly more pairs than there are contacts, it runs on several threads, and it needs no order that rounding could spoil.
- Snap rounding has the right idea about nodes and curves that pass by. The fixed point of Halperin and Packer is kept, without the grid.

## Rules

Points no farther apart than TOL = 1e-7 mm are one point. From this follow:

1. **One contact for each stretch.** Two curves are *together* where they are no farther apart than TOL. Each connected stretch of that is one contact. An end of a curve in the stretch is the contact. Without one, it is the crossing, or the closest place if they only touch.
2. **A contact is measured once and becomes a node with a number.** Ends and contacts within TOL are one node, at the place of the first of them.
3. **Tangent curves** share one node and no piece. Two circles that touch from outside give two regions, and from inside a disc and a crescent. The crescent is an outer circle with a hole that touches it.
4. **A line that cuts a circle twice within the tolerance** (a sagitta below TOL) has one contact with it. No region comes of the sliver.
5. **Three curves through one point** give three contacts in one place and so one node.
6. **Overlaps.** Two pieces between the same two nodes that are together in the middle are one piece with several sources. Because every contact is a node, such pieces are together everywhere or apart somewhere in between, so one place decides. The simpler geometry stays: a line before an arc, an arc before an ellipse, an ellipse before a spline.
7. **Splines that run along each other** without an end in the stretch get a node at each end of it if it is longer than 0.1 mm, and share what is between.
8. **An end that misses a curve by up to TOL** lies on it, whether it is short of it or beyond. The other curve is bent through the end. If it misses by more, it is a loose end, and a gap is reported.
9. **An end on a curve next to the curve's own end** (within 1.5 TOL, or 4 TOL on a piece no longer than that) is that end.
10. **Curves that cross themselves** are cut there. A curve that stops or turns back on the spot is refused, and so are the two sides of a hairpin that is narrower than TOL.
11. **Tiny loops** are regions if their nodes are farther apart than TOL. A triangle with sides of 5e-7 mm is one, and one with sides of 5e-8 mm is a point.
12. **Pieces that bound nothing** are loose: dangling ends, and bridges from one closed shape to another. They are the pieces with one loop on both sides.
13. **Chains.** "Closer than TOL" is not transitive. A group of points wider than 4 TOL is refused (`Crowded`).

A refusal is a `SketchError` that names the curves and usually the place.

## Finding the contacts

**Pairs.** The boxes of the curves are sorted along a curve that fills the plane, every four in a row get a common box, and so on up. One walk down both sides at once gives all pairs of overlapping boxes.

**Lines and arcs** have closed forms, also for the stretch. Along a line the distance from a centre falls to one place and rises after it, the same on both sides. Along a circle it does the same between the two points on the line of the centres. So "within TOL of the radius" is one interval or two mirrored ones, and an end is compared with that interval.

**Splines and ellipses** are cut into pieces. Each pair of pieces ends in one of these ways:

- The hulls are more than TOL apart.
- *No direction in common.* The directions of a piece lie in the fan of the steps between its control points. If no direction of one is a direction of the other, up to sign, they cross at most once: the vector between two common points would be a direction of both. If Newton's method finds a crossing within both, it is the only one.
- *The same direction.* Both are graphs over a line `e`. They are cut to the range that they share, get the same number of control points and the same end weights. Then the difference of the heights lies between the smallest and largest difference of the control points across `e`. A shift along `e` adds at most the shift times the slope, and different weights add their difference times the size. That proves them apart, or together all the way.
- *Straight to 0.05 TOL.* The stretch of two straight pieces is a formula.

Stretches that continue from one pair to the next are joined. Nothing is sampled, so no small loop is missed. Splines with a common part have the same polynomials there, up to a linear change of the parameter. Between two known ends their control points are compared first. More than 60,000 pairs of pieces for two curves give the error `SideBySide`.

## Rounds

Pieces are put on their nodes and move by up to a tolerance. That can make a new contact. And near a contact at a small angle a third curve can pass by the node without being cut there. So the pieces go through another round, with the nodes as ends, until nothing is new. In a later round only pairs count in which one piece is *in doubt*: it moved by more than rounding, or it is so short next to the stretch of a contact at its end that a third curve could be involved. Other pairs were settled before.

*Why this ends* is not proved. Rule 9 removes the only loop that was found: three points slightly more than TOL apart, each within TOL of the line through the other two. There every line was sent around the third point, again and again. After twelve rounds the sketch is refused (`Unsettled`).

## The map

Around each node the pieces are sorted by the direction in which they leave. Where two directions differ by less than about 0.1 they are ordered by position: walk outwards to the first place where the two are more than TOL apart. Closer to the node, in the stretch where they are together, the sign of the gap says nothing. For the two ends of one loop the sign of its area decides.

Following "the next piece clockwise" gives the loops. For each connected group, **V − E + L = 2** must hold for V nodes, E pieces and L loops, with one loop of negative area on the outside. A wrong order around a node makes a surface with a hole through it, and the sum is then smaller. This is tested **before** loose pieces are taken away. Our first version tested it afterwards, and a wrong order could make a good piece look loose. The faulty piece vanished and took the evidence with it.

A group lies in the face that is found to the left of its leftmost point.

## Offsets

Let P be a region without holes, bounded by one curve, and D(x) the disc of radius d around x. Move every segment sideways by d, and at each corner add the arc around the corner from the end of one to the start of the next, turning by the angle of the corner, forwards or backwards.

**Theorem 1 (the idea is the convolution of Guibas, Ramshaw and Stolfi; the use here is ours).** The winding number w(x) of this path is the number of connected parts of P ∩ D(x). So P grown by d is the set where w ≥ 1.

*Sketch of the proof.* The path is the convolution of the boundary of P with a circle, and its winding number about x is the Euler characteristic of P ∩ D(x): parts minus holes. P and D(x) have no holes, and a part of the intersection of two such sets in the plane has none either. So only the parts are counted, and P ∩ D(x) is empty exactly when there are none. ∎

With holes the theorem is false. A plate with a tiny hole in the middle of D(x) gives 1 − 1 = 0, although x is covered. Therefore every wire is moved on its own, and a profile is put together from the counts: a point is in the result if it is in the grown outer boundary of a lump and in none of its shrunk holes. This is exact, because D(x) misses the lump only if all of it lies outside the outer boundary or all of it in one hole.

**Theorem 2 (ours).** When P shrinks, w(x) = 1 − (parts − holes of the outside within D(x)). So w(x) = 1 if D(x) lies in P, and otherwise w(x) ≤ 0, unless P lies within D(x).

*Proof.* A hole of (outside ∩ D(x)) is a part of P that lies in the open disc with all of its boundary. P is connected, so that is all of P. ∎

In the exceptional case P fits into a disc of radius d. If P also held such a disc, P would be that disc. So **all** that seems to be left is then wrong, and one place decides. Wires whose box is no larger than 2d are treated alone: on the boundary of what is left, the old boundary must be at the distance d.

**A shortcut, and where it fails (ours).** Where the boundary moves into a corner, the two moved lines cross before their ends. Behind the crossing the path makes a small loop, which adds one to w. Cutting the lines at the crossing removes most crossings of a polygon. For growth this is right: in the small loop, D(x) meets both sides of the corner in two separate parts, because a way from one to the other in D(x) would go around a hole. So w is at least 2 there and at least 1 after the cut. For shrinking the two parts of the *outside* can be joined around the rest of P, when P lies within D(x) and the corner. Then the cut leaves a wrong region. Our random tests found a triangle of size 5 moved in by 1.55. The shortcut is taken only when P is larger than twice the way from the corner to the crossing.

**Vanishing sides need no events.** [Note 12](12-theory-offsets.md) lists the moments at which a side vanishes and may return. Here only the end counts. An arc whose radius goes through zero comes out on the other side of its centre, and the winding numbers do the rest.

**Sharp corners** go on in straight lines along the direction of each side until they meet. This adds to w exactly on the kite between the arc and the tip, so the same rule holds. OpenCASCADE extends arcs as arcs instead, which gives slightly other areas. A cusp has its tip at infinity, so tips farther than 1000 d stay round.

**Ellipses and splines.** The curve at the distance d is no spline. It is replaced by polynomials q of degree seven with the exact ends and end directions. Let p be the old curve and e = q − p. If |e·p′| ≤ a|p′| and ||e|² − d²| ≤ b, then e has a part of at most a along the curve, and a part across it that differs from d by at most (b + a²)/d. So q is within sqrt(a² + ((b + a²)/d)²) of the true curve. After multiplying by the weights both conditions are about polynomials, which lie between their Bernstein coefficients. A third polynomial, q′·p′, must have one sign, so that q does not turn back. A piece that fails is halved. Pieces join with one derivative, so the knots between them have one place less than they could, and the curve is smooth by construction. The default tolerance is 1e-8 mm.

Where the old curve bends with radius d the new one stands still. There a fit has directions made of nothing but its error. As much as a line can stand for within the tolerance is left out, and lines lead to the point where it stops. Faces narrower than 1e-4 mm on average that this may leave are compared with the distance itself.

## Booleans of profiles

Put both boundaries into one sketch and count for each face how often each profile goes around it. Union, difference and intersection choose faces by the two numbers. Every piece is crossed when the faces are counted, so most are reached in several ways, and all have to agree.

## Tests, and what they found

- **Closed forms:** lenses, crescents, touching circles, a self-crossing Bézier curve, ellipses that cross, Steiner's formula for an ellipse.
- **Euler's formula** V − E + F = 1 + C, counted again from the result.
- **Cover:** for closed shapes, the areas of the regions times the number of shapes over each add up to the areas of the shapes.
- **Order, place and threads:** shuffled curves, turned, 800 m from the origin, and the same bits with 1, 3 and 4 threads.
- **Curves on a coarse grid,** where nearly everything overlaps or touches, moved by 0 to 1e-4 mm. The last run had 240,000 sketches with 11 refusals, all `Tangled` or `Unsettled`. Ten of them were moved by 1e-7 or 1e-6 mm. No wrong result was seen.
- **Offsets against the distance:** 300 random points for each, and places on the new boundary. The last runs had 84,000 offsets of random profiles, with one profile refused, and 68,000 of regions of sketches, with none refused.
- **Solids:** regions are extruded, and `check`, the audit and the volume judge them.
- **Other programs:** GEOS on dense polylines gives the same 321 regions for 200 random cubics and an area that converges to ours. For the offset of 40 splines, GEOS converges to our area to 1e-4 of 8480.7573. OpenCASCADE finds 295 regions there, because it leaves out loops of curves that cross themselves, and its offset area is off by 0.27.

## Speed

One thread, on a virtual machine with four cores, the least of several runs, in milliseconds. OpenCASCADE 8.0.1: `BOPAlgo_Tools` for regions, `BRepOffsetAPI_MakeOffset` for offsets. Clipper2 through pyclipr 0.1.8 with an arc tolerance of 1e-6 mm. `bench/sketch/run.py` repeats this. Regions include all profiles.

| Case | Heartwood | OpenCASCADE | Clipper2 |
|---|---|---|---|
| 70 × 70 lines, 4,761 regions | 3.7 | 304 | |
| One ring of 10,000 lines | 4.0 | 5,435 | |
| 2,500 rectangles | 6.4 | 657 | |
| 10,000 random lines, 12,400 crossings | 36 | 2,489 | |
| 1,000 random circles, 2,837 regions | 4.6 | 655 | |
| 625 slots with holes | 2.1 | 223 | |
| 200 random cubics | 19 | 352 (26 regions missing) | |
| Ring of 1,000 lines, 1 out, round | 1.1 | 91 | 4.5 |
| Ring of 10,000 lines, 1 out, round | 22 | 2,703 | 38 |
| Ring of 10,000 lines, 5 in, round | 30 | 2,572 | 637 |
| Plate with 400 holes, 0.5 out | 0.29 | crashes | |
| Plate with 400 holes, 0.5 in | 0.28 | 2,243 | |
| Gear with 120 teeth, 0.3 out | 0.54 | 28 | |
| 40 splines, 1 out | 16 | 50 (area off by 0.27) | |

For sharp corners on small moves Clipper2 is faster than Heartwood, for example 0.6 ms against 1 to 2 ms for the ring of 1,000 lines. It works on whole numbers and knows only lines.

## Not done

- A proof that the rounds end.
- Two different curves, such as a spline that follows an arc, that run side by side at about the tolerance for more than some decimetres are refused.
- A gap between the end of a curve and its own middle is not reported.
- Closing a gap moves ends. It does not extend a line or arc along itself.
- A shared node may be up to 2 TOL away from a curve that it was put on.

## State of the repairs

This is the report on the branch `claude/sketch-repairs`, 25 December 2026. It repairs what [the review](review-sketch.md) found. The work stopped early, so points 2 to 5 of the task are open. The table of the review was not measured again, and the sections above still describe the code before the repairs.

**What works.** The 27 tests of the module pass, and 13 of the 17 tests of the review. The four others are still marked `ignore`.

| Finding | Now |
|---|---|
| 1, what lies in what | Repaired in `place.rs`. The point moves within the disc that no piece reaches, so its face stays the same and the line meets no node. Pieces closer than 1.5 TOL are ordered by the map. A second line upwards has to agree, or the sketch is refused. |
| 2, a bent line beside an ellipse | Repaired in `free.rs`. The stretch around a crossing is cut back to where the distance reaches the tolerance. That distance only grows, since the two pieces have no direction in common. |
| 3, an ellipse vanishes | Repaired in `arrange.rs`: the middles of both pieces have to agree. |
| 4, an arc of radius 1e-7 | Repaired in `offset.rs`: a line takes its place. |
| 5, joined arcs move | Repaired in `outline.rs`. Arcs stay two if the joined one leaves the old circle by more than a tenth of TOL. The largest distance has a formula. |
| 6, a hole between two circles | Repaired with finding 1. |
| 7, a wrong order | The cause was another one, see below. |

**Finding 7** was a missing contact and not a wrong order. The start of an arc lay on a line, which counts as their contact. A third curve cut the line within that stretch, and the part beyond the cut crossed the arc again. Nobody looked, because contacts at ends did not say how far their stretch goes. Now they do. In `meet.rs`, two crossings that count as one were also lost when the middle between them lay before the start of a segment.

**New guards** refuse with an error: a piece that moves by more than 6 TOL in a round (`SketchError::Moved`), a path of an offset or a boolean that is not closed (`closed.rs`), a lump whose holes are larger than its outer boundary, and a loop that passes a node twice and whose parts do not lie as the map says (`wind.rs`, with winding numbers). `short.rs` orders the pieces around nodes that are joined by pieces of up to 8 TOL. No test needs it alone.

**Unfinished.**

- `tests/sketch_judge.rs` compares chains of booleans and offsets with a judge that shares no code with the kernel. In its last run of 30 seconds it differed in 937 of 55,788 chains, with 116,383 booleans and 40,590 offsets, and 32 chains were refused. Most of the differences listed are of some thousandths of the area. Seed 66 differs by 21. Three earlier versions of the judge had faults of their own that looked like this, and these cases were not looked at. **So it is not known whether the kernel or the judge is wrong**, and the test is marked `ignore`. The run of an hour was not made.
- The refusals: thin ellipses, tight splines, the limit of twelve rounds. The time for many curves through one point.
- The interface: tags of both profiles after a boolean, the right numbers in errors of an offset, shapes of pieces in C and Python, `HwGap`.
- The comparison with Clipper2 and others, and all times after the repairs. The second line, the guards and the further rounds cost something, and it was not measured.
- The new guards have no tests that need them alone. Clippy, the whole workspace and the tests of C and Python were not run.

**Known faults.**

- The 32 refusals are all `Tangled`. The first is seed 3590, at step 2. Their cause is not known.
- `Profile::build` joins arcs with `join_up` in `sweep/profile.rs`, which has no guard against finding 5. That is outside of this module and was left as it is.

**Decisions.** `Regions::at` cannot return an error. Where the two lines do not agree it names the closest piece. For the face around a group the sketch is refused instead, since nothing later would see a mistake there.

**Next step.** Run `HEARTWOOD_SKETCH_SEED=66 cargo test --release -p heartwood --test sketch_judge -- --ignored --nocapture`, which prints both shapes, and find out who is wrong. Then seeds 8 and 78, which stand for the small differences, and 3590 for the refusals.

## Sources

None of the papers could be opened from the machine that this was written on. What is said about them comes from their abstracts, from search results and from general knowledge, and should be checked against the text before it is relied on. No statement about the code rests on them.

- J. L. Bentley, T. A. Ottmann, ["Algorithms for reporting and counting geometric intersections"](https://doi.org/10.1109/TC.1979.1675432), IEEE Transactions on Computers C-28, 1979
- E. Berberich, A. Eigenwillig, M. Hemmer, S. Hert, K. Mehlhorn, E. Schömer, ["A computational basis for conic arcs and boolean operations on conic polygons"](https://doi.org/10.1007/3-540-45749-6_19), ESA 2002
- A. Eigenwillig, L. Kettner, E. Schömer, N. Wolpert, ["Exact, efficient, and complete arrangement computation for cubic curves"](https://dblp.org/rec/journals/comgeo/EigenwilligKSW06), Computational Geometry 35, 2006
- A. Eigenwillig, M. Kerber, ["Exact and efficient 2D-arrangements of arbitrary algebraic curves"](https://www.geometrie.tugraz.at/kerber/kerber_papers/ek-arrangements-2008-authprep.pdf), SODA 2008
- J. D. Hobby, ["Practical segment intersection with finite precision output"](https://doi.org/10.1016/S0925-7721(99)00021-8), Computational Geometry 13, 1999
- D. Halperin, E. Packer, ["Iterated snap rounding"](https://www.cgl.cs.tau.ac.il/projects/iterated-snap-rounding/), Computational Geometry 23, 2002
- L. Guibas, L. Ramshaw, J. Stolfi, ["A kinetic framework for computational geometry"](https://ic.unicamp.br/~stolfi/EXPORT/bibliography/split-bib/1983/gui-ram-sto-83-kin.bib), FOCS 1983
- X. Chen, S. McMains, ["Polygon offsetting by computing winding numbers"](https://mcmains.me.berkeley.edu/pubs/DAC05OffsetPolygon.pdf), DETC2005-85513, 2005. It uses winding numbers for polygons with holes.
