# The theory of tolerances

Research note 09, December 2026. It says what can be proved about a kernel that rounds every number and compares every distance with a tolerance. [Note 04](04-robust-booleans.md) covers how a boolean is put together, and this note covers why its answers can be trusted.

A kernel compares distances all the time: is this corner on that edge, do these two faces lie on one plane? The numbers are rounded, so no such question has an exact answer. The kernel has to say when two things count as one, and every part of it has to say the same. Almost every wrong solid found in Heartwood so far came from two places that asked one question in two ways.

A result with a paper beside it comes from that paper, and the list at the end says how much of the paper was read. "Ours" means worked out for Heartwood. "Not proved" means that there are reasons and tests, but no proof. Lengths are in millimetres.

## Three questions that must not be mixed up

- Is the result **valid**, the boundary of some solid?
- Is it **close** to the exact answer, and in which measure?
- Is it **meant**: did the program treat two things as one, or as two, the way the user would?

The first two can be proved under conditions. The third is a choice, so a kernel can only report how it chose.

### Words

- τ is the tolerance, `TOL` = 1e-7 on the first attempt of a boolean.
- η is the rounding error of one measured distance. For a part of 100 mm it is about 5e-14, and at 10 km from the origin about 4e-9.
- θ is the angle at which two faces cross.
- A band is the range of distances that count as "together".

### The measure of "close"

