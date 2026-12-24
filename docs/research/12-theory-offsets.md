# The theory of offsets, rounds, shells, drafts and sweeps

Research note 12, December 2026. It says what a round, a shell and a draft are as sets of points, when a strip or a sweep folds, which moments between start and end have to be looked at, and which identities test these operations without another kernel. [Note 05](05-blends-offsets-sweeps.md) describes how to build them.

These operations move faces, and the shape can change on the way: an edge vanishes, a wall turns inside out, a hollow falls apart. Results at the end can look right to every check that compares faces with each other. So a kernel needs conditions that say when an end result can be trusted, and it has to know which of several meanings of "offset" it builds.

A result with a paper beside it comes from that paper, and the list at the end says how much of it was read. "Ours" means worked out for Heartwood. "Not proved" and "a guess" mean what they say.

## Rounds and fills without an algorithm

Let B be a solid and r a radius.

- The **opening** O(B) is the union of all balls of radius r that lie in B. It rounds what is convex.
- The **closing** C(B) is what is left when all open balls of radius r that miss B are taken out of space. It fills what is concave.

[Rossignac and Requicha 1986](https://doi.org/10.1016/0167-8396(86)90017-8) define both as offsets, inwards and then outwards for the opening. They prove O(B) ⊂ B ⊂ C(B), and that the boundary of an offset lies in the union of the offsets of faces, edges and vertices. It is an inclusion only. Pieces of those surfaces have to be cut away, and the theorem does not say which.

Three facts follow at once (ours, surely known). Write O for the opening with radius r.

1. O(O(B)) = O(B). Every ball that made the set is in the set.
2. **The opening does not notice what it takes away itself:** if O(B) ⊂ D ⊂ B, then O(D) = O(B). *Proof.* The opening keeps inclusions, so O(B) = O(O(B)) ⊂ O(D) ⊂ O(B). ∎
3. Openings with two radii, in either order, are the opening with the larger one, because a large ball is a union of small ones.

By fact 3 **there is no global definition of a round with different radii on different edges.** A body with one edge rounded by 1 and another by 3 is not an opening of anything natural. A round is a local operation, and its definition has to name edges.

Opening and closing do not commute. Williams and Rossignac prove O(B) ⊂ O(C(B)) ⊂ C(B) and O(B) ⊂ C(O(B)) ⊂ C(B). So the two orders differ only within C(B) − O(B), which they call the mortar. Rounds and fills of one request can be made in either order where their mortars do not touch. At a vertex with convex and concave edges they do touch, both orders are right, and a kernel should fix one by a rule and say so.

**The local definition.** Take an edge between two faces. The centre of the ball moves along the curve where the two faces, offset by r, meet. At each place the ball touches the faces in two contacts. In the plane square to the edge, let T be the region between the edge and the near arc of the ball. The round of a set of edges takes away T along each convex edge and adds T along each concave one. Where a hole or a groove cuts T into pieces, only the piece at the edge counts.

**Theorem 1, the sandwich (ours).** Let F be the round of any set of convex edges of B by radius r, with both contacts on the trimmed faces everywhere. Let the faces beside each edge be planes, or cylinders and cones about the edge's own axis. Then every ball of radius r in B lies in F, provided that at the place of its centre along each edge the two faces are there as described.

So O(B) ⊂ F ⊂ B wherever the condition holds, whichever edges were chosen.

*Proof.* Suppose a ball in B with centre c has a point p inside some T.

First to the plane. Along a straight edge, project along the edge. In the plane through c square to the edge the ball becomes a disc D of radius r, and the image of p lies in D and in T. Along a round edge, turn p about the axis into the half plane of c. This brings p nearer to c, so it stays in the ball. In both cases D lies in the section of B, and so it does not cross the two sides of T that belong to the boundary of B.

Now in the plane. Let D0 be the rolling disc with centre c0, contacts q1 and q2, and outward normals n1 and n2 there. The interior angle at the edge is θ < π, so the angle between n1 and n2 is π − θ. T lies outside D0, and it lies on the near side of the two tangent lines at q1 and q2, so it is part of a triangle whose inscribed circle is smaller than r. So D does not fit into T. It has a point in T, and it can leave T only through the arc of D0. So D meets D0, and the two circles, being of one size, cross in two points. The part of D outside D0 is connected, contains a point of T, meets no side of T and does not cross the arc. So it lies in T, and the piece of D0's circle within D lies on the arc.

Let w be the direction from c0 to the centre of D. The point of D0's circle in the direction w is the middle of that piece, so w lies strictly between n1 and n2. If w·n1 > 0, the point of D that is farthest in the direction n1 lies beyond the tangent line at q1. It is outside D0, so it is in T, and T is on the near side of that line. So w·n1 ≤ 0, and in the same way w·n2 ≤ 0. Then w makes at least a right angle with both, while the two angles add up to π − θ < π. That cannot be. ∎

The proof uses the tangent lines only to keep T on their near side. This holds as well for a side that is an arc with the material inside it, such as the wall of a boss. For the wall of a hole it does not hold, and there the theorem is **not proved**. Measured in the plane: none of 3,839 random sections broke it, and 2,572 of them had such a wall.

*What fails without the condition.* Put a boss on a plate and round an upright edge of the boss. A ball in the plate can reach a little into the foot of the boss, where the edge no longer has its two faces. The opening keeps a small horn there, and the round cuts it off. At a corner that bends both ways it fails too. Put a block on a plate and fill two of its edges at the plate, which meet at one of its upright edges. The usual construction draws both fills on until they cut each other in a mitre, while the closing lets the ball turn around the upright edge. With right angles the ball that touches the plate and the upright edge has its centre at (r/√2, r/√2, r) from the corner, and the mitre comes as near to it as r √(2√2 − 2) = 0.910 r. So a mitre adds more than the closing. Both are fills by the local definition, and a test with balls has to leave such corners out.

*Corners.* Where three rounds of one radius between plane faces end on a common ball, the round leaves exactly the union of the balls that fit into the corner, so the theorem holds there too. For concave edges replace B by its complement: B ⊂ F ⊂ C(B).

**Corollary, order does not matter for one radius (ours).** Round convex edges one after the other with one radius, each step within Theorem 1. After each step O(B) ⊂ F ⊂ B, so O(F) = O(B) by fact 2. If the process ends in a body that is its own opening, that body is O(B), whatever the order was. *Measured:* 12,813 pairs of bodies, rounded in random order and all at once, were the same.

**The opening is no definition of the round.** A plate of thickness 5 has an empty opening for r > 2.5. Rounding one edge of its top with r = 4 makes sense all the same. The opening is an invariant that every implementation must keep.

**Which radii fit (ours).** The radii for which a ball fits between the two sides of a section form an interval that starts at zero. *Proof.* Let R fit, with centre c0. The two sides up to the contacts, and the two radii from the contacts to c0, enclose a region. On the boundary from the edge over the first contact to c0, the first side is at least as near as the second, and on the other half it is the reverse. So the points with equal distance to both sides contain a connected set from the edge to c0. The distance runs continuously from 0 to R on it and takes every value between. ∎ So halving finds the largest radius of a ball. This says nothing about chamfers, and nothing about further conditions.

**A round is G1 and never G2 (ours).** Across the strip the normal curvature is 1/r everywhere. Equal curvature with the face would need a face with curvature 1/r towards the ball, and there the offset of the face folds, which a regular strip excludes. So the curvature always jumps, by 1/r − k. Three rounds of one radius end on a ball, again with equal tangent planes only. For a vertex with different radii the known ways out are a strip that runs through while the others end on it, or strips that stop short of the vertex and a patch between them.

## When a strip folds

Let the centre run along c(t), with unit tangent T, curvature κ and curvature direction N. A point of the strip is x = c + r n, with a unit vector n square to T between the two contacts. When the centre moves by one unit, x moves forwards along T by the **rate** 1 − κ (x − c)·N, because (x − c)·T = 0 along the way. The strip is regular where the rate is positive, and it folds where it is not.

**Theorem 2 (ours).** The rate is affine in x within the plane square to T. Therefore:

1. At a contact the rate is positive whenever the offset of the face is regular there, which means r k < 1 for the larger principal curvature k towards the ball.
2. Let e\* be the point where the tangents at the two contacts meet. If the rate is positive at both contacts and at e\*, it is positive on the whole arc.
3. Regular contacts alone are not enough.

*Proof.* (1) Let q be the contact and S the shape operator of the face there, so that c = q + r n(q) moves by c′ = (1 − rS) q′. The forward part of q′ is T·(1 − rS)⁻¹T times |c′|, which is positive when 1 − rS is positive definite. (2) An affine function that is positive at three points is positive on their triangle, and the arc lies inside it. (3) If N points into the arc, the worst point is in the middle. The condition there is rκ < 1, while at contacts at an angle β from it the condition is only rκ cos β < 1. ∎

For flat sides e\* is the edge itself, and the third condition says that the edge moves forwards along the path of the centre. The use for a kernel is in (2): a condition on a surface becomes the sign of three functions of t. On a piece where the centre is a polynomial or rational curve these are polynomials, and the smallest Bernstein coefficient decides without samples.

**A bump between two samples (measured).** On the code of 24 December 2026 a ball of radius 5 rolled between a floor and a wall that is flat except for one bump, 0.13 high and 0.8 wide, at 21.3 along a corner of length 40. The trace had stations at 0, 2.5, 5 and so on, and the fit was tested at three places in each piece. All of them lay on the flat part. The strip went straight through the bump, 0.133 off the wall, and reported an error of 6e-15. A face is one polynomial within a knot span, so pieces that end at the knot lines cannot hide a bump much narrower than the span.

**A fold brings a crossing with it (ours).** Offset the curve y = x²/2 + a x⁴ upwards by d, with a < 1/8. Its curvature is 1 + (12a − 3/2) x² to second order, largest at x = 0. For d = 1 + ε the rate 1 − dκ is negative between x = ±√(ε / (3/2 − 12a)). The ends of this interval are two cusps, and the branches beyond them cross on the axis. The parameters between the cusps span about √ε, but the loop is only about ε^(3/2) wide and ε² high. So a search for crossings with a tolerance sees nothing for small ε, while the sign of the rate does.

## Reach, and the largest pipe

The **reach** of a closed set is the largest ρ such that every point nearer than ρ has one nearest point in the set (Federer 1959). For a closed smooth surface without border the reach comes about in one of two ways ([Aamari and others 2019](https://arxiv.org/abs/1705.04565), theorem 3.4). Either there is a bottleneck, two points 2ρ apart whose midpoint has both as nearest points, or there is a point with curvature 1/ρ. Below the reach an offset surface has a continuous normal with bounded slope, and it is the level set of the distance ([Sánchez-Reyes 2022](https://doi.org/10.3934/math.2022435), theorem 1 and corollary 1).

A path has ends, so a pipe has more cases. [Maekawa, Patrikalakis, Sakkalis and Yu](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node239.html) give four critical radii: the least radius of curvature, and those between two ends, between two inner points, and between an end and an inner point.

**All four are one formula (ours).** Let P(s) be the plane square to the path at s. The largest radius of a pipe that does not cross itself is

    r* = inf over s ≠ t of the least value of max(|x − c(s)|, |x − c(t)|) over x in P(s) ∩ P(t).

*Proof.* The pipe crosses itself exactly when two of its flat discs meet. The discs of radius r at s and t meet exactly when some point of both planes is within r of both centres. As t tends to s, the line P(s) ∩ P(t) tends to the axis of curvature and the value to 1/κ, so bends are included. ∎

*Measured:* of 32 round pipes, 9 were limited by a bend, 15 by another strand and 8 by an end. At 0.97 r\* all were made, with the right volume to 1e-9, and at 1.001 r\* all were refused. At 0.999 r\* two were refused as well, both limited by another strand. The reason for these two was not found.

## Shells: two meanings of an offset

The **true** inward offset is the set of points of B with distance at least d to the outside. The **sharp** one moves each face by d and lets neighbours meet again. At convex edges they agree. At a concave edge the true one has a round of radius d about the edge. The sharp one has a corner at distance d / sin(θ/2) from it, where θ is the angle of the empty space at the edge.

**Theorem 3 (ours).** Up to the first change of its topology, the sharp hollow lies in the true hollow. So **a sharp shell is never thinner than asked**, and it is thicker behind concave edges, by up to the factor 1/sin(θ/2).

*Proof.* Let x be a point of B at distance δ < d from the outside, and move the sharp boundary by s, from 0 to d. As long as x is inside, let ρ(s) be its distance to the moved boundary and q the nearest point there. Then x − q = Σ αᵢ nᵢ with αᵢ ≥ 0, over the inner unit normals nᵢ of the faces that meet at q. The point q moves with a velocity v that has v·nᵢ = 1 for each of these faces. So ρ falls at a rate of at least (x − q)·v / |x − q| = Σ αᵢ / |Σ αᵢ nᵢ| ≥ 1. The boundary therefore passes x at a time of at most δ. By Theorem 4 below, x never gets back inside. ∎

**They fall apart at different times.** Take a plate with a V-shaped groove of 60° in its top, and a web of thickness 3 below the tip of the groove. In the true hollow the web is used up at d = 1.5. In the sharp one the corner goes down at the rate 1/sin 30° = 2 while the bottom comes up at the rate 1, so it falls apart at d = 1. A shell of thickness 1.2 has one hollow by the first meaning and two by the second. Both are fair, and a kernel has to say which one it means. Heartwood builds the sharp one.

**When the true offset changes.** The distance to the outside has a critical point where a point lies in the convex hull of its nearest points. Between two critical values the offsets have the same topology (Grove 1993, read as lemma 3.1 of [Chazal and Oudot](https://arxiv.org/abs/0712.2638)). For generic smooth surfaces there are finitely many critical points, and the nearest points of each form a simplex, so there are at most four in space ([theorem 1.1 of arXiv 2312.13147](https://arxiv.org/abs/2312.13147)). For a body with simple faces this gives a finite list of candidates: sets of two to four faces, edges or vertices whose offsets touch with normals that balance.

**When the sharp offset changes.** The arrangement of the moved surfaces changes its type only when four of them pass through one point, when the curve of two is tangent to a third, or when two are tangent (standard, by transversality). With planes only the first is left.

**The result after such an event is not always unique.** For bodies with plane faces [Aurenhammer and Walzl 2016](https://doi.org/10.1007/s00454-016-9811-5) show that a valid offset surface always exists (theorem 3.3). The smallest ambiguous case is a vertex of degree 4 whose edges are convex and concave in turn. A generic event has at most two answers, and as many when it is played backwards (lemma 6.3). [Barequet and others 2008](https://arxiv.org/abs/0805.0022) resolve the ambiguity by another rule and can get another valid surface. So **moving out and back in is not the identity across an ambiguous event**, even in a perfect program. *Measured:* 577 of 2,815 such pairs gave another body. An edge had been lost on the way in each of those that were looked at.

**A face can come back (ours).** In a true offset a face that has vanished never returns: if a point at distance d′ has its nearest point on the face, so has every point of the segment between them. In a sharp offset it can return, as the next section shows.

## Which moments on the way have to be looked at

**Theorem 4, winding on the way (ours).** Let a closed oriented surface start as the boundary of a solid. Let it move so that every face goes to its inner side and no face turns over. Then the winding number about a fixed point never rises. If the surface bounds a solid at the end, no two parts of it crossed on the way.

*Proof.* The winding number about x changes only when a face passes x. The face goes to its inner side, so x comes from its inner side to its outer side, and the number falls by one. It starts as 0 or 1, so it is never above 1. Where two parts cross, the four sectors around the crossing have the numbers k, k + 1, k + 2 and k + 1. As k + 2 ≤ 1, there is an open set with a number of −1 or less, and its points keep such a number to the end. The boundary of a solid has no such points. ∎

With all signs turned this holds for a move outwards, and it holds in the plane. **It fails for mixed moves:** slide a boss through a rib to its other side, and start and end are both fine. It also needs that no face turns over, so edges that vanish have to be looked for on their own.

**Corners as tracks (ours).** In a section, let a line move by d as n·x = k + d, and a circle as |x − c| = R + s d with s = ±1. Put w = |x|² − d². Then the circle is the equation w − 2c·x − 2sR d = R² − |c|², which is linear in x, d and w. Lines are linear already.

**Theorem 5.** Three such tracks pass through one point at no more than two values of d, and at no more than one if all three are lines. The exception is three tracks whose equations depend on each other, such as three circles about one centre.

*Proof.* Three independent linear equations in the four unknowns x, y, d and w leave a line, and w = x² + y² − d² is one quadratic equation on it. With three lines w does not occur, and three equations fix x, y and d. ∎

A segment between two corners loses its length when both corners fall together. Then its own track and those of its two neighbours pass through one point. So **a segment vanishes at no more than two moments, and they are the roots of one quadratic.** *Measured:* for 31,874 meetings of tracks with at least one circle the closed form found every one, at most 1e-13 away, in 0.1 to 0.3 µs.

**Theorem 6 (ours).** A corner that exists at two values of d exists at every value between.

*Proof.* For a line and a circle, the square of half the chord is (R + s d)² − (e ± d)², where e is the distance of the centre from the line. The squares of d cancel, so it is linear in d, and so is R + s d. For two circles with centres l apart, let P be the sum of the two radii and Q their difference. The circles meet when P ≥ l and |Q| ≤ l. Of P and Q one does not depend on d and the other is linear in it. In both cases the condition holds on an interval. ∎

**A length can dip (ours).** Between two lines a length is linear in d, so the end tells everything. A line between two arcs has the length C ± √(a₁ + b₁d) ± √(a₂ + b₂d). With both signs negative this is convex, so it can be positive at the start and at the end and negative between. Example: arcs of radius 66.528 (outer) and 89.035 (inner), with centres 53.305 and 74.247 above the line. While the wall moves by 57.878, the line has the lengths 64.415, 46.917, 34.194, 24.090, 15.811, 9.022, 3.663, 0.031 and 0.020 at nine equal stops, and −0.787 at 54.85.

Together these give a **certificate for the whole way** out of three cheap things. Each segment is looked at in at most two places, contacts are tested once at the end, and no stops are needed between.

In space the same count works for planes and balls, because a ball is linear in x, y, z, d and w. Four of them pass through one point at no more than two values of d. For cylinders and cones about one direction, the usual walls, the plane case applies. For the rest it is a system of low degree, and no bound is claimed here.

**A draft holds all moments at once.** A drafted wall over a line is a plane, and over an arc a cone. Its section at the height h is the profile moved by h tan α. So a drafted extrusion is the stack of all sections between 0 and the full move, and what happens between is part of the body. A segment that vanishes for a while leaves a wall that is turned inside out for a while. *Measured:* with the profile above, a draft of atan 0.5 and a height of 115.756, the kernel returned a body in which the two long edges of one wall cross twice, and `check` and the audit both passed it. Of 4,345 segments that kept a length at all nine stops, 25 vanished between them, and the closed form found exactly these 25.

## Sweeps

Let a flat profile move along a path, always square to it. The point x of the profile goes forwards at the rate 1 − κ (x − c)·N, as before.

- **The local condition** is κ · h(N) < 1 everywhere, where h is the support function of the profile, that is, how far it reaches in the direction N. It is exact. Twist does not matter, because it moves points within the plane.
- **The global condition** is that no two sections meet, and there is no local test for it. For round profiles the number r\* answers it.
- **Neighbours need no test (ours).** A bend by at most half a turn lies on one side of the plane at its start, because each of its sections lies in a half plane that begins at the axis. So two pieces that share such a plane do not meet.

**Frames.** A frame that does not turn about the path obeys x′ = −(x·T′) T. The method of double reflection follows it with a global error of fourth order in the step, and it is exact on plane and spherical curves ([Wang, Jüttler, Zheng and Liu 2008](https://doi.org/10.1145/1330511.1330513)). Around a closed path the frame comes back turned by the area that T encloses on the unit sphere (classical). Spreading the missing angle evenly over the length gives the least total squared turning speed (the same paper).

**No volume can see a wrong frame (ours).** A frame that is off by an angle ε moves a point at distance ρ from the path by ρε. The volume is area times length for any turning, so it does not change. Only the place of a corner at the end shows the error. *Measured:* on 9,919 bars along curves on a ball, where the exact angle is known, the last corners were off by at most 3.2e-13.

## Volumes and identities that need no other kernel

**Steiner's formula.** Below the reach the volume of the offset by d is a polynomial of degree 3 in d (Federer 1959, second hand). For a body with a continuous normal, with area A, integral M of the mean curvature, and boundary surfaces of genus gᵢ,

    V(d) = V + A d + M d² + (4π/3) Σ (1 − gᵢ) d³.

**Four volumes give the genus (ours).** For equal steps h,

    V(3h) − 3 V(2h) + 3 V(h) − V(0) = 8π h³ Σ (1 − gᵢ).

*Proof.* The third difference of d³ is 6h³, and those of lower powers vanish. ∎ Checked: a ball gives 1, a ring 0, and a hollow ball 2.

**A block with all edges rounded.** For sides a, b, c and a′ = a − 2r and so on,

    V = a′b′c′ + 2 (a′b′ + b′c′ + c′a′) r + π (a′ + b′ + c′) r² + (4π/3) r³.

For 20 × 14 × 9 and r = 2 this is 2383.067810683, and for r = 4.4 it is 1919.474385445.

**Drafted profiles (classical).** A profile of lines and arcs with area A, length P and corner turns φᵢ has, after a move inwards by d, the area A − P d + (Σ tan(φᵢ/2) + ½ Σ turns of the arcs) d², as long as no segment vanishes. Integrated over the height this gives the volume.

| Identity | It holds when | It sees | It is blind to |
|---|---|---|---|
| O(B) ⊂ F ⊂ B, with random balls | the edges are convex and the ball's centre is beside the edge | a strip that cuts too deep or on the wrong side | a strip that cuts too little |
| One radius in any order | every step is within Theorem 1 | patches at corners | errors that both orders share |
| Steiner's cubic and its third difference | all edges are rounded and d is below the reach | offsets, area, volume and genus | place in space |
| Rounding by r, then offsetting by −r, is offsetting by −r | a ball of radius r fits everywhere | rounds against offsets | errors of the offset |
| Offset by a and then b is offset by a + b | there is no ambiguous event | the order of events | errors that depend on the sum alone |
| Out and back is the identity | there is no event | the placement of edges | errors that undo themselves |
| V′(d) = A(d) for a sharp offset | faces keep their neighbours | volume against area | **an edge turned inside out**, because both sides continue with signs |
| V = area × length | the centroid is on the path and nothing crosses | the walls and the length of a sweep | the frame |
| A pipe exists exactly for r < r\* | the profile is round | both conditions on sweeps | |
| A lower drafted body exists whenever a higher one does | always | dips | errors that every height shares |
| For one edge, no size above a named limit works, and a larger size never takes less | for balls by the interval above. For chamfers it is a wish, and it found two faults | wrong ends of a strip | faults that grow steadily with the size |

## What the kernel builds on it

The modules `blend` and `direct` were on branches when this was written.

| Part | Rule it has to keep | Because of |
|---|---|---|
| `shrunk` in `sweep/extrude.rs` | Between start and end, each segment with an arc among itself and its neighbours is looked at in the two moments of the closed form, and nowhere else. | Theorems 5 and 6, a length can dip |
| The test for contact at the end of a draft or an offset | One test at the end is enough when all faces move to one side and none turns over. The comment says that this is a theorem. | Theorem 4 |
| `settle` in `direct/events.rs` | An edge that vanishes and comes back is an event too. One step over the whole way and two steps give the same body. | Theorem 5. With the profile above, the wall was gone at a move of 54.87 and back at 57.88. |
| `stays_on_side` in `direct/events.rs` | The side of an edge comes from the zeros of its distance to the surface, at most two for a line and four for a circle on a quadric. It does not come from samples. | bounds and signs, not samples |
| `verify` in `direct/verify.rs` | For edits that move some faces out and some in, it judges the result and not the way there. The comment says so. | Theorem 4 fails for mixed moves |
| `next_edge`, `is_saddle` in `direct/heal.rs` | At a vertex of degree 4 with alternating edges, a move to one side takes the extreme answer of that side, and a mixed move without a clear choice is refused. | not unique after an event |
| `offset_body`, `shell` | The text says that the offset is sharp, that a wall is never thinner than asked and may be thicker behind concave edges, and that out and back is the identity only when no edge vanished. | Theorem 3, ambiguous events |
| `check`, and the audit | No two edges of one face cross. | Condition 2 in [note 08](08-theory-solids.md). The drafted body above passed both. |
| `margins`, `clearance`, `room`, `steps`, `fit` in `blend/rolling.rs` | The strip is proved regular on whole pieces, by the signs of three functions. A piece never reaches across a knot line of a face. | Theorem 2, a bump between samples |
| `largest` in `blend/strip.rs` | Halving names the largest radius of a ball. For chamfers the largest size comes from the events themselves. | which radii fit |
| `step_over` in `blend/strip.rs` | A strip that is wider than its wall ends where its line crosses the face behind. The line crosses a round face twice, once into the body and once out of it. The direction decides which one is meant, and not which one is nearer. | The contact must lie on the trimmed face. A chamfer of 4.5 on a bar with a hole took 51.436 where 24.255 is right. |
| `walk` in `blend/strip.rs` | A setback on a round face is shorter than once around the face. | A setback of 9.5 on a hole of radius 1.5 started again at the edge. |
| `blend` | Rounds of one radius give one body in any order. With several radii the largest goes first. The text says that rounds are G1. | the corollary, fact 3 |
| `forwards` in `sweep/motion.rs` | The local condition is decided on whole pieces from the support function. This is kept, and it is the model for the rolling ball. | κ · h(N) < 1 |
| `piece`, `around` in the sweeps | The tolerance covers each piece of the motion. The error of the frame's angle adds up on top, and a test compares the last section with an exact one. | no volume sees the frame |

## Patents

Offsets, shells and drafts here never go through a mesh. [Decision 11](../plan.md#decisions) names US patent 12,645,851 as the reason. The number was checked against the [copy of the US patent office](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12645851) on 24 December 2026. It is "Modelling method and system", granted to Siemens Industry Software on 2 June 2026 and filed on 7 September 2015, with 888 days of adjustment. [Google Patents](https://patents.google.com/patent/US12645851B2/en) lists it as active and expects it to end on 11 February 2038. It has one independent claim. That claim needs an object with both mesh regions and classical regions, an offset, shell or thickening applied to the mesh data without converting it, and a standalone copy stored outside the kernel. This is a reading by engineers and no legal advice.

## Ideas beyond the literature

**Drafts as a test of offsets.** A drafted extrusion holds all offsets from 0 to its full move, stacked by height. So its section at the height h must be the profile offset by h tan α. That compares the draft, the offset and the plane section with each other, and they share almost no code. *To refute it:* run 1,000 random profiles with arcs at three heights each. If the differences come only from tolerances at grazing arcs, the test finds nothing.

**The largest thickness by halving.** By Theorem 4 the end alone decides whether a move to one side was clean. So the largest shell, or the largest offset without a change of topology, could be found by halving on the question "does the end pass, with all faces and edges still there". The words after the comma matter. In 49 of 3,125 random offsets a smaller move was refused and a larger one was right, because a pocket closed and its void vanished later. *To refute it:* compare with the first event on 1,000 parts. One part that passes with all its edges above a refusal ends the idea.

**The genus inside the audit.** The third difference gives a whole number for every body without sharp edges, and it ties the surface, its curvature, the volume and the topology together. *To refute it:* run it on bars around knotted closed paths, where it must vanish. The noise of the volume, about 1e-13 of V, has to stay below 8πh³, so h must be above about 1e-4 of the size. If the reach of real parts is smaller, the test is of no use.

**Three signs for more kinds of strips.** The argument of Theorem 2 needs only that the rate is affine in the section plane. A ball of variable radius may need four signs. This is a guess. *To refute it:* write down the rate for a radius r(t), and see whether it is still affine.

**Horns as a definition of the end of a round.** Where an edge runs into a wall, the opening keeps a horn that every kernel cuts off. "The opening, minus what the strip cut off at its ends" could define the end of a round without naming a construction. *To refute it:* compare the ends of rounds with the opening for a boss on a plate at several angles. If the difference is not always within one ball of the vertex, the definition fails.

## Sources

Read in full or in the parts named:

- J. Rossignac, A. Requicha, ["Offsetting operations in solid modelling"](https://doi.org/10.1016/0167-8396(86)90017-8), Computer Aided Geometric Design 3, 1986, in full in the [open copy](https://faculty.cc.gatech.edu/~jarek/papers/Offsets.pdf)
- J. Williams, J. Rossignac, ["Mason: morphological simplification"](https://doi.org/10.1016/j.gmod.2004.10.001), Graphical Models 67, 2005, theorems 1 to 3
- E. Aamari, J. Kim, F. Chazal, B. Michel, A. Rinaldo, L. Wasserman, ["Estimating the reach of a manifold"](https://arxiv.org/abs/1705.04565), Electronic Journal of Statistics 13, 2019, sections 2 to 4
- J. Sánchez-Reyes, ["On the reach and the smoothness class of pipes and offsets: a survey"](https://doi.org/10.3934/math.2022435), AIMS Mathematics 7(5), 2022
- N. Patrikalakis, T. Maekawa, W. Cho, [Shape interrogation for computer aided design and manufacturing](https://web.mit.edu/hyperbook/Patrikalakis-Maekawa-Cho/node239.html), the sections on pipes. They report Maekawa, Patrikalakis, Sakkalis and Yu, "Analysis and applications of pipe surfaces", 1998.
- F. Aurenhammer, G. Walzl, ["Straight skeletons and mitered offsets of nonconvex polytopes"](https://doi.org/10.1007/s00454-016-9811-5), Discrete and Computational Geometry 56, 2016, read in the [open copy](https://pmc.ncbi.nlm.nih.gov/articles/PMC7175731/)
- G. Barequet, D. Eppstein, M. Goodrich, A. Vaxman, ["Straight skeletons of three-dimensional polyhedra"](https://arxiv.org/abs/0805.0022), 2008
- F. Chazal, S. Oudot, ["Towards persistence-based reconstruction in Euclidean spaces"](https://arxiv.org/abs/0712.2638), 2007, for the lemma of Grove
- ["Critical points of the distance function to a generic submanifold"](https://arxiv.org/abs/2312.13147), 2023, theorem 1.1 and its conditions
- W. Wang, B. Jüttler, D. Zheng, Y. Liu, ["Computation of rotation minimizing frames"](https://doi.org/10.1145/1330511.1330513), Transactions on Graphics 27(1), 2008, read as a preprint
- B. Adsul, J. Machchhar, M. Sohoni, ["Local and global analysis of parametric solid sweeps"](https://arxiv.org/abs/1305.7351), 2013, in part. It treats sweeps of a whole solid, which Heartwood does not have.

Quoted through others: H. Federer, "Curvature measures", 1959, through Aamari and others and through Sánchez-Reyes. K. Grove, "Critical point theory for distance functions", 1993, through Chazal and Oudot.

Only the abstract was read, and nothing here rests on it: F. Chazal, A. Lieutier, "Stability and homotopy of a subset of the medial axis", 2004. T. Várady, A. Rockwood, "Geometric construction for setback vertex blending", 1997. G. Lukács, "Differential geometry of G1 variable radius rolling ball blend surfaces", 1998.
