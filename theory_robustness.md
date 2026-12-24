# What can be guaranteed when geometry is rounded and compared with a tolerance

Area `robustness`. Measured on the frozen copy 564cf1c and on the live sources of a18b09d. Lengths are in millimetres. Marks: a paper is named where I use it; "mine" is my own working; "I suspect" is a guess.

**In short.** A valid boundary can be guaranteed and is. The right solid can be guaranteed too, up to a stated distance, if the features of the two bodies leave a gap around the tolerance and faces do not meet at tiny angles. The kernel does not check either condition, and three lines break the guarantee even where they hold. The two worst faults return wrong solids without an error, on the first step, with faces along the axes:

- a plug that is flush within 2e-9 to 1e-7 mm is not joined, not cut and not intersected (M1);
- a small pad with a tilt of 1e-10 rad or more, joined in the order `pad + plate`, tilts the whole plate, and later cuts at its far side do nothing (M5).

Four small changes remove both. With them all 2,345 random cases that meet the theorem's conditions come out right, where 190 were refused before. I have not run the project's own tests on the changed copy.

Probes beside this report: `theory_robustness_live.rs` (builds the kernel from a copy, with switches), `theory_robustness_probe.rs`, `theory_robustness_more.rs`, `theory_robustness_fixes.diff`, and short scripts `theory_robustness_{plug,turned,round,walk,lever,lever2,drift,stack,slope,places}.py`.

## 1. What the theory says

Three questions are easy to mix up, and most disagreement in this field comes from mixing them.

- **Valid.** Is the result the boundary of some solid?
- **Close.** Is that solid near the exact answer, and measured how?
- **Meant.** Did the program treat two things as one, or as two, the way the user would?

The first two can be proved under conditions. The third can only be reported, because it is a choice.

### 1.1 Words

τ is the tolerance, 1e-7 mm on the first step of our ladder. η is the rounding error in one measured distance. For a part of 100 mm η is about 5e-14 mm, and at 10 km it is about 4e-9 mm (`geom/section.rs:452` uses 4e-16 · (25 + |p|)). θ is the angle at which two faces cross.

A **representation** is what the program stores. A **model** is an exact solid with the same faces, edges and vertices and with nearly the same numbers. This is the pair of words of Hoffmann, Hopcroft and Karasick. A step is **backward stable** if its result is the exact result for inputs that were moved a little. Its **forward error** is how far the result is from the exact result for the inputs as given.

"Close" needs a measure, and the usual one does not work for us. Hoffmann and Stewart ("Accuracy and semantics in shape-interrogation applications", 2005, read in full) use the larger of the Hausdorff distance of the solids and that of their boundaries. Take a plate, and subtract a copy that is 5e-8 mm thinner. The exact answer is a film of 100 × 100 × 5e-8 mm. Ours is empty, which is what the user wants. The Hausdorff distance between a film and nothing is infinite, yet the volume that differs is 5e-4 mm³. So the statement I prove below is about points: *every point farther than ε from both input boundaries is classified correctly*. It bounds the volume of the difference by about 2ε times the area of the two inputs, and it allows films to come and go.

### 1.2 "Closer than τ" is not an equivalence

Three points at 0, 0.9τ and 1.8τ: the first equals the second, the second equals the third, the first does not equal the third. Every kernel has to live with this. Hoffmann, Hopcroft and Karasick wrote it down for solids in 1987 to 1989 ("Towards implementing robust geometric computations", Purdue CSD-TR-729, and "Robust set operations on polyhedral solids", CSD-TR-723, both read in full). They call vertex coincidence "neither symmetric nor transitive".

The condition under which the problem goes away is short, and I did not find it stated with rounding included.

**Lemma 1, the gap (my wording and proof).** Take a finite set of points and measure each distance with an error of at most η, where η < τ. If no true distance lies in (τ − η, 2τ], then "measured distance at most τ" is an equivalence, and it is the same relation whichever way each distance was computed.

*Proof.* A measured distance of at most τ means a true one of at most τ + η. That is less than 2τ, so by the assumption it is at most τ − η. A measured distance above τ means a true one above τ − η, so above 2τ. The answer therefore depends on the true distance only. If a and b are together and b and c are together, a and c are at most 2τ − 2η apart, so they are not above 2τ, so they are together. ∎

The factor 2 cannot be lowered: take 0, τ, 2τ. With the gap, a cluster of any size has a diameter of at most τ. Without it, a chain of m points has a diameter of up to (m − 1)τ, and that is what `make_nodes` builds, because it joins an event to a cluster when *any* member is near.

### 1.3 A distance to a surface is not a distance to a curve

