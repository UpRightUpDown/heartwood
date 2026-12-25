# Review of sketches, offsets in the plane and booleans of profiles

December 2026. Under review is the branch `claude/sketch` at 8bb8945: `crates/heartwood/src/sketch`, its functions in the C interface and in Python, and [research note 20](20-sketches.md). The tests are in `crates/heartwood/tests/review_sketch.rs`. A test that fails is marked `ignore` with what is wrong.

## In short

**Grade: 6 of 10.** Lines, arcs and splines in general position come out right, and that was checked with four judges that share no code with it. The two theorems about offsets are true, and so is the shortcut. Full proofs are below. The offsets of splines keep their bound.

The branch should not be merged as it is, because an ordinary drawing can give a wrong profile without an error. **A ring that touches the side of a block loses its hole.** Of 20,000 random drawings of two to six rectangles, circles and rings on a grid, 70 have wrong areas. One function causes nearly all of that, and a repair of it was tried in a copy and works. Six more faults give wrong results, but only where two things nearly touch.

| | Finding | Result | How ordinary | Repair tried |
|---|---|---|---|---|
| 1 | What lies in what is taken from a line through a node | wrong profile, wrong place, lost parts | ordinary drawings | yes, works |
| 2 | A line that touches an ellipse is bent by up to 1 mm | wrong shape | within 1e-7 of a tangent | yes, works |
| 3 | An ellipse vanishes beside a corner | wrong profile | a corner 1e-7 to 2e-7 from its start | yes, works |
| 4 | An arc of radius 1e-7 is left out of a path | all is lost, even when growing | a distance 5e-8 to 1e-7 off a radius | yes, works |
| 5 | Joined arcs move by up to 0.002 mm | wrong shape | a corner that reaches less than 1e-4 into a circle | yes, works |
| 6 | Curves that are nearly one put a hole in the gap between them | negative area | two circles 1e-7 apart | yes, works |
| 7 | Wrong order around a node that Euler's formula does not see | lost corners | a passage that closes to within 1e-7 | no |
| 8 | Refusals of thin ellipses and tight splines, with a wrong reason | refusal | rare | no |
| 9 | Twelve rounds are not always enough | refusal | twelve ends in a row near a line | no |
| 10 | Many curves through one point take time with the third to fourth power | slow | 400 circles through a point take 9 s | no |
| 11 | Tags, error numbers and shapes do not reach the program | gaps in the interface | always | no |

"Repair tried" means that it was made in a private copy, the test then passed, the random tests ran again, and the 27 tests of the module still pass with all of these repairs together. The branch itself has no changes to the kernel.

## Wrong results

### 1. What lies in what

`Map::to_the_left` (map.rs:453) looks left from a point and names the first piece there. Two things rest on it: `Regions::at`, and the choice of the face that each separate group of curves lies in (`place_groups`, map.rs:404). The second one is measured once, and no later check can see a wrong answer. A group that lands in the wrong face keeps V - E + L = 2, and the winding numbers in `choose` stay consistent.

The function goes wrong when the line runs through a node. For the leftmost point of a circle that is no rare chance: concentric circles, slots and tangent circles all have nodes at the height of their centres.

```rust
rectangle (-5, 0) to (0, 10), circle at (1, 3) with radius 1, circle at (1, 3) with radius 0.5
// areas 50, 0.785 and 3.142 instead of 50, 0.785 and 2.356: the ring has no hole
```

There are four causes, and each is enough alone:

- **An arc that ends at the height of the point.** `contact::cross` (contact.rs:407) finds the two places where the circle has that height and corrects them only if their number is odd. A half circle below the point has both ends at the height, so both count, one on each side of the point. The number is even and right, but the place to the left is a hit that does not exist. Then the hits do not all come out of the node in one direction, the rule for that case (map.rs:515) is passed over, and the distance decides between three hits at the same distance.
- **A corner with two pieces.** The rule for nearly equal directions asks whether one half is the next clockwise from the other (map.rs:533). At a node with two pieces both are the next of each other, and the first one always wins. For the triangle (13.2, -7.18), (13.115, -7.3), (13.16, -7.255) the point (13.3, -7.3) is said to be inside.
- **A level end far from the origin.** An arc that ends with a level tangent gives one hit by rounding, although both of its ends are on one side. The rule at map.rs:495 repairs only the case with ends on different sides. The offset of the polygon (0, 0), (6, 0), (6, 1), (12, 1), (15, 9), (8, 4), (4, 4) by -1.5 has two parts with an area of 3.87. Moved to (1000, 1000) it has one with 0.85. **78 percent of the area is missing.** The second part was placed inside the first, and the boundary between two chosen faces is left out.
- **Hits that are closer than the tolerance** are ordered by where they are. That is finding 6.

