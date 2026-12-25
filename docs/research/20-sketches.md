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

Pieces are put on their nodes and move by up to a tolerance. That can make a new contact. And near a contact at a small angle a third curve can pass by the node without being cut there. So the pieces go through another round, with the nodes as ends, until nothing is new. In a later round only pairs count in which one piece is *in doubt*: it moved by more than rounding, or it is so short next to the stretch of a contact at its end that a third curve could be involved, or the stretch of a contact beyond another cut goes on into it. Other pairs were settled before.

The last case is easy to miss. An arc starts on a line, and that start is their contact. A third curve cuts the line a little farther on, where the two are still together. What is left of the line beyond the cut has no contact with the arc yet, although they may cross there. So every contact at an end says how far its stretch goes. If few pieces are in doubt, only those and what comes close to them go through the next round.

*Why this ends* is proved for straight lines only, in the [review](review-sketch.md). Rule 9 removes the only loop that was found: three points slightly more than TOL apart, each within TOL of the line through the other two. There every line was sent around the third point, again and again. Many ends in a row near one line need a round each. After the third round, pieces in doubt may be no farther than 16 TOL from the curve that they came from, and after 64 rounds the sketch is refused in any case (`Unsettled`).

In one round a piece moves by no more than 6 TOL: a group of points that is one node is no wider than 4 TOL, and a contact is within TOL of both curves. More is not rounding but a fault, and an error (`Moved`).

## The map

Around each node the pieces are sorted by the direction in which they leave. Where two directions differ by less than about 0.1 they are ordered by position: walk outwards to the first place where the two are more than TOL apart. Closer to the node, in the stretch where they are together, the sign of the gap says nothing. For the two ends of one loop the sign of its area decides.

Following "the next piece clockwise" gives the loops. For each connected group, **V − E + L = 2** must hold for V nodes, E pieces and L loops, with one loop of negative area on the outside. A wrong order around a node makes a surface with a hole through it, and the sum is then smaller. This is tested **before** loose pieces are taken away. Our first version tested it afterwards, and a wrong order could make a good piece look loose. The faulty piece vanished and took the evidence with it.

The formula has one gap. Where a loop passes a node twice, the part between can be turned to the other side of the rest, and the drawing stays flat. So such a loop is taken apart into rings. Around a face there has to be one ring of positive area with all others within it, and around a group all rings lie side by side. Winding numbers of the middle of one piece of each ring about all other rings decide that. They use no order around any node.

**What lies around a group** is seen from its leftmost point.

*The point may move.* Let r be the distance from the point to the nearest piece of another group. The open disc with this radius meets no such piece. It is connected, so all of it lies in one face of the map without the group, and every point in it has the same answer. The point moves by up to 0.9 r, by a share that has no simple ratio to anything drawn, and so the line to the left does not run through a node.

*Close pieces.* Two pieces that are more than TOL apart where the line meets them have no contact there, and their places are in the right order up to rounding, which is smaller. Closer ones belong to one group, and the map knows their order: the face behind one is the face before the next. The first one is that whose near side lies behind no other. If there is none, as in a strip that leads out of a face and back into it, this line gives no answer, and another height is tried.

*Two answers.* A second line goes up from a place just left of the point. It meets nothing of the group itself, which reaches no farther to the left, and all that it meets belongs to groups that reach farther to the left and have a face already. If the answers differ, the sketch is refused. If a line has none, winding numbers about the point decide: of all loops around faces that go around it, the smallest is the closest. That looks at every loop and is rarely needed.

`Regions::at` asks in the same way.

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

**What a path must be.** A path is closed, and cutting it, moving it and putting pieces together leaves it closed: it comes to every node as often as it leaves it. That is checked for offsets and booleans. Without the check a gap makes all of the path a loose end, and a whole profile vanishes without a word. A lump whose holes are larger than its outer boundary is refused as well.

**Nothing left.** A region that lies between two parallel lines no farther apart than 2d holds no disc of radius d. That is asked for the axes, for ellipses along theirs, and for wires of up to 16 segments square to each chord, before anything is moved.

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