The usual measure is the Hausdorff distance, between the solids and between their boundaries. [Hoffmann and Stewart](https://doi.org/10.1016/j.gmod.2005.01.001) use the larger of the two. It does not suit a kernel with a tolerance. Take a plate of 100 × 100 and subtract a copy that is 5e-8 thinner. The exact answer is a film 5e-8 thick. Ours is empty, which is what the user wants. The Hausdorff distance between a film and nothing is infinite, yet only 5e-4 mm³ differ.

So the statements here are about points: every point farther than ε from both input boundaries is classified correctly. This bounds the volume that can differ by about 2ε times the area of the inputs, and it lets films come and go.

## "Closer than the tolerance" is not an equivalence

Take three points at 0, 0.9τ and 1.8τ. The first is together with the second, and the second with the third, but the first is not together with the third. Hoffmann, Hopcroft and Karasick wrote this down for solids. They call their test for equal vertices ["neither symmetric nor transitive"](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Hoffmann-IEEE-1989-Robust_set_operations_on_polyhedral_solids.pdf).

**Lemma 1, the gap (ours).** Take a finite set of points, and measure each distance with an error of at most η, where η < τ. If no true distance lies in the interval (τ − η, 2τ], then "the measured distance is at most τ" is an equivalence, and it is the same relation whichever way each distance was measured.

*Proof.* A measured distance of at most τ means a true one of at most τ + η. That is less than 2τ, so by the assumption it is at most τ − η. A measured distance above τ means a true one above τ − η, and so above 2τ. The answer therefore depends on the true distance only. If a and b are together and b and c are together, then a and c are at most 2τ − 2η apart. That is not above 2τ, so they are together. ∎

The factor 2 cannot be lowered, as the points 0, τ and 2τ show. With the gap, a cluster of any size has a diameter of at most τ. Without it, a chain of m points can be (m − 1)τ long.

**Lemma 3, there is always a gap somewhere (ours).** Take N distances. In any range [lo, hi] there is a tolerance with a room of at least (hi/lo)^(1/(2(N + 1))) on both sides, which means that no distance lies within that factor of it.

*Proof.* On a logarithmic scale the N numbers cut the range into at most N + 1 parts. The widest part has a ratio of at least (hi/lo)^(1/(N + 1)) between its ends. Take its middle. ∎

For the range from 1e-9 to 1e-5, one doubtful distance leaves a room of 10, three leave 3.2 and nine leave 1.6.

## A distance to a surface is not a distance to a curve

**Lemma 2, planes** (the formula is in [Segal 1990](https://doi.org/10.1145/97879.97891), the proof is ours). Two planes cross at the angle θ. A point is at the signed distances a and b from them. Its distance from their common line is

```
sqrt(a² + b² - 2ab cos θ) / sin θ,   which is at most   (|a| + |b|) / sin θ
```

*Proof.* Work in the plane square to the line, with the two unit normals m and n. We need the vector p with p·m = a and p·n = b. The matrix of products of m and n is G = [[1, cos θ], [cos θ, 1]] with determinant sin²θ, and |p|² = (a, b) G⁻¹ (a, b)ᵀ. Writing that out gives the formula. ∎

**Lemma 2, curved surfaces (ours).** Let f and g be the signed distances to two surfaces, with f(p) = a, g(p) = b and r = sqrt(a² + b²). Let θ be the angle between the two gradients at p. Suppose the second derivatives of f and g are at most κ in the ball of radius 3r / sin θ about p. If r κ ≤ sin²θ / 6, there is a point of the common curve within 3r / sin θ of p.

*Proof.* Look for the zero of F = (f, g) in the plane through p that both gradients span. The rows of its derivative J are unit vectors at the angle θ, so the smallest singular value of J is sqrt(1 − |cos θ|), and that is at least sin θ / √2. J changes by at most √2 κ per unit of length. The theorem of Newton and Kantorovich needs |J⁻¹| · √2 κ · |J⁻¹F| ≤ 1/2. The left side is at most 2√2 κ r / sin²θ, and 2√2 / 6 < 1/2. The zero is then within 2 |J⁻¹F| ≤ 2√2 r / sin θ. ∎

Below that angle the curve can be missing altogether. For κ = 0.1 per mm and a = b = τ the limit is θ ≈ 3e-4. A signed distance has the curvatures of its surface as second derivatives, a little larger at a distance from it, so for κ one takes the largest curvature with some room. In 11,688 random pairs of circles that meet the conditions, the largest distance was 1.64 r / sin θ.

**The lever (ours).** Two planes that agree here may disagree there. If two planes are at most τ apart on a disk of radius r, then at the distance L ≥ r from its centre they are at most τL/r apart, and no smaller number is right.

*Proof.* The difference is an affine function a + b·x. On the disk |a| + |b|r ≤ τ, so at L it is at most |a| + |b|L ≤ (|a| + |b|r) L/r. ∎

A pad of 2 mm on a plate of 1 m gives a factor of about 1,000. Papers with one tolerance for each feature do not mention this. It means that "within τ" is a statement about a place, while "on the same surface" is a statement about everything the surface will ever carry.

**At a contact the error is a square root (ours, elementary).** Move a plane by e into a cylinder of radius R that it touched. The line of contact becomes two lines, each sqrt(2Re) away from it. For R = 10 and e = 1e-7 that is 1.4e-3, or 14,000 tolerances. No fixed multiple of τ covers this, so a contact needs its own rule. [Note 10](10-theory-intersection.md) has it.

**A worked example.** A block with its top at z = 10 is joined to one whose top is at 10 + d. The faces merge, and the surface at z = 10 is kept, but some corners are still at 10 + d. Now cut with a plane that passes through such a corner at the angle θ to the top. The corner is at the distance d from the kept surface and 0 from the cutting plane, so it is d / sin θ from the curve where the two meet. For d = 5e-8 and θ = 1e-3 that is 5e-5, or 500 tolerances, although every number is within half a tolerance of its surface.

## What is known about whole operations

**Minimum features.** Hoffmann, Hopcroft and Karasick prove that the intersection of two simple polygons can be computed correctly, if all angles stay away from 0 and π and all features of one polygon are more than 3ε apart. Correct means that exact models of the inputs and of the output exist near the stored ones. The paper states three limits that are often left out when it is cited. The result need not satisfy the condition again, so nothing follows for a chain. For three polygons, consistent models already need Pascal's theorem. And the authors say that they could not prove the same for solids.

**Tolerances that grow.** [Segal](https://doi.org/10.1145/97879.97891) keeps a tolerance for each vertex, edge and face. Things whose tolerance regions overlap are merged, and the region grows to hold both. The result is always consistent, and the process ends because things only ever merge. In one of Segal's runs a cube that was copied, turned and joined to itself eleven times collapsed to a single vertex. So "always returns a valid body" can be kept by a useless body.

**ε-solids.** [Qi and Shapiro](https://doi.org/10.1016/j.cad.2005.10.010) give the only definition of a valid body with gaps that comes with theorems. A body is safe to compute with if ε ≥ δ ≥ λ: the gap it may have, the precision of point tests, and the accuracy of the data, in that order. Merging vertices to repair a body can destroy one that was fine, and taking a neighbourhood twice gives a larger set than taking it once, so tolerances add up along a chain.

**Homotopy.** [Shapiro](https://doi.org/10.1007/978-3-540-85521-7_10) shows that tolerance zones give the right shape if all zones and all their overlaps can be shrunk to a point, and the zones overlap exactly where the body says that its parts meet. By this paper, the conditions of Segal and of Jackson are rules of thumb, and neither is necessary.

**Contradictions need redundancy.** Zhu and Brüderlin (Utah report UUCS-93-018, 1993) say it best. A program can only contradict itself where one decision follows from others and is computed anyway. Their remedy for coincident surfaces is to replace one by the other everywhere, at once, before anything else is measured.

**Consistent and wrong.** [Sugihara, Iri, Inagaki and Imai](https://ftp1.cs.wisc.edu/pub/users/prem/for-prem/sugihara-algorithmica-2000.pdf) build only structures that some input could have, whatever the numbers say. The result is consistent, and there is no bound on how wrong it is.

**Answers that carry their own ε.** In the epsilon geometry of [Guibas, Salesin and Stolfi](https://doi.org/10.1145/73833.73857) a predicate gets no tolerance. It returns how far the input would have to move to make it true, and how far to make it false. Their complete results are for predicates and for convex hulls in the plane.

**Rounding exact answers.** After an exact boolean the coordinates are long, and they have to be rounded without making the body cross itself. [Devillers, Lazard and Lenhart](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SoCG.2018.30) move points by at most 3/2 grid units, with a bound of O(n¹⁵) in the worst case and O(n⁵) under mild assumptions. They cite that deciding whether a rounding without a change of topology exists is NP-hard already for polygons. All of this is for flat faces.

**Moving the input on purpose.** Halperin and Shelton, and [Mehlhorn, Osbild and Sagraloff](https://people.mpi-inf.mpg.de/~mehlhorn/ftp/ControlledPerturbationGeneralStrategy.pdf), move the input until every test is safe. This destroys contacts that were meant. A kernel whose users place a boss exactly on a plate cannot do that.

## The four theorems a boolean rests on

### Theorem A: what sewing guarantees (ours)

If every new or changed edge of the result is used exactly twice, once in each direction, and the new loops close, and if edges that were not touched keep both neighbours or lose both, then the result has no free edge, provided the inputs had none.

*Proof.* Each edge of the result is new, changed or untouched, and in all three cases it has its two uses. ∎

The theorem does not say that edges lie on their faces, that faces do not cross, or that the solid is the right one. It is the kind of guarantee that Sugihara and others give.

### Theorem B: right under a gap (ours, not proved)

Let K = 100 / sin θ. Assume:

1. Between the inputs, every vertex, edge and face of one body is either within τ/K of a feature of the other or at least Kτ from it. Two faces either lie within τ/K of each other over the whole of their common box, or cross at an angle of at least θ, or stay Kτ apart.
2. Within each input, vertices, and edges and faces that do not touch, are at least Kτ apart. Faces meet at angles that differ from 0 and π by at least θ.
3. The rounding η of every compared distance is at most τ/K.
4. Every comparison asks about the distance of two features, with a band between τ and 80τ, widened by 1/sin θ where a point is compared with a curve.

Then the first attempt succeeds, all places that ask one question get one answer, and every point farther than ε = 100τ / sin θ from both input boundaries is in the result exactly when the operation says so.

*Sketch.* Each compared number is a distance of features, or follows from one by at most two uses of Lemma 2. Under 1 to 3 it is below the smallest band or above the largest one, whatever arithmetic computed it. So each answer is a function of the exact configuration, with every "within τ/K" read as "together". By Lemma 1, "together" is an equivalence. The rules for splitting, labelling and sewing then work on one consistent configuration, and none of them finds a contradiction. The labels are right on each fragment because they are right at one place of it. A point farther than ε from both boundaries can be joined, without crossing a fragment, to a point next to a fragment, and it has the membership of that side.

What is missing is a list of all comparisons in the kernel with their bands, checked against assumption 4. The list changes with the code, so this stays a sketch until the comparisons are gathered in one place. The factor 100 is what the present constants add up to: a corner may claim 20τ, an edge shorter than four corner tolerances is dropped, and that makes 80τ.

Three remarks:

- The theorem does not produce a nearby exact model. For parts whose planes are forced through common points such a model need not exist, by the argument with Pascal's theorem. The claim about points far from the boundary does not need one.
- Nothing in the kernel measures K, so the kernel cannot say whether an input was inside the theorem.
- A legal result can leave the class. It can have a step of 1.1τ. So nothing follows about a chain of operations unless each result is brought back into the class.

*Evidence.* 3,600 random pairs of blocks with offsets from 0 to 1e-4 and angles from 0 to 1e-2 were combined with the tolerance in the middle of the widest gap (Lemma 3). With the first rule of the next section kept, all 2,345 pairs with a least angle above 0.05 and a room above 10 came out right. Of the 1,255 pairs with smaller angles, 252 were refused, so the condition on the angle is needed. "Right" means that 60 random points of the audit and one point beside each face agree. The blocks were fresh from the primitives, and results of earlier operations were not tested.

### Theorem C: one point in each cell is a proof (ours, the topology is standard)

Let the result be closed, and let its boundary lie within ε of the boundaries of A and B. Remove from space all points within ε of those two boundaries. On each connected piece of what is left, membership in A, in B and in the result is constant. So the result is right at every point farther than ε from both inputs if and only if it is right at one point of each piece.

*Proof.* The winding number of a closed oriented surface is constant on each connected set that does not meet the surface. ∎

**Corollary: what cannot detect a wrong label (ours).** Give any fragments any labels. Then vol(A ∪ B) + vol(A ∩ B) = vol(A) + vol(B) and vol(A − B) + vol(A ∩ B) = vol(A) hold all the same. If the wrong label sits on a whole group of fragments that has no contact with the other body, the result is closed as well, and `check` passes.

*Proof.* A union keeps the fragments labelled outside and an intersection those labelled inside, so together they keep each fragment once. The volume is a sum over fragments. A group without contact is a complete shell, so keeping or dropping all of it leaves every other edge with its two uses. ∎

So closure, `check` and the volume laws are blind to the fault with the largest effect. Only a point can see it. Random points, as in `audit`, find it with a chance that grows with the size of the lost piece.

### Theorem D: when two faces may become one (ours, for flat faces)

Join two flat faces only if every edge of both faces lies within τ of both planes. Then every edge of the joined face lies within 2τ of the plane that is kept, and this does not grow with the number of operations.

*Proof.* An edge of the joined face is an old edge or was cut out of one of the two faces, and an old edge is within τ of both planes by the test. The face f is the region of its plane inside the projections of its edges. The projection moves a point of an edge by at most τ, so every point on the rim of the region is within 2τ of the other plane. The distance to a plane is an affine function, so it is largest on the rim. Therefore the whole region, and every edge cut out of it, is within 2τ of the other plane. A later joining asks again for τ from both planes, so an edge that is farther off prevents it and nothing adds up. ∎

The bound is reached. Let the plane of f be at height 0, the edges of both faces at height τ, and the plane of g at 2τ. Everything passes the test, and an edge cut out of f at height 0 is 2τ from the kept plane at 2τ. If the edges of f lie in its plane exactly, the bound is τ. Two further conditions matter:

- Testing each face only against the other plane is not enough. If the edges of f are δ off their own plane, a new edge can be τ + δ off the kept one, and δ can grow from one operation to the next.
- Testing the joined face at the end, with its new edges and against the plane that is kept, gives τ with no proof needed. It also covers two faces of one body that both join a third face.

For curved faces the largest distance need not be on the rim. There the test has to bound the distance over the whole face.

## What exact arithmetic could and could not do

Exact geometric computation gives every sign correctly. [Yap's handbook chapter](https://www.csun.edu/~ctoth/Handbook/chap45.pdf) describes it: a filter, a more precise second try, and a bound below which a number must be zero. It would not make this kernel more reliable at the size of parts:

- **It answers another question.** Wrong answers came from bands that were asked in different ways. Between the noise of 1e-13 and the band of 1e-7 lie six orders of magnitude, so the sign of "distance minus τ" is almost never in doubt. The relation is not transitive even when every sign is exact.
- **It needs another remedy for contacts.** Ouchi and Keyser, who worked on the exact modeller ESOLID, write that it "fails for almost all degenerate situations" ("Handling degeneracies in exact boundary evaluation", 2004). They then move the inputs by a tolerance.
- **It keeps what nobody wants.** Two faces that are 1e-14 apart after a turn are different to an exact kernel, and the film between them becomes a solid.
- **It costs time.** [ESOLID's page](http://gamma.cs.unc.edu/ESOLID/) gives 620 s against 6.8 s for one model. In [Shewchuk's tables](https://people.eecs.berkeley.edu/~jrs/papers/robustr.pdf) the orientation of four points takes 0.25 µs in plain doubles, 0.6 µs with a filter that suffices and 33 to 43 µs exactly, on a 225 MHz machine.

Our own times for the question "on which side of a fourth plane do three planes meet", a determinant of degree four, on one core of a busy Core Ultra 7 155U. The planes meet within 100 mm of the origin, and the fourth plane misses the point by the distance in the heading.

| Method | Time | Signs left open or wrong at 1e-9, 1e-11, 1e-13 | The same at 1 km, at 1e-7, 1e-9 |
|---|---|---|---|
| Doubles | 11 ns | wrong in 0, 0.1, 3.5% | wrong in 0.1, 3.1% |
| Doubles with an error bound | 26 ns | open in 0, 3.4, 99% | open in 4, 99.5% |
| Intervals | 0.7 µs | open in 0, 0.9, 80% | open in 1.4, 81% |
| Double-double | 0.26 µs | none | none |
| Exact sums | 23 to 32 µs | none | none |

A whole cut of a block with a turned block took 129 µs on the same machine. At the size of parts a filter settles every sign that matters, because 1e-9 is a hundred times finer than the tolerance. Far from the origin, and at a tolerance of 0.1 τ, it does not, and there a second try in double-double has a use. Triangulation is the other place for exact signs, because its input points are final and a wrong sign gives crossing triangles.

## Tolerances that belong to an edge

Bodies made in Heartwood have edges that lie on their faces. Imported bodies may not: other programs write edges that are up to 1e-3 off. The conditions below are what the theory asks of a body with such edges. Jackson's come from [Boundary representation modelling with local tolerances](https://ftp1.cs.wisc.edu/pub/users/prem/jackson-SM-95.pdf). Jackson calls them conditions for a sensible model and claims no theorem.

1. **Nesting** (Jackson, Segal). The tolerance of a face is at most that of its edges, and that of an edge at most that of its vertices.
2. **The tube holds the curves** (Jackson). An edge with the tolerance t is the tube of radius t about one curve. It has to hold the trace of the edge on both faces along its whole length, and it ends inside the balls of its two vertices.
3. **An overlap means contact** (Jackson as a rule, Shapiro as a theorem). Two tubes, or a tube and a ball, may overlap only where the parts share a vertex, and the overlap must shrink to a point. A loop that raises a tolerance until something fits breaks this first.
4. **Sums, not maxima** (Jackson, Segal). Two things meet if their distance is at most t₁ + t₂. For things that came from different places the larger of the two is too small.
5. **ε ≥ δ ≥ λ** (Qi and Shapiro). A point test at a tolerant edge needs a band at least as wide as the gap there. A ray that goes through a gap of 1e-3 with a band of 1e-7 finds no wall.
6. **A distance test belongs to the parts it is about.** A gap of 1e-3 at one edge must not make a hole of 5e-4 elsewhere vanish. That is the argument against one tolerance for a whole imported body.
7. **Growth is recorded and has a limit** (Segal, Jackson). A merged part covers both zones. If a zone would reach a neighbour that it does not touch, the operation is refused.
8. **Tolerances scale with the body**, and a turn or a move does not change them.
9. **Do not repair what is valid** (Qi and Shapiro).

[Decision 6](../plan.md#decisions) says that a tolerance for each edge makes results depend on history. That is true, and one global number does not avoid it: without Theorem D, faces that are joined in a row drift by one tolerance with each step, and no tolerance is on record. The choice is between a dependence that is written down and one that is not.

## What the kernel builds on it

| Part | Rule it has to keep | Because of |
|---|---|---|
| `Chart::side`, `meet` in `query.rs` | A quick test with a box may only reject what is far away. The box of a face is made from its edges, and both the point and the surface may lie a tolerance or more off them, so the box needs room well above the tolerance | Lemma 1: both ways to ask "is this point on this face" must give one answer |
| `arrange`, `Sew::merge_faces` | Two faces become one only if every edge of the joined face, new ones included, lies within the tolerance of the surface that is kept. If not, they still count as coincident for the labels, and an edge stays between them | Theorem D and the lever |
| `arrange` | Coincidence is a relation between surfaces, decided once and over the boxes of all faces they carry. If f and g agree and g and h agree but f and h do not, the case is doubtful, and this tolerance is given up | Lemma 1 |
| `make_nodes` | A cluster of events with a diameter above the band of its members is a chain and not a corner | Lemma 1 |
| `edge_face`, `cut_section` | A band that compares a point with a curve is widened by 1/sin θ, with the true angle of the two surfaces. A corner that lies on both faces by record and is still farther away is a contradiction, and must not be skipped | Lemma 2 |
| `by_point` | A group of fragments without contact has one witness only, and no second one can contradict it. So its point must not lie within the tolerance of the other body, unless a coincident pair explains that | Theorem C |
| `sew`, `trace` | Keep a piece only if its uses balance, and a loop only if it closes | Theorem A |
| `retry` | A larger tolerance leaves a worse body and loses features, so only finer ones are tried. A result from such a step is returned only if it passes `check` at `TOL` | Theorem D |
| `clear_batch` | Tools that are cut together stay farther apart than twice the tolerance | Lemma 1 |
| All constants | Every band is a multiple of the tolerance plus a rounding term such as 1e-14 times the distance from the origin. A constant without a unit says what it is relative to | η grows with the distance from the origin |
| `SectionCurve` | The error of a computed point is the rounding divided by the sine of the angle between the two normals there | Lemma 2 |

**The attempts at other tolerances.** Trying several tolerances is a sound way to avoid a refusal, because Lemma 3 says that some tolerance has a gap around it. It is no way to find the answer that was meant. Two attempts can both succeed and mean different things: at 10τ, two walls 5τ apart are one wall. One hard corner would raise the tolerance for the whole operation and drop sound features far away from it. So the kernel tries only finer tolerances: 0.3, 0.1, 0.03 and 0.01τ. What such an attempt says is right farther than τ / sin θ from the inputs' boundaries, the same as for the first one. What it can add is a skin thinner than τ between faces that agree less well than the finer tolerance.

This was measured on 15,000 pairs of blocks that agree almost, with three operations each. 4,368 of these failed at τ. The steps 0.1, 10 and 100τ settled all but 587 of them, the finer steps all but 501.

**Inherited numbers.** A boolean here invents no surface. Every surface of the result is the same object as in an input, a corner keeps the position of an input corner, and an edge is computed once from its two surfaces. So a chain of cuts does not drift. This was measured in December 2026 on commit a18b09d: a random turned block was cut out of a cube and put back 300 times, and the corners were where they had been to the last bit. With a random turn of everything in each of 200 rounds, corners were 2.5e-13 off at the origin and 8.3e-10 off at 100 m. Kernels that fit new curves in each step cannot have this property. Whoever changes how surfaces, corners or section curves are kept has to preserve it.

**Turning.** 3,000 random turns moved edges 8e-12 off their faces at the origin and 6e-9 at 1 km. The growth is about linear, so at 10 km a few thousand turns would reach the tolerance.

## Ideas beyond the literature

These were not found built anywhere, in a search that was not complete.

1. **A boolean that returns its own warranty.** During an attempt, keep the largest distance that counted as together and the smallest that counted as apart. Their ratio is the room of Lemma 3. With the least angle, Theorem B turns it into one sentence for the user: "right everywhere except within 3e-7 mm of the input faces". *To refute it:* find a pair with a room above 10 and a least angle above 0.05 whose result is wrong, with curved faces and with bodies that are results of earlier operations.
2. **A certificate that is cheaper than the operation.** Theorem C asks for one point in each cell. The kernel knows the groups of fragments that share a label, so one point on each side of one fragment of each group is enough, as long as the cut lines are complete. For a cut of two blocks 38 points took 133 µs with a plain search over all faces, about as long as the cut. *To refute it:* flip the label of one random group before sewing, on the 88 parts of the benchmark, and count the flips that the points miss. The theorem says none.
3. **Move the tolerance, not the input.** Draw the tolerance evenly on a logarithmic scale from a range of D decades. With N doubtful distances, the chance that one of them lies within a factor K of the tolerance is at most 2N log₁₀K / D, because each distance spoils an interval of 2 log₁₀K decades (Lemma 4, ours). For D = 4, K = 3 and one doubtful distance, a draw is good with a chance of at least 76%, and four draws all fail with a chance of at most 0.4%. A fixed list of four tolerances has no such bound. The draws must come from the input, so that the same input gives the same answer. *To refute it:* on pairs that are refused today, compare the four fixed steps with four draws and with the widest gap.
4. **Reach as a part of coincidence.** A merged surface carries the box in which the identity was tested, and a later use outside that box tests again. *To refute it:* extend a merged face by later joins, and see how often the second test disagrees with the first. If never, the box is not needed.
5. **Exact reversal as a test for everything.** Cutting a piece out and putting it back returns the same corners to the last bit. That is much sharper than a test of the volume, and it needs no other kernel. *First experiment:* free-form tools and the 88 parts. Each corner that differs in one bit marks a place where a number was computed twice.
6. **Two cheap relatives.** The result must have the same number of faces when both inputs are turned by 0.001 rad, and `a + b` and `b + a` must agree within a few tolerances.
7. **A suspicion.** There may be no rule that keeps a chain inside the class of Theorem B without sometimes changing the topology, because that is close to the rounding problem that is NP-hard. If so, the honest contract is to refuse, to name the two features that are too close, and to let the caller decide.

## Sources

Read in full:

- C. Hoffmann, J. Hopcroft, M. Karasick, ["Towards implementing robust geometric computations"](https://doi.org/10.1145/73393.73405), read as Purdue report CSD-TR-729, 1987, and ["Robust set operations on polyhedral solids"](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Hoffmann-IEEE-1989-Robust_set_operations_on_polyhedral_solids.pdf), 1989, read as report CSD-TR-723
- M. Segal, ["Using tolerances to guarantee valid polyhedral modeling results"](https://doi.org/10.1145/97879.97891), SIGGRAPH 1990
- D. Jackson, ["Boundary representation modelling with local tolerances"](https://ftp1.cs.wisc.edu/pub/users/prem/jackson-SM-95.pdf), Solid Modeling 1995
- J. Qi, V. Shapiro, ["ε-topological formulation of tolerant solid modeling"](https://doi.org/10.1016/j.cad.2005.10.010), CAD 38(4), 2006, read as the authors' version
- V. Shapiro, ["Homotopy conditions for tolerant geometric queries"](https://doi.org/10.1007/978-3-540-85521-7_10), read as the authors' version of 2006
- X. Zhu, B. Brüderlin, "Robust solid modeling by avoiding redundancy for manifold objects in boundary representation", University of Utah report UUCS-93-018, 1993
- L. Guibas, D. Salesin, J. Stolfi, ["Epsilon geometry: building robust algorithms from imprecise computations"](https://doi.org/10.1145/73833.73857), 1989
- K. Sugihara, M. Iri, H. Inagaki, T. Imai, ["Topology-oriented implementation"](https://ftp1.cs.wisc.edu/pub/users/prem/for-prem/sugihara-algorithmica-2000.pdf), Algorithmica 27, 2000
- C. Hoffmann, ["Robustness in geometric computations"](https://doi.org/10.1115/1.1375815), 2001, and C. Hoffmann, N. Stewart, ["Accuracy and semantics in shape-interrogation applications"](https://doi.org/10.1016/j.gmod.2005.01.001), 2005. The first reports a growing agreement that exact computation is the way. The second says that exact arithmetic on uncertain data yields very thin sets that mean nothing. This note sides with the second.
- C. Yap, ["Robust geometric computation"](https://www.csun.edu/~ctoth/Handbook/chap45.pdf), a chapter of the Handbook of Discrete and Computational Geometry. An older edition was read, where it is chapter 35.
- K. Ouchi, J. Keyser, "Handling degeneracies in exact boundary evaluation", Solid Modeling 2004

Read in part:

- O. Devillers, S. Lazard, W. Lenhart, ["3D snap rounding"](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SoCG.2018.30), SoCG 2018, and S. Fortune, ["Vertex-rounding a three-dimensional polyhedral subdivision"](https://doi.org/10.1145/276884.276897), 1998
- K. Mehlhorn, R. Osbild, M. Sagraloff, ["Reliable and efficient computational geometry via controlled perturbation"](https://people.mpi-inf.mpg.de/~mehlhorn/ftp/ControlledPerturbationGeneralStrategy.pdf), and D. Halperin, C. Shelton, ["A perturbation scheme for spherical arrangements with application to molecular modeling"](https://doi.org/10.1016/S0925-7721(98)00014-5), read as MIT AI Memo 1618, 1997
- J. Shewchuk, ["Adaptive precision floating-point arithmetic and fast robust geometric predicates"](https://people.eecs.berkeley.edu/~jrs/papers/robustr.pdf), 1997, tables 4 and 9
- The [ESOLID page](http://gamma.cs.unc.edu/ESOLID/)

Only the abstracts of these were read, and nothing here rests on them: Milenkovic 1988, Hu, Patrikalakis and Ye 1996, Andersson, Dorney, Peters and Stewart 1995, and Edelsbrunner and Mücke 1990 on symbolic perturbation.