How often: 70 of 20,000 drawings in the test `rectangles_and_rings_on_a_grid_cover_what_they_should`; 46 of 20,000 when slots are drawn as well; about 1 in 1,000 chains of booleans of shapes on a grid; 1 in 4,000 offsets of shapes made of a grid. A click into the middle of a circle that touches a line on its left was answered with "outside" in 537 of 585 tries.

**Repair, tried.** The face does not change while the point moves within the disc that no curve reaches. That disc is larger than the tolerance, or the point would lie on a curve. So measure the distance to the nearest piece first (the tree can do that), and move the point up or down within 0.9 of it to the height that is farthest from all heights at which a piece in the way ends or runs level. Then no node is near the line, and the rules for nodes at map.rs:503 to 543 can go. My copy took the best of 41 heights. After that, 13,000 grid drawings and 44,000 chains of booleans had none of these faults left. A real repair has to look only at pieces near the line, since mine visits all of them.

A second opinion is cheap as well: ask once more to the right, and refuse if the two answers differ.

### 2. A line that touches an ellipse is bent

```rust
s.ellipse((0.0, 0.0), (5.0, 2.0), 0.0);
s.line((-5.0, 2.0 - 3.4693912955952766e-8), (5.0, 2.0 + 3.821519145165343e-8));
// the line ends at (5.0, 1.0)
```

Of 15,000 lines that end within 5e-7 of the tangent of this ellipse, 33 came back bent, the worst by 1 mm. In a chain of booleans a side of a triangle was bent by 0.07 mm.

Where two pieces cross, `look` (free.rs:486) estimates how long they are together as `TOL / sine`. That is right for straight lines. If the crossing is next to the place where the curves are parallel, the sine is nearly zero and the estimate reaches to the end of the piece. The stretch then counts as long (free.rs:334), each of its ends becomes a node half way between the two curves, and both curves are pulled there. The distance of the ends is known at this place, is stored as `off`, and nobody compares it with the tolerance.

A smaller form of the same fault needs no bad luck. Even where the stretch is right, its ends are taken from each curve on its own. For large ellipses they differ along the curve, and the pieces move by up to 0.004 mm for half axes of 9,000 mm.

**Repair, tried.** For each end of a long stretch take the point of one curve, project it onto the other, and use that share. If the two points are more than 2 TOL apart, there is no long stretch, and the crossing is the contact. After that, no line of 39,000 was bent. A general guard belongs into `part` or `round`: a piece that has to move by more than 4 TOL is an error and not a shape.

### 3. An ellipse vanishes

```rust
ellipse at (0, 0) with half axes 3 and 4, united with the rectangle (3, 2e-7) to (9, 1)
// area 6.0 instead of 43.7
```

The corner cuts a piece of 2e-7 mm off the start of the ellipse. That piece and the rest have the same two ends. `together` (arrange.rs:336) takes the middle of the first of them, finds it within the tolerance of the second, and `merge` makes one piece of both, with a source in each direction. The ellipse then bounds nothing and is taken out. The comment says that one place decides, but it only decides when it is in the middle of the longer piece.

**Repair, tried.** Ask for the middles of both pieces.

### 4. An arc that nearly vanishes takes everything with it

`draw` (offset.rs:304) leaves out an arc whose new radius is at most TOL. Its ends can then be up to 2 TOL apart, and nothing joins them. The path is open, every piece of it counts as loose, and the result is `None`. This also happens **when a profile grows**, where `None` is impossible: a block with a round notch of radius 1 that grows by 0.99999992.