One thread, on a virtual machine with four cores, the least of several runs, in milliseconds. OpenCASCADE 8.0.1: `BOPAlgo_Tools` for regions, `BRepOffsetAPI_MakeOffset` for offsets. Clipper2 through pyclipr 0.1.8 with an arc tolerance of 1e-6 mm, on whole numbers of 1e-6 mm. Cavalier Contours 0.9.0, with its own tolerances of 1e-5 and 1e-4. `bench/sketch/run.py` and `bench/sketch/cavalier` repeat this.

25 December 2026, with the code of 8bb8945 on the same machine beside it. Runs of the same case differ by up to a half. For regions, the time without the profiles.

| Case | Heartwood | 8bb8945 | Clipper2 | Cavalier Contours |
|---|---|---|---|---|
| 70 × 70 lines, 4,761 regions | 2.6 | 2.5 | | |
| One ring of 10,000 lines | 3.7 | 3.8 | | |
| 2,500 rectangles | 12 to 19 | 7 to 11 | | |
| 10,000 random lines, 12,400 crossings | 41 to 69 | 43 | | |
| 1,000 random circles, 2,837 regions | 4.5 | 3.9 | | |
| 625 slots with holes | 4.8 | 2.1 | | |
| 200 random cubics | 24 | 22 | | |
| Ring of 1,000 lines, 1 out, round | 1.6 | 1.4 | 4.6 | 1.3 |
| the same, sharp | 1.1 | 2.2 | 0.65 | |
| Ring of 1,000 lines, 5 in, round | 1.9 | 1.6 | 25 | 0.87 |
| the same, sharp | 1.5 | 1.7 | 1.9 | |
| Ring of 10,000 lines, 1 out, round | 25 | 28 | 71 | 14 |
| the same, sharp | 19 | 35 | 46 | |
| Ring of 10,000 lines, 1 in, round | 32 | 49 | 88 | 14 |
| the same, sharp | 26 | 53 | 52 | |
| Ring of 10,000 lines, 5 in, round | 35 | 50 | 992 | 8.3 |
| the same, sharp | 29 | 55 | 392 | |
| Plate with 400 holes, 0.5 out | 0.90 | 0.57 | | 1.5 |
| Gear with 120 teeth, 0.3 out | 1.2 | 0.69 | | 0.24 |
| 40 splines, 1 out | 25 | 19 | | |
| Two rings of 1,000 lines, union | 0.77 | | 0.52 | 0.30 |
| Two rings of 10,000 lines, union | 9.5 | | 4.7 | 2.6 |
| Two gears with 120 teeth, union | 0.91 | | | 0.78 |

The most memory in use, in kilobytes: ring of 10,000 lines, 1 out, 17,100 against 1,900 for Cavalier Contours. Two such rings, 11,500 against 1,100. Plate, 360 against 550. Gear, 900 against 90.

Earlier times on another machine, for OpenCASCADE: 70 × 70 lines 304, ring of 10,000 lines 5,435, 2,500 rectangles 657, 1,000 circles 655, 625 slots 223, 200 cubics 352 with 26 regions missing. Offsets of the ring of 10,000 lines 2,703, of the plate 2,243 inwards and a crash outwards, of the gear 28, and of 40 splines 50 with an area that is off by 0.27.

## Not done