**Lemma 2 (Segal's formula, proof mine).** Two planes cross at the angle θ. A point is at the signed distances a and b from them. Its distance from their common line is √(a² + b² − 2ab cos θ) / sin θ, so at most (|a| + |b|) / sin θ.

*Proof.* Work in the plane square to the line, with the two unit normals m and n. We need the vector p with p·m = a and p·n = b. The matrix of products of m and n is G = [[1, cos θ], [cos θ, 1]] with determinant sin² θ, and |p|² = (a, b) G⁻¹ (a, b)ᵀ. Writing that out gives the formula. ∎

Segal has the same expression for the tolerance of a line ("Using tolerances to guarantee valid polyhedral modeling results", SIGGRAPH 1990, read in full).

For curved surfaces the lemma holds with another constant as long as the angle is not too small for the curvature. My estimate, from the theorem of Newton and Kantorovich: if both surfaces have curvature at most κ and √(a² + b²) · κ ≤ sin² θ / 6, there is a point of the common curve within 3 √(a² + b²) / sin θ. Below that angle the curve can be missing altogether. For κ = 0.1 per mm and a = b = τ the limit is θ ≈ 3e-4.

**Two planes that agree here may disagree there.** Suppose two planes are at most τ apart on a disk of radius r. At the distance L ≥ r from its centre they can be τ · L / r apart, and no more. *Proof.* The difference is an affine function a + b · x. On the disk |a| + |b| r ≤ τ, so at L it is at most |a| + |b| L ≤ τ L / r. ∎ A pad of 2 mm on a plate of 1 m gives a factor of about 1,000. Papers with one tolerance per feature do not mention this lever. It is the cause of M5.

**At a tangency the error is a square root.** Move a plane by e towards a cylinder of radius R that it touches. The contact line becomes a pair of lines √(2Re) apart from it. For R = 10 mm and e = 1e-7 mm that is 1.4e-3 mm, or 14,000 tolerances. No fixed multiple of τ covers it. The code has to treat such a contact as its own case, and it does (`intersect/surfaces.rs` returns touching curves apart from crossing ones).

**Worked example.** A block with its top at z = 10 is joined to a block whose top is at 10 + d. The faces merge and one surface is kept, say z = 10. Some corners are still at 10 + d. Now cut with a plane that meets the top at the angle θ, close to such a corner. The corner is d from the kept surface, 0 from the cutting plane if the plane passes through it, and so d / sin θ from the curve in which the two meet. For d = 5e-8 and θ = 1e-3 that is 5e-5 mm, which is 500 tolerances, although every number is within half a tolerance of its surface. `cut_section` looks for corners within `node.tol + 2 tol` of the curve. The largest value that can have is 22 · tol, because `edge_face` caps the factor 1/sin θ at 20. So the corner is not found, the curve has no end, and the operation is refused. The measured limit agrees, see M4.

### 1.4 What has been proved about whole operations

**Two polygons, one operation, minimum features.** Hoffmann, Hopcroft and Karasick prove correctness for the intersection of two simple polygons (Theorem 1 of CSD-TR-729). Conditions: angles in (α, π − α), and all vertices and edges of one polygon more than 3ε apart, where ε depends on the condition number at α. "Correct" means that exact models of both inputs and of the output exist near the stored ones. Three limits are stated openly in the paper and often forgotten when it is cited.

- The result need not satisfy the condition again, so nothing follows for a chain.
- For three polygons, keeping the models consistent needs Pascal's theorem, and for general planar arrangements it needs all theorems of projective geometry about points on lines. No local test can supply them.
- For solids they write that they were unable to prove correctness.

**Tolerances that grow.** Segal keeps a tolerance per vertex, edge and face. Two things meet if their tolerance regions overlap, and then a larger region has to contain both. If a region grows until it reaches a neighbour, the operation goes back and merges. He proves that the result is always consistent, and the proof is honest about its price: the process ends because things only ever merge. In one of his runs a model collapsed to a single vertex after 11 operations. So "always returns a valid body" can be met by a useless body.

**Parasolid.** Jackson ("Boundary representation modelling with local tolerances", 1995, read in full) describes tolerant edges as tubes. The conditions are quoted in section 1.9. He calls them conditions for a sensible model and claims no theorem.

**ε-solids.** Qi and Shapiro ("ε-topological formulation of tolerant solid modeling", 2006, read as the preprint of 2004) give the only definition of a valid body with gaps that comes with theorems. With i_ε for the points deeper than ε and k_ε for the points within ε, a set X is ε-regular if i_ε k₀ X ⊆ X ⊆ k_ε i₀ X. Being ε-regular for one ε implies it for every larger ε. A body is safe to compute with if ε ≥ δ ≥ λ: the size of gap it may have, the precision of the point tests, and the accuracy of the data, in that order. They also show that merging vertices to repair a body can destroy one that was fine, and that the operation "take the ε-neighbourhood" is not idempotent, so tolerances add up along a chain.

**Homotopy.** Shapiro ("Homotopy conditions for tolerant geometric queries", 2006) shows that tolerance zones give the right shape if all zones and all their non-empty intersections are contractible and the zones overlap exactly where the body says that its parts meet. He states that the conditions of Segal and of Jackson are heuristics, and that neither is necessary.

**Contradictions need redundancy.** Zhu and Brüderlin (Utah UUCS-93-018, 1993; the earlier report UUCS-92-030 with Fang is the source of the CAD paper) say it best: a program can only contradict itself where one decision follows from others and is computed anyway. Their remedy for coincident surfaces is to replace one by the other everywhere, at once, before anything else is measured. Their first figure has two surfaces that count as equal and an edge that is found to lie on one and not on the other. That is our worst fault, M1, with corners in place of the edge.

**Answers that carry their own ε.** Guibas, Salesin and Stolfi ("Epsilon geometry", 1989, read in full) turn the question round. A predicate does not get a tolerance. It returns how far the input would have to move to make it true, and how far to make it false. The algorithm then reports its own warranty. Their complete results are for predicates and for convex hulls of points in the plane, not for solids.

**Consistent and wrong.** Sugihara, Iri, Inagaki and Imai ("Topology-oriented implementation", 2000) build only combinatorial structures that some input could have, whatever the numbers say. The result never crashes and is consistent, and there is no bound on how wrong it is. This is the opposite of the exact approach, and the difference matters below, because `sew` is topology-oriented and gives exactly that guarantee and no more.

**Rounding exact answers back.** After an exact boolean the coordinates are long, and they have to be rounded without making the body cross itself. Fortune ("Vertex-rounding a three-dimensional polyhedral subdivision", 1998) does it within 3/2 grid units with up to O(n⁴) vertices. Devillers, Lazard and Lenhart ("3D snap rounding", 2018) also move points by at most 3/2 units, with a bound of O(n¹⁵) in the worst case and O(n⁵) under mild assumptions. They cite the result that deciding whether a rounding without a change of topology exists is NP-hard already for polygons in the plane. All of this is for flat faces.

**Moving the input on purpose.** Halperin and Shelton (MIT AIM-1618, 1997) move spheres so that all near-degenerate cases exceed the precision, in expected linear time. Mehlhorn, Osbild and Sagraloff turn this into a method with a success probability of at least 1/2 per round (their Theorem 1). Both destroy intended contacts. For a kernel whose users place a boss exactly on a plate, that is not acceptable.

**Where the papers disagree.** Hoffmann ("Robustness in geometric computations", 2001) reports an emerging agreement that exact computation is the way, and in the same paper that it is not practical in many situations. Hoffmann and Stewart later say that exact arithmetic on uncertain data yields very thin sets that are entirely spurious. I side with the second, for the reason in section 1.8.

Papers of which I could read only the abstract, and use only for what it says: Milenkovic 1988 (two methods, one that moves the data until all tests are safe and one that picks a structure for which nearby exact data exist); Hu, Patrikalakis and Ye 1996; Andersson, Dorney, Peters and Stewart 1995 (a sufficient condition, by a limit on how far vertices move, for a polyhedron to keep its form); Edelsbrunner and Mücke 1990 (a symbolic perturbation, so every tie is broken and no contact survives). Of Seidel 1998 I read the first page. I did not get Karasick's thesis (a scan without text; I know it through CSD-TR-723), Yap 1997 (I read his handbook chapter instead), MAPC and Higham.

### 1.5 Theorem A: what sewing guarantees

**Theorem A (mine).** If `attempt` returns `Ok`, then every new or changed edge is used exactly twice, once in each direction, and the new loops close. So the boundary of the result has no free edge, provided the inputs had none.

*Why.* `sew.rs:81` keeps a piece only if its uses balance and returns `Open` otherwise. `trace` returns a loop only if it comes back to its start. Untouched edges have both neighbours kept or both lost, because `label` links them.

*What it does not say.* That edges lie on their faces beyond 4τ. That faces do not cross. That the solid is the right one. It is Sugihara's kind of guarantee.

### 1.6 Theorem B: right under a gap

**Theorem B (mine, for flat faces; a proof sketch).** Let K = 100 / sin θ. Assume:

1. Between the inputs: every vertex, edge and face of one body is either within τ/K of a feature of the other, or at least Kτ from it. Two faces of A and B either lie within τ/K of each other over the whole of their common box, or cross at an angle of at least θ, or stay Kτ apart.
2. Within each input: vertices, and edges and faces that do not touch, are at least Kτ apart, and faces meet at angles that differ from 0 and π by at least θ.
3. The rounding η of any compared distance is at most τ/K.
4. Every comparison in the pipeline asks about the distance of features with a band of between τ and 80τ, widened by 1/sin θ where a point is compared with a curve.

Then the first step succeeds, all places that ask the same question get the same answer, and every point farther than ε = 100 τ / sin θ from both input boundaries is in the result exactly when the operation says so.

*Proof sketch.* Each compared number is a distance of features, or follows from one by at most two uses of Lemma 2. Under 1 to 3 it is below the smallest band or above the largest one, whichever arithmetic computed it. So each answer is a function of the exact configuration with every "within τ/K" read as "together". By Lemma 1 "together" is an equivalence. The rules in `split`, `label` and `sew` are then applied to one consistent configuration, and no rule finds a contradiction. The labels are right on each fragment because they are right at one place on its rim or at one point inside. A point beyond ε from both boundaries can be joined, without crossing a fragment, to a point next to a fragment, and its membership is the one of that side. ∎

Four remarks.

- **The theorem does not produce a nearby model.** It does not claim that the result is exact for some nearby inputs. For blocks in general position that is easy. For parts whose planes are forced through common points it is false in general, by the Pascal argument above. The claim about points far from the boundary does not need a model, and it is what a user needs.
- **The inputs are not checked.** Nothing measures K. The kernel cannot say whether it was inside the theorem.
- **Assumption 4 fails in the code at two lines.** `topo/chart.rs:870` compares with 1e-9 and not with τ. `boolean/arrange.rs:934` is not widened by 1/sin θ. Both failures are easy to show (M1, M4). The conclusion about ε fails at a third place: `sew.rs:162` lets the surface of a small face replace that of a large one, and the error is multiplied by the lever (M5). With these three changed I found no counterexample (M8).
- **The class of inputs is not closed.** A legal result can have a step of 1.1τ, or edges 7τ off their face (M3), or 400τ (M5). So nothing follows about chains unless each result is brought back into the class.

The bound of 100 is what the constants of the code add up to: a node may claim 20τ, an edge shorter than 4 node tolerances is dropped, and that is 80τ.

**Lemma 3, there is always a gap somewhere (mine).** Take N distances. In any range [lo, hi] there is a tolerance with a room of at least (hi/lo)^(1/(2(N+1))) on both sides.

*Proof.* The N numbers cut the range, on a logarithmic scale, into at most N + 1 parts. The widest has a ratio of at least (hi/lo)^(1/(N+1)). Take its middle. ∎

For the range from 1e-9 to 1e-5 mm: one doubtful distance leaves a room of 10, three leave 3.2, nine leave 1.6. A ladder with four fixed steps uses none of this.

### 1.7 Theorem C: one point per cell is a proof

**Theorem C (mine; the topology is standard).** Let the result be closed (Theorem A), and let its boundary lie within ε of the boundaries of A and B. Remove from space all points within ε of those two boundaries. On each connected piece of what remains, membership in A, in B and in the result is constant. So the result is right at every point farther than ε from both inputs if and only if it is right at **one** point of each piece.

*Proof.* The winding number of a closed oriented surface is constant on each connected set that does not meet the surface. ∎

**Corollary, what cannot detect a wrong label (mine).** Suppose a group of fragments gets the label "outside" instead of "inside". Then the result still closes, `check` still passes, and all volume identities still hold: vol(A ∪ B) + vol(A ∩ B) = vol(A) + vol(B), and vol(A − B) + vol(A ∩ B) = vol(A). *Proof.* Union keeps the fragments labelled outside, intersection those labelled inside. Together they keep each fragment once, whatever the labels are. Volume is a sum over fragments. ∎

So tests by closure, `check` and volume identities are blind to the fault with the largest effect. Only a point can see it. The audit in `audit.rs` uses random points, and that is why it finds such faults where the lost piece is large, and only with some probability.

### 1.8 Exact arithmetic: what it could and could not do

Exact geometric computation (Yap's handbook chapter, read in full) evaluates each sign correctly. It needs a filter, a more precise second try, and at the end a bound below which a number must be zero.

- **It answers another question.** The refusals and wrong answers I found come from bands (is this within 1e-7?) that are asked in different ways. At part size the distance between the noise (1e-13) and the band (1e-7) is six orders of magnitude, so the sign of "distance minus τ" is almost never in doubt. The relation is not transitive even when every sign is exact.
- **It fails at contacts unless they are handled apart.** Ouchi and Keyser, who worked on the exact modeller ESOLID, write that ESOLID "fails for almost all degenerate situations" ("Handling degeneracies in exact boundary evaluation", 2004, read in full). Their remedy is to move the inputs by a tolerance.
- **It keeps what nobody wants.** Two faces that are 1e-14 apart after a turn are different to an exact kernel, and the film between them becomes a solid.
- **What it costs.** Shewchuk (1997, tables 4 and 9, read) measured for the orientation of four points 0.25 µs approximate, 0.6 µs with a filter that suffices and 33 to 43 µs exact, on a 225 MHz Alpha. A whole 3D program became 35% slower on random points and 11 times slower on points close to a sphere. The ESOLID page gives 620 s against 6.8 s for one model. My own figures are in M9.

There is one honest use: far from the origin η grows to 4e-9, and on the 0.1 step of the ladder the band is 1e-8. There the filter can say "in doubt", and double-double would answer.

### 1.9 Tolerances that belong to an edge

This is question 6. The conditions below are what the theory asks of any body with edges that lie off their faces.

1. **Nesting** (Jackson, Segal). tol(face) ≤ tol(edge) ≤ tol(vertex) for a face at an edge at a vertex. In our kernel a face has none, an edge has none and a vertex has one, so edges off their faces have nowhere to record it.
2. **The tube contains the curves** (Jackson). An edge with tolerance t is the tube of radius t around one curve, and it has to contain the edge's trace on both faces along its whole length, not at 7 samples. The tube ends inside the balls of its two vertices.
3. **Overlaps mean contact** (Jackson as a rule, Shapiro as a theorem). Two tubes, or a tube and a ball, may overlap only where the parts share a vertex, and the overlap must be contractible. Two edges that run along each other closer than t₁ + t₂ break this. This is the condition that a "raise the tolerance until it fits" loop breaks first.
4. **Sums, not maxima** (Jackson, Segal). Two things meet if their distance is at most t₁ + t₂. For things that came from different places the maximum is too small.
5. **ε ≥ δ ≥ λ** (Qi and Shapiro). The tolerance of point tests at a tolerant edge must be at least the gap there. A ray that passes through a gap of 1e-3 with a band of 1e-7 finds no wall.
6. **A distance test belongs to the parts it is about.** A gap of 1e-3 at one edge must not make a hole of 5e-4 elsewhere vanish. That is the argument against one tolerance per body.
7. **Growth is recorded and has a limit** (Segal, Jackson). A merged part covers both zones. If a zone would reach a neighbour that it does not touch, the operation is refused.
8. **Tolerances scale with the body** and are not changed by a turn or a move.
9. **Do not repair what is valid** (Qi and Shapiro). Merging vertices to remove gaps can turn a good ε-solid into a bad one.

Decision 6 of the plan says that tolerances per edge make results depend on history. That is true, and one global number does not avoid it: M3 shows a dependence on history without any tolerance on record. The choice is between a dependence that is written down and one that is not.

## 2. What we built and whether it holds

I measured on two versions: the frozen copy (564cf1c) through its library, and the live sources of commit a18b09d, which I copied and compiled into my own probe (`theory_robustness_live.rs`). The faults M1 to M5 are in both. The box test behind M1 is unchanged in 15 of the worktrees.

### 2.1 What I measured

**M1. A plug that is flush within a tolerance gives a wrong solid, without an error.** A plate of 100 × 100 × 10, and a block from (20, 20, 5) to (60, 60, 10 + h). For every tested h with 2e-9 ≤ |h| ≤ 9.9e-8:

| Operation | Result | Error in volume |
|---|---|---|
| plate + plug, plug + plate | both bodies kept whole, one inside the other, 12 faces | +8,000 mm³ |
| plate − plug | the plate, uncut | +8,000 mm³ |
| plate & plug | empty | −8,000 mm³ |

`check` passes. The answer comes from the first step of the ladder. h = 1e-9 and h = 2e-7 are right.

With a round plug the volume is as good as right and the solid is still wrong. `plate − round plug` has 9 faces in 2 shells and not 8 faces in one. The pocket is a sealed hollow under a skin of no thickness. The live code does this too, on the first step, for h of 2e-9, 1e-8, 9e-8 and -5e-8 (`sealed` in `theory_robustness_more.rs`). The volume is off by 3e-5 mm³ at most, so no test of volumes will find it. With the repair of 3.1 the pocket is open in all of these cases, with 8 faces in one shell.

*Cause.* `Chart::side` (`topo/chart.rs:870`) starts with a quick test for planes: a point that is not in the face's box, grown by 1e-9, is outside. The box of a face along the axes has no thickness. A point that is 5e-9 above the plane fails the test, although the plane counts as coincident up to 1e-7. So `coincides` says "same plane" and `locate` says "not in the face", about the same pair. Then no contact is made, all faces of the plug form one group, and one point decides for all of them. For the square plug that point is on the top and is called outside. For the round one it is elsewhere and is called inside.

*Evidence that this is the cause.* A turned face has a box with thickness. Turned by 0.001 rad about a slanted axis, the same plug comes out right. With the one test repaired, every case is right on all four steps, which are 480 cells of the table that `plug` prints.

The fault needs faces along the axes, which is how most parts are drawn. `booleans_thin.rs` turns two thirds of its cases off the axes, which hides it. I did not find out why the other third did not show it.

**M2. Tilted pads.** A pad on a plate, tilted by an angle about its edge, 2 × 2 or 150 × 150. Before the repair 1e-9 rad is refused at all four steps for the small pad. For the large pad 1e-10 rad is refused at three steps and answered at 0.1 with two faces that only touch. After the repair all 22 cases are answered at the first step. The two pads still get different answers for the same tilt (joined and not joined), because coincidence depends on the size of the common box. That is correct, since the pads really are at different distances.

**M3. Joins in a row carry the top away.** Blocks in a row, each 0.9e-7 higher than the one before.

| Blocks | Height of the top over the *first* block, in tolerances (`new + result`) | Largest distance of an edge from its face |
|---|---|---|
| 2 | 0.9 | 0.9 |
| 5 | 3.6 | 3.6 |
| 9 | 7.2 | 7.2 |
| 13 | not read | 10.8 |

The merged face takes the newest block's surface each time, so material that nobody touched moves with every join. No error is returned, the largest tolerance on record is 2.7e-7, and `check(1e-7)` fails from the sixth block. After that, cuts at a small angle are refused.

**M4. Grazing cuts after a join.** Join two blocks whose tops differ by d, then cut with a plane at the angle θ to the top. Refused at all four steps in 24 of 70 cases, along the line d/θ ≈ 2.2e-5 mm that section 1.3 predicts for the step 10×. The smallest: d = 1e-9, θ = 3e-5. With the band widened by 1/sin θ, 6 of 70 are refused, and 41 instead of 22 are answered at the first step.

**M5. A small part tilts a large one.** This is the most harmful one after M1, and I had to derive it before I saw it. Coincidence is decided in the common box of two faces. The kept surface then serves the whole merged face. A pad of 2 × 2 mm, tilted by 4e-8 rad, is within 1e-7 of the plate over its own 2 mm. Join it to a plate of 1000 × 1000 × 10, both turned off the axes:

| Order | Tilt | Edges off their face, in tolerances | Volume off by |
|---|---|---|---|
| plate + pad | 4e-8 | 0.4 | −1e-5 mm³ |
| pad + plate | 1e-10 | 1 | 0.013 mm³ |
| pad + plate | 4e-8 | **400** | **5.4 mm³** |

All on the first step, without an error. The error is the tilt times the lever arm, so it has no bound in tolerances. What follows is worse. After `pad + plate` along the axes with a tilt of only 1e-10, a pocket of 50 × 50 × 5 cut at the far corner removes **0 of 12,500 mm³**, again without an error. After a tilt of 5e-10, 320 of 400 rays from above go through the top of the plate as if it were not there. After `plate + pad` everything works. Which part's surface is kept depends on the order of the operands and on the number of faces.

**M6. Cut and refill does not drift.** 300 times: cut a random turned block out of a cube, put exactly that piece back. The corners are where they were to the last bit, the volume is right to 2e-16. The same with cylinders, spheres and cones. With a random turn of everything in each round, 200 rounds: corners 2.5e-13 mm off at the origin and 8.3e-10 mm at 100 m, nothing refused. The reason is in the design and deserves to be kept: a boolean invents no surface. Every surface in the result is the same object as in an input, corners keep the position of an input corner, and an edge is computed once from its two surfaces.

**M7. Turning.** 3,000 random turns: edges 8e-12 mm off their faces at the origin, 6e-9 mm at 1 km. Axes are not made square again and are off by 2.8e-13 after that. The growth is about linear, so at 10 km a few thousand turns would reach the tolerance.

**M8. Random near-special pairs.** Two tests. In `scan` 1,100 pairs of blocks with offsets from 0 to 1e-4 and angles from 0 to 1e-2. In `gap` 3,600 pairs with the exact list of feature distances, and one attempt with the tolerance in the middle of the widest gap (Lemma 3).

| | As built | With 3.1 | With 3.1 to 3.4 |
|---|---|---|---|
| `scan`, refused, of 1,100 | 90 | 29 | 21 |
| `scan`, answered at the first step | 868 | 959 | 969 |
| `scan` at 5 km from the origin, refused | 134 | 63 | 35 |
| `scan`, half with cylinders and spheres, refused | 50 | 34 | 28 |
| `gap`, least angle above 0.05, room above 10, refused | 190 of 2,345 | **0** | **0** |
| `gap`, smaller angles, refused, of 1,255 | 256 | 252 | 201 |
| `gap` with the ladder instead, wrong answers, of 3,600 | 6 | 0 | 0 |

The row in bold is the test of Theorem B: all 2,345 cases that meet its assumptions are right, although the room was only 10 to 100 for 195 of them, and I did not ask for the 100 / sin θ of the proof. The row below it shows that the condition on the angle is needed. Two limits of the test: the bodies are blocks fresh from the primitives, and "right" means that 60 random points of the audit and one point beside each face agree.

A lesson from the way there. My first version of repair 3.1 moved the point onto the plane and kept the 1e-9. It left 7 pairs that my test called wrong. In those I opened, the volume was right and the audit passed, and the body still answered "outside" for a point 0.01 mm under a plain face. The merged face had the surface of one part and the edges of the other, and the surface stuck out of the box of the edges by 4e-9 mm. So the box is unsafe in both directions.

**M9. What a certain sign costs.** The question "on which side of a fourth plane do three planes meet" is a determinant of degree four. My own code, not tuned, one core of this laptop:

| Method | Time | Signs it leaves open, planes through one point within 100 mm, fourth plane off by 1e-9 / 1e-11 / 1e-13 mm | The same at 1 km, off by 1e-7 / 1e-9 mm |
|---|---|---|---|
| doubles | 11 ns | wrong: 0 / 0.1 / 3.5% | wrong: 0.1 / 3.1% |
| doubles with an error bound | 26 ns | 0 / 3.4 / 99% | 4 / 99.5% |
| intervals | 0.7 µs | 0 / 0.9 / 80% | 1.4 / 81% |
| double-double | 0.26 µs | 0 / 0 / 0% | 0 / 0% |
| exact sums | 23 to 32 µs | none | none |

A whole cut of a block with a turned block takes 129 µs. So at part size a filter settles every sign that matters, because 1e-9 is a hundred times finer than the tolerance. At 1 km it does not. And when the four planes were meant to meet, plain doubles get the sign of the stored numbers wrong in a third of the cases, but the exact sign is noise as well, because the stored planes were already rounded.

**M10. Predictions that failed.** I expected refusals for a block edge near a sloping slab, and got none in 768 cases. I expected rays and cuts to miss walls beyond 4 km, because there one step of a double is as large as the 1e-9 of the box test. In 150 tries at each of 8 distances up to 9.9 km nothing was missed. A coordinate plus 1e-9 rounds up to the next double there, and an error of one step just fits. It holds with no room to spare. Chains of facets of 5e-8 mm, shorter than the tolerance, are refused at 1× and right at 0.1×; I saw no collapse.

### 2.2 Property by property

| Property | Where | What gives it, and the conditions | Checked? | Verdict |
|---|---|---|---|---|
| The result has no free edge | `sew.rs:81`, `split.rs:337` `trace`, `sew.rs:784` | Theorem A | yes, parity and closing of loops | **holds** |
| The result is the right solid, up to ε | `label.rs` | Theorem B, needs a gap and angles above θ | no | **does not hold**, M1; holds in my tests once line 870 is repaired and the gap exists |
| Contradictions are always noticed (rule 3 of `boolean/mod.rs`) | `label.rs:41` | needs a contact between the bodies, since labels only meet at shared edges | no | **does not hold**: a group without contact has a single witness, `by_point` |
| Every contact is measured once (rule 1) | `arrange.rs` | nothing, see 2.3 | no | **does not hold** as written |
| Coincidence is decided for whole surfaces (rule 2) | `arrange.rs:190` | decided for the common box of two faces, and again in `locate` | no | **does not hold** as written, M1, M5 |
| "Together" is an equivalence for corners | `make_nodes` 489, 518 | Lemma 1, needs a gap | no, a chain has no limit | holds with a gap |
| Edges lie within a tolerance of their faces, after one operation | `sew.rs` | nothing | `check` can see it (4τ), but `boolean` does not call it | **does not hold**, M5 |
| The same along a chain | `sew.rs` | nothing | no | **does not hold**, M3 |
| Cut and refill returns to the start | whole design | inherited surfaces and corners | n/a | **holds**, M6 |
| A curve finds the corners at its ends | `arrange.rs:934` | Lemma 2, needs 1/sin θ | capped at 20 in 398, absent in 934 | **does not hold** below d/θ, M4 |
| A crossing's position has a tolerance fitted to its angle | `arrange.rs:398` | Lemma 2, down to sin θ = 0.05 | capped without a note | holds with a gap |
| Tangent contacts are found apart from crossings | `intersect/surfaces.rs` | exact special cases | yes | holds, see `geometry.md` |
| The error of a computed curve is known | `geom/section.rs:263` | rounding / \|n₁ × n₂\| | yes, the only place that divides by the true sine | **holds** |
| Boxes contain what they should | `bvh.rs` | rounded outward, factor 1 ± 1e-6 | by construction | **holds** |
| Point in body is right or refuses | `inside.rs:11` | signed crossings along a ray have to add up to 0 or 1; refuses at grazing contact | a point within τ of a wall gets a definite side | holds with a gap: right for the stored body, wrong witness for a coincident face |
| `check` accepts only valid bodies | `topo/check.rs` | no test for faces that cross or for one shell inside another | n/a | does not hold, by its own description; M1 passes |
| `audit` finds a wrong label | `audit.rs` | random points: a piece with share p of the box is missed with probability (1 − p)ⁿ | n/a | a test and not a proof |
| The ladder returns the answer the user meant | `mod.rs:108` | nothing | the step is not reported | **not proved**, see 2.5 |
| Rounding is far below the tolerance within 10 km | `lib.rs` REACH | η ≈ 4e-9 at 10 km against 1e-7 | yes, `TooFar` | holds at 1×; **not** on the step 0.1×, where the band is 1e-8 |
| Moving a body keeps edges on faces | `topo/body.rs:604` | rounding only, grows with the number of moves | no | holds, M7 |

### 2.3 Where one question gets two answers

This is question 3. Each row is a pair of code places that can disagree today.

| Question | Asked in | And again in | Can they differ? |
|---|---|---|---|
| Does this face lie on that surface? | `coincides`, band τ over the common box | `chart.rs:870`, band 1e-9 | **yes, M1** |
| The same | `coincides` over the common box | `sew.rs:162`, which uses the answer for the whole face | **yes, M5** |
| Are f and g the same plane, g and h, f and h? | per pair | per pair | yes, chain of three |
| Does this edge lie on that face? | `edge_face` 389 (`Zeros::Everywhere`, band τ along the edge) | `coincides` for its face; `same_piece` 1016, band 4τ at three points | yes, between τ and 4τ |
| Is this corner on that edge? | `edge_face` 417 with 1/sin θ up to 20 | `close_edges` 614 with `node.tol` | yes |
| Is this corner on this curve? | implied by being on both faces | `cut_section` 934 | **yes, M4** |
| Is this piece inside the face? | `cut_section` 976, one point at 0.4831 | `imprint_edges` 850, the middle | yes, when a corner was missed |
| Which way round do faces meet at an edge? | `split.rs:450`, angle below 1e-3 | `label.rs:334`, sine below 1e-3, and 357, 5τ; `sew.rs:545`, 553 | yes; three versions of one comparison |
| Which loop is inside which? | `chart.groups` | `loop_below` | see `booleans.md` |
| Is a point on the face? | `chart.rs:870`, 1e-9 | `region.rs:330`, 1.01τ; `query.rs:75`, box plus τ | yes: rays and booleans then see different bodies |

What is asked once: an event becomes a node once, a corner of an input keeps its number, a shared edge is one object. This part of rule 1 is true, and it is why M6 is so good.

### 2.4 The constants

This is question 4. A constant with a length has to be compared with τ and with η; one without a unit has to say what it is relative to.

| Constant | Where | Reason I can give |
|---|---|---|
| τ = 1e-7 mm | `lib.rs` | 25 times η at 10 km. Sound with 1×, too large a claim with 0.1× |
| 1e-9 | `chart.rs:870` | **none, and wrong**, M1. It is the only band on a length in the boolean that ignores `tol` |
| 0.05 (20 times) | `arrange.rs:398` | none. Below 2.9° the band is too small by 0.05/sin θ |
| 2τ | `arrange.rs:472`, 925, 934 | the sum of two bands; correct only for crossings near a right angle |
| 4τ | `arrange.rs:701`, 710, 972, `inside.rs:60`, `check.rs` | the sum of two bands on each side; plausible, not written down |
| 5τ, 10τ | `label.rs:357`, `sew.rs:545`, `split.rs:292`, 328 | none; different numbers for "clearly to one side" |
| 100τ | `sew.rs:583` | none |
| 1e-3 as an angle | `split.rs:450`, `label.rs:334`, `sew.rs:553` | none. Two faces at this angle are a tolerance apart after 1e-4 mm already, so for every real part it calls faces "the same" that `coincides` calls apart |
| 0.4831, 0.31, 0.64, 0.4871, tilted rays | `arrange.rs`, `label.rs`, `chart.rs`, `inside.rs` | sample places chosen to miss symmetric features; no proof possible, each is one witness |
| 1e-4 as a cosine | `inside.rs:66` | Lemma 2: the crossing is then known to 1e4 · η = 5e-10 at part size. Sound there; at 10 km it is 4e-5 mm |
| 4e-16 (25 + \|p\|) | `section.rs:452` | proper error estimate, with units |
| rounding / \|n₁ × n₂\| | `section.rs:263` | Lemma 2. The model for the others |
| 1e-7 as a determinant | `section.rs:469` | no scale |
| noise = 1e-6 τ | `intersect/mod.rs` | 1e-13: right at part size, **below η beyond about 300 mm**; harmless, since it only adds turning points |
| 1e-10 as a tolerance for rays | `query.rs:128`, 147, `cells.rs:519` | below η beyond about 1e5 mm |
| 1e-12, 1e-14, 1e-28 on squares, determinants and sines | `chart.rs:191`, 385, 564, `surfaces.rs:190`, 310, 447, 579 | guards against division by zero. No unit in some of them (`1e-14` on a squared distance is 1e-7 mm) |
| 1e-9 · period, 1e-6 · period, 1e-12 | `sew.rs:380`, 430, 466, 839 | relative ones are sound. **839 compares points with 1e-12 mm**, which is below one step of a double beyond about 4,000 mm |
| 1.01 · tol + 1e-14 \|p\| | `region.rs:330` | sound: a band and a rounding term. All bands should look like this |
| 2, 4, 8 and 64 machine epsilons times a size | `poly.rs:132` to 184, `cells.rs:105`, `geom/nurbs/*` | sound: relative to the right size, and larger than the number of roundings behind them |

The sound ones in this list are those that carry a rounding term or a sine. The rest work because at part size there are six orders of magnitude between η and τ.

### 2.5 The ladder

**Can it be defended?** As a way to avoid a refusal, yes: Lemma 3 says that some tolerance has a gap around it, and four tries sometimes hit one. As a way to get the meant answer, no.

- **It cannot tell which step is right.** Two attempts at different tolerances can both succeed and mean different things: at 10× two walls 5e-7 apart are one wall. `booleans.md` and `plan.md` show the numbers (a feature of 1.1 to 2τ vanishes; only 57% of near contacts pass at 1×).
- **The larger steps leave worse bodies.** In `scan` with repair 3.1 and angles of 1e-7, 25 of the 38 answers from the 10× step fail `check(1e-7)`. At 1e-6, 16 of 32 answers from later steps do. Repair 3.2 does not change this, because it compares with the tolerance of the step.
- **One place decides for all.** The tolerance of the whole operation is raised because of one hard corner. In my probe `ladder` a film of 5e-7 far away from the hard place is refused at 10× and 100×.
- **It hides faults.** In M1, as built, the steps 1×, 10× and 100× are wrong and 0.1× is right for h = 1e-8. The first success is not the best one.

**What does an answer at 100× mean?** By Theorem B: every point farther than about 1e-5/sin θ mm from the inputs' boundaries is right, and features below 1e-5 mm may be gone. That is a hundredth of a micrometre, so for a machinist it means what they think. It does not mean what the *next operation* thinks, which works with 1e-7 and gets a body with edges 1e-5 off. The user need not be told; the body has to be.


### 2.6 What is right, and why

- **Inherited numbers.** M6 is a property that kernels with refitted curves cannot have. Exact section curves (decision 4) and shared surfaces make a chain of cuts free of drift.
- **Refusing instead of guessing** (decision 5). In all probes, wrong answers came from questions that had only one witness. Wherever two witnesses met, `Labels`, `Trace` or `Open` stopped the operation, as rule 3 promises. The rule is good. It needs a second witness where there is no contact.
- **Tangent contact without an edge** (decision 10). By the square root law any band there is thousands of tolerances wide, so treating it as its own case is the only choice that can be defended.
- **Own math functions** (decision 9). η is then the same on each machine, and so is each decision.
- **One tolerance** (decision 6). For bodies made in this kernel the theory supports it, with 3.1, 3.2 and 3.4: Theorem D gives a bound that does not grow. For imported bodies it does not hold, because assumption 2 of Theorem B is false for them, as `plan.md` found by counting.

### 2.7 Would an exact fallback close the last refusals?

This is question 5, and the answer is no. After repairs 3.1 to 3.4 `scan` still refuses 21 of 1,100 pairs. All of them have an angle of 1e-5 to 1e-2 and an offset between 0 and τ. There the numbers are known to about 1e-14 mm and are compared with 1e-7, so every sign is certain already. What is missing is the room K = 100 / sin θ of Theorem B, and no arithmetic can supply it. A kernel without any tolerance, computing exactly, would answer all 21. Its answers would contain slivers as thin as the offset, down to 1e-12 mm, and the next operation would have to live with them.

Three places would gain something, and only these:

1. **Far from the origin or on the step 0.1×.** The value in `zeros` (`math/poly.rs`) minus the band is in doubt when it is below η. Return "doubtful" from `zeros` when | |d| − tol | < 64 · eps · (|p| + size), and settle it in double-double for planes and quadrics. By M9 the test costs about 15 ns, and the second try 0.26 µs for a polynomial of degree four. At part size it would practically never run.
2. **Order of two hits in one column** (`Chart::first_above`), where the code pairs hits closer than 1e-6 today. An exact comparison of two lines in a plane is the orientation test of Shewchuk's paper.
3. **Triangulation**, which has exact predicates already, and rightly so: there the input points are final, and a wrong sign is a crossing triangle.

Exact algebraic numbers for corners of three quadrics, as in ESOLID, would cost 5 to 90 times the whole operation by the figures on their page. They help a kernel that has no tolerance. They do not help one that has.

## 3. Changes, worst first

The code below is what I compiled and tested in my own copy of a18b09d. Nothing in the project was changed. The patch is `theory_robustness_fixes.diff`; there each change hangs on a switch, so that they can be measured one by one.

### 3.1 Give the quick test for planes room (M1, M2, and the silent pocket)

*Where.* `Chart::side`, `topo/chart.rs:870`, and `meet`, `query.rs:75`.

*Smallest input.* `block(100,100,10) + block(40,40,5+1e-8)` placed at (20, 20, 5): volume 108,000 and not 100,000, no error.

*Why.* The box of a face is made from its edges. A point of the question may lie a tolerance off the plane, and the plane may lie a tolerance off the edges. The test is there for speed only, so it should reject only what is far away.

```rust
// The box is made of the edges, which may lie off the surface, and the point
// may lie off it as well. Only what is far away is settled here.
let room = 1e-4 + 1e-2 * self.bbox.diagonal();
if c.s.is_plane() && !self.bbox.grow(room).contains(p) {
    return false;
}
```

and in `query.rs:75` the same room in place of `TOL`.

*Result.* All 480 cells of `plug` are right, and all 22 pads are answered at the first step. On random near-special pairs refusals fall from 90 to 29 of 1,100, and wrong answers of the ladder in `gap` from 6 to 0 of 3,600. The missed rays of M5 come back. The moved plate of M5 stays moved, and its pocket is still lost for tilts of 5e-10 and more. That needs 3.2.

*Cost.* I expect none. A few more points near the rim go through the full test. The laptop was too busy to time a difference this small.

*Test.* The table of `plug` (two tools, 15 heights, four operations, four steps), along the axes and turned. The answer must not depend on the turn. Compare the number of faces and shells too, because the round pocket has the right volume.

### 3.2 Merge two faces only if every edge stays within the tolerance (M3, M5)

*Where.* `arrange.rs:197` to 206, using `apart`, which already exists for free-form faces.

*Smallest input.* A pad of 2 × 2 tilted by 4e-8 rad on a plate of 1000 × 1000, joined as `pad + plate`: edges 400 tolerances off their face and 5.4 mm³ too much, no error.

```rust
/// Whether all edges of one face lie on the surface of another.
fn lies(&self, x: u32, y: u32) -> bool {
    let (f, s) = (&self.faces[x as usize], &self.faces[y as usize].face.surface);
    let body = self.bodies[f.side as usize];
    f.face.fins().all(|fin| {
        let g = &body.edge(fin.edge).geom;
        (0..=4).all(|i| s.dist(g.curve.eval(g.t0 + (g.t1 - g.t0) * i as f64 / 4.0)).abs() <= self.tol)
    })
}
// in arrange(), after `apart` is known:
let apart = apart || !(ar.lies(x, y) && ar.lies(y, x));
```

The pair still counts as coincident for the labels. Only the joining into one face is left out, and an edge stays between the two.

**Theorem D (mine, for planes).** If every edge of the inputs lies within τ of its faces, and two faces are merged only under this rule, then every edge of the merged face lies within τ of it, whichever surface is kept. *Proof.* Each of its edges comes from one of the two faces, or is cut out of one. The first kind is within τ of both surfaces by the test. The distance to a plane is an affine function, so on a flat face it is largest at an edge. So the whole face, and with it every edge cut out of it, is within τ of the other plane. ∎ The bound is the same after any number of operations. For curved faces the proof needs the largest distance over the face and not only on the rim. `coincides` with the box of the *whole* face gives that bound.

*Result.* M3: edges stay at 0.9 tolerances after 13 joins, `check` passes, and all five cuts at angles from 1 to 0.003 are right at 1×, where before none was. M5: at most 1 tolerance in both orders, and the pocket at the far corner is cut in all ten cases. The price is one more face where the two parts really are at different heights, and that is the truth.

If two faces of one body are both joined to one face of the other, each pair passes the test and the first is within 2τ of the third. A test in `sew::merge_faces`, of the kept surface against all edges of the group, closes that. It is also the place to pick the surface with the smallest deviation.

*Cost.* Five distances per edge of each coincident pair. For a face with 1,000 round holes that is 5,000 evaluations, by my estimate about 50 µs. Testing only the edges outside the common box halves it.

*Test.* `stack` and `lever` in both orders, with `check(1e-7)` on each result.

### 3.3 A point on the other body's boundary has no side (guards against the class of M1)

*Where.* `by_point`, `label.rs:251`.

A group of fragments without any contact is labelled by one point, and no second witness can contradict it. That point must not be a doubtful one. If it lies within the tolerance of a face of the other body, and no coincident pair explains that, return `None`. The caller then tries another fragment of the group, or answers `Undecided`.

```rust
let o = ar.bodies[1 - s];
if o.faces().any(|(id, g)| {
    o.face_bbox(id).grow(ar.tol).contains(p)
        && g.surface.dist(p).abs() <= ar.tol
        && o.chart(id).locate(g.surface.closest(p), ar.tol) != Loc::Out
}) {
    return None;
}
```

*Result.* With this guard alone, and the fault of 3.1 still in, all wrong solids of `plug` become refusals or right answers. It is the cheapest protection against the next fault of this kind.

*Cost.* One look into the box tree per group (the loop above is for the trial; use `body.index.overlapping`).

Better still, ask two points of two different faces of the group whenever there is no contact. They have to agree.

### 3.4 Widen the search for corners by the angle (M4)

*Where.* `cut_section`, `arrange.rs:934`.

*Smallest input.* Two blocks whose tops differ by 1e-9, then a cut at 3e-5 rad: refused at all four steps.

```rust
let q = c.curve.eval(t);
let sin = f.face.surface.normal(q).cross(g.face.surface.normal(q)).norm();
let near = node.tol + 2.0 * self.tol / sin.max(1e-3);
```

The corner is on both faces by record. Lemma 2 then says that it lies within this distance of their curve. So a corner that is farther away is a contradiction, and not a corner to be skipped.

*Result.* Refused grazing cuts fall from 24 to 6 of 70 with a floor of 1e-6 for the sine. A floor of 1e-3 keeps the band under 2.1e-4 mm at 1×. On random blocks both floors work alike; with curved tools the floor of 1e-6 refused 22 of 1,100 and that of 1e-3 refused 28. I would start with 1e-3 and lower it once 3.5 can tell a wide band from a sure one.

The cap of 20 in line 398 should become a decision too: below sin θ = 0.05 the event is doubtful. Use the true factor, down to the angle where Lemma 2 for curved surfaces ends, sin² θ = 6 κ · √2 τ.

*Cost.* Two normals per corner on a curve. My estimate is 20 ns.

### 3.5 Say what was decided, and choose the tolerance from the data

*Where.* `boolean`, `mod.rs:101`.

Keep two numbers during an attempt: the largest distance that counted as "together" and the smallest that counted as "apart". Return them, with the step used. This is idea B of `plan.md`, and Theorem B is the reason for it. Their ratio is the room K, and K is the assumption of the theorem. A result with a room of 10 or more, and angles above 0.05, was refused or wrong in none of 2,345 tries after repair 3.1.

Then replace the fixed ladder. After a refusal, take the middle of the widest gap between 1e-9 and 1e-5 (Lemma 3 says how wide it must be). Try the smaller tolerance first when two gaps are equal, because a smaller one leaves a better body. Until that is built, the order 1, 0.1, 10, 100 of `booleans.md` is right, and an answer from 10× or 100× should be returned only if `check(1e-7)` passes on its changed faces.

*Cost.* Two comparisons per decision. The `check` of changed faces costs about as much as the sewing.

### 3.6 Decide coincidence once per pair of surfaces

This is the change of design that the theory asks for (Zhu and Brüderlin). Today a pair of faces is asked, over their common box, and everybody later asks again with coordinates.

1. Before cutting, collect the *surfaces* that meet, not the faces. Equal pointers are equal surfaces. Ask each other pair once, over the union of the boxes of all faces they carry.
2. Build classes. If f ~ g and g ~ h but not f ~ h, the case is doubtful: refuse this tolerance and take another gap. Do not chain.
3. In each class pick one surface and let all faces use it for this operation. After that, "on the same surface" is the comparison of two numbers.
4. In `make_nodes`, refuse a cluster with a diameter above 2τ/sin θ, for the same reason.

With this in place rules 1 and 2 at the top of `boolean/mod.rs` become true. Until then they should say what the code does. This also gives 3.2 for free, because step 1 uses the whole faces.

### 3.7 One function for the order around an edge

`split.rs:450`, `label.rs:334` and `sew.rs:553` each decide with their own numbers whether two faces leave an edge in the same direction. Write one function that takes two faces, an edge and a point, and returns before, after, same or doubtful. Its band is "farther than 5τ at some distance within the length of the edge", as `label.rs:354` has it, without the angle of 1e-3. Record the answer with the piece, so that all three places read it.

### 3.8 Constants

Replace each bare length by band plus rounding, as `region.rs:330` does: `k · tol + 1e-14 · |p|`. The ones to change first: `sew.rs:839` (1e-12 mm between points), `query.rs:128` and `cells.rs:519` (1e-10 as a tolerance), `intersect/mod.rs` (noise 1e-6 τ). Drop the 0.1× step beyond 1e6 mm, or stop it at `64 · η`.

### 3.9 For the work on tolerant edges

This is for the person who builds tolerances for imported parts. The nine conditions of 1.9 are the specification. In order of what goes wrong first:

1. Store the tolerance on the **edge**, not on the body. A body-wide value makes a gap of 1e-3 at one seam merge every small feature elsewhere.
2. Keep vertex ≥ edge ≥ 0, and make `check` test it. Test "edge on face" against the edge's own tolerance and not against 4τ.
3. Compare with the **sum** of the two tolerances. The places to change are `make_nodes` 518 (today the maximum), `close_edges` 614, `same_piece` 710, `edge_face` 398 and 417, `cut_section` 934, `sew` 583.
4. A point test within an edge's tolerance answers "on this edge" (`Chart::locate` with the tolerance of each fin). Rays that come that close try another direction. Otherwise a ray slips through the gap.
5. Before raising a tolerance, test that the new tube overlaps no other edge or vertex except where they share a corner. If it does, refuse and name the edge.
6. Theorem D has a version with tolerances: merge two faces only if every edge stays within its **own** tolerance of the kept surface. If it does not, keep both faces. Do not raise the tolerance to make it fit, or M5 comes back with a record of it.
7. `edge_for` (`sew.rs:583`) raises a corner's tolerance to whatever is needed, up to 100τ. That is Segal's growth without Segal's test for neighbours. It needs step 5.
8. Scale the tolerances in `transformed` and in a scaled import.

## 4. Beyond the literature

I looked for these and did not find them built. My search was not complete, so "new" would be too strong a word.

**4.1 A boolean that returns its own warranty.** Guibas, Salesin and Stolfi do this for predicates, plan.md proposes the record, and Theorem B says what the record proves. The new part is the combination: the result carries the room K, the least angle and the step, and Theorem B turns them into one sentence for the user, "right everywhere except within ε of the input faces, with ε = 3e-7 mm". *Reason to believe in it:* in 3,600 random near contacts with K above 10 and angles above 0.05 nothing went wrong once 3.1 was in. *First experiment that could refute it:* search for a pair with K > 10 and least angle > 0.05 whose result is wrong, with curved faces and with bodies that are results of earlier operations. My test had only fresh blocks.

**4.2 A certificate that is cheaper than the operation.** Theorem C asks for one point in each cell of space between the faces. The kernel already knows the groups of fragments that share a label. One point on each side of one fragment per group is enough, as long as the cut lines themselves are complete. Run it only if there was no contact, if the step was not 1×, or if the room is small. *Reason:* in `plug` it caught every wrong solid, on all steps. For a cut of two blocks 38 points cost 133 µs with a plain search over all faces, about as much as the cut itself, and groups are far fewer than faces. *First experiment:* flip the label of one random group in `label.rs` before sewing, on the 88 parts of the benchmark, and count how many flips it misses. Theorem C says none, unless a cut line is missing as well.

**4.3 Move the tolerance, not the input.** Controlled perturbation moves the input until all tests are safe, and it destroys intended contacts. Here the *tolerance* can be drawn at random instead.

*Lemma 4 (mine).* Draw the tolerance at random, evenly on a logarithmic scale, from a range of D decades. With N doubtful distances, the chance that one of them lies within a factor K of the tolerance is at most 2N log₁₀K / D. *Proof.* Each distance spoils an interval of 2 log₁₀K decades. Add them up. ∎

For D = 4 (1e-9 to 1e-5), K = 3 and one doubtful distance a draw is good with a chance of at least 76%, and four draws all fail with a chance of at most 0.4%. Intended contacts are at distance 0 or at the rounding level and are never in doubt. The fixed ladder has no such bound, because an input can be bad for all four steps. *Limit:* the numbers must come from the input, so that the same input gives the same answer. *First experiment:* on the refused cases of `scan`, compare the four fixed steps with four draws and with the widest gap.

**4.4 Reach as part of coincidence.** M5 says that "within τ" is a statement about a place, and "the same surface" is a statement about everything the surface will ever carry. So a merged surface should carry the box in which the identity was tested, and a later use outside of it has to test again. I have not seen this in the papers, whose tolerances are numbers per feature without a place. *First experiment:* store the box with the class of 3.6, extend a merged face by later joins, and see how often the second test disagrees with the first.

**4.5 Exact reversal as a test for everything.** By M6 "cut, then put the piece back" returns the same corners to the last bit, because all numbers are inherited. That is a much sharper test than volume, and it needs no other kernel to compare with. *First experiment:* run it with free-form tools and on the 88 parts, and report every corner that differs in a single bit. Each one marks a place where a number was computed twice.

Two cheaper relatives would have found M1 and M5 long ago: the result must have the same number of faces when both inputs are turned by 0.001 rad, and `a + b` and `b + a` must agree within a few tolerances.

**4.6 What I only suspect.** There may be no rule that keeps a chain inside the class of Theorem B without sometimes changing the topology. Rounding a body into such a class is close to the rounding problem that Devillers, Lazard and Lenhart call NP-hard. If so, the honest contract is the one of 3.5: refuse, name the two features that are too close, and let the caller decide.