**Repair, tried.** Put a line in place of the arc if its ends are not the same point. A guard is also needed: a path is closed, so a loose piece in the map of an offset or of a boolean is an error. Only pieces that lie on each other in opposite directions may bound nothing. That guard would have caught findings 3 and 4.

### 5. Joined arcs move

A corner that reaches 1e-5 mm into a circle leaves a gap of about that width in it. When the pieces of the circle are put together again, `join_up` (profile.rs) calls `Segment::arc`, which moves the centre along the chord until both ends are at one distance. The ends are off by rounding only, but next to so short a chord a small error of the ends moves the centre by a lot: 2e-4 mm for a radius of 500 at the origin, and up to 2e-3 mm far from it.

`outline` (outline.rs:103) knows the danger and compares the areas before and after. **The area of a circle does not change when the circle moves**, so this guard cannot see it. A third of my inputs, with corners up to 1e-4 deep and radii from 1 to 500, moved by more than 1e-6 mm.

**Repair, tried.** Compare the middle and the quarters of the joined arc with the old circle, and keep two arcs if one is off by more than a tenth of TOL. No case of 799,000 was left. `Profile::build` calls `join_up` without any guard, so drawn profiles should be looked at as well.

### 6. A hole between two circles that are nearly one

Two circles of radius 4500 whose centres are 1.3e-7 apart are 2e-7 apart on one side and less than TOL on the other. The region between them is known to the map as a face. On the side where they are together their order is not that of the map. A hole just inside is put into the sliver, and `combine` returns a profile with an area of **-15,904,312**.

**Repair, tried.** Hits that follow each other at less than 2 TOL have no order in the plane, but one in the map: the loop on the far side of one is the loop on the near side of the next. The hit that is on the far side of no other is the first one. Beyond that, `outline` should refuse a lump whose holes are larger than its outer boundary. It has both areas at hand.

### 7. A wrong order that Euler's formula does not see

Note 20 says that a wrong order around a node makes a surface with a hole through it. That is not always so. Where a loop passes a node twice, the part between can be turned to the other side, and the drawing is still flat: a small loop inside a large one and one beside it both have V - E + L = 2. The order is wrong and the formula holds.

The test `two_offsets_give_the_same_as_one` is an L with an arm that is 20 wide, moved in by 5.000000025 twice. A piece of 1.4e-7 mm is left between two nodes. Each of them was moved by up to TOL, so its direction means nothing. Two corners of 5.4 mm² are then cut from the result, which is 0.4 percent of it. This needs a distance that closes a passage to within 1e-7, and one of the shapes that I tried has it. Among 86,000 other offsets in the repaired copy there was one more.

**Proposed.** Order a piece that is no longer than a few TOL by the pieces that go on from its other end. Where a loop passes a node twice, ask with geometry whether the part between lies inside or outside of the rest, and refuse if the answers differ. I first thought that the sum of the areas times the winding numbers would find it. It cannot: that sum follows from the pieces alone and holds for every order.

### Smaller ones

- `settle` (offset.rs:159) looks at the thin faces one after another and changes each at once, so a right face next to a wrong one can be turned over before the wrong one is reached. It also decides from the middle of each piece. I saw no wrong result.
- `vanishes` keeps a remainder up to 4e-7 wide of a wire that nearly is a circle of radius `d`. That is harmless next to a tolerance of 1e-7, but the comment says that all of it goes.
- In a build with overflow checks, `offset(square, -1e15)` panics in nodes.rs:112. `vanishes` works on the path before the test for `REACH`. The C interface refuses such numbers earlier.
- `Old::leave` (parallel.rs:286) decides from samples how far a line can stand for the curve, and `stops` finds the slow places with a model that is checked at three points. The error bound afterwards covers the polynomials, but not the lines.

## The theorems

Both theorems hold, and the shortcut does too. The sketch of a proof in note 20 rests on the convolution without saying why its winding number is the Euler characteristic. Here are proofs that can stand alone.

Let P be closed and bounded by one simple closed curve, D(x) the closed disc of radius d, and w(x) the winding number of the path. "Almost every x" leaves out the path itself.

**Theorem 1.** *w(x) is the number of parts of P ∩ D(x).*