- A proof that the rounds end for arcs and splines.
- Two different curves, such as a spline that follows an arc, that run side by side at about the tolerance for more than some decimetres are refused.
- A gap between the end of a curve and its own middle is not reported.
- Closing a gap moves ends. It does not extend a line or arc along itself.
- A shared node may be up to 2 TOL away from a curve that it was put on.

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
- Cavalier Contours, ["2D polyline library for offsetting, combining, and more"](https://github.com/jbuckmccready/cavalier_contours), used for comparison only

## The review, and where its numbers are now

25 December 2026. The [review](review-sketch.md) looked at the state of 8bb8945. This is its table once more, with what the branch `claude/sketch-repairs` gives. Its 17 tests pass, none of them is left out any more.

| | Finding | Then | Now |
|---|---|---|---|
| 1 | What lies in what | 70 of 20,000 drawings on a grid wrong | 0 of the same 20,000 |
| | Offset of a polygon that splits, far away | 78 percent of the area missing | none missing |
| | A click into the middle of a circle that touches a line on its left | 537 of 585 wrong | 0 of 2,000 |
| 2 | Lines within 5e-7 of the tangent of an ellipse | 33 of 15,000 bent, by up to 1 mm | 0 of 15,000, the most is 5e-8 mm |
| 3 | An ellipse beside a corner | area 6.0 for 43.7 | 43.7 |
| 4 | An arc whose radius becomes 1e-7 | nothing left | the right area |
| 5 | Arcs that are joined next to a corner | a third moved by more than 1e-6, up to 2e-3 mm | 0 of 20,000, the most is 1e-8 mm |
| 6 | A hole between two circles that are nearly one | area -15,904,312 | between 0 and 0.01 |
| 7 | An L that shrinks twice | 0.4 percent missing | the same as once, within 1e-3 |
| 8 | Thin ellipses | refused for large distances | 0 of 3,000 refused |
| | Tight splines | 1 in 13,000 offsets of regions refused | 0 of 19,880 offsets of random cubics refused |
| 9 | Ends in a row near a line | 11 accepted | 24 accepted. The next one would move the line by more than 16 TOL. |
| 10 | 400, 800 and 1,600 lines through a point | 94 ms, 0.9 s, 8.9 s | 8.6 ms, 44 ms, 0.22 s |
| | 100, 200 and 400 circles through a point | 73 ms, 0.84 s, 9.2 s | 6.5 ms, 30 ms, 0.16 s |
| 11 | Shapes, names, numbers in errors | do not reach the program | in Rust, C and Python, see below |

### What the repairs found

**Finding 7 was a lost contact, not a wrong order.** The section on rounds has the case: an arc starts on a line, and a third curve cuts the line within the stretch in which both are together. The review proposed to order short pieces by what goes on from their other ends. That was built and taken out again, because it sorted triangles with sides of about 8 TOL wrongly, and nothing needed it. A second way to lose a contact was next to it: two crossings of a line and an arc that count as one were dropped when the middle between them lay just before the start of a segment.

**Thin ellipses were refused for lost digits.** The bound on an offset took directions from differences of control points that had been cut to a tiny piece. The distance multiplies the error of a direction. Now the derivative is cut.

**What a touch is made of.** Where an ellipse or a spline only touches something, the place on the second curve came from the share of a chord. Both places are now the closest to each other.

### The random tests

`tests/sketch_judge.rs` makes chains of two to five booleans and offsets, of blocks, circles, rings, slots, L shapes, triangles and notched blocks on a grid. Half of all numbers are moved by 1e-9 to 1e-4. The drawings are at the origin, turned, and up to 200 km away. The judge shares no code with the kernel. It says of every point whether it is inside, from how the shape was made, and finds the area by cutting the plane into slabs between all heights at which something happens. The expected area of a union so does not come from another boolean of the kernel, as it would with inclusion and exclusion. The first versions of the judge had faults of their own. Every difference that was found after findings 1 to 7 were repaired turned out to be one of the judge. In the last run that is seed 22776345: the kernel says 57.67 for a slot of 44.63, a block of 10.5 beside it and a piece of about 2.5 on top, and the judge says 32.17. Why the judge loses a part there was not found.

An offset is left out when the shape before it has something thinner than 2e-4 mm, or a cusp. By rules 1 and 4 a crack of 1e-8 mm may be closed or not, and an offset by 1 mm turns that into a lot of area.

`tests/sketch_free.rs` puts lines and circles next to the tangents of ellipses, up to 6 m large, and compares every piece with all curves that it is said to come from. It also combines and moves profiles with ellipses and Bézier curves and asks points.

| Run | Done | Refused | Wrong |
|---|---|---|---|
| Judge, 20 minutes, an earlier state | 1,215,100 chains, 2,702,271 booleans, 727,014 offsets | 10 | 0, after 13 that were the judge's own |
| Judge, an hour | 3,097,760 chains, 6,890,955 booleans, 1,855,660 offsets | 13 | 1 |
| Free-form, the same hour | 682,681 sketches with an ellipse and what touches it | 16 | 0 |
| Free-form, the same hour | 297,285 pairs with free-form sides, each with three booleans and an offset | 117 | 0 |

The last three rows are one run of an hour with the final code, on three cores, with a pause of two minutes and a half. Nearly all refusals are `Tangled`. **Offsets of profiles with free-form sides are refused far more often than others,** in 117 of 297,285 cases, or one in 2,500. Those that were printed shrink by 0.25 to 1. Their cause was not looked for, and that is the next thing to do. The two that were looked at are offsets at the very moment at which a passage closes. The others were not. Short versions of both tests run with the others.

### Faults put in on purpose

The review put 23 faults into the module, and nine of them were not noticed. These were tried again, and four guards that are new. Seen now: accepting faces with different answers, a wrong bound for offset splines, a segment named after the last curve, and leaving out the new check for loops that pass a node twice. Leaving out Euler's formula is seen as well, by a drawing of six places and nine lines that only the formula refuses. A crowded group of points and joined arcs without a guard have a test each that asks for just that, but the faults were not put in again. **Not seen: `settle` is never called.** No input is known that needs it. The comparison of two splines without shift and weights, and the later `SideBySide`, were not tried again for lack of time.

### Beside other libraries

- **Clipper2** is slower than Heartwood for round corners, by a factor of about 3 to 28 for the rings of 1,000 and 10,000 lines. For sharp corners it is ahead on the ring of 1,000 lines, except for 5 in, and behind on the one of 10,000. For booleans of polygons it is one and a half to two times as fast, and more in quieter runs.
- **Cavalier Contours** moves and combines closed lines and arcs, as Heartwood does. It is ahead on speed, by up to 5 times, and uses a seventh to a tenth of the memory. Its results agree with ours to 5e-10 of the area for these cases. It has no ellipses and splines, no sharp corners, no regions of loose curves, and no errors: it cannot say that a result is not to be relied on. For 100,000 pairs of blocks, circles and slots on a grid, the areas of the union and the intersection have to add up to those of both. They did for both libraries. With half of the numbers moved by 1e-9 to 1e-4, the sum was off by more than 0.01 for 18 pairs with Cavalier Contours, and for none with Heartwood.
- **OpenCASCADE** was not run again. The table has its times from the first version of this note, on another machine.

**The goal was missed.** It was two thirds of the time and memory of the best other library, for the same exactness. It is met against Clipper2 for round corners, in time. The memory of Clipper2 was not measured. Against Cavalier Contours the time is from about the same to 5 times as long for rings and gears, and it is shorter only for the plate with holes, by a third. What is left, for the ring of 10,000 lines: finding pairs takes a fifth of the time, cutting an eighth, and the rest is spread evenly. Every segment is copied into a piece with its ends and sources, also the many that are not cut. Keeping those as they are would be the first thing to try.

**What the guards cost.** Asking twice what lies around a group takes one to two microseconds for each group. For 400 holes or 625 slots, which are little else, the time is 1.4 to 2.3 times that of 8bb8945, and for gears it is 1.7 times. For the ring of 10,000 lines the time fell to between two thirds and nine tenths all the same.

### The interface

- `SketchError` of an offset names the segment of the profile, counted over all wires, and that before the corner for a corner. For a boolean the segments of the second profile are counted on from the first.
- After `combine`, wires in the names of the second profile are counted on from the largest in the first. `sketch::names` gives that number.
- `sketch::CORNER` marks what an offset adds at a corner.
- C has `hw_profile_segments` and `hw_regions_segments` with kind, numbers, name and place in the profile, and `hw_profile_nurbs` and `hw_regions_nurbs` for free-form ones. `HwGap` says which end of the other curve is near.
- Python has `profile.segments`, `regions.segments`, `regions.piece_at` and `gap.other_end`.
- New errors: `SketchError::Moved` and `Fault::TooTight`.

### Decisions

- **Two lines and not one.** The options were one line at a well-chosen height, as in the review's copy, or winding numbers for each group. One line has no check, and windings look at every loop. The second line costs little and cannot be wrong for the same reason.
- **`Regions::at` gives a place and no error,** also where the numbers do not tell the face. It names the closest piece then, since the point is within some tolerances of it.
- **Names shift by wires.** A field in `SegmentId` for the profile would have changed a type that all sweeps use.
- **Lost paths are errors.** A path that is not closed could be closed by guessing a line. It is refused.

### Still missing

- Faces of an extruded body have no link to the segment that made them. That is in the sweeps and not here.
- The offset of open curves, of some sides only, and trimming to a piece. A gap between an end of a curve and its own middle.
- Several curves that cannot be used are still reported one at a time.
- `Profile::build` joins arcs with `join_up` (`sweep/profile.rs`), which has no guard against finding 5. It is outside of this module and was left as it is.