*Proof.* Take a smooth boundary first. Fix x and let the radius r grow from 0 to d. For tiny r, w is 1 if x lies in P and else 0, and so is the number of parts minus the number of holes, χ. Both change only when the path of radius r passes over x. That is when x = p + r n for a boundary point p with outer normal n, so p is a critical point of the distance from x along the boundary, and P lies on the far side of p. If p is a minimum of the distance, a new part of P ∩ D is born, and χ grows by 1. If it is a maximum, two ends of P ∩ D meet there and χ falls by 1. The path passes over x in one direction in the first case and in the other in the second, because its speed along the boundary, 1 + r κ, has a different sign. So w changes by the same amount. At a critical point with P on the near side, x is not on the path, and D(x) grows over the boundary without a change of χ. Hence w = χ for r = d. A boundary with corners is a limit of smooth ones: rounding each corner by a tiny radius changes neither number for an x that is not on the path, and the arcs at the corners are the limits of the rounded parts, forwards at a corner that points out and backwards at one that points in.

It is left to show that P ∩ D(x) has no holes. On the sphere, the complement of P ∩ D is the union of the complements of P and of D. Each is connected, and both contain the point at infinity. So the union is connected, and P ∩ D has no holes. ∎

**Theorem 2.** *When P shrinks, w(x) = 1 if D(x) lies in P, and otherwise w(x) ≤ 0, unless P lies in D(x).* The proof in the note is complete once Theorem 1 is there. Apply the argument above to the closure Q of the outside: w = 1 - χ(Q ∩ D). A hole of Q ∩ D is a part of the open set inside P that D surrounds, and since P is connected that is all of P. In the exceptional case w ≤ 1 as well, because there is only one hole and at least one part. The code may treat such a wire as a whole: if P lies in D(x) and a disc of radius d in P, both are the same disc.

**The shortcut.** At a corner v that the boundary moves into, both moved lines end where they cross. This takes away the small loop between the crossing and v. Let k be the number of small loops that contain x.

*Lemma.* If x is in the loop of the corner v, then |x - v| > d, D(x) meets both sides of v in the parts that were cut off, and these two contacts f and g lie in different parts of P ∩ D(x).

*Proof.* The loop is bounded by the arc of radius d around v and by two tangents of that arc, so its points are farther than d from v and closer than d to both sides. Suppose a way in P ∩ D(x) leads from f to g. Together with the two pieces of the sides from g over v to f it is a closed curve in P. Within the disc, which does not contain v, the way can be drawn together to the chord from f to g without passing over points near v. So the closed curve goes once around the points just outside of P at v. P would have a hole there. ∎

**Theorem 3 (growing).** *P ∩ D(x) has more than k parts if it has any.* So the count after the cuts is at least 1 exactly where it was before.

*Proof.* Make a graph with a point for each part of P ∩ D and for each part E of P outside of D, and an edge for each piece of the circle where two of them meet. P is connected and has no holes, so the graph is a tree. If E has m(E) edges, then the number of parts of P ∩ D is 1 + Σ (m(E) - 1). Now go around the boundary of one E. Between two edges that follow each other there is one piece of the boundary of P, m(E) in all. Each corner with x in its loop is one of these pieces, and with the disc it encloses a pocket that belongs to the outside. E is bounded and lies outside of the disc, so exactly one of the m(E) pieces has E on its inner side and encloses no such pocket. At most m(E) - 1 pieces are corners. Summed up, k ≤ Σ (m(E) - 1). The rooms that the code asks for keep the parts that are cut off one side apart, so no corner is counted twice. ∎

**Theorem 4 (shrinking).** *If P is larger than twice the way from a corner to its crossing, the same holds for the outside.*

*Proof.* Do the same with Q on the sphere. For every E that does not contain infinity nothing changes. The one that does may consist of corners only, and then the number of parts is k and the count after the cuts is wrong by one. In that case all of P outside of D(x) lies in the tips at these corners. Each tip is a triangle whose points are no farther from x than v or the circle is, and |x - v| is at most the way from v to the crossing. So P lies in a disc around x with that radius, and its box is no larger than twice that. ∎

So the condition in `draw` is enough, and the triangle in note 20 shows the only way in which the cut can fail: all of P that lies outside of the disc is tips.

**Sharp corners** add the kite once to a region that grows, and take it away once from w ≤ 1 when it shrinks. The rule w ≥ 1 stays right in both cases, with the cuts as well.

I looked for counterexamples with 50,000 further offsets that were made for this: polygons of three to six corners that shrink by 0.02 to 1.5 of their size, plates with up to 36 holes that grow into each other, and teeth down to a millionth of the size of their plate, up to 1e6 mm from the origin. There was none.

## Do the rounds end?

**For straight lines, yes,** without rounding and without the second half of rule 9 (the one for pieces up to 4 TOL).

- *No new crossings.* A line pq that is bent through an end e moves over the triangle p e q, which is no higher than TOL. Another line that enters this triangle and did not meet pq has to pass between e and pq. It is then within TOL of e as well and goes through the same node. So after the first round nodes can only be joined, and there are finitely many.
- *Shorter pieces.* By rule 9 a piece is only bent through a node that is more than 1.5 TOL from both of its ends. The foot of that node on the piece is then more than 1.1 TOL from each end and the height is at most TOL, and so both new pieces are shorter than the old one.
- Joining nodes makes their number smaller. Between two such events each round replaces pieces between known nodes by strictly shorter ones between known nodes. There are finitely many lengths, so this ends. ∎

For arcs and splines a piece that is bent can cross a neighbour anew, and the rule for short pieces can move a node by 4 TOL past a third line. I have no proof for them. In 90,000 sketches with 3 to 11 curves that all pass within 1 to 100 TOL of one point, no round was ever the last one.

**But twelve rounds are not always enough.** Put the end of a short line 0.95e-7 over the middle of a long one, then the next end 0.95e-7 over the middle of the piece that this bends, and so on. Every end needs a round of its own. Eleven are accepted and the line has then moved by 7 TOL. Twelve are refused, although the highest end is only 7.8e-7 from the line. The limit has one good side that note 20 should mention: it bounds how far a curve can move, to about 12 TOL. The error names the first curve of the sketch and not one of those that are in doubt (arrange.rs:88), and it has no place.

## Refusals of ordinary inputs

- **Thin ellipses.** With half axes 500 and 5, moving in by 400 is refused, where nothing is left. Half axes 100 and 1 moved by 1,000, or 1000 and 200 by 100,000, are refused as well. About one in 13,000 offsets of random regions with splines is refused for a tight bend. The reason that is given is wrong: "curves 0 and 0 leave (500, 0) so close together that their order is not clear". `parallel` returned nothing because the tolerance cannot be met with the numbers at hand. Before a refusal, a wire that shrinks could be tested for vanishing with its box: if the narrow side of the box is below 2d, nothing is left, whatever the shape. That costs nothing and settles the first example.
- **Distances that close a passage to within 1e-7** are refused as `Tangled` or `Undecided` in about 1 of 1,000 cases.
- **Offsets of tiny ellipses far away.** For half axes of 0.1 mm at 800 m from the origin, 3 of 284 offsets succeed but cannot be extruded, because the ends of the curve meet at an angle.
- Points that crowd within some tolerances are refused in 3 percent of the sketches that were made for that. That is the rule, and it is right.

No ordinary sketch of lines, arcs and circles was refused in 310,000 on a grid, apart from curves that I had made too short.

## Other judges

- **CGAL 5.6,** `Arrangement_2` with exact lines and circles: 3,000 sketches, 270,925 regions. The numbers agree in all but one. There an end that lies on a line in decimal numbers misses it by 1e-16 in binary ones, so CGAL leaves a gap and Heartwood closes it. Heartwood took 0.45 s in all and CGAL 1.96 s.
- **GEOS** on dense polylines: 11,000 sketches with circles, arcs and cubics, with no other number of regions and areas within 1.3e-4.
- **GEOS and Clipper2 for offsets:** 40,000 offsets of regions of sketches. GEOS differs by more than 0.02 in 62 of them, by up to 2.2. An integral over a grid of distances agrees with Heartwood each time, to a few thousandths, which is what the grid can tell. GEOS simplifies its input before it moves it.
- **Clipper2** gives the same areas as Heartwood for the rings of 1,000 and 10,000 lines, up to about 3e-7 of the area.
- **My own fuzzer** with distances and winding numbers from formulas: 290,000 offsets of lines and arcs, which found 1, 4, 5 and 7, and 65,000 of ellipses and splines in the repaired copy. The last had no wrong result. The largest error on a boundary was 1.2e-8 for a tolerance of 1e-8, at the limit of what I can measure.
- Curves side by side were good. A circle and a closed spline through 8 to 200 of its points, an ellipse that differs from a circle by 1e-9 to 1e-3, and a spline with a moved copy or with its own halves all gave the right regions in less than 0.2 s.

OpenCASCADE was not compared again, since the numbers of the builder show what is of interest.

## Speed

Times are for one thread on a machine with four cores, the least of several runs.

**Growth.** Rings, combs, squares in a row, plates with holes and offsets by any distance grow a little faster than the number of lines, up to 32,000 squares in 0.11 s. These grow faster than they have to:

| Case | Times | Factor for twice as many | Why |
|---|---|---|---|
| Lines through one point | 400: 94 ms, 800: 0.9 s, 1,600: 8.9 s | 9 to 10 instead of 4 | `nodes::group` compares every contact with all others in its square, and then all points of a group with each other |
| Circles through one point | 100: 73 ms, 200: 0.84 s, 400: 9.2 s | 11 instead of 4 | the same |

n lines through a point have n²/2 contacts there, each a rounding error away from the others. A repair: sort the contacts within a square by place, or compare a new point only with the first point of each group and with those near the edge of it. The width of a group follows from its box.

**Sharp corners against Clipper2,** in milliseconds:

| Case | Heartwood | Clipper2 | With longer sides |
|---|---|---|---|
| 1,000 lines, 1 out | 1.3 to 1.6 | 0.57 | 1.3 |
| 1,000 lines, 5 out | 1.2 to 1.4 | 1.02 | 1.2 |
| 1,000 lines, 1 in | 0.8 to 0.9 | 1.00 | 0.6 |
| 1,000 lines, 5 in | 1.4 | 1.66 | |
| 10,000 lines, 1 out | 32 to 47 | 25 | 16 |
| 10,000 lines, 1 in | 50 to 53 | 30 | 37 |
| 10,000 lines, 5 in | 48 | 264 | |

The machine was not quiet, so these are good to about a third. Three things would close the gap:

1. **Do not draw a sharp corner as two more lines.** `draw` (offset.rs:392) adds a line from the end of each side to the tip. It lies on the side, is cut from it, and is joined with it at the end. If both sides are lines, the sides can simply end at the tip, as they do at corners that are cut. For 10,000 lines that makes 10,700 lines out of 22,600 and halves the time. The last column has it.
2. **Do not repeat the whole round.** For 10,000 lines there are three rounds. After the first one 256 of 17,000 pieces are in doubt, and yet all boxes, the tree, the nodes and the pieces are made anew. Only the pieces in doubt and what is near them need that. `arrange` takes 60 percent of the time, and most of it is spent twice or three times.
3. A wire is already sorted along itself. Every eight neighbours could share a box without sorting along a curve that fills the plane, which takes about an eighth of the time.

## The interface, as a person who builds a sketcher sees it

What is good: a sketch takes everything, `regions` gives pieces, loose ends, gaps with their places, and all curves that share a piece, with their directions. Regions can be joined. That is more than most libraries give.

What is in the way:

1. **Nobody outside of Rust can see the result.** C and Python get the ends of a piece but not its shape, so an arc cannot be drawn. There is no way at all to read the curves of a profile that `offset` or a boolean made. A sketcher has to show an offset before it extrudes it. `HwPiece` needs the kind and the numbers of `HwCurve2`, and a profile needs a function that lists its segments.
2. **Tags do not come back.** In Rust a segment of a region has the number of its curve, which is right. In C and Python that number is lost, so after an extrusion no face can be traced to the line that made it.
3. **Tags get mixed up.** After `combine`, segment 0 of wire 0 can be from either profile. After a round offset the arc at a corner has the same name as the side before it. `SegmentId` could say from which profile and whether it is a corner.
4. **Errors of an offset name the wrong curve.** The comment on `SketchError` promises the number of a segment of the profile, counted over all wires. `offset_with` gives the place in its own list of moved sides and corner arcs (offset.rs:130), `draw` counts within one wire (offset.rs:313), and `corner` gives the number of the wire (offset.rs:421). A profile with 13 segments was refused because of "curve 23".
5. **Region numbers change with every edit,** since they go from left to right. A program has to remember a region by a point or by its curves. A function that finds the region with most of a given boundary would help, and at least a sentence in the documentation.
6. `Regions.at` in Python gives `None` for a point outside and for one on a curve. In C `HwGap` leaves out which end of the other curve is near, which Rust has.
7. **Missing beside other sketchers:** the offset of open curves and chains, which is the usual "offset" button; an offset for some sides only; trimming to a piece; and a gap between the end of a curve and its own middle, as the note says.
8. The first curve that cannot be used is reported only by `regions`. That is fine, but the others are not reported at all, so a person repairs them one by one.

What the functions promise is what commercial kernels promise for the same step. As far as I know, and I did not look it up, Parasolid and ACIS also move open wires, and offer a third kind of corner where arcs go on as arcs.

## The tests of the branch

They are good at general position and at random overlaps. What they cannot see:

- **Nothing tests which face a group lies in when it matters.** `random_sketches_keep_eulers_formula...` compares sums of areas with the area of all regions joined, and with another order. Both come from maps with the same fault. The cover test has all angles at random, so nothing is level. `holes_and_islands_nest` has no hole at the height of a node of another group.
- **No test compares a piece with the curve that it came from.** That finds findings 2 and 5 at once: a piece has to stay within a few TOL of every curve in `from`.
- `on_a_grid` compares the area of a profile with the area of its region. Both come from the same map.
- `judge` for sharp offsets checks one direction only, so a sharp offset may be too large without notice.

Faults that I put in on purpose, and what the 27 tests of the module said:

| Fault | Noticed |
|---|---|
| `Map::new` does not check Euler's formula | no |
| `choose` accepts faces that are reached with different answers | no |
| `settle` is never called | no |
| A crowded group of points is not refused | no |
| The guard for joined arcs in `outline` is off | no |
| The bound of an offset spline leaves out the part along the curve and is 100 times too small | no |
| The comparison of two splines ignores shift and weights | no |
| `SideBySide` comes after a thousand times as many steps | no |
| A segment is named after the last curve that runs along it, not the first | no |
| Directions count as close below 0.001 instead of 0.1 | by one input from the past |
| Sides of a small region are cut as those of a large one | by one input from the past |
| Rule 9 is left out | by one input from the past |
| Only one round | by the random sketches on a grid |
| Hits where a line grazes a curve are not cancelled | by one test |
| Planes are not compared, a gap is closed to its middle, `forward` is not turned, tiny loops count as outer ones | by one or two tests each |
| A vanishing region is not looked for, the limit of sharp corners is ignored, only a winding number of exactly one counts, areas leave out holes, offsets of splines are off by 3e-8 | by three to six tests each |

Nine of 23 pass. Two of them are the safety nets of the module: nobody would see if they were gone. Each needs an input that it alone stops. The bound for splines is not tested at all, because `judge` allows 2e-7 beyond the tolerance of 1e-8.

## What I would do, in this order

1. Move the point before the line is drawn (finding 1), and order hits by the map (6).
2. Refuse when a piece moves by more than some tolerances, when the path of an offset has a loose piece, and when a profile has a lump without area. These three guards turn findings 2, 3, 4 and 6 into errors, and whatever is still unknown with them.
3. The small repairs for 2, 3, 4 and 5. Each is a few lines.
4. Add tests with everything on a grid and nothing turned, and a test that compares pieces with their curves.
5. Give C and Python the shapes and the names of segments.
6. Sort contacts at one point, draw sharp corners as longer sides, and repeat only what is in doubt.

With the first four this is an 8 or a 9. The ideas behind the module are sound, and most repairs were a few lines, because each question is asked in one place.
